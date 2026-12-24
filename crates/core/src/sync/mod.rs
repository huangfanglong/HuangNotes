//! Sync over remotes that can only store and list objects.
//!
//! Each device writes packs: encrypted batches of the present state of things
//! it changed. It reads the packs of all others and merges them. Nothing on
//! the remote is ever changed, and no device has to be online for another.
//! When small packs pile up, a device rolls them into one and deletes them.

mod records;
mod tree;
mod vault;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;

use futures::{StreamExt, TryStreamExt, stream};
use huangnotes_remote::{Remote, RemoteError, RemoteObject};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::db::{get_kv, set_kv};
use crate::error::{Error, Result};
use crate::files::FileInfo;
use crate::ids::{now_ms, random_name};
use crate::library::{Entity, Library};
use records::{Applied, Record};
pub use vault::{Header, Vault, attach, change_passphrase, libraries};

/// A place the library syncs with.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteInfo {
    pub id: i64,
    pub kind: String,
    pub config: serde_json::Value,
    pub synced_at: Option<i64>,
    pub paused: bool,
    /// Changes that still have to go there.
    pub waiting: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct SyncOptions {
    /// Files up to this size are fetched right away, larger ones when they
    /// are opened.
    pub fetch_up_to: u64,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub step: Step,
    pub done: u32,
    pub total: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    Receiving,
    Sending,
    SendingFiles,
    ReceivingFiles,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub received: u32,
    pub sent: u32,
    pub files: u32,
    /// Notes where two devices changed the same words. The other version of
    /// each is in its history.
    pub conflicts: Vec<String>,
    /// Notes that lost their place in the tree and now stand at the top.
    pub recovered: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Pack {
    format: u32,
    device: String,
    at: i64,
    records: Vec<Record>,
}

/// Says that `packs` hold everything that was in `replaces`.
#[derive(Serialize, Deserialize)]
struct Manifest {
    packs: Vec<String>,
    replaces: Vec<String>,
}

const FORMAT: u32 = 1;
const PACK_BYTES: usize = 3 << 20;
const PACK_RECORDS: usize = 4000;
const SMALL: u64 = 512 << 10;
/// Small packs that may pile up before they are rolled into one.
const PILE: usize = 64;
const PART: usize = 16 << 20;

const DONE: i64 = 1;
const GONE: i64 = 2;
const UNREADABLE: i64 = 3;

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(work).await.map_err(|e| Error::Damaged(format!("A background task stopped ({e}).")))?
}

type Report<'a> = &'a (dyn Fn(Progress) + Send + Sync);

/// One library talking to one remote.
struct Session<'a> {
    lib: Library,
    id: i64,
    remote: &'a dyn Remote,
    vault: Vault,
    report: Report<'a>,
}

/// Receives everything new, then sends everything that waits.
pub async fn sync(
    lib: &Library,
    id: i64,
    remote: &dyn Remote,
    vault: &Vault,
    options: SyncOptions,
    report: Report<'_>,
) -> Result<Outcome> {
    let session = Session { lib: lib.clone(), id, remote, vault: vault.clone(), report };
    let mut out = Outcome::default();
    session.receive(&mut out).await?;
    session.send(&mut out).await?;
    session.send_files(&mut out).await?;
    session.fetch_files(options, &mut out).await?;
    session.tidy().await?;
    let lib = lib.clone();
    blocking(move || {
        lib.maintain(|db| {
            db.execute("UPDATE remotes SET synced_at = ? WHERE id = ?", params![now_ms(), id])?;
            Ok(())
        })
    })
    .await?;
    Ok(out)
}

/// Fetches one file now. `false` if the remote doesn't have it (yet).
pub async fn fetch_file(lib: &Library, id: i64, remote: &dyn Remote, vault: &Vault, hash: &str) -> Result<bool> {
    let session = Session { lib: lib.clone(), id, remote, vault: vault.clone(), report: &|_| {} };
    session.discover().await?;
    session.fetch(hash).await
}

