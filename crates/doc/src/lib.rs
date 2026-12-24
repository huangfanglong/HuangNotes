//! The document format and everything that can be done with it in memory.
//! `docs/architecture.md` lists the nodes, marks and attributes.

use serde_json::{Map, Value, json};

mod book;
pub mod diff;
pub mod docx;
pub mod epub;
pub mod find;
pub mod html;
mod inline;
pub mod markdown;
pub mod merge;
mod outline;
pub mod plain_import;
pub mod text;

pub use book::{Book, Imported, ImportedMedia, ImportedSection, ImportedSource, MediaFile, MediaSource, Section};

/// Why a file could not be read or written. The messages are for the user.
#[derive(Debug, thiserror::Error)]
pub enum FormatError {
    #[error("This is not a Word document in the .docx format. Word can save older .doc files as .docx.")]
    NotDocx,
    #[error("This is not an EPUB book.")]
    NotEpub,
    #[error("This document has a password. Remove it in Word and import the file again.")]
    Password,
    #[error("This book is protected against copying (DRM), so its text cannot be read.")]
    Protected,
    #[error("This file is damaged: its part “{0}” cannot be read.")]
    Damaged(String),
    #[error("This file is not complete: its part “{0}” is missing.")]
    Missing(String),
    #[error("This file unpacks to far more data than a book holds, so it was not opened.")]
    TooLarge,
    #[error("Some text of this document is in other files. Open it in Word, save a copy and import the copy.")]
    Scattered,
    #[error("The file could not be put together. It may have become too large.")]
    Write,
}

/// A document with one empty paragraph.
pub fn empty() -> Value {
    json!({ "type": "doc", "content": [{ "type": "paragraph" }] })
}

/// Serialises with sorted keys, so equal documents give equal strings on every
/// device whatever order the editor or a parser produced.
pub fn canonical(value: &Value) -> String {
    let mut out = String::new();
    write_canonical(value, &mut out);
    out
}

fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort_unstable();
            out.push('{');
            for (i, key) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(key.clone()).to_string());
                out.push(':');
                write_canonical(&map[key], out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(item, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

/// The node's type, or an empty string.
pub fn kind(node: &Value) -> &str {
    node.get("type").and_then(Value::as_str).unwrap_or("")
}

/// The node's children.
pub fn children(node: &Value) -> &[Value] {
    node.get("content").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// One attribute, or null.
pub fn attr<'a>(node: &'a Value, name: &str) -> &'a Value {
    node.get("attrs").and_then(|a| a.get(name)).unwrap_or(&Value::Null)
}

/// Whether the node holds text directly.
pub fn is_textblock(node: &Value) -> bool {
    matches!(kind(node), "paragraph" | "heading" | "codeBlock" | "figure")
}

pub(crate) fn node(kind: &str, attrs: Option<Value>, content: Vec<Value>) -> Value {
    let mut map = Map::new();
    map.insert("type".into(), kind.into());
    if let Some(attrs) = attrs {
        map.insert("attrs".into(), attrs);
    }
    if !content.is_empty() {
        map.insert("content".into(), content.into());
    }
    Value::Object(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_form_ignores_key_order() {
        let a: Value = serde_json::from_str(r#"{"type":"text","text":"a\"b","marks":[]}"#).unwrap();
        let b: Value = serde_json::from_str(r#"{"marks":[],"text":"a\"b","type":"text"}"#).unwrap();
        assert_eq!(canonical(&a), canonical(&b));
        assert_eq!(canonical(&a), r#"{"marks":[],"text":"a\"b","type":"text"}"#);
    }
}
