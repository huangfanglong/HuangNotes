//! Plain text, word counts and the references a document makes.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{attr, children, is_textblock, kind};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Count {
    pub words: u32,
    /// Characters other than white space.
    pub chars: u32,
}

impl std::ops::AddAssign for Count {
    fn add_assign(&mut self, other: Self) {
        self.words += other.words;
        self.chars += other.chars;
    }
}

/// Characters that count as a word each.
pub fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x3005..=0x3007 | 0x3021..=0x3029 | 0x3041..=0x3096 | 0x309D..=0x309F
        | 0x30A1..=0x30FA | 0x30FC..=0x30FF | 0x31F0..=0x31FF | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0xFF66..=0xFF9F | 0x20000..=0x3FFFF)
}

fn in_word(c: char) -> bool {
    (c.is_alphanumeric() || matches!(c as u32, 0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF)) && !is_cjk(c)
}

/// `ui/src/lib/words.ts` counts the same way. Change both together.
pub fn count(text: &str) -> Count {
    let mut count = Count::default();
    let mut inside = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if !c.is_whitespace() {
            count.chars += 1;
        }
        if is_cjk(c) {
            count.words += 1;
            inside = false;
        } else if in_word(c) {
            if !inside {
                count.words += 1;
            }
            inside = true;
        } else {
            let joins = matches!(c, '\'' | '\u{2019}' | '-' | '\u{2010}' | '\u{2011}');
            inside = inside && joins && chars.peek().is_some_and(|&next| in_word(next));
        }
    }
    count
}

/// Counts what a reader reads: private comments are left out, captions and
/// footnotes are in.
pub fn count_doc(doc: &Value) -> Count {
    count(&plain(doc))
}

/// The text of a document, one block to a line.
pub fn plain(doc: &Value) -> String {
    let mut out = String::new();
    write_plain(doc, &mut out);
    out.truncate(out.trim_end().len());
    out
}

fn write_plain(node: &Value, out: &mut String) {
    if is_textblock(node) {
        let mut notes = Vec::new();
        write_inline(node, out, &mut notes);
        out.push('\n');
        for note in notes {
            out.push_str(note);
            out.push('\n');
        }
    } else {
        for child in children(node) {
            write_plain(child, out);
        }
    }
}

fn write_inline<'a>(block: &'a Value, out: &mut String, notes: &mut Vec<&'a str>) {
    for child in children(block) {
        match kind(child) {
            "text" => out.push_str(child["text"].as_str().unwrap_or("")),
            "hardBreak" => out.push('\n'),
            "footnote" => notes.extend(attr(child, "text").as_str()),
            _ => {}
        }
    }
}

/// Text of one block without footnotes.
pub fn block_text(block: &Value) -> String {
    let mut out = String::new();
    write_inline(block, &mut out, &mut Vec::new());
    out
}

/// Notes the document links to or embeds, in order and without repeats.
pub fn note_links(doc: &Value) -> Vec<String> {
    let mut found = Vec::new();
    walk(doc, &mut |node| {
        let mut add = |id: &str| {
            if !id.is_empty() && !found.iter().any(|f| f == id) {
                found.push(id.to_owned());
            }
        };
        if kind(node) == "noteEmbed" {
            add(attr(node, "note").as_str().unwrap_or(""));
        }
        for mark in node.get("marks").and_then(Value::as_array).into_iter().flatten() {
            if kind(mark) == "link"
                && let Some(id) = attr(mark, "href").as_str().and_then(|h| h.strip_prefix("note:"))
            {
                add(id);
            }
        }
    });
    found
}

/// Hashes of the files the document shows, in order and without repeats.
pub fn files(doc: &Value) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    walk(doc, &mut |node| {
        if kind(node) == "figure"
            && let Some(file) = attr(node, "file").as_str()
            && !found.iter().any(|f| f == file)
        {
            found.push(file.to_owned());
        }
    });
    found
}

pub fn walk<'a>(node: &'a Value, visit: &mut dyn FnMut(&'a Value)) {
    visit(node);
    for child in children(node) {
        walk(child, visit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn counts_words() {
        // The same cases are in ui/src/lib/words.test.ts.
        for (text, words) in [
            ("", 0),
            ("One two  three.", 3),
            ("Don’t stop, it's half-built", 4),
            ("rock 'n' roll", 3),
            ("wait—what", 2),
            ("a - b", 2),
            ("Chương một: Trời đã sáng", 5),
            ("e\u{301}te\u{301}", 1),
            ("黄芳龙写小说", 6),
            ("第3章 The end", 5),
            ("ひらがなとカタカナ", 9),
            ("3.14", 2),
        ] {
            assert_eq!(count(text).words, words, "{text}");
        }
        assert_eq!(count("a b\nc").chars, 3);
    }

    #[test]
    fn reads_text_links_and_files() {
        let doc = json!({"type":"doc","content":[
            {"type":"paragraph","content":[
                {"type":"text","text":"Meet "},
                {"type":"text","text":"Mai","marks":[{"type":"link","attrs":{"href":"note:abc"}}]},
                {"type":"footnote","attrs":{"text":"Her sister."}},
                {"type":"text","text":"."}]},
            {"type":"bulletList","content":[{"type":"listItem","content":[
                {"type":"paragraph","content":[{"type":"text","text":"one"},{"type":"hardBreak"},{"type":"text","text":"two"}]}]}]},
            {"type":"figure","attrs":{"file":"f1"},"content":[{"type":"text","text":"The harbour"}]},
            {"type":"noteEmbed","attrs":{"note":"xyz"}},
            {"type":"figure","attrs":{"file":"f1"}}]});
        assert_eq!(plain(&doc), "Meet Mai.\nHer sister.\none\ntwo\nThe harbour");
        assert_eq!(note_links(&doc), ["abc", "xyz"]);
        assert_eq!(files(&doc), ["f1"]);
    }
}
