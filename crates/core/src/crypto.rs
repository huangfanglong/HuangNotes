//! XChaCha20-Poly1305 for everything, Argon2id for passwords, BLAKE3 to derive
//! separate keys for separate jobs.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::error::{Error, Result};
use crate::ids::{random, random_name};

#[derive(Clone, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct Key([u8; 32]);

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Key(..)")
    }
}

impl Key {
    pub fn generate() -> Self {
        Self(random())
    }

    /// A key for one purpose. `purpose` is a constant in the code.
    pub fn derive(&self, purpose: &str) -> Self {
        Self(blake3::derive_key(&format!("HuangNotes v1 {purpose}"), &self.0))
    }

    /// A name for `data` that says nothing about it without the key.
    pub fn name(&self, data: &[u8]) -> String {
        blake3::keyed_hash(&self.0, data).to_hex()[..40].to_owned()
    }

    pub fn to_text(&self) -> String {
        BASE64.encode(self.0)
    }

    pub fn from_text(text: &str) -> Option<Self> {
        Some(Self(BASE64.decode(text).ok()?.try_into().ok()?))
    }

    fn cipher(&self) -> XChaCha20Poly1305 {
        XChaCha20Poly1305::new(&self.0.into())
    }

    /// Encrypts. `about` is not hidden but must be the same when opening, which
    /// stops one sealed thing from being passed off as another.
    pub fn seal(&self, about: &str, plain: &[u8]) -> Vec<u8> {
        let nonce: [u8; 24] = random();
        let mut out = nonce.to_vec();
        let sealed = self
            .cipher()
            .encrypt(&XNonce::from(nonce), Payload { msg: plain, aad: about.as_bytes() })
            .expect("a message under 256 GB can be encrypted");
        out.extend(sealed);
        out
    }

    /// `None` when the key is wrong or the data was changed.
    pub fn open(&self, about: &str, sealed: &[u8]) -> Option<Vec<u8>> {
        let (nonce, body) = sealed.split_first_chunk::<24>()?;
        self.cipher().decrypt(&XNonce::from(*nonce), Payload { msg: body, aad: about.as_bytes() }).ok()
    }
}

/// Keys that are open at the moment. There is more than one only when two
/// devices each chose a password for protected notes before they first synced.
#[derive(Clone)]
pub struct Keyring(Vec<Key>);

impl Keyring {
    /// `None` without any key.
    pub fn new(keys: Vec<Key>) -> Option<Self> {
        (!keys.is_empty()).then_some(Self(keys))
    }

    pub fn seal(&self, about: &str, plain: &[u8]) -> Vec<u8> {
        self.0[0].seal(about, plain)
    }

    pub fn open(&self, about: &str, sealed: &[u8]) -> Option<Vec<u8>> {
        self.0.iter().find_map(|key| key.open(about, sealed))
    }

    pub fn derive(&self, purpose: &str) -> Self {
        Self(self.0.iter().map(|key| key.derive(purpose)).collect())
    }

    pub fn first(&self) -> &Key {
        &self.0[0]
    }

    pub fn open_file(&self, path: &Path) -> Result<SealedFile> {
        let mut last = Error::Locked;
        for key in &self.0 {
            let mut file = SealedFile::open(key, path)?;
            match file.read(0, 1) {
                Ok(_) => return Ok(file),
                Err(e) => last = e,
            }
        }
        Err(last)
    }
}

/// A random key locked with a password. Changing the password rewraps the same
/// key, so nothing encrypted with it has to change.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WrappedKey {
    /// Names the key inside, whatever password locks it.
    pub id: String,
    salt: String,
    memory_kib: u32,
    passes: u32,
    key: String,
}

impl WrappedKey {
    pub fn wrap(key: &Key, password: &str) -> Result<Self> {
        Self::wrap_as(random_name(8), key, password)
    }

    /// Locks the same key with another password.
    pub fn rewrap(&self, key: &Key, password: &str) -> Result<Self> {
        Self::wrap_as(self.id.clone(), key, password)
    }

