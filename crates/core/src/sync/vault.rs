//! The key a synced library is encrypted with, and joining a library that a
//! remote already holds.

use huangnotes_remote::Remote;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::blocking;
use crate::crypto::{Key, WrappedKey};
use crate::db::{get_kv, set_kv};
use crate::error::{Error, Result};
use crate::ids::{now_ms, random_name};
use crate::library::{Entity, Library};

/// The key to everything a library stores on its remotes.
#[derive(Clone)]
pub struct Vault {
    id: String,
    key: Key,
}

/// Stored on the remote next to the notes. It holds the key, locked with the
/// sync passphrase.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Header {
    format: u32,
    id: String,
    key: WrappedKey,
    pub created_at: i64,
}

const FORMAT: u32 = 1;
const STORED: &str = "vault";

impl Vault {
    pub fn id(&self) -> &str {
        &self.id
    }

    /// For the credential store of this device.
    pub fn key_text(&self) -> String {
        self.key.to_text()
    }

    pub fn from_key_text(id: &str, text: &str) -> Option<Self> {
        Some(Self { id: id.to_owned(), key: Key::from_text(text)? })
    }

    pub(super) fn name(&self, kind: &str, rest: &str) -> String {
        format!("hn1-{}-{kind}-{rest}", self.id)
    }

    /// The part of a name after vault and kind.
    pub(super) fn split<'a>(&self, name: &'a str) -> Option<(&'a str, &'a str)> {
        name.strip_prefix("hn1-")?.strip_prefix(self.id.as_str())?.strip_prefix('-')?.split_once('-')
    }

    pub(super) fn seal(&self, name: &str, plain: &[u8]) -> Vec<u8> {
        self.key.seal(name, plain)
    }

    pub(super) fn open(&self, name: &str, sealed: &[u8]) -> Result<Vec<u8>> {
        self.key.open(name, sealed).ok_or_else(|| Error::Damaged("A synced file can't be decrypted.".into()))
    }

    /// Names a file so that the remote can't match it against known files.
    pub(super) fn file_name(&self, hash: &str, sealed: bool) -> String {
        self.key.derive("file names").name(format!("{hash}{}", if sealed { " sealed" } else { "" }).as_bytes())
    }
}

impl Header {
    fn create(passphrase: &str) -> Result<(Self, Vault)> {
        if passphrase.chars().count() < 10 {
            return Err(Error::invalid("Use at least 10 characters. A few random words work well."));
        }
        let vault = Vault { id: random_name(8), key: Key::generate() };
        let header = Self {
            format: FORMAT,
            id: vault.id.clone(),
            key: WrappedKey::wrap(&vault.key, passphrase)?,
            created_at: now_ms(),
        };
        Ok((header, vault))
    }

    fn open(&self, passphrase: &str) -> Result<Vault> {
        if self.format != FORMAT {
            return Err(Error::invalid("This library was made by a newer HuangNotes. Update this one to open it."));
        }
        let key = self.key.unwrap(passphrase).map_err(|e| match e {
            Error::WrongPassword => Error::WrongPassphrase,
            other => other,
        })?;
        Ok(Vault { id: self.id.clone(), key })
    }

    fn object(&self) -> String {
        format!("hn1-{}-key-{:012x}", self.id, self.created_at)
    }
}

/// The libraries a remote holds, oldest first.
pub async fn libraries(remote: &dyn Remote) -> Result<Vec<Header>> {
    let mut found: Vec<Header> = Vec::new();
    for object in remote.list(None).await?.objects {
        let mut parts = object.name.splitn(4, '-').skip(2);
        if parts.next() != Some("key") {
            continue;
        }
        let Ok(header) = serde_json::from_slice::<Header>(&remote.get(&object).await?) else { continue };
        // A changed passphrase leaves a newer header behind for the same library.
        match found.iter_mut().find(|h| h.id == header.id) {
            Some(known) if known.created_at < header.created_at => *known = header,
            Some(_) => {}
            None => found.push(header),
        }
    }
    found.sort_by_key(|h| h.created_at);
    Ok(found)
}

