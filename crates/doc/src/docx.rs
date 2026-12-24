//! Word documents.

use crate::{Book, FormatError, Imported, MediaSource};

mod numbering;
pub(crate) mod package;
mod parts;
mod read;
mod styles;
mod write;
pub(crate) mod xml;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DocxStyle {
    /// Laid out for reading.
    Book,
    /// The usual form for sending a novel to an agent or a publisher.
    Manuscript,
}

/// Writes a book. WebP pictures become PNG. Of a video or sound only the
/// caption and the name of the file are written.
pub fn write(book: &Book, media: &dyn MediaSource, style: DocxStyle) -> Result<Vec<u8>, FormatError> {
    write::write(book, media, style)
}

/// Reads a document. Tracked changes count as accepted, and page breaks and
/// tables of contents are left out.
pub fn read(bytes: &[u8]) -> Result<Imported, FormatError> {
    read::read(bytes)
}
