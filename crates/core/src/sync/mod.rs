//! Sync over remotes that can only store and list objects.
//!
//! Each device writes packs: encrypted batches of the present state of things
//! it changed. It reads the packs of all others and merges them. Nothing on
//! the remote is ever changed, and no device has to be online for another.
//! What is out of date there is cleared away by `clear`.

mod clear;
mod records;
mod tree;
mod vault;

use std::collections::{BTreeSet, HashSet};
use std::io::Write as _;

use futures::{StreamExt, TryStreamExt, stream};
use huangnotes_remote::{Remote, RemoteError, RemoteObject};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::db::{delete_kv, get_kv, set_kv};
use crate::error::{Error, Result};
use crate::files::{self, FileInfo, must_be_sealed};
use crate::ids::{now_ms, random_name};
use crate::library::{Entity, Library};
use records::{Applied, Record, Rival, Worth};
pub use vault::{Header, Other, Vault, attach, change_passphrase, libraries, open_other};
use vault::{left_key, other, other_key};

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
    /// Bytes that the library takes up there.
    pub stored: u64,
    /// Other devices store a library of their own there.
    pub other: Option<Other>,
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
    /// New notes with what was written into notes that another device deleted
    /// for good without knowing of it.
    pub rescued: Vec<String>,
}

/// What this device has put into a folder that another program hasn't uploaded
/// yet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Underway {
    pub files: u32,
    pub bytes: u64,
    /// Since when the oldest of them has been waiting.
    pub since: Option<i64>,
}

#[derive(Serialize, Deserialize)]
struct Pack {
    format: u32,
    device: String,
    /// When it was written. Later than every pack its device had read.
    at: i64,
    records: Vec<Record>,
}

const FORMAT: u32 = 1;
const PACK_BYTES: usize = 3 << 20;
const PACK_RECORDS: usize = 4000;
const PART: usize = 16 << 20;
/// A pause waits for so many bytes that are still to be received.
const LITTLE: u64 = if cfg!(test) { 16 << 10 } else { 1 << 20 };
/// A remote that only tells what is new is asked for everything this often.
const LIST_ALL: i64 = 7 * 86_400_000;

const DONE: i64 = 1;
const GONE: i64 = 2;
const UNREADABLE: i64 = 3;

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(work).await.map_err(|e| Error::Damaged(format!("A background task stopped ({e}).")))?
}

/// Hears how far a sync is, and says whether it is to go on.
type Report<'a> = &'a (dyn Fn(Progress) -> bool + Send + Sync);

/// One library talking to one remote.
struct Session<'a> {
    lib: Library,
    id: i64,
    remote: &'a dyn Remote,
    vault: Vault,
    report: Report<'a>,
}

/// Receives everything new, then sends everything that waits. When `report` stops it, the next one
/// goes on from there, as after a broken connection.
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
    let files = lib.clone();
    blocking(move || files.mark_unused_files()).await?;
    session.receive(&mut out).await?;
    session.heal().await?;
    session.send(&mut out).await?;
    let files = lib.clone();
    if let Err(e) = blocking(move || files.settle_files()).await {
        tracing::warn!("a file of a protected note stays as it is for now: {e}");
    }
    session.send_files(&mut out).await?;
    session.fetch_files(options, &mut out).await?;
    session.clear().await?;
    session.clear_left().await?;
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

