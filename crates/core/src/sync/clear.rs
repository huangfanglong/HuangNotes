//! Keeps a remote from filling up. Packs that are mostly out of date, or that
//! hold something deleted for good, are written anew without it. Packs with
//! nothing left in them and files that no note shows are deleted.
//!
//! Several devices may do this at once without knowing of each other. So a
//! device gives something up only after it has read it in another pack: in a
//! newer state, or in the same state in a pack that was written later. The
//! latest copy of anything is therefore never deleted. If a pack is missing all
//! the same, perhaps because someone deleted it by hand, what only it held is
//! sent again.

use std::collections::{BTreeSet, HashSet};

use huangnotes_remote::RemoteObject;
use rusqlite::params;

use super::records::{self, Record, Worth};
use super::{Item, Packed, Session, Vault, blocking, make_pack, object, stored};
use crate::content::UNKNOWN;
use crate::db::{delete_kv, get_kv, set_kv};
use crate::error::Result;
use crate::files::{must_be_sealed, swapped};
use crate::ids::now_ms;
use crate::library::{Entity, Library, Write};

// Tests work with little text, and much smaller numbers make them clear all the time.
const PACK_BYTES: usize = if cfg!(test) { 3 << 10 } else { super::PACK_BYTES };
/// Packs below this size are written anew together, once enough of them lie there.
const SMALL: u64 = if cfg!(test) { 1 << 10 } else { 512 << 10 };
pub(super) const PILE: usize = if cfg!(test) { 8 } else { 64 };
/// How much is written anew in one step.
const STEP: u64 = if cfg!(test) { 4 << 10 } else { 16 << 20 };
/// Packs with nothing left in them wait until there are this many, or an hour.
const SPENT: usize = if cfg!(test) { 3 } else { 16 };
const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;
/// How long something is left alone that this device can't explain.
const PATIENCE: i64 = 30 * DAY;