impl Session<'_> {
    /// Learns which objects the remote has.
    async fn discover(&self) -> Result<()> {
        let (lib, id) = (self.lib.clone(), self.id);
        let cursor: Option<String> = blocking(move || {
            Ok(lib.read()?.query_row("SELECT cursor FROM remotes WHERE id = ?", [id], |r| r.get(0))?)
        })
        .await?;
        let listing = self.remote.list(cursor.as_deref()).await?;
        // A cursor that counts from another start means that the channel, the
        // folder or the server's list is a new one, so this lists all it has.
        let full = cursor.as_deref().map(start_of) != listing.cursor.as_deref().map(start_of) || cursor.is_none();
        let (lib, vault) = (self.lib.clone(), self.vault.clone());
        blocking(move || {
            lib.write(|w| {
                let known: bool =
                    w.tx.query_row("SELECT EXISTS(SELECT 1 FROM objects WHERE remote = ? AND done = 1)", [id], |r| {
                        r.get(0)
                    })?;
                let mut has_key = false;
                let mut add = w.tx.prepare(
                    "INSERT INTO objects VALUES (?, ?, ?, ?, ?)
                     ON CONFLICT DO UPDATE SET locator = excluded.locator, done = CASE WHEN done = 2 THEN 0 ELSE done END",
                )?;
                for object in &listing.objects {
                    let Some((kind, _)) = vault.split(&object.name) else { continue };
                    has_key |= kind == "key";
                    let todo = matches!(kind, "p" | "m" | "s");
                    add.execute(params![id, object.name, object.locator, object.size as i64, i64::from(!todo)])?;
                }
                drop(add);
                if full && known && !has_key {
                    return Err(Error::invalid(
                        "The library is no longer in this place. Disconnect it and connect again to store it there anew.",
                    ));
                }
                w.tx.execute("UPDATE remotes SET cursor = ? WHERE id = ?", params![listing.cursor, id])?;
                Ok(())
            })
        })
        .await
    }

    async fn todo(&self, kind: &'static str) -> Result<Vec<RemoteObject>> {
        let (lib, id, prefix) = (self.lib.clone(), self.id, self.vault.name(kind, ""));
        blocking(move || {
            let db = lib.read()?;
            let mut query = db.prepare_cached(
                "SELECT name, locator, size FROM objects WHERE remote = ? AND done = 0 AND name GLOB ? ORDER BY name",
            )?;
            let rows = query.query_map(params![id, format!("{prefix}*")], object)?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
        .await
    }

    async fn finish(&self, name: String, state: i64) -> Result<()> {
        let (lib, id) = (self.lib.clone(), self.id);
        blocking(move || {
            lib.maintain(|db| {
                db.execute("UPDATE objects SET done = ? WHERE remote = ? AND name = ?", params![state, id, name])?;
                Ok(())
            })
        })
        .await
    }

    async fn receive(&self, out: &mut Outcome) -> Result<()> {
        let mut check = BTreeSet::new();
        // A pack may vanish between listing and reading because another device
        // rolled it up. The next listing then shows what took its place.
        for _ in 0..3 {
            self.discover().await?;
            let mut packs = self.follow_manifests().await?;
            packs.extend(self.todo("p").await?);
            let total = packs.len() as u32;
            let mut missing = false;
            let mut bodies = stream::iter(packs)
                .map(|object| async move {
                    let body = match self.remote.get(&object).await {
                        Ok(body) => Some(body),
                        Err(RemoteError::Missing(_)) => None,
                        Err(e) => return Err(Error::from(e)),
                    };
                    Ok((object, body))
                })
                .buffered(4);
            let mut done = 0;
            while let Some((object, body)) = bodies.try_next().await? {
                match body {
                    Some(body) => {
                        let applied = self.apply(object, body, out).await?;
                        check.extend(applied.check);
                        out.conflicts.extend(applied.conflicts);
                    }
                    None => {
                        missing = true;
                        self.finish(object.name, GONE).await?;
                    }
                }
                done += 1;
                (self.report)(Progress { step: Step::Receiving, done, total });
            }
            if !missing {
                break;
            }
        }
        if !check.is_empty() {
            let lib = self.lib.clone();
            out.recovered = blocking(move || lib.write(|w| w.settle_tree(&check))).await?;
        }
        out.conflicts.sort();
        out.conflicts.dedup();
        Ok(())
    }

    /// Reads manifests and returns the rolled packs that hold something new.
    async fn follow_manifests(&self) -> Result<Vec<RemoteObject>> {
        let mut out = Vec::new();
        for object in self.todo("m").await? {
            let body = match self.remote.get(&object).await {
                Ok(body) => body,
                Err(RemoteError::Missing(_)) => {
                    self.finish(object.name, GONE).await?;
                    continue;
                }
                Err(e) => return Err(e.into()),
            };
            let manifest: Manifest = serde_json::from_slice(&self.vault.open(&object.name, &body)?)?;
            let (lib, id) = (self.lib.clone(), self.id);
            let packs = blocking(move || {
                lib.write(|w| {
                    let mut applied =
                        w.tx.prepare("SELECT 1 FROM objects WHERE remote = ? AND name = ? AND done = 1")?;
                    let mut all = true;
                    for name in &manifest.replaces {
                        all &= applied.exists(params![id, name])?;
                    }
                    let mut settle =
                        w.tx.prepare("UPDATE objects SET done = 1 WHERE remote = ? AND name = ? AND done <> 1")?;
                    for name in manifest.replaces.iter().chain(all.then_some(&manifest.packs).into_iter().flatten()) {
                        settle.execute(params![id, name])?;
                    }
                    settle.execute(params![id, object.name])?;
                    let mut find = w.tx.prepare(
                        "SELECT name, locator, size FROM objects WHERE remote = ? AND name = ? AND done = 0",
                    )?;
                    let mut packs = Vec::new();
                    for name in &manifest.packs {
                        packs.extend(find.query_row(params![id, name], self::object).optional()?);
                    }
                    Ok(packs)
                })
            })
            .await?;
            out.extend(packs);
        }
        Ok(out)
    }

    async fn apply(&self, object: RemoteObject, body: Vec<u8>, out: &mut Outcome) -> Result<Applied> {
        let (lib, id, vault) = (self.lib.clone(), self.id, self.vault.clone());
        let name = object.name.clone();
        let result = blocking(move || {
            let pack = read_pack(&vault, &object.name, &body)?;
            if pack.format > FORMAT {
                return Err(Error::invalid(
                    "Another device uses a newer HuangNotes. Update this one, then sync again.",
                ));
            }
            lib.write_from(Some(id), |w| {
                let mut applied = Applied::default();
                let mut items = w.tx.prepare("INSERT OR IGNORE INTO pack_items VALUES (?, ?, ?, ?)")?;
                for record in &pack.records {
                    if let Some((entity, key)) = w.apply(record, &mut applied)?
                        && object.size < SMALL
                    {
                        items.execute(params![id, object.name, entity.name(), key])?;
                    }
                }
                w.tx.execute("UPDATE objects SET done = 1 WHERE remote = ? AND name = ?", params![id, object.name])?;
                Ok((applied, pack.records.len() as u32))
            })
        })
        .await;
        match result {
            Ok((applied, count)) => {
                out.received += count;
                Ok(applied)
            }
            // One broken pack must not stop all others for ever.
            Err(Error::Damaged(why)) => {
                tracing::warn!("skipping {name}: {why}");
                self.finish(name, UNREADABLE).await?;
                Ok(Applied::default())
            }
            Err(e) => Err(e),
        }
    }

    async fn send(&self, out: &mut Outcome) -> Result<()> {
        let (lib, id) = (self.lib.clone(), self.id);
        let total = blocking(move || {
            Ok(lib.read()?.query_row("SELECT COUNT(*) FROM dirty WHERE remote = ?", [id], |r| r.get::<_, u32>(0))?)
        })
        .await?;
        let mut done = 0;
        loop {
            let (lib, vault) = (self.lib.clone(), self.vault.clone());
            let Some(batch) = blocking(move || collect(&lib, id, &vault)).await? else { return Ok(()) };
            if let Some((name, body)) = batch.pack {
                let object = self.remote.put(&name, body).await?;
                let (lib, items) = (self.lib.clone(), batch.items.clone());
                blocking(move || {
                    note_pack(&lib, id, &object, &items)?;
                    lib.note_push()
                })
                .await?;
                out.sent += batch.items.len() as u32;
            }
            done += batch.items.len() as u32;
            let lib = self.lib.clone();
            blocking(move || {
                lib.write(|w| {
                    let mut clear =
                        w.tx.prepare("DELETE FROM dirty WHERE remote = ? AND entity = ? AND key = ? AND turn = ?")?;
                    for (entity, key, turn) in &batch.items {
                        clear.execute(params![id, entity.name(), key, turn])?;
                    }
                    Ok(())
                })
            })
            .await?;
            (self.report)(Progress { step: Step::Sending, done, total: total.max(done) });
        }
    }

    fn part_size(&self) -> usize {
        // Room for the nonce and the tag.
        self.remote.limits().max_object.saturating_sub(64).clamp(1, PART)
    }

    async fn send_files(&self, out: &mut Outcome) -> Result<()> {
        let (lib, id) = (self.lib.clone(), self.id);
        let waiting: Vec<FileInfo> = blocking(move || {
            let db = lib.read()?;
            let mut query = db.prepare_cached(
                "SELECT hash FROM files f WHERE here = 1
                   AND NOT EXISTS(SELECT 1 FROM sent_files s WHERE s.remote = ? AND s.hash = f.hash)
                   AND EXISTS(SELECT 1 FROM file_uses u WHERE u.hash = f.hash) ORDER BY size",
            )?;
            let hashes: Vec<String> = query.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
            let infos = hashes.iter().map(|h| crate::files::file(&db, h)).collect::<Result<Vec<_>>>()?;
            Ok(infos.into_iter().flatten().collect())
        })
        .await?;
        let total = waiting.len() as u32;
        for (i, file) in waiting.into_iter().enumerate() {
            (self.report)(Progress { step: Step::SendingFiles, done: i as u32, total });
            self.send_file(&file).await?;
            out.files += 1;
        }
        Ok(())
    }

    async fn send_file(&self, file: &FileInfo) -> Result<()> {
        let path = self.lib.stored_file(file);
        let len = tokio::fs::metadata(&path).await?.len();
        let size = self.part_size() as u64;
        let count = len.div_ceil(size).max(1);
        let base = self.vault.name(if file.sealed { "x" } else { "b" }, &self.vault.file_name(&file.hash, file.sealed));
        for part in 0..count {
            let name = format!("{base}-{part:05}-{count:05}");
            let (lib, id, known) = (self.lib.clone(), self.id, name.clone());
            // Sent before the connection broke, or by another device.
            let there = blocking(move || {
                Ok(lib
                    .read()?
                    .prepare_cached("SELECT 1 FROM objects WHERE remote = ? AND name = ?")?
                    .exists(params![id, known])?)
            })
            .await?;
            if there {
                continue;
            }
            let (vault, path, about) = (self.vault.clone(), path.clone(), name.clone());
            let body = blocking(move || {
                use std::io::{Read, Seek, SeekFrom};
                let mut file = std::fs::File::open(path)?;
                file.seek(SeekFrom::Start(part * size))?;
                let mut plain = Vec::new();
                file.take(size).read_to_end(&mut plain)?;
                Ok(vault.seal(&about, &plain))
            })
            .await?;
            let object = self.remote.put(&name, body).await?;
            let (lib, id) = (self.lib.clone(), self.id);
            blocking(move || note_pack(&lib, id, &object, &[])).await?;
        }
        let (lib, id, hash) = (self.lib.clone(), self.id, file.hash.clone());
        blocking(move || {
            lib.maintain(|db| {
                db.execute("INSERT OR IGNORE INTO sent_files VALUES (?, ?)", params![id, hash])?;
                Ok(())
            })
        })
        .await
    }

    async fn fetch_files(&self, options: SyncOptions, out: &mut Outcome) -> Result<()> {
        let lib = self.lib.clone();
        let wanted: Vec<String> = blocking(move || {
            let db = lib.read()?;
            let mut query = db.prepare_cached(
                "SELECT hash FROM files f WHERE here = 0 AND size <= ?
                   AND EXISTS(SELECT 1 FROM file_uses u WHERE u.hash = f.hash) ORDER BY size",
            )?;
            let rows = query.query_map([options.fetch_up_to.min(i64::MAX as u64) as i64], |r| r.get(0))?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
        .await?;
        let total = wanted.len() as u32;
        for (i, hash) in wanted.iter().enumerate() {
            (self.report)(Progress { step: Step::ReceivingFiles, done: i as u32, total });
            if self.fetch(hash).await? {
                out.files += 1;
            }
        }
        Ok(())
    }

    /// Puts a file together from its parts. `false` while parts are missing.
    async fn fetch(&self, hash: &str) -> Result<bool> {
        for sealed in [false, true] {
            let base = self.vault.name(if sealed { "x" } else { "b" }, &self.vault.file_name(hash, sealed));
            let (lib, id, pattern) = (self.lib.clone(), self.id, format!("{base}-*"));
            let parts: Vec<RemoteObject> = blocking(move || {
                let db = lib.read()?;
                let mut query = db.prepare_cached(
                    "SELECT name, locator, size FROM objects WHERE remote = ? AND name GLOB ? ORDER BY name",
                )?;
                Ok(query.query_map(params![id, pattern], object)?.collect::<Result<_, _>>()?)
            })
            .await?;
            let Some(count) = parts.first().and_then(|p| p.name.rsplit('-').next()?.parse::<usize>().ok()) else {
                continue;
            };
            // Devices with different part sizes may both have sent the file.
            let suffix = format!("-{count:05}");
            let parts: Vec<_> = parts.into_iter().filter(|p| p.name.ends_with(&suffix)).collect();
            if parts.len() != count {
                continue;
            }
            let partial = self.lib.dir().join("files").join(format!("partial-{}", random_name(12)));
            let done = self.assemble(hash, &parts, &partial, sealed).await;
            let _ = tokio::fs::remove_file(&partial).await;
            return done;
        }
        Ok(false)
    }

    async fn assemble(
        &self,
        hash: &str,
        parts: &[RemoteObject],
        partial: &std::path::Path,
        sealed: bool,
    ) -> Result<bool> {
        let mut hasher = blake3::Hasher::new();
        for (i, part) in parts.iter().enumerate() {
            let body = match self.remote.get(part).await {
                Ok(body) => body,
                Err(RemoteError::Missing(_)) => return Ok(false),
                Err(e) => return Err(e.into()),
            };
            let (vault, name, path) = (self.vault.clone(), part.name.clone(), partial.to_owned());
            hasher = blocking(move || {
                let plain = vault.open(&name, &body)?;
                hasher.update(&plain);
                std::fs::OpenOptions::new().create(true).append(true).open(path)?.write_all(&plain)?;
                Ok(hasher)
            })
            .await?;
            (self.report)(Progress { step: Step::ReceivingFiles, done: i as u32 + 1, total: parts.len() as u32 });
        }
        if !sealed && hasher.finalize().to_hex().as_str() != hash {
            return Err(Error::Damaged("A synced file arrived incomplete.".into()));
        }
        let (lib, hash, path) = (self.lib.clone(), hash.to_owned(), partial.to_owned());
        blocking(move || lib.receive_file(&hash, &path, sealed)).await?;
        Ok(true)
    }

    /// Rolls a pile of small packs into one, then deletes them.
    async fn tidy(&self) -> Result<()> {
        let (lib, id, vault) = (self.lib.clone(), self.id, self.vault.clone());
        let rolled = blocking(move || roll_up(&lib, id, &vault)).await?;
        let Some(rolled) = rolled else { return Ok(()) };
        let mut packs = Vec::new();
        for (name, body, items) in rolled.packs {
            let object = self.remote.put(&name, body).await?;
            let lib = self.lib.clone();
            blocking(move || note_pack(&lib, id, &object, &items)).await?;
            packs.push(name);
        }
        let name = self.vault.name("m", &format!("{:012x}{}", now_ms(), random_name(4)));
        let manifest = Manifest { packs, replaces: rolled.replaces.iter().map(|o| o.name.clone()).collect() };
        let object = self.remote.put(&name, self.vault.seal(&name, &serde_json::to_vec(&manifest)?)).await?;
        let lib = self.lib.clone();
        blocking(move || note_pack(&lib, id, &object, &[])).await?;
        // Only now that the new packs and their manifest are stored.
        self.remote.delete(&rolled.replaces).await?;
        let lib = self.lib.clone();
        blocking(move || {
            lib.write(|w| {
                for object in &rolled.replaces {
                    // The rows stay, so that a late listing doesn't bring the
                    // packs back as something new.
                    w.tx.execute("DELETE FROM pack_items WHERE remote = ? AND pack = ?", params![id, object.name])?;
                }
                Ok(())
            })
        })
        .await
    }
}

/// A cursor without the number at its end.
fn start_of(cursor: &str) -> &str {
    cursor.trim_end_matches(|c: char| c.is_ascii_digit())
}

fn object(r: &rusqlite::Row) -> rusqlite::Result<RemoteObject> {
    Ok(RemoteObject { name: r.get(0)?, locator: r.get(1)?, size: r.get::<_, i64>(2)? as u64 })
}

type Item = (Entity, String, i64);

/// Remembers an object this device stored.
fn note_pack(lib: &Library, id: i64, object: &RemoteObject, items: &[Item]) -> Result<()> {
    lib.write(|w| {
        w.tx.execute(
            "INSERT OR REPLACE INTO objects VALUES (?, ?, ?, ?, ?)",
            params![id, object.name, object.locator, object.size as i64, DONE],
        )?;
        if object.size < SMALL {
            let mut add = w.tx.prepare("INSERT OR IGNORE INTO pack_items VALUES (?, ?, ?, ?)")?;
            for (entity, key, _) in items {
                add.execute(params![id, object.name, entity.name(), key])?;
            }
        }
        Ok(())
    })
}

fn read_pack(vault: &Vault, name: &str, body: &[u8]) -> Result<Pack> {
    let plain = vault.open(name, body)?;
    let mut bytes = Vec::new();
    let mut unpacked = std::io::Read::take(zstd::stream::read::Decoder::new(plain.as_slice())?, 1 << 30);
    std::io::Read::read_to_end(&mut unpacked, &mut bytes).map_err(|e| Error::Damaged(e.to_string()))?;
    rmp_serde::from_slice(&bytes).map_err(|e| Error::Damaged(e.to_string()))
}

fn write_pack(lib: &Library, vault: &Vault, name: &str, records: Vec<Record>) -> Result<Vec<u8>> {
    let pack = Pack { format: FORMAT, device: lib.device().to_owned(), at: now_ms(), records };
    let bytes = rmp_serde::to_vec(&pack).map_err(|e| Error::Damaged(e.to_string()))?;
    Ok(vault.seal(name, &zstd::bulk::compress(&bytes, 3)?))
}

struct Batch {
    /// Name and body. `None` when nothing in the batch exists any more.
    pack: Option<(String, Vec<u8>)>,
    items: Vec<Item>,
}

/// Takes the next things that wait for a remote and packs them.
fn collect(lib: &Library, id: i64, vault: &Vault) -> Result<Option<Batch>> {
    let mut items = Vec::new();
    let mut records = Vec::new();
    {
        let db = lib.read()?;
        let mut query = db.prepare_cached("SELECT key, turn FROM dirty WHERE remote = ? AND entity = ? LIMIT ?")?;
        let mut size = 0;
        'full: for entity in Entity::ALL {
            let room = PACK_RECORDS - items.len();
            let rows: Vec<(String, i64)> = query
                .query_map(params![id, entity.name(), room as i64], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<_, _>>()?;
            for (key, turn) in rows {
                if let Some(record) = records::load(&db, entity, &key)? {
                    size += record.1.len();
                    records.push(record);
                }
                items.push((entity, key, turn));
                if size >= PACK_BYTES || items.len() >= PACK_RECORDS {
                    break 'full;
                }
            }
        }
    }
    if items.is_empty() {
        return Ok(None);
    }
    if records.is_empty() {
        return Ok(Some(Batch { pack: None, items }));
    }
    // The number is used up before the pack leaves, so that a crash in between
    // can't lead to two different packs with one name.
    let number = lib.maintain(|db| {
        let next = get_kv(db, "pack_number")?.and_then(|n| n.parse::<u64>().ok()).unwrap_or(0) + 1;
        set_kv(db, "pack_number", &next.to_string())?;
        Ok(next)
    })?;
    let name = vault.name("p", &format!("{}-{number:08x}", lib.device()));
    let body = write_pack(lib, vault, &name, records)?;
    Ok(Some(Batch { pack: Some((name, body)), items }))
}

struct Rolled {
    packs: Vec<(String, Vec<u8>, Vec<Item>)>,
    replaces: Vec<RemoteObject>,
}

fn roll_up(lib: &Library, id: i64, vault: &Vault) -> Result<Option<Rolled>> {
    let db = lib.read()?;
    let pattern = |kind: &str| format!("{}*", vault.name(kind, ""));
    let waiting: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM dirty WHERE remote = ?)", [id], |r| r.get(0))?;
    let small: Vec<RemoteObject> = db
        .prepare(
            "SELECT name, locator, size FROM objects o WHERE remote = ?1 AND done = 1 AND size < ?2
               AND (name GLOB ?3 OR name GLOB ?4)
               AND EXISTS(SELECT 1 FROM pack_items i WHERE i.remote = ?1 AND i.pack = o.name)",
        )?
        .query_map(params![id, SMALL as i64, pattern("p"), pattern("s")], object)?
        .collect::<Result<_, _>>()?;
    if waiting || small.len() < PILE {
        return Ok(None);
    }
    let mut wanted: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    let mut items = db.prepare("SELECT entity, key FROM pack_items WHERE remote = ? AND pack = ?")?;
    for pack in &small {
        for row in items.query_map(params![id, pack.name], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))? {
            let (entity, key): (String, String) = row?;
            if let Some(entity) = Entity::ALL.iter().position(|e| e.name() == entity) {
                wanted.entry(entity).or_default().insert(key);
            }
        }
    }
    let roll = random_name(8);
    let mut packs = Vec::new();
    let mut records = Vec::new();
    let mut names = Vec::new();
    let mut size = 0;
    let mut close = |records: &mut Vec<Record>, names: &mut Vec<Item>| -> Result<()> {
        let name = vault.name("s", &format!("{roll}-{:04x}", packs.len()));
        packs.push((name.clone(), write_pack(lib, vault, &name, std::mem::take(records))?, std::mem::take(names)));
        Ok(())
    };
    for (entity, keys) in wanted {
        for key in keys {
            let entity = Entity::ALL[entity];
            let Some(record) = records::load(&db, entity, &key)? else { continue };
            size += record.1.len();
            records.push(record);
            names.push((entity, key, 0));
            if size >= PACK_BYTES {
                close(&mut records, &mut names)?;
                size = 0;
            }
        }
    }
    if !records.is_empty() {
        close(&mut records, &mut names)?;
    }
    Ok(Some(Rolled { packs, replaces: small }))
}

impl Library {
    pub fn remotes(&self) -> Result<Vec<RemoteInfo>> {
        let db = self.read()?;
        let mut query = db.prepare(
            "SELECT id, kind, config, synced_at, paused, (SELECT COUNT(*) FROM dirty WHERE remote = remotes.id) FROM remotes ORDER BY id",
        )?;
        let rows = query.query_map([], |r| {
            Ok(RemoteInfo {
                id: r.get(0)?,
                kind: r.get(1)?,
                config: serde_json::from_str(r.get_ref(2)?.as_str()?).unwrap_or_default(),
                synced_at: r.get(3)?,
                paused: r.get(4)?,
                waiting: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn update_remote(&self, id: i64, config: &serde_json::Value) -> Result<()> {
        self.maintain(|db| {
            db.execute("UPDATE remotes SET config = ? WHERE id = ?", params![config.to_string(), id])?;
            Ok(())
        })
    }

    pub fn pause_remote(&self, id: i64, paused: bool) -> Result<()> {
        self.maintain(|db| {
            db.execute("UPDATE remotes SET paused = ? WHERE id = ?", params![paused, id])?;
            Ok(())
        })
    }

    /// Stops syncing with a remote. What is stored there stays.
    pub fn forget_remote(&self, id: i64) -> Result<()> {
        self.write(|w| {
            for table in ["dirty", "objects", "pack_items", "sent_files"] {
                w.tx.execute(&format!("DELETE FROM {table} WHERE remote = ?"), [id])?;
            }
            w.tx.execute("DELETE FROM remotes WHERE id = ?", [id])?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests;