/// Looks how far the program that carries the files has come. `None` where nobody
/// does that, or it can't be told.
pub async fn underway(lib: &Library, id: i64, remote: &dyn Remote) -> Result<Option<Underway>> {
    if remote.limits().settle == 0 {
        return Ok(None);
    }
    let reader = lib.clone();
    let waiting: Vec<RemoteObject> = blocking(move || {
        let db = reader.read()?;
        // After the first upload of a large library a part of them will do.
        let mut query = db.prepare_cached(
            "SELECT o.name, o.locator, o.size FROM underway u JOIN objects o ON o.remote = u.remote AND o.name = u.name
             WHERE u.remote = ? AND o.done <> 2 ORDER BY u.at LIMIT 2000",
        )?;
        Ok(query.query_map([id], object)?.collect::<Result<_, _>>()?)
    })
    .await?;
    let uploaded = remote.carried(&waiting).await;
    let lib = lib.clone();
    blocking(move || {
        lib.maintain(|db| {
            let Some(uploaded) = uploaded else {
                db.execute("DELETE FROM underway WHERE remote = ?", [id])?;
                return Ok(None);
            };
            let mut arrived = db.prepare_cached("DELETE FROM underway WHERE remote = ? AND name = ?")?;
            for (object, _) in waiting.iter().zip(uploaded).filter(|(_, uploaded)| *uploaded) {
                arrived.execute(params![id, object.name])?;
            }
            db.execute(
                "DELETE FROM underway WHERE remote = ?1
                   AND name NOT IN (SELECT name FROM objects WHERE remote = ?1 AND done <> 2)",
                [id],
            )?;
            Ok(Some(db.query_row(
                "SELECT COUNT(*), COALESCE(SUM(size), 0), MIN(at) FROM underway WHERE remote = ?",
                [id],
                |r| Ok(Underway { files: r.get(0)?, bytes: r.get::<_, i64>(1)? as u64, since: r.get(2)? }),
            )?))
        })
    })
    .await
}

/// Fetches one file now. `false` if the remote doesn't have it (yet).
pub async fn fetch_file(lib: &Library, id: i64, remote: &dyn Remote, vault: &Vault, hash: &str) -> Result<bool> {
    let session = Session { lib: lib.clone(), id, remote, vault: vault.clone(), report: &|_| true };
    session.discover().await?;
    session.fetch(hash).await
}