    fn wrap_as(id: String, key: &Key, password: &str) -> Result<Self> {
        // Unit tests wrap hundreds of keys; the full cost would add minutes.
        let (memory_kib, passes) = if cfg!(test) { (64, 1) } else { (64 * 1024, 3) };
        let salt: [u8; 16] = random();
        let lock = stretch(password, &salt, memory_kib, passes)?;
        Ok(Self {
            id,
            salt: BASE64.encode(salt),
            memory_kib,
            passes,
            key: BASE64.encode(lock.seal("wrapped key", &key.0)),
        })
    }

    pub fn unwrap(&self, password: &str) -> Result<Key> {
        let damaged = || Error::Damaged("The stored key is not readable.".into());
        let salt = BASE64.decode(&self.salt).map_err(|_| damaged())?;
        let sealed = BASE64.decode(&self.key).map_err(|_| damaged())?;
        // The numbers come from a remote. Refuse ones that would exhaust memory.
        if self.memory_kib > 1 << 20 || self.passes > 16 {
            return Err(damaged());
        }
        let lock = stretch(password, &salt, self.memory_kib, self.passes)?;
        let mut key = lock.open("wrapped key", &sealed).ok_or(Error::WrongPassword)?;
        let out = key.as_slice().try_into().map(Key).map_err(|_| damaged());
        key.zeroize();
        out
    }
}

fn stretch(password: &str, salt: &[u8], memory_kib: u32, passes: u32) -> Result<Key> {
    let fail = |e: argon2::Error| Error::Damaged(format!("The password settings are not usable ({e})."));
    let params = Params::new(memory_kib, passes, 1, Some(32)).map_err(fail)?;
    let mut out = [0; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password.as_bytes(), salt, &mut out)
        .map_err(fail)?;
    let key = Key(out);
    out.zeroize();
    Ok(key)
}

const CHUNK: usize = 64 * 1024;
const HEADER: usize = 4 + 8 + 20;

/// A large file encrypted in pieces, so any range can be read without
/// decrypting what comes before it.
pub struct SealedFile {
    file: File,
    key: Key,
    prefix: [u8; 20],
    pub len: u64,
}

impl SealedFile {
    /// `hash` is that of the plain bytes. The nonces come from it, so the same file is the same
    /// everywhere: two devices may each store some of its parts in one place. Different files
    /// never share a nonce.
    pub fn write(key: &Key, hash: &str, mut from: impl Read, len: u64, to: &Path) -> Result<()> {
        let mut out = std::io::BufWriter::new(File::create(to)?);
        let mut prefix = [0; 20];
        let name = blake3::keyed_hash(&key.derive("file nonces").0, hash.as_bytes());
        prefix.copy_from_slice(&name.as_bytes()[..20]);
        out.write_all(b"HNF1")?;
        out.write_all(&len.to_le_bytes())?;
        out.write_all(&prefix)?;
        let mut left = len;
        let mut index = 0u32;
        let mut chunk = vec![0; CHUNK];
        while left > 0 {
            let size = left.min(CHUNK as u64) as usize;
            from.read_exact(&mut chunk[..size])?;
            let sealed = key
                .cipher()
                .encrypt(&nonce(&prefix, index), Payload { msg: &chunk[..size], aad: &len.to_le_bytes() })
                .map_err(|_| Error::invalid("The file is too large to protect."))?;
            out.write_all(&sealed)?;
            left -= size as u64;
            index = index.checked_add(1).ok_or(Error::invalid("The file is too large to protect."))?;
        }
        chunk.zeroize();
        out.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        Ok(())
    }

    pub fn open(key: &Key, path: &Path) -> Result<Self> {
        let mut file = File::open(path)?;
        let mut header = [0; HEADER];
        file.read_exact(&mut header)?;
        if &header[..4] != b"HNF1" {
            return Err(Error::Damaged("A protected file has an unknown format.".into()));
        }
        let mut len = [0; 8];
        let mut prefix = [0; 20];
        len.copy_from_slice(&header[4..12]);
        prefix.copy_from_slice(&header[12..]);
        Ok(Self { file, key: key.clone(), prefix, len: u64::from_le_bytes(len) })
    }

