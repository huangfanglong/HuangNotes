//! EPUB books.

use crate::{Book, FormatError, Imported, MediaSource};

mod contents;
mod read;
mod write;

/// Writes an EPUB 3.3 book. `id` tells it apart from all others, and
/// `modified` looks like `2026-12-24T10:00:00Z`. The same book always gives
/// the same bytes. Files that readers of e-books need not know are left out,
/// and their captions stay.
pub fn write(book: &Book, media: &dyn MediaSource, id: &str, modified: &str) -> Result<Vec<u8>, FormatError> {
    write::write(book, media, id, modified)
}

/// Reads a book. Its table of contents says where chapters begin. The picture
/// of the cover is in `media` with the key `cover`, and no figure shows it.
pub fn read(bytes: &[u8]) -> Result<Imported, FormatError> {
    read::read(bytes)
}