impl Session<'_> {
    fn tell(&self, step: Step, done: u32, total: u32) -> Result<()> {
        if (self.report)(Progress { step, done, total }) { Ok(()) } else { Err(Error::Stopped) }
    }

    /// Learns which objects the remote has.
    async fn discover(&self) -> Result<()> {
        let (lib, id) = (self.lib.clone(), self.id);
        let cursor: Option<String> = blocking(move || {
            Ok(lib.read()?.query_row(
                "SELECT CASE WHEN listed_at > ? THEN cursor END FROM remotes WHERE id = ?",
                params![now_ms() - LIST_ALL, id],
                |r| r.get(0),
            )?)
        })
        .await?;
        let listing = self.remote.list(cursor.as_deref()).await?;
        // A cursor that counts from another start means that the channel, the
        // folder or the server's list is a new one, so this lists all it has.
        let full = cursor.as_deref().map(start_of) != listing.cursor.as_deref().map(start_of) || cursor.is_none();
        let (lib, vault) = (self.lib.clone(), self.vault.clone());
        let lacks_key = blocking(move || {
            let mut beside = None;
            if full && let Some(own) = lib.header()? {
                // One that this device has just left goes at the end of this sync.
                let left = get_kv(&*lib.read()?, &left_key(id))?.map(|id| format!("hn1-{id}-"));
                let names = listing.objects.iter().map(|object| object.name.as_str());
                beside = other(&own, names.filter(|name| left.as_ref().is_none_or(|left| !name.starts_with(left))));
                let text = beside.as_ref().map(serde_json::to_string).transpose()?;
                if get_kv(&*lib.read()?, &other_key(id))? != text {
                    lib.maintain(|db| match &text {
                        Some(text) => set_kv(db, &other_key(id), text),
                        None => delete_kv(db, &other_key(id)),
                    })?;
                }
            }
            let (mut fresh, mut gone) = (Vec::new(), Vec::new());
            let mut has_key = false;
            {
                let db = lib.read()?;
                let mut listed = HashSet::new();
                let mut find = db.prepare("SELECT done, locator FROM objects WHERE remote = ? AND name = ?")?;
                for object in &listing.objects {
                    let Some((kind, _)) = vault.split(&object.name) else { continue };
                    has_key |= kind == "key";
                    let known: Option<(i64, String)> = find
                        .query_row(params![id, object.name], |r| Ok((r.get(0)?, r.get(1)?)))
                        .optional()?;
                    if known.is_none_or(|(done, locator)| done == GONE || locator != object.locator) {
                        fresh.push((object, matches!(kind, "p" | "s")));
                    }
                    listed.insert(object.name.as_str());
                }
                if full {
                    let known: Vec<(String, i64)> = db
                        .prepare("SELECT name, done FROM objects WHERE remote = ? AND done <> 2")?
                        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
                        .collect::<Result<_, _>>()?;
                    if !has_key && known.iter().any(|(_, done)| *done == DONE) {
                        return Err(Error::invalid(if beside.is_some() {
                            "Another of your devices has moved its notes to another library in this place."
                        } else {
                            "The library is no longer in this place. Disconnect it and connect again to store it there anew."
                        }));
                    }
                    gone.extend(known.into_iter().map(|(name, _)| name).filter(|name| !listed.contains(name.as_str())));
                }
            }
            if fresh.is_empty() && gone.is_empty() && !full && cursor == listing.cursor {
                return Ok(false);
            }
            lib.write(|w| {
                for (object, todo) in fresh {
                    let read: bool = w
                        .tx
                        .prepare_cached("SELECT EXISTS(SELECT 1 FROM objects WHERE remote = ? AND name = ? AND done = 1)")?
                        .query_row(params![id, object.name], |r| r.get(0))?;
                    if read {
                        w.tx.execute(
                            "UPDATE objects SET locator = ? WHERE remote = ? AND name = ?",
                            params![object.locator, id, object.name],
                        )?;
                    } else {
                        w.note_object(id, object, i64::from(!todo), 0)?;
                    }
                }
                w.miss(id, &vault, &gone)?;
                if full {
                    w.tx.execute("UPDATE remotes SET listed_at = ? WHERE id = ?", params![now_ms(), id])?;
                }
                w.tx.execute("UPDATE remotes SET cursor = ? WHERE id = ?", params![listing.cursor, id])?;
                Ok(())
            })?;
            Ok(full && !has_key)
        })
        .await?;
        if lacks_key {
            self.store_key().await?;
        }
        Ok(())
    }

    /// Packs that haven't been read, those written anew by the first format too.
    async fn todo(&self) -> Result<Vec<RemoteObject>> {
        let (lib, id, vault) = (self.lib.clone(), self.id, self.vault.clone());
        blocking(move || {
            let db = lib.read()?;
            let mut query = db.prepare_cached(
                "SELECT name, locator, size FROM objects WHERE remote = ? AND done = 0 ORDER BY name",
            )?;
            let rows: Vec<RemoteObject> = query.query_map([id], object)?.collect::<Result<_, _>>()?;
            Ok(rows.into_iter().filter(|o| matches!(vault.split(&o.name), Some(("p" | "s", _)))).collect())
        })
        .await
    }

    async fn finish(&self, name: String, state: i64) -> Result<()> {
        let (lib, id) = (self.lib.clone(), self.id);
        blocking(move || {
            lib.maintain(|db| {
                db.execute(
                    "UPDATE objects SET done = ?, at = ? WHERE remote = ? AND name = ?",
                    params![state, now_ms(), id, name],
                )?;
                Ok(())
            })
        })
        .await
    }

    async fn receive(&self, out: &mut Outcome) -> Result<()> {
        let mut paused = Ok(());
        // A pack may vanish between listing and reading because another device
        // wrote it anew. The next listing then shows what took its place.
        for _ in 0..3 {
            self.discover().await?;
            let packs = self.todo().await?;
            let total = packs.len() as u32;
            let mut left: u64 = packs.iter().map(|pack| pack.size).sum();
            let mut missing = false;
            let mut rivals = Vec::new();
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
                left = left.saturating_sub(object.size);
                match body {
                    Some(body) => {
                        let applied = self.apply(object, body, out).await?;
                        out.conflicts.extend(applied.conflicts);
                        out.rescued.extend(applied.rescued);
                        rivals.extend(applied.rivals);
                    }
                    None => {
                        missing = true;
                        self.finish(object.name, GONE).await?;
                    }
                }
                done += 1;
                // With half of it, notes can be missing from the tree. A pause waits for the
                // rest, unless that is a lot.
                let told = self.tell(Step::Receiving, done, total);
                if left > LITTLE {
                    told?;
                } else if paused.is_ok() {
                    paused = told;
                }
            }
            let applied = self.settle_rivals(rivals).await?;
            out.conflicts.extend(applied.conflicts);
            if !missing {
                break;
            }
        }
        let (lib, id) = (self.lib.clone(), self.id);
        out.recovered = blocking(move || {
            // Also what a sync has left that ended in the middle.
            let settled = tree::is_settled(&*lib.read()?, id)?;
            if settled { Ok(Vec::new()) } else { lib.write(|w| w.settle(id)) }
        })
        .await?;
        out.recovered.retain(|id| !out.rescued.contains(id));
        out.conflicts.sort();
        out.conflicts.dedup();
        paused
    }

    /// Brings texts together that were changed apart. Only now is it clear which of
    /// them are the latest: usually one contains the others, because another device
    /// did this long ago.
    async fn settle_rivals(&self, mut rivals: Vec<Rival>) -> Result<Applied> {
        if rivals.is_empty() {
            return Ok(Applied::default());
        }
        let (lib, id) = (self.lib.clone(), self.id);
        blocking(move || {
            rivals.sort_by_key(|rival| std::cmp::Reverse(rival.edits));
            let mut applied = Applied::default();
            for Rival { pack, record, .. } in &rivals {
                let done = lib.write_from(Some(id), |w| {
                    if let Some((entity, key, worth)) = w.apply(record, &mut applied)? {
                        w.hold(id, *pack, entity, &key, record.1.len(), worth)?;
                    }
                    w.settle_later(id, &applied.check)?;
                    w.check_text(*pack, now_ms() + records::LATER)
                });
                match done {
                    // One broken text must not stop all others for ever.
                    Err(Error::Damaged(why)) => tracing::warn!("skipping a text: {why}"),
                    done => done?,
                }
            }
            lib.maintain(|db| {
                let mut done = db.prepare("UPDATE objects SET done = 1 WHERE id = ?")?;
                for rival in &rivals {
                    done.execute([rival.pack])?;
                }
                Ok(applied)
            })
        })
        .await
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
                let from: i64 = w.tx.query_row(
                    "UPDATE objects SET done = 1, at = ?, written = ?, due = NULL, spent = NULL
                     WHERE remote = ? AND name = ? RETURNING id",
                    params![now_ms(), pack.at, id, object.name],
                    |r| r.get(0),
                )?;
                w.tx.execute("DELETE FROM pack_items WHERE pack = ?", [from])?;
                if pack.at > last_written(&w.tx)? {
                    set_kv(&w.tx, WRITTEN, &pack.at.to_string())?;
                }
                let mut merge = |record: &Record| -> Result<()> {
                    if let Some(edits) = w.edits_apart(record)? {
                        let record = Record(record.0.clone(), record.1.clone());
                        applied.rivals.push(Rival { pack: from, record, edits });
                    } else if let Some((entity, key, worth)) = w.apply(record, &mut applied)? {
                        w.hold(id, from, entity, &key, record.1.len(), worth)?;
                    }
                    Ok(())
                };
                let mut ends = Vec::new();
                for record in &pack.records {
                    match records::ended(record) {
                        Some(note) => ends.push((note, record)),
                        None => merge(record)?,
                    }
                }
                for record in w.outermost_first(ends)? {
                    merge(record)?;
                }
                if !applied.rivals.is_empty() {
                    // Should this end before they are settled, it is read again.
                    w.tx.execute("UPDATE objects SET done = 0 WHERE id = ?", [from])?;
                }
                w.settle_later(id, &applied.check)?;
                w.check_text(from, now_ms() + records::LATER)?;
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
            if let Some(pack) = batch.pack {
                out.sent += pack.items.len() as u32;
                self.store(pack).await?;
            }
            done += batch.items.len() as u32;
            let lib = self.lib.clone();
            blocking(move || {
                lib.write(|w| {
                    let mut clear =
                        w.tx.prepare("DELETE FROM dirty WHERE remote = ? AND entity = ? AND key = ? AND turn = ?")?;
                    for item in &batch.items {
                        clear.execute(params![id, item.entity.name(), item.key, item.turn])?;
                        if item.size.is_none() {
                            // It no longer exists, so nobody needs what was sent of it.
                            w.retire(id, item.entity, &item.key, 0)?;
                        }
                    }
                    Ok(())
                })
            })
            .await?;
            self.tell(Step::Sending, done, total.max(done))?;
        }
    }

    /// Stores a pack and remembers what is in it.
    async fn store(&self, pack: Packed) -> Result<()> {
        let object = self.remote.put(&pack.name, pack.body).await?;
        let (lib, id, carried) = (self.lib.clone(), self.id, self.is_carried());
        blocking(move || {
            note_stored(&lib, id, &object, pack.written, &pack.items, carried)?;
            lib.note_push()
        })
        .await
    }

    fn is_carried(&self) -> bool {
        self.remote.limits().settle > 0
    }

    fn part_size(&self) -> usize {
        // Room for the nonce and the tag.
        self.remote.limits().max_object.saturating_sub(64).clamp(1, PART)
    }

    async fn send_files(&self, out: &mut Outcome) -> Result<()> {
        let (lib, id, vault) = (self.lib.clone(), self.id, self.vault.clone());
        let waiting: Vec<FileInfo> = blocking(move || {
            let db = lib.read()?;
            let mut query = db.prepare_cached(
                "SELECT hash FROM files f WHERE here = 1
                   AND NOT EXISTS(SELECT 1 FROM sent_files s WHERE s.remote = ? AND s.hash = f.hash)
                   AND EXISTS(SELECT 1 FROM file_uses u WHERE u.hash = f.hash) ORDER BY size",
            )?;
            let hashes: Vec<String> = query.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
            let mut out = Vec::new();
            for hash in hashes {
                let Some(file) = files::file(&db, &hash)? else { continue };
                // Without the password it can't be brought into the form that its notes ask for.
                // It needn't go if others have stored it in that.
                let other = must_be_sealed(&db, &hash)?.filter(|sealed| *sealed != file.sealed);
                let there = match other {
                    Some(sealed) => stored(&db, id, &vault, &hash, sealed, i64::MAX)?.is_some(),
                    None => false,
                };
                if !there {
                    out.push(file);
                }
            }
            Ok(out)
        })
        .await?;
        let total = waiting.len() as u32;
        for (i, file) in waiting.into_iter().enumerate() {
            self.send_file(&file, i as u32, total).await?;
            out.files += 1;
        }
        Ok(())
    }

    /// Sends one of so many files.
    async fn send_file(&self, file: &FileInfo, nth: u32, total: u32) -> Result<()> {
        let path = self.lib.stored_file(file);
        // Held open, so that all parts are of the same form even if it changes now.
        let bytes = match tokio::fs::File::open(&path).await {
            Ok(bytes) => bytes.into_std().await,
            // It has just done that. The next sync sends the other one.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        let bytes = std::sync::Arc::new(bytes);
        let len = bytes.metadata()?.len();
        let size = self.part_size() as u64;
        let count = len.div_ceil(size).max(1);
        let base = clear::base(&self.vault, &file.hash, file.sealed);
        for part in 0..count {
            self.tell(Step::SendingFiles, nth, total)?;
            let name = format!("{base}-{part:05}-{count:05}");
            let (lib, id, known) = (self.lib.clone(), self.id, name.clone());
            // Sent before the connection broke, or by another device.
            let there = blocking(move || {
                Ok(lib
                    .read()?
                    .prepare_cached("SELECT 1 FROM objects WHERE remote = ? AND name = ? AND done <> 2")?
                    .exists(params![id, known])?)
            })
            .await?;
            if there {
                continue;
            }
            let (vault, bytes, about) = (self.vault.clone(), bytes.clone(), name.clone());
            let body = blocking(move || {
                use std::io::{Read, Seek, SeekFrom};
                let mut file = &*bytes;
                file.seek(SeekFrom::Start(part * size))?;
                let mut plain = Vec::new();
                file.take(size).read_to_end(&mut plain)?;
                Ok(vault.seal(&about, &plain))
            })
            .await?;
            let object = self.remote.put(&name, body).await?;
            let (lib, id, carried) = (self.lib.clone(), self.id, self.is_carried());
            blocking(move || note_stored(&lib, id, &object, 0, &[], carried)).await?;
        }
        let (lib, id, hash, sealed) = (self.lib.clone(), self.id, file.hash.clone(), file.sealed);
        blocking(move || {
            lib.maintain(|db| {
                // Not if it has changed its form meanwhile.
                db.execute(
                    "INSERT OR IGNORE INTO sent_files SELECT ?, hash FROM files WHERE hash = ? AND sealed = ?",
                    params![id, hash, sealed],
                )?;
                Ok(())
            })
        })
        .await
    }

    async fn fetch_files(&self, options: SyncOptions, out: &mut Outcome) -> Result<()> {
        let (lib, id, vault) = (self.lib.clone(), self.id, self.vault.clone());
        let wanted: Vec<String> = blocking(move || {
            let db = lib.read()?;
            let mut query = db.prepare_cached(
                "SELECT hash FROM files f WHERE here = 0 AND size <= ?
                   AND EXISTS(SELECT 1 FROM file_uses u WHERE u.hash = f.hash) ORDER BY size",
            )?;
            let rows = query.query_map([options.fetch_up_to.min(i64::MAX as u64) as i64], |r| r.get(0))?;
            let mut wanted: Vec<String> = rows.collect::<Result<_, _>>()?;
            if lib.key().is_none() {
                // Another device has encrypted some since, or decrypted them. What it stored takes
                // the place of what is here, which can't be changed without the password. However
                // large it is: the limit is for files that aren't here.
                for file in files::misfits(&db)? {
                    if stored(&db, id, &vault, &file.hash, !file.sealed, i64::MAX)?.is_some() {
                        wanted.push(file.hash);
                    }
                }
            }
            Ok(wanted)
        })
        .await?;
        let total = wanted.len() as u32;
        for (i, hash) in wanted.iter().enumerate() {
            self.tell(Step::ReceivingFiles, i as u32, total)?;
            if self.fetch(hash).await? {
                out.files += 1;
            }
        }
        Ok(())
    }

    /// Puts a file together from its parts. `false` while parts are missing.
    async fn fetch(&self, hash: &str) -> Result<bool> {
        let (lib, id, vault, of) = (self.lib.clone(), self.id, self.vault.clone(), hash.to_owned());
        let found = blocking(move || {
            let db = lib.read()?;
            let forms: &[bool] = match (must_be_sealed(&db, &of)?, lib.key().is_some()) {
                // Nobody can look at it before the password is there. Until then it would only lie
                // here for everyone to read.
                (Some(true), false) => &[true],
                (Some(true), true) => &[true, false],
                _ => &[false, true],
            };
            for &sealed in forms {
                if let Some(parts) = stored(&db, id, &vault, &of, sealed, i64::MAX)? {
                    return Ok(Some((sealed, parts)));
                }
            }
            Ok(None)
        });
        let Some((sealed, parts)) = found.await? else { return Ok(false) };
        let partial = self.lib.dir().join("files").join(format!("partial-{}", random_name(12)));
        let done = self.assemble(hash, &parts, &partial, sealed).await;
        let _ = tokio::fs::remove_file(&partial).await;
        done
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
                Err(RemoteError::Missing(_)) => {
                    self.finish(part.name.clone(), GONE).await?;
                    return Ok(false);
                }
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
            self.tell(Step::ReceivingFiles, i as u32 + 1, parts.len() as u32)?;
        }
        if !sealed && hasher.finalize().to_hex().as_str() != hash {
            return Err(Error::Damaged("A synced file arrived incomplete.".into()));
        }
        let (lib, hash, path) = (self.lib.clone(), hash.to_owned(), partial.to_owned());
        blocking(move || lib.receive_file(&hash, &path, sealed)).await?;
        Ok(true)
    }
}