impl Write<'_> {
    /// Remembers an object that is on a remote. Returns its id.
    pub(super) fn note_object(&self, remote: i64, object: &RemoteObject, done: i64, written: i64) -> Result<i64> {
        Ok(self
            .tx
            .prepare_cached(
                "INSERT INTO objects (remote, name, locator, size, done, at, written) VALUES (?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT DO UPDATE SET locator = excluded.locator, size = excluded.size, done = excluded.done,
                   at = CASE WHEN done = 2 THEN excluded.at ELSE at END, written = excluded.written
                 RETURNING id",
            )?
            .query_row(
                params![remote, object.name, object.locator, object.size as i64, done, now_ms(), written],
                |r| r.get(0),
            )?)
    }

    /// Remembers that a pack holds something, and which other packs hold it in
    /// vain from now on.
    pub(super) fn hold(
        &self,
        remote: i64,
        pack: i64,
        entity: Entity,
        key: &str,
        size: usize,
        worth: Worth,
    ) -> Result<()> {
        let live = match worth {
            Worth::Old => false,
            Worth::New | Worth::Joined => true,
            // Every device must choose the same one of two equal copies.
            Worth::Same => !self
                .tx
                .prepare_cached(
                    "SELECT EXISTS(SELECT 1 FROM pack_items i JOIN objects o ON o.id = i.pack JOIN objects p ON p.id = ?3
                       WHERE i.entity = ?1 AND i.key = ?2 AND i.pack <> ?3 AND i.live = 1
                         AND o.remote = p.remote AND o.done < 2 AND (o.written, o.name) > (p.written, p.name))",
                )?
                .query_row(params![entity.name(), key, pack], |r| r.get::<_, bool>(0))?,
        };
        if live && worth != Worth::Joined {
            self.retire(remote, entity, key, pack)?;
        }
        self.tx
            .prepare_cached(
                "INSERT INTO pack_items (entity, key, pack, size, live) VALUES (?, ?, ?, ?, ?)
                 ON CONFLICT DO UPDATE SET size = excluded.size, live = excluded.live",
            )?
            .execute(params![entity.name(), key, pack, size as i64, live])?;
        Ok(())
    }

    /// If a pack holds text that no longer exists here, its note was deleted for
    /// good, perhaps while the pack was on its way. It is written anew from
    /// `due` on.
    pub(super) fn check_text(&self, pack: i64, due: i64) -> Result<()> {
        self.tx
            .prepare_cached(
                "UPDATE objects SET due = MIN(COALESCE(due, ?1), ?1) WHERE id = ?2 AND EXISTS(
                   SELECT 1 FROM pack_items i WHERE i.pack = ?2 AND (
                     i.entity = 'content' AND NOT EXISTS(SELECT 1 FROM contents c WHERE c.note_id = i.key)
                     OR i.entity = 'revision' AND NOT EXISTS(SELECT 1 FROM revisions r WHERE r.id = i.key)))",
            )?
            .execute(params![due, pack])?;
        Ok(())
    }

    /// What packs other than this one hold of something is of no use any more.
    pub(super) fn retire(&self, remote: i64, entity: Entity, key: &str, except: i64) -> Result<()> {
        self.tx
            .prepare_cached(
                "UPDATE pack_items SET live = 0 WHERE entity = ? AND key = ? AND live = 1 AND pack <> ?
                   AND (SELECT remote FROM objects WHERE id = pack) = ?",
            )?
            .execute(params![entity.name(), key, except, remote])?;
        Ok(())
    }

    /// Notes that objects are missing which another device or a person deleted.
    /// What was in packs stays known until it is clear whether it stands
    /// elsewhere; files are sent again at once if a note here still shows them.
    pub(super) fn miss(&self, remote: i64, vault: &Vault, names: &[String]) -> Result<()> {
        let mut files = HashSet::new();
        for name in names {
            self.tx
                .prepare_cached("UPDATE objects SET done = 2, at = ?, spent = NULL WHERE remote = ? AND name = ?")?
                .execute(params![now_ms(), remote, name])?;
            if matches!(vault.split(name), Some(("b" | "x", _))) {
                files.insert(base_of(name));
            }
        }
        if files.is_empty() {
            return Ok(());
        }
        let sent: Vec<String> = self
            .tx
            .prepare("SELECT hash FROM sent_files WHERE remote = ?")?
            .query_map([remote], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        for hash in sent {
            if [false, true].iter().any(|sealed| files.contains(base(vault, &hash, *sealed).as_str())) {
                self.tx.execute("DELETE FROM sent_files WHERE remote = ? AND hash = ?", params![remote, hash])?;
            }
        }
        Ok(())
    }

    /// Notes that this device deleted objects from the remote.
    fn note_gone(&self, remote: i64, objects: &[RemoteObject]) -> Result<()> {
        for object in objects {
            self.tx
                .prepare_cached(
                    "DELETE FROM pack_items WHERE pack = (SELECT id FROM objects WHERE remote = ? AND name = ?)",
                )?
                .execute(params![remote, object.name])?;
            self.tx
                .prepare_cached(
                    "UPDATE objects SET done = 2, at = ?, due = NULL, spent = NULL WHERE remote = ? AND name = ?",
                )?
                .execute(params![now_ms(), remote, object.name])?;
        }
        Ok(())
    }
}

/// The names of the parts of a file lie between these two.
pub(super) fn parts(base: &str) -> (String, String) {
    (format!("{base}-"), format!("{base}."))
}

/// The name of a file on the remote, without the numbers of its parts.
pub(super) fn base(vault: &Vault, hash: &str, sealed: bool) -> String {
    vault.name(if sealed { "x" } else { "b" }, &vault.file_name(hash, sealed))
}

/// The same from the name of a part.
pub(super) fn base_of(part: &str) -> &str {
    part.rsplitn(3, '-').nth(2).unwrap_or(part)
}

struct Renewed {
    packs: Vec<Packed>,
    /// What was in the old packs and no longer exists.
    lost: Vec<(Entity, String)>,
}

