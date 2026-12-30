//! Protected notes. One password opens them all for a while; the title, text,
//! history and files of each are encrypted on disk.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use rusqlite::params;
use serde::Serialize;

use crate::content::{Body, UNKNOWN, body, files_of_any_kind, seal_name};
use crate::crypto::{Key, Keyring, WrappedKey};
use crate::error::{Error, Result};
use crate::library::{Entity, Library, Write, exists};
use crate::notes::{open_title, subtree};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProtectStatus {
    /// No password has been chosen.
    Unset,
    Locked,
    Unlocked,
}

/// The key travels with the library, locked with the password, so the same
/// password works on every device.
pub(crate) const SETTING: &str = "protection";

/// Where a second key is kept when two devices each made one.
pub(crate) fn spare_setting(id: &str) -> String {
    format!("{SETTING}:{id}")
}

impl Library {
    pub fn protection(&self) -> Result<ProtectStatus> {
        Ok(match (self.setting(SETTING)?, self.key()) {
            (None, _) => ProtectStatus::Unset,
            (_, None) => ProtectStatus::Locked,
            _ => ProtectStatus::Unlocked,
        })
    }

    /// All locked keys with the names of their settings, the newest choice first.
    fn wrapped(&self) -> Result<Vec<(String, WrappedKey)>> {
        let db = self.read()?;
        let mut query =
            db.prepare_cached("SELECT key, value FROM settings WHERE key = ?1 OR key LIKE ?1 || ':%' ORDER BY key")?;
        let rows: Vec<(String, String)> =
            query.query_map([SETTING], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        if rows.is_empty() {
            return Err(Error::invalid("Choose a password for protected notes first."));
        }
        rows.into_iter().map(|(name, text)| Ok((name, serde_json::from_str(&text)?))).collect()
    }

    /// The keys a password opens.
    fn try_password(&self, password: &str) -> Result<Vec<(String, WrappedKey, Key)>> {
        let mut opened = Vec::new();
        for (name, wrapped) in self.wrapped()? {
            match wrapped.unwrap(password) {
                Ok(key) => opened.push((name, wrapped, key)),
                Err(Error::WrongPassword) => {}
                Err(e) => return Err(e),
            }
        }
        if opened.is_empty() { Err(Error::WrongPassword) } else { Ok(opened) }
    }

    pub fn set_password(&self, password: &str) -> Result<()> {
        if self.setting(SETTING)?.is_some() {
            return Err(Error::invalid("Protected notes already have a password."));
        }
        check_strength(password)?;
        let key = Key::generate();
        self.set_setting(SETTING, &serde_json::to_value(WrappedKey::wrap(&key, password)?)?)?;
        self.open_protection(vec![key])
    }

    pub fn change_password(&self, old: &str, new: &str) -> Result<()> {
        let opened = self.try_password(old)?;
        check_strength(new)?;
        for (name, wrapped, key) in &opened {
            self.set_setting(name, &serde_json::to_value(wrapped.rewrap(key, new)?)?)?;
        }
        self.open_protection(opened.into_iter().map(|(_, _, key)| key).collect())
    }

    pub fn unlock(&self, password: &str) -> Result<()> {
        let opened = self.try_password(password)?;
        self.open_protection(opened.into_iter().map(|(_, _, key)| key).collect())
    }

    fn open_protection(&self, keys: Vec<Key>) -> Result<()> {
        *self.0.protection.write() = Keyring::new(keys);
        self.write(|w| {
            w.settle_protection()?;
            w.settle_file_uses()?;
            w.changed_everything();
            Ok(())
        })
    }

    pub fn lock(&self) -> Result<()> {
        *self.0.protection.write() = None;
        self.0.recent.lock().forget_all();
        self.write(|w| {
            w.changed_everything();
            Ok(())
        })
    }

    /// Encrypts writing of a protected note that couldn't be saved, so that it can wait outside
    /// the library.
    pub fn seal_draft(&self, id: &str, text: &str) -> Result<String> {
        let key = self.key().ok_or(Error::Locked)?;
        Ok(BASE64.encode(key.seal(&draft_name(id), text.as_bytes())))
    }

    pub fn open_draft(&self, id: &str, sealed: &str) -> Result<String> {
        let key = self.key().ok_or(Error::Locked)?;
        let plain = BASE64.decode(sealed).ok().and_then(|sealed| key.open(&draft_name(id), &sealed));
        plain.and_then(|plain| String::from_utf8(plain).ok()).ok_or(Error::Locked)
    }

    /// Protects a note or lifts the protection, with everything inside it if
    /// `inside` is set.
    pub fn protect(&self, id: &str, on: bool, inside: bool) -> Result<()> {
        if self.key().is_none() {
            return Err(Error::Locked);
        }
        self.write(|w| {
            exists(&w.tx, id)?;
            let notes = if inside { subtree(&w.tx, id)? } else { vec![id.to_owned()] };
            notes.iter().try_for_each(|note| w.protect(note, on))
        })?;
        if on {
            // Old words linger in the index and the write-ahead log until both
            // are rewritten. On a large library that takes a moment.
            let lib = self.clone();
            std::thread::spawn(move || {
                let done = lib.maintain(|db| {
                    Ok(db.execute_batch(
                        "INSERT INTO search(search) VALUES('optimize'); PRAGMA wal_checkpoint(TRUNCATE);",
                    )?)
                });
                if let Err(e) = done {
                    tracing::warn!("clearing the index after protecting a note: {e}");
                }
            });
        }
        Ok(())
    }
}

fn draft_name(id: &str) -> String {
    format!("draft {id}")
}

fn check_strength(password: &str) -> Result<()> {
    if password.chars().count() < 8 {
        return Err(Error::invalid("Use at least 8 characters."));
    }
    Ok(())
}

impl Write<'_> {
    pub fn protect(&self, id: &str, on: bool) -> Result<()> {
        let key = self.lib.key().ok_or(Error::Locked)?;
        let (title, sealed, protected): (String, Option<Vec<u8>>, bool) =
            self.tx.query_row("SELECT title, sealed_title, protected FROM notes WHERE id = ?", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?;
        if protected == on {
            return Ok(());
        }
        let (title, _) = open_title(Some(&key), id, title, sealed);
        self.tx
            .execute("UPDATE notes SET protected = ?, state_clock = ? WHERE id = ?", params![on, self.stamp(), id])?;
        self.set_title(id, &title)?;
        if !on {
            self.tx.execute("UPDATE notes SET sealed_title = NULL WHERE id = ?", [id])?;
        }
        self.tx.execute("DELETE FROM bases WHERE note_id = ?", [id])?;
        self.reseal_content(id, &key, on)?;
        self.protect_versions(id, on)?;
        self.index(id)?;
        let files: Vec<String> = self
            .tx
            .prepare(
                "SELECT DISTINCT hash FROM file_uses WHERE owner = ?1
                   OR owner IN (SELECT 'revision ' || id FROM revisions WHERE note_id = ?1)",
            )?
            .query_map([id], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        self.reseal_files(&files)?;
        self.changed_note(id);
        self.mark(Entity::Note, id)
    }

    /// Changes how the content is stored without counting it as an edit of the
    /// text, except to other devices, which must replace what they hold.
    fn reseal_content(&self, id: &str, key: &Keyring, on: bool) -> Result<()> {
        let Some(old) = body(&self.tx, id)?.filter(|b| b.sealed != on) else { return Ok(()) };
        let bytes = if on {
            key.seal(&seal_name(id), &old.bytes)
        } else {
            key.open(&seal_name(id), &old.bytes).ok_or(Error::Locked)?
        };
        let hashed = if on { bytes.clone() } else { zstd::stream::decode_all(bytes.as_slice())? };
        let hash = blake3::hash(&hashed).to_hex()[..32].to_owned();
        let mut versions = old.versions;
        versions.bump(self.lib.device());
        self.changed_content(id, &hash);
        self.store_body(id, &Body { bytes, sealed: on, hash, versions, merged: false, clock: self.stamp() })?;
        self.mark(Entity::Content, id)
    }

    /// Finds out which files notes show that arrived while they were locked.
    fn settle_file_uses(&self) -> Result<()> {
        let owners: Vec<String> = self
            .tx
            .prepare("SELECT owner FROM file_uses WHERE hash = ?")?
            .query_map([UNKNOWN], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        for owner in owners {
            let known = match owner.strip_prefix("revision ") {
                Some(id) => self
                    .lib
                    .load_revision(&self.tx, id)
                    .and_then(|(_, content)| self.put_file_uses(&owner, &files_of_any_kind(&content))),
                None => self.lib.load(&self.tx, &owner).and_then(|_| self.derive_file_uses(&owner)),
            };
            match known {
                // Its password is another one.
                Err(Error::Locked) => {}
                done => done?,
            }
        }
        Ok(())
    }

    /// Brings content that arrived while the notes were locked into the form
    /// its note asks for.
    fn settle_protection(&self) -> Result<()> {
        let key = self.lib.key().ok_or(Error::Locked)?;
        let odd: Vec<(String, bool)> = self
            .tx
            .prepare(
                "SELECT n.id, n.protected FROM notes n JOIN contents c ON c.note_id = n.id
                 WHERE n.purged = 0 AND n.protected <> c.sealed",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (id, on) in odd {
            match self.reseal_content(&id, &key, on) {
                Err(Error::Locked) => continue,
                done => done?,
            }
            self.index(&id)?;
        }
        let odd: Vec<(String, String, Option<Vec<u8>>)> = self
            .tx
            .prepare(
                "SELECT id, title, sealed_title FROM notes
                 WHERE purged = 0 AND protected <> (sealed_title IS NOT NULL) AND kind <> 'root'",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<_, _>>()?;
        for (id, title, sealed) in odd {
            let was_sealed = sealed.is_some();
            let (title, locked) = open_title(Some(&key), &id, title, sealed);
            if !locked {
                self.set_title(&id, &title)?;
                if was_sealed {
                    self.tx.execute("UPDATE notes SET sealed_title = NULL WHERE id = ?", [&id])?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::testing::*;
    use crate::{ROOT, SearchOptions};
    use serde_json::json;

    /// Whether any file of the library holds these bytes.
    fn on_disk(lib: &TestLibrary, needle: &str) -> bool {
        lib.maintain(|db| Ok(db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?)).unwrap();
        fn scan(dir: &std::path::Path, needle: &[u8]) -> bool {
            std::fs::read_dir(dir).unwrap().flatten().any(|e| {
                if e.path().is_dir() {
                    return scan(&e.path(), needle);
                }
                std::fs::read(e.path()).unwrap_or_default().windows(needle.len()).any(|w| w == needle)
            })
        }
        scan(lib.dir(), needle.as_bytes())
    }

    #[test]
    fn protects_title_text_history_and_files() {
        let lib = library();
        let file = lib.add_file("photo.bin", b"PICTUREBYTES of the lighthouse").unwrap();
        let id = lib.add_text(ROOT, "Zanzibar confession", &["The lighthouse burned."]);
        let note = lib.note(&id).unwrap();
        let mut content = note.content.clone().unwrap();
        content["content"].as_array_mut().unwrap().push(json!({"type":"figure","attrs":{"file": file.hash}}));
        lib.keep(&id, "early").unwrap();
        lib.save(&id, content, note.hash.as_deref(), None).unwrap();
        assert!(on_disk(&lib, "Zanzibar"));

        assert!(matches!(lib.protect(&id, true, false), Err(Error::Locked)));
        assert!(lib.set_password("short").is_err());
        lib.set_password("a long password").unwrap();
        lib.protect(&id, true, false).unwrap();
        assert_eq!(lib.note(&id).unwrap().title, "Zanzibar confession");
        assert_eq!(lib.search("lighthouse", &SearchOptions::default()).unwrap().len(), 1);
        assert_eq!(lib.open_file(&file.hash).unwrap().read_all().unwrap(), b"PICTUREBYTES of the lighthouse");
        // Clears the index the way the background thread does, but waits for it.
        lib.maintain(|db| Ok(db.execute_batch("INSERT INTO search(search) VALUES('optimize');")?)).unwrap();

        lib.lock().unwrap();
        for word in ["Zanzibar", "zanzibar", "PICTUREBYTES"] {
            assert!(!on_disk(&lib, word), "{word} is still readable");
        }
        let locked = lib.note(&id).unwrap();
        assert!(locked.locked && locked.content.is_none() && locked.title.is_empty());
        assert!(lib.children(ROOT).unwrap()[0].locked);
        assert!(lib.search("lighthouse", &SearchOptions::default()).unwrap().is_empty());
        assert!(matches!(lib.save(&id, doc(&["x"]), None, None), Err(Error::Locked)));
        assert!(matches!(lib.open_file(&file.hash), Err(Error::Locked)));
        assert!(matches!(lib.revision(&lib.revisions(&id).unwrap()[0].id), Err(Error::Locked)));

        assert!(matches!(lib.unlock("wrong password"), Err(Error::WrongPassword)));
        lib.change_password("a long password", "another password").unwrap();
        lib.protect(&id, false, false).unwrap();
        lib.lock().unwrap();
        assert_eq!(lib.note(&id).unwrap().title, "Zanzibar confession");
        assert_eq!(lib.search("lighthouse", &SearchOptions::default()).unwrap().len(), 1);
        assert!(lib.revision(&lib.revisions(&id).unwrap()[0].id).is_ok());
        assert_eq!(lib.open_file(&file.hash).unwrap().read_all().unwrap(), b"PICTUREBYTES of the lighthouse");
    }

    #[test]
    fn a_draft_can_be_read_only_with_the_password_and_for_its_note() {
        let lib = library();
        let (id, other) = (lib.add(ROOT, "One"), lib.add(ROOT, "Two"));
        assert!(matches!(lib.seal_draft(&id, "Precious."), Err(Error::Locked)));
        lib.set_password("a long password").unwrap();
        let sealed = lib.seal_draft(&id, "Precious.").unwrap();
        assert!(!sealed.contains("Precious") && lib.open_draft(&other, &sealed).is_err());
        lib.lock().unwrap();
        assert!(matches!(lib.open_draft(&id, &sealed), Err(Error::Locked)));
        lib.unlock("a long password").unwrap();
        assert_eq!(lib.open_draft(&id, &sealed).unwrap(), "Precious.");
    }

    #[test]
    fn protects_everything_inside() {
        let lib = library();
        let folder = lib.add(ROOT, "Folder");
        let inner = lib.add(&folder, "Inner");
        lib.set_password("a long password").unwrap();
        lib.protect(&folder, true, true).unwrap();
        lib.save(&inner, doc(&["More."]), lib.note(&inner).unwrap().hash.as_deref(), None).unwrap();
        lib.lock().unwrap();
        assert!(lib.note(&inner).unwrap().locked);
        lib.unlock("a long password").unwrap();
        assert_eq!(lib.text(&inner), "More.");
    }
}