/// A cursor without the number at its end.
fn start_of(cursor: &str) -> &str {
    cursor.trim_end_matches(|c: char| c.is_ascii_digit())
}

/// The parts of a file in one form, if all of them have been in a place since then or longer.
fn stored(
    db: &rusqlite::Connection,
    remote: i64,
    vault: &Vault,
    hash: &str,
    sealed: bool,
    since: i64,
) -> Result<Option<Vec<RemoteObject>>> {
    let (first, last) = clear::parts(&clear::base(vault, hash, sealed));
    let parts: Vec<RemoteObject> = db
        .prepare_cached(
            "SELECT name, locator, size FROM objects
             WHERE remote = ? AND name > ? AND name < ? AND done <> 2 AND at <= ? ORDER BY name",
        )?
        .query_map(params![remote, first, last, since], object)?
        .collect::<Result<_, _>>()?;
    // Devices with different part sizes may both have sent it.
    let count = |part: &RemoteObject| part.name.rsplit('-').next().and_then(|count| count.parse::<usize>().ok());
    let counts: BTreeSet<usize> = parts.iter().filter_map(count).collect();
    let whole = counts.into_iter().find(|n| parts.iter().filter(|part| count(part) == Some(*n)).count() == *n);
    Ok(whole.map(|n| parts.into_iter().filter(|part| count(part) == Some(n)).collect()))
}

