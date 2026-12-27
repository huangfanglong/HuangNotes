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

/// What the attributes of a node or a mark are where a document doesn't name them.
pub fn defaults(kind: &str) -> Value {
    match kind {
        "paragraph" => json!({ "textAlign": null }),
        "heading" => json!({ "textAlign": null, "level": 1 }),
        "orderedList" => json!({ "start": 1, "type": null }),
        "codeBlock" => json!({ "language": null }),
        "taskItem" => json!({ "checked": false }),
        "tableCell" | "tableHeader" => json!({ "colspan": 1, "rowspan": 1, "colwidth": null, "align": null }),
        "figure" => json!({
            "file": "", "media": "image", "alt": "", "size": "column", "float": "none",
            "width": null, "height": null, "loop": false, "autoplay": false, "muted": false
        }),
        "footnote" => json!({ "text": "" }),
        "noteEmbed" => json!({ "note": "" }),
        "link" => json!({ "href": null, "target": null, "rel": null, "class": null, "title": null }),
        "highlight" => json!({ "color": "1" }),
        "comment" => json!({ "id": "", "text": "", "at": 0 }),
        "ruby" => json!({ "rt": "" }),
        _ => json!({}),
    }
}

/// A node without what goes without saying. The editors write every attribute, importers only
/// those that say something, and that alone is no difference between two documents.
pub(crate) fn bare(node: &Value) -> Value {
    let Value::Object(map) = node else { return node.clone() };
    let usual = defaults(kind(node));
    let mut out = Map::new();
    for (name, value) in map {
        let value = match (name.as_str(), value) {
            ("attrs", Value::Object(attrs)) => {
                let said = attrs.iter().filter(|(name, value)| usual.get(name.as_str()) != Some(value));
                Value::Object(said.map(|(name, value)| (name.clone(), value.clone())).collect())
            }
            ("content" | "marks", Value::Array(parts)) => parts.iter().map(bare).collect(),
            _ => value.clone(),
        };
        let says_nothing = matches!(name.as_str(), "attrs" | "content" | "marks")
            && (value.as_object().is_some_and(Map::is_empty) || value.as_array().is_some_and(Vec::is_empty));
        if !says_nothing {
            out.insert(name.clone(), value);
        }
    }
    Value::Object(out)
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

    #[test]
    fn the_bare_form_leaves_out_what_is_usual() {
        let full = json!({"type":"orderedList","attrs":{"start":1,"type":null},"content":[
            {"type":"listItem","content":[
                {"type":"paragraph","attrs":{"textAlign":null},"content":[
                    {"type":"text","text":"a","marks":[{"type":"link","attrs":{"href":"note:x","target":null,"rel":null,"class":null,"title":null}}]}]},
                {"type":"heading","attrs":{"level":2,"textAlign":"center"},"content":[]}]}]});
        let bare_one = json!({"type":"orderedList","content":[
            {"type":"listItem","content":[
                {"type":"paragraph","content":[
                    {"type":"text","text":"a","marks":[{"type":"link","attrs":{"href":"note:x"}}]}]},
                {"type":"heading","attrs":{"level":2,"textAlign":"center"}}]}]});
        assert_eq!(bare(&full), bare_one);
        assert_eq!(bare(&bare_one), bare_one);
        // What a newer version has added is left as it is.
        let new = json!({"type":"poem","attrs":{"rhyme":null},"lines":[]});
        assert_eq!(bare(&new), new);
    }
}