/// Connects the library to a remote: joins the library stored there if the
/// passphrase opens it, or stores this one when `new` is set.
pub async fn attach(
    lib: &Library,
    remote: &dyn Remote,
    kind: &str,
    config: &Value,
    passphrase: &str,
    new: bool,
) -> Result<(i64, Vault)> {
    let own = lib.header()?;
    let there = libraries(remote).await?;
    let (header, passphrase) = (own.clone(), passphrase.to_owned());
    let (header, vault) = blocking(move || match header {
        // Already synced elsewhere, so the same passphrase goes for all remotes.
        Some(header) => {
            let vault = header.open(&passphrase)?;
            Ok((header, vault))
        }
        None if new => Header::create(&passphrase),
        None if there.is_empty() => Err(Error::invalid("There is no HuangNotes library in this place yet.")),
        None => {
            for header in there {
                match header.open(&passphrase) {
                    Ok(vault) => return Ok((header, vault)),
                    Err(Error::WrongPassphrase) => {}
                    Err(e) => return Err(e),
                }
            }
            Err(Error::WrongPassphrase)
        }
    })
    .await?;
    let object = header.object();
    if !remote.list(None).await?.objects.iter().any(|o| o.name == object) {
        remote.put(&object, serde_json::to_vec(&header)?).await?;
    }
    let (lib, kind, config) = (lib.clone(), kind.to_owned(), config.to_string());
    let id = blocking(move || {
        lib.write(|w| {
            set_kv(&w.tx, STORED, &serde_json::to_string(&header)?)?;
            w.tx.execute("INSERT INTO remotes (kind, config) VALUES (?, ?)", params![kind, config])?;
            let id = w.tx.last_insert_rowid();
            queue_everything(&w.tx, id, w.turn())?;
            Ok(id)
        })
    })
    .await?;
    Ok((id, vault))
}

/// Changes the passphrase new devices need. Devices that are already
/// connected keep working.
pub async fn change_passphrase(lib: &Library, remotes: &[&dyn Remote], old: &str, new: &str) -> Result<()> {
    let header = lib.header()?.ok_or_else(|| Error::invalid("Sync isn't set up yet."))?;
    let (old, new) = (old.to_owned(), new.to_owned());
    let before = header.object();
    let header = blocking(move || {
        let vault = header.open(&old)?;
        if new.chars().count() < 10 {
            return Err(Error::invalid("Use at least 10 characters. A few random words work well."));
        }
        let key = header.key.rewrap(&vault.key, &new)?;
        Ok(Header { key, created_at: now_ms().max(header.created_at + 1), ..header })
    })
    .await?;
    for remote in remotes {
        remote.put(&header.object(), serde_json::to_vec(&header)?).await?;
        let old: Vec<_> = remote.list(None).await?.objects.into_iter().filter(|o| o.name == before).collect();
        remote.delete(&old).await?;
    }
    let lib = lib.clone();
    blocking(move || lib.maintain(|db| set_kv(db, STORED, &serde_json::to_string(&header)?))).await
}

pub(super) fn queue_everything(db: &rusqlite::Connection, remote: i64, turn: i64) -> Result<()> {
    for (entity, rows) in [
        (Entity::Note, "id FROM notes WHERE kind <> 'root'"),
        (Entity::Branch, "parent_id || '/' || note_id FROM branches"),
        (Entity::Content, "note_id FROM contents"),
        (Entity::Revision, "id FROM revisions"),
        (Entity::Relation, "id FROM relations"),
        (Entity::File, "hash FROM files"),
        (Entity::Writing, "day || '/' || device || '/' || book FROM writing"),
        (Entity::Setting, "key FROM settings"),
    ] {
        db.execute(
            &format!(
                "INSERT OR IGNORE INTO dirty (remote, entity, key, turn) SELECT ?1, '{}', x, ?2 FROM (SELECT {} )",
                entity.name(),
                rows.replacen(" FROM", " AS x FROM", 1)
            ),
            params![remote, turn],
        )?;
    }
    Ok(())
}

impl Library {
    pub(super) fn header(&self) -> Result<Option<Header>> {
        let text = get_kv(&*self.read()?, STORED)?;
        Ok(text.map(|t| serde_json::from_str(&t)).transpose()?)
    }

    /// The name of the library on its remotes, once sync is set up.
    pub fn vault_id(&self) -> Result<Option<String>> {
        Ok(self.header()?.map(|h| h.id))
    }
}