fn object(r: &rusqlite::Row) -> rusqlite::Result<RemoteObject> {
    Ok(RemoteObject { name: r.get(0)?, locator: r.get(1)?, size: r.get::<_, i64>(2)? as u64 })
}

#[derive(Clone)]
struct Item {
    entity: Entity,
    key: String,
    /// The entry in `dirty` that it answers.
    turn: i64,
    /// `None` if it no longer exists.
    size: Option<usize>,
}

/// Remembers an object this device stored, and that it still has to go further
/// where another program carries the files.
fn note_stored(
    lib: &Library,
    id: i64,
    object: &RemoteObject,
    written: i64,
    items: &[Item],
    carried: bool,
) -> Result<()> {
    lib.write(|w| {
        let pack = w.note_object(id, object, DONE, written)?;
        if carried {
            w.tx.execute(
                "INSERT OR REPLACE INTO underway VALUES (?, ?, ?, ?)",
                params![id, object.name, object.size as i64, now_ms()],
            )?;
        }
        for item in items {
            w.hold(id, pack, item.entity, &item.key, item.size.unwrap_or(0), Worth::New)?;
        }
        w.check_text(pack, now_ms())
    })
}

/// When the latest pack was written that this device has seen.
const WRITTEN: &str = "pack_written";

fn last_written(db: &rusqlite::Connection) -> Result<i64> {
    Ok(get_kv(db, WRITTEN)?.and_then(|t| t.parse().ok()).unwrap_or(0))
}