/// Takes the packs that are worth it and writes what is left of them anew.
fn renew(lib: &Library, id: i64, vault: &Vault) -> Result<Option<Renewed>> {
    struct Old {
        id: i64,
        size: u64,
        due: bool,
        wasteful: bool,
    }
    let db = lib.read()?;
    if db.query_row("SELECT EXISTS(SELECT 1 FROM dirty WHERE remote = ?)", [id], |r| r.get(0))? {
        return Ok(None);
    }
    let packs: Vec<Old> = db
        .prepare(
            "SELECT id, size, COALESCE(due <= ?, 0), bytes_live * 2 < bytes FROM objects
             WHERE remote = ? AND done = 1 AND live > 0 ORDER BY written",
        )?
        .query_map(params![now_ms(), id], |r| {
            Ok(Old { id: r.get(0)?, size: r.get::<_, i64>(1)? as u64, due: r.get(2)?, wasteful: r.get(3)? })
        })?
        .collect::<Result<_, _>>()?;
    let pile = packs.iter().filter(|p| p.size < SMALL).count() >= PILE;
    let mut taken = 0;
    let mut wanted = BTreeSet::new();
    let mut items = db.prepare("SELECT entity, key FROM pack_items WHERE pack = ? AND live = 1")?;
    for pack in packs.iter().filter(|p| p.due || if p.size < SMALL { pile } else { p.wasteful }) {
        if taken >= STEP {
            break;
        }
        taken += pack.size;
        for row in items.query_map([pack.id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (entity, key) = row?;
            wanted.extend(Entity::ALL.iter().position(|e| e.name() == entity).map(|entity| (entity, key)));
        }
    }
    if taken == 0 {
        return Ok(None);
    }
    let mut out = Renewed { packs: Vec::new(), lost: Vec::new() };
    let mut records: Vec<Record> = Vec::new();
    let mut names: Vec<Item> = Vec::new();
    let mut size = 0;
    for (entity, key) in wanted {
        let entity = Entity::ALL[entity];
        let Some(record) = records::load(&db, entity, &key)? else {
            out.lost.push((entity, key));
            continue;
        };
        names.push(Item { entity, key, turn: 0, size: Some(record.1.len()) });
        size += record.1.len();
        records.push(record);
        if size >= PACK_BYTES {
            out.packs.push(make_pack(lib, vault, std::mem::take(&mut records), std::mem::take(&mut names))?);
            size = 0;
        }
    }
    if !records.is_empty() {
        out.packs.push(make_pack(lib, vault, records, names)?);
    }
    Ok(Some(out))
}

/// Files that are on the remote and that no note shows, with their parts.
fn unused(lib: &Library, id: i64, vault: &Vault) -> Result<(Vec<String>, Vec<RemoteObject>)> {
    let (mut hashes, mut objects) = (Vec::new(), Vec::new());
    let db = lib.read()?;
    // A locked note may show any of them.
    if db.query_row("SELECT EXISTS(SELECT 1 FROM file_uses WHERE hash = ?)", [UNKNOWN], |r| r.get(0))? {
        return Ok((hashes, objects));
    }
    let unexplained = now_ms() - PATIENCE;
    // By then its parts are gone. Should some come back, they count as strays.
    let forgotten = now_ms() - 2 * PATIENCE;
    // A part that came after the last use had ended was sent for a use of which
    // this device hasn't heard yet.
    let mut find = db.prepare(
        "SELECT name, locator, size FROM objects
         WHERE remote = ? AND name > ? AND name < ? AND done <> 2 AND (at <= ? OR at < ?)",
    )?;
    let mut files = db.prepare("SELECT hash, unused_since FROM files WHERE unused_since > ?")?;
    for file in files.query_map([forgotten], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let (hash, since) = file?;
        let before = objects.len();
        for sealed in [false, true] {
            let (first, last) = parts(&base(vault, &hash, sealed));
            for part in find.query_map(params![id, first, last, since, unexplained], object)? {
                objects.push(part?);
            }
        }
        if objects.len() > before {
            hashes.push(hash);
        }
    }
    // Once a day, parts of files that this library doesn't know or need.
    let looked = format!("strays:{id}");
    if get_kv(&db, &looked)?.and_then(|t| t.parse().ok()).unwrap_or(0) < now_ms() - DAY {
        let known: HashSet<String> = db
            .prepare("SELECT hash FROM files WHERE unused_since IS NULL OR unused_since > ?")?
            .query_map([forgotten], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?
            .iter()
            .flat_map(|hash| [base(vault, hash, false), base(vault, hash, true)])
            .collect();
        for kind in ["b", "x"] {
            let (first, last) = parts(vault.name(kind, "").trim_end_matches('-'));
            for part in find.query_map(params![id, first, last, unexplained, unexplained], object)? {
                let part = part?;
                if !known.contains(base_of(&part.name)) {
                    objects.push(part);
                }
            }
        }
        lib.maintain(|db| set_kv(db, &looked, &now_ms().to_string()))?;
    }
    Ok((hashes, objects))
}

/// Files that have changed their form on this device, with the parts of the old one that are still
/// on the remote. The new one has to be there since `before`. Every device deletes the old form
/// once and never again, or two that don't agree would delete and store for ever. An older
/// HuangNotes stores its form again when it is gone.
fn outdated(lib: &Library, id: i64, vault: &Vault, before: i64) -> Result<(Vec<String>, Vec<RemoteObject>)> {
    let (mut hashes, mut objects) = (Vec::new(), Vec::new());
    let db = lib.read()?;
    let begin = swapped(id, "");
    let all: Vec<String> = db
        .prepare_cached("SELECT substr(key, length(?1) + 1) FROM kv WHERE substr(key, 1, length(?1)) = ?1")?
        .query_map([&begin], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut find = db.prepare_cached(
        "SELECT name, locator, size FROM objects WHERE remote = ? AND name > ? AND name < ? AND done <> 2",
    )?;
    for hash in all {
        let mut there = |sealed: bool| -> Result<Vec<RemoteObject>> {
            let (first, last) = parts(&base(vault, &hash, sealed));
            Ok(find.query_map(params![id, first, last], object)?.collect::<Result<_, _>>()?)
        };
        let (plain, sealed) = (there(false)?, there(true)?);
        let old = match must_be_sealed(&db, &hash)? {
            Some(true) if plain.is_empty() || stored(&db, id, vault, &hash, true, before)?.is_some() => plain,
            Some(false) if sealed.is_empty() || stored(&db, id, vault, &hash, false, before)?.is_some() => sealed,
            None if plain.is_empty() && sealed.is_empty() => plain,
            // It isn't clear yet which one is to stay, or that one isn't there.
            _ => continue,
        };
        hashes.push(hash);
        objects.extend(old);
    }
    Ok((hashes, objects))
}

impl Session<'_> {
    /// Sends again what stood only in packs that are gone. Whoever writes packs
    /// anew does that before deleting the old ones, but the new ones may take a
    /// while to get here.
    pub(super) async fn heal(&self) -> Result<()> {
        let (lib, id) = (self.lib.clone(), self.id);
        blocking(move || {
            let before = now_ms() - DAY;
            let some: bool = lib.read()?.query_row(
                "SELECT EXISTS(SELECT 1 FROM objects WHERE remote = ? AND done = 2 AND at < ? AND bytes > 0)",
                params![id, before],
                |r| r.get(0),
            )?;
            if !some {
                return Ok(());
            }
            lib.write(|w| {
                let sent = w.tx.execute(
                    "INSERT INTO dirty (remote, entity, key, turn)
                     SELECT DISTINCT ?1, i.entity, i.key, ?2 FROM objects o JOIN pack_items i ON i.pack = o.id
                     WHERE o.remote = ?1 AND o.done = 2 AND o.at < ?3 AND i.live = 1
                     ON CONFLICT DO NOTHING",
                    params![id, w.turn(), before],
                )?;
                if sent > 0 {
                    tracing::info!("{sent} things were missing from remote {id} and are sent again");
                }
                w.tx.execute(
                    "DELETE FROM pack_items WHERE pack IN (SELECT id FROM objects WHERE remote = ? AND done = 2 AND at < ?)",
                    params![id, before],
                )?;
                Ok(())
            })
        })
        .await
    }

    pub(super) async fn clear(&self) -> Result<()> {
        // Each step leaves everything on the remote that was there before.
        loop {
            let (lib, id, vault) = (self.lib.clone(), self.id, self.vault.clone());
            let Some(renewed) = blocking(move || renew(&lib, id, &vault)).await? else { break };
            for pack in renewed.packs {
                self.store(pack).await?;
            }
            let lib = self.lib.clone();
            blocking(move || {
                lib.write(|w| renewed.lost.iter().try_for_each(|(entity, key)| w.retire(id, *entity, key, 0)))
            })
            .await?;
        }
        self.clear_packs().await?;
        self.clear_files().await
    }

    /// Deletes packs with nothing left in them.
    async fn clear_packs(&self) -> Result<()> {
        let (lib, id, vault) = (self.lib.clone(), self.id, self.vault.clone());
        // Where another program carries the files, the new ones get a head start. Everywhere
        // else a pack goes at once, so it must not be spent a moment later than this.
        let now = now_ms();
        let ripe = now - self.remote.limits().settle as i64 * 1000;
        let gone = blocking(move || {
            lib.maintain(|db| {
                db.execute(
                    "UPDATE objects SET spent = ? WHERE remote = ? AND done = 1 AND live = 0 AND bytes > 0 AND spent IS NULL",
                    params![now, id],
                )?;
                Ok(())
            })?;
            let db = lib.read()?;
            let mut urgent = false;
            let mut packs: Vec<RemoteObject> = db
                .prepare(
                    "SELECT name, locator, size, due IS NOT NULL OR spent <= ?1 - ?3 FROM objects
                     WHERE remote = ?2 AND done = 1 AND live = 0 AND spent <= ?1",
                )?
                .query_map(params![ripe, id, HOUR], |r| {
                    urgent |= r.get::<_, bool>(3)?;
                    object(r)
                })?
                .collect::<Result<_, _>>()?;
            if !urgent && packs.len() < SPENT {
                packs.clear();
            }
            // The first format wrote a manifest beside packs that it had written
            // anew. They go with the last of those packs.
            let (first, last) = parts(vault.name("m", "").trim_end_matches('-'));
            let (rolled, end) = parts(vault.name("s", "").trim_end_matches('-'));
            let manifests = db
                .prepare(
                    "SELECT name, locator, size FROM objects WHERE remote = ?1 AND name > ?2 AND name < ?3 AND done <> 2
                       AND NOT EXISTS(SELECT 1 FROM objects WHERE remote = ?1 AND name > ?4 AND name < ?5 AND done <> 2)",
                )?
                .query_map(params![id, first, last, rolled, end], object)?
                .collect::<Result<Vec<_>, _>>()?;
            packs.extend(manifests);
            Ok(packs)
        })
        .await?;
        self.delete(gone, Vec::new()).await
    }

    async fn clear_files(&self) -> Result<()> {
        let (lib, id, vault) = (self.lib.clone(), self.id, self.vault.clone());
        let (hashes, objects) = blocking(move || unused(&lib, id, &vault)).await?;
        self.delete(objects, hashes).await?;
        let (lib, id, vault) = (self.lib.clone(), self.id, self.vault.clone());
        // Another program may need a while to carry the new form on.
        let before = now_ms() - if self.is_carried() { DAY } else { 0 };
        let (hashes, objects) = blocking(move || outdated(&lib, id, &vault, before)).await?;
        if hashes.is_empty() {
            return Ok(());
        }
        self.delete(objects, Vec::new()).await?;
        let lib = self.lib.clone();
        blocking(move || lib.write(|w| hashes.iter().try_for_each(|hash| delete_kv(&w.tx, &swapped(id, hash))))).await
    }

    async fn delete(&self, objects: Vec<RemoteObject>, files: Vec<String>) -> Result<()> {
        if objects.is_empty() {
            return Ok(());
        }
        self.remote.delete(&objects).await?;
        let (lib, id) = (self.lib.clone(), self.id);
        blocking(move || {
            lib.write(|w| {
                w.note_gone(id, &objects)?;
                for hash in &files {
                    w.tx.execute("DELETE FROM sent_files WHERE remote = ? AND hash = ?", params![id, hash])?;
                }
                // Rows of what has long been gone say nothing any more.
                w.tx.execute(
                    "DELETE FROM objects WHERE remote = ? AND done = 2 AND at < ? AND bytes = 0",
                    params![id, now_ms() - PATIENCE],
                )?;
                Ok(())
            })
        })
        .await
    }
}