    pub fn read(&mut self, start: u64, len: usize) -> Result<Vec<u8>> {
        let end = start.saturating_add(len as u64).min(self.len);
        let mut out = Vec::with_capacity(end.saturating_sub(start) as usize);
        let mut at = start;
        while at < end {
            let index = at / CHUNK as u64;
            let size = (self.len - index * CHUNK as u64).min(CHUNK as u64) as usize;
            self.file.seek(SeekFrom::Start(HEADER as u64 + index * (CHUNK as u64 + 16)))?;
            let mut sealed = vec![0; size + 16];
            self.file.read_exact(&mut sealed)?;
            let plain = self
                .key
                .cipher()
                .decrypt(&nonce(&self.prefix, index as u32), Payload { msg: &sealed, aad: &self.len.to_le_bytes() })
                .map_err(|_| Error::Damaged("A protected file can't be decrypted.".into()))?;
            let from = (at % CHUNK as u64) as usize;
            let to = ((end - index * CHUNK as u64) as usize).min(size);
            out.extend_from_slice(&plain[from..to]);
            at = index * CHUNK as u64 + to as u64;
        }
        Ok(out)
    }
}

fn nonce(prefix: &[u8; 20], index: u32) -> XNonce {
    let mut nonce = [0; 24];
    nonce[..20].copy_from_slice(prefix);
    nonce[20..].copy_from_slice(&index.to_le_bytes());
    XNonce::from(nonce)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sealed_data_opens_only_as_what_it_is() {
        let key = Key::generate();
        let sealed = key.seal("note 1", b"secret");
        assert_eq!(key.open("note 1", &sealed).unwrap(), b"secret");
        assert!(key.open("note 2", &sealed).is_none());
        assert!(Key::generate().open("note 1", &sealed).is_none());
        let mut changed = sealed.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert!(key.open("note 1", &changed).is_none());
        assert!(key.open("note 1", b"short").is_none());
    }

    #[test]
    fn wrapped_key_needs_its_password() {
        let key = Key::generate();
        let wrapped = WrappedKey::wrap(&key, "đúng mật khẩu").unwrap();
        assert_eq!(wrapped.unwrap("đúng mật khẩu").unwrap(), key);
        assert!(matches!(wrapped.unwrap("sai"), Err(Error::WrongPassword)));
        let greedy = WrappedKey { memory_kib: u32::MAX, ..wrapped };
        assert!(matches!(greedy.unwrap("x"), Err(Error::Damaged(_))));
    }

    #[test]
    fn sealed_files_read_by_range() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("video");
        let data: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let key = Key::generate();
        let hash = blake3::hash(&data).to_hex();
        SealedFile::write(&key, &hash, data.as_slice(), data.len() as u64, &path).unwrap();
        let mut file = SealedFile::open(&key, &path).unwrap();
        for (start, len) in [(0, 10), (65_530, 20), (131_072, 100_000), (199_990, 500), (0, 200_000), (300_000, 5)] {
            let end = (start + len).min(data.len());
            let want = data.get(start..end).unwrap_or(&[]);
            assert_eq!(file.read(start as u64, len).unwrap(), want, "{start}+{len}");
        }
        assert!(SealedFile::open(&Key::generate(), &path).unwrap().read(0, 1).is_err());

        // Another device makes the same of it, and of any other file something else.
        let (again, other) = (dir.path().join("again"), dir.path().join("other"));
        SealedFile::write(&key, &hash, data.as_slice(), data.len() as u64, &again).unwrap();
        assert!(std::fs::read(&again).unwrap() == std::fs::read(&path).unwrap());
        SealedFile::write(&key, &"0".repeat(64), data.as_slice(), data.len() as u64, &other).unwrap();
        let start = |path: &Path| std::fs::read(path).unwrap()[HEADER - 20..HEADER + 100].to_vec();
        assert!(start(&other)[..20] != start(&path)[..20] && start(&other)[20..] != start(&path)[20..]);
    }
}