fn read_pack(vault: &Vault, name: &str, body: &[u8]) -> Result<Pack> {
    let plain = vault.open(name, body)?;
    let mut bytes = Vec::new();
    let mut unpacked = std::io::Read::take(zstd::stream::read::Decoder::new(plain.as_slice())?, 1 << 30);
    std::io::Read::read_to_end(&mut unpacked, &mut bytes).map_err(|e| Error::Damaged(e.to_string()))?;
    rmp_serde::from_slice(&bytes).map_err(|e| Error::Damaged(e.to_string()))
}

/// A pack that is ready to be stored.
struct Packed {
    name: String,
    body: Vec<u8>,
    written: i64,
    items: Vec<Item>,
}

fn make_pack(lib: &Library, vault: &Vault, records: Vec<Record>, items: Vec<Item>) -> Result<Packed> {
    // The number is used up before the pack leaves, so that a crash in between
    // can't lead to two different packs with one name. The time comes after that
    // of every known pack, so that all devices agree on which of two is later.
    let (number, written) = lib.maintain(|db| {
        let number = get_kv(db, "pack_number")?.and_then(|n| n.parse::<u64>().ok()).unwrap_or(0) + 1;
        let written = now_ms().max(last_written(db)? + 1);
        set_kv(db, "pack_number", &number.to_string())?;
        set_kv(db, WRITTEN, &written.to_string())?;
        Ok((number, written))
    })?;
    let name = vault.name("p", &format!("{}-{number:08x}", lib.device()));
    let pack = Pack { format: FORMAT, device: lib.device().to_owned(), at: written, records };
    let bytes = rmp_serde::to_vec(&pack).map_err(|e| Error::Damaged(e.to_string()))?;
    let body = vault.seal(&name, &zstd::bulk::compress(&bytes, 3)?);
    Ok(Packed { name, body, written, items })
}

