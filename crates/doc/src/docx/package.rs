//! Zip packages, which DOCX and EPUB files are.

use std::collections::HashMap;
use std::io::{Cursor, Read, Write};

use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, System, ZipArchive, ZipWriter};

use crate::FormatError;
use crate::plain_import::decode;

/// The most that one part with text may unpack to. The longest novels take a
/// tenth of it.
const MAX_TEXT: u64 = 128 << 20;

/// What a package may unpack to in all, apart from four times its own size.
const MAX_GROWTH: u64 = 256 << 20;

pub(crate) struct Package<'a> {
    zip: ZipArchive<Cursor<&'a [u8]>>,
    /// Entries by name in small letters. Some programs do not mind the case.
    index: HashMap<String, usize>,
    /// Bytes that may still be unpacked.
    budget: u64,
}

impl<'a> Package<'a> {
    /// `None` when the bytes are no zip file.
    pub fn open(bytes: &'a [u8]) -> Option<Self> {
        let zip = ZipArchive::new(Cursor::new(bytes)).ok()?;
        let names = (0..zip.len()).filter_map(|at| Some((simple(&zip.name_for_index(at)?.ok()?), at)));
        let index = names.collect();
        Some(Self { zip, index, budget: MAX_GROWTH + 4 * bytes.len() as u64 })
    }

    pub fn names(&self) -> Vec<String> {
        self.zip.file_names().filter_map(|name| Some(name.ok()?.into_owned())).collect()
    }

    /// The bytes of a part, or `None` if there is no such part.
    pub fn bytes(&mut self, name: &str) -> Result<Option<Vec<u8>>, FormatError> {
        self.read(name, self.budget)
    }

    /// The text of a part.
    pub fn text(&mut self, name: &str) -> Result<Option<String>, FormatError> {
        Ok(self.read(name, self.budget.min(MAX_TEXT))?.map(|bytes| decode(&bytes)))
    }

    fn read(&mut self, name: &str, limit: u64) -> Result<Option<Vec<u8>>, FormatError> {
        let exact = self.zip.index_for_name(name);
        let Some(index) = exact.or_else(|| self.index.get(&simple(name)).copied()) else {
            return Ok(None);
        };
        let damaged = || FormatError::Damaged(name.to_owned());
        let file = self.zip.by_index(index).map_err(|error| match error {
            ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED) => FormatError::Protected,
            _ => damaged(),
        })?;
        // The size in the header may be a lie, so the reader is what stops.
        let mut bytes = Vec::new();
        file.take(limit + 1).read_to_end(&mut bytes).map_err(|_| damaged())?;
        if bytes.len() as u64 > limit {
            return Err(FormatError::TooLarge);
        }
        self.budget -= bytes.len() as u64;
        Ok(Some(bytes))
    }
}

fn simple(name: &str) -> String {
    name.replace('\\', "/").trim_start_matches('/').to_lowercase()
}

/// Puts a package together. The same parts always give the same bytes.
pub(crate) struct PackageWriter(ZipWriter<Cursor<Vec<u8>>>);

impl PackageWriter {
    pub fn new() -> Self {
        Self(ZipWriter::new(Cursor::new(Vec::new())))
    }

    /// Adds a part and packs it.
    pub fn add(&mut self, name: &str, bytes: &[u8]) -> Result<(), FormatError> {
        self.write(name, bytes, CompressionMethod::Deflated)
    }

    /// Adds a part as it is: pictures and videos do not get smaller.
    pub fn store(&mut self, name: &str, bytes: &[u8]) -> Result<(), FormatError> {
        self.write(name, bytes, CompressionMethod::Stored)
    }

    fn write(&mut self, name: &str, bytes: &[u8], method: CompressionMethod) -> Result<(), FormatError> {
        let options = SimpleFileOptions::default()
            .compression_method(method)
            .last_modified_time(DateTime::DEFAULT)
            .system(System::Unix)
            .large_file(bytes.len() as u64 >= u32::MAX as u64);
        self.0.start_file(name, options).map_err(|_| FormatError::Write)?;
        self.0.write_all(bytes).map_err(|_| FormatError::Write)
    }

    pub fn finish(self) -> Result<Vec<u8>, FormatError> {
        Ok(self.0.finish().map_err(|_| FormatError::Write)?.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_parts_whatever_the_case() {
        let mut writer = PackageWriter::new();
        writer.add("Word\\Document.xml", b"\xff\xfe<\0a\0/\0>\0").unwrap();
        let bytes = writer.finish().unwrap();
        let mut package = Package::open(&bytes).unwrap();
        assert_eq!(package.text("word/document.xml").unwrap().as_deref(), Some("<a/>"));
        assert!(package.text("word/styles.xml").unwrap().is_none());
        assert!(Package::open(b"PK").is_none());
    }

    #[test]
    fn stops_at_a_zip_bomb() {
        let mut writer = PackageWriter::new();
        writer.add("a", &vec![0; 90 << 20]).unwrap();
        writer.add("b", &vec![0; 90 << 20]).unwrap();
        writer.add("c", &vec![0; 90 << 20]).unwrap();
        let bytes = writer.finish().unwrap();
        assert!(bytes.len() < 1 << 20);
        let mut package = Package::open(&bytes).unwrap();
        assert!(package.bytes("a").unwrap().is_some());
        assert!(package.bytes("b").unwrap().is_some());
        assert!(matches!(package.bytes("c"), Err(FormatError::TooLarge)));
    }
}