struct Batch {
    /// `None` when nothing in the batch exists any more.
    pack: Option<Packed>,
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
                let record = records::load(&db, entity, &key)?;
                let bytes = record.as_ref().map(|r| r.1.len());
                size += bytes.unwrap_or(0);
                records.extend(record);
                items.push(Item { entity, key, turn, size: bytes });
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
    let packed = items.iter().filter(|i| i.size.is_some()).cloned().collect();
    Ok(Some(Batch { pack: Some(make_pack(lib, vault, records, packed)?), items }))
}

impl Library {
    pub fn remotes(&self) -> Result<Vec<RemoteInfo>> {
        let db = self.read()?;
        let mut query = db.prepare(
            "SELECT id, kind, config, synced_at, paused, (SELECT COUNT(*) FROM dirty WHERE remote = remotes.id),
               (SELECT COALESCE(SUM(size), 0) FROM objects WHERE remote = remotes.id AND done <> 2),
               (SELECT value FROM kv WHERE key = 'other:' || remotes.id)
             FROM remotes ORDER BY id",
        )?;
        let rows = query.query_map([], |r| {
            Ok(RemoteInfo {
                id: r.get(0)?,
                kind: r.get(1)?,
                config: serde_json::from_str(r.get_ref(2)?.as_str()?).unwrap_or_default(),
                synced_at: r.get(3)?,
                paused: r.get(4)?,
                waiting: r.get(5)?,
                stored: r.get::<_, i64>(6)? as u64,
                other: r.get::<_, Option<String>>(7)?.and_then(|text| serde_json::from_str(&text).ok()),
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
            // Should it have ended in the middle, the rest doesn't come any more.
            w.settle(id)?;
            w.tx.execute("DELETE FROM pack_items WHERE pack IN (SELECT id FROM objects WHERE remote = ?)", [id])?;
            for table in ["dirty", "objects", "sent_files", "underway"] {
                w.tx.execute(&format!("DELETE FROM {table} WHERE remote = ?"), [id])?;
            }
            w.tx.execute("DELETE FROM remotes WHERE id = ?", [id])?;
            w.tx.execute("DELETE FROM kv WHERE key LIKE ? || '%'", [files::swapped(id, "")])?;
            delete_kv(&w.tx, &other_key(id))?;
            delete_kv(&w.tx, &left_key(id))
        })
    }
}

#[cfg(test)]
mod tests;
