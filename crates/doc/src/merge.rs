//! Three-way merge for a note that was edited on two devices.

use std::hash::Hash;
use std::ops::Range;

use serde_json::Value;
use similar::{Algorithm, DiffOp, capture_diff_slices};

use crate::inline::{Token, tokens, untokenize};
use crate::{bare, canonical, children};

pub struct Merged {
    pub doc: Value,
    /// Places where both sides changed the same words. The newer side was kept
    /// there, so the caller should save the older document in the history.
    pub conflicts: usize,
}

/// Merges two documents that both grew out of `base`. The result depends only
/// on the documents and on which of them is newer, so two devices that merge
/// the same pair arrive at the same text.
pub fn merge(base: &Value, older: &Value, newer: &Value) -> Merged {
    let (b, o, n) = (keys(children(base)), keys(children(older)), keys(children(newer)));
    let mut content = Vec::new();
    let mut conflicts = 0;
    for chunk in diff3(&b, &o, &n) {
        match chunk {
            Chunk::Older(range) => content.extend_from_slice(&children(older)[range]),
            Chunk::Newer(range) => content.extend_from_slice(&children(newer)[range]),
            Chunk::Conflict { base: br, older: or, newer: nr } => {
                let (bs, os, ns) = (&children(base)[br], &children(older)[or], &children(newer)[nr]);
                if bs.is_empty() {
                    content.extend(both(os, ns));
                } else if bs.len() == os.len() && bs.len() == ns.len() {
                    for ((b, o), n) in bs.iter().zip(os).zip(ns) {
                        let (block, clash) = merge_block(b, o, n);
                        content.push(block);
                        conflicts += clash as usize;
                    }
                } else {
                    content.extend_from_slice(ns);
                    conflicts += 1;
                }
            }
        }
    }
    let mut doc = newer.clone();
    doc["content"] = content.into();
    Merged { doc, conflicts }
}

/// What each block says, to compare it with others.
fn keys(blocks: &[Value]) -> Vec<String> {
    blocks.iter().map(|block| canonical(&bare(block))).collect()
}

/// What both sides added in the same place. Where that is the same, one of them
/// may have it from the other, so it comes once.
fn both(older: &[Value], newer: &[Value]) -> Vec<Value> {
    let mut out = Vec::new();
    for op in capture_diff_slices(Algorithm::Myers, &keys(older), &keys(newer)) {
        out.extend_from_slice(&older[op.old_range()]);
        if !matches!(op, DiffOp::Equal { .. }) {
            out.extend_from_slice(&newer[op.new_range()]);
        }
    }
    out
}

/// Merges one block. The flag is set when words clash.
fn merge_block(base: &Value, older: &Value, newer: &Value) -> (Value, bool) {
    let (b, o, n) = (bare(base), bare(older), bare(newer));
    if o == n || o == b {
        return (newer.clone(), false);
    }
    if n == b {
        return (older.clone(), false);
    }
    let shell = |block: &Value| {
        let mut shell = block.clone();
        if let Value::Object(map) = &mut shell {
            map.remove("content");
        }
        shell
    };
    let same_shell = shell(&b) == shell(&o) && shell(&b) == shell(&n);
    if !same_shell || !crate::is_textblock(base) {
        return (newer.clone(), true);
    }
    let (b, o, n) = (tokens(&b), tokens(&o), tokens(&n));
    let mut out: Vec<Token> = Vec::new();
    for chunk in diff3(&b, &o, &n) {
        match chunk {
            Chunk::Older(range) => out.extend_from_slice(&o[range]),
            Chunk::Newer(range) => out.extend_from_slice(&n[range]),
            Chunk::Conflict { .. } => return (newer.clone(), true),
        }
    }
    let mut block = newer.clone();
    block["content"] = untokenize(&out).into();
    (block, false)
}

enum Chunk {
    Older(Range<usize>),
    Newer(Range<usize>),
    Conflict { base: Range<usize>, older: Range<usize>, newer: Range<usize> },
}

/// Parts of `base` that survive unchanged in `side`: (start in base, start in side, length).
fn matches<T: Eq + Hash + Ord>(base: &[T], side: &[T]) -> Vec<(usize, usize, usize)> {
    capture_diff_slices(Algorithm::Myers, base, side)
        .into_iter()
        .filter_map(|op| match op {
            DiffOp::Equal { old_index, new_index, len } => Some((old_index, new_index, len)),
            _ => None,
        })
        .collect()
}

fn diff3<T: Eq + Hash + Ord>(base: &[T], older: &[T], newer: &[T]) -> Vec<Chunk> {
    let (mo, mn) = (matches(base, older), matches(base, newer));
    let (mut b, mut o, mut n) = (0, 0, 0);
    let (mut io, mut inn) = (0, 0);
    let mut out = Vec::new();
    loop {
        // The next stretch of base that both sides kept.
        let stable = loop {
            let (Some(&(bo, so, lo)), Some(&(bn, sn, ln))) = (mo.get(io), mn.get(inn)) else {
                break None;
            };
            let start = bo.max(bn);
            let end = (bo + lo).min(bn + ln);
            if start < end {
                break Some((start, so + (start - bo), sn + (start - bn), end - start));
            }
            if bo + lo <= bn + ln { io += 1 } else { inn += 1 }
        };
        let (bs, os, ns, len) = stable.unwrap_or((base.len(), older.len(), newer.len(), 0));
        if bs > b || os > o || ns > n {
            let (br, or, nr) = (b..bs, o..os, n..ns);
            let same = |x: &[T], y: &[T]| x == y;
            out.push(if same(&base[br.clone()], &older[or.clone()]) {
                Chunk::Newer(nr)
            } else if same(&base[br.clone()], &newer[nr.clone()]) || same(&older[or.clone()], &newer[nr.clone()]) {
                Chunk::Older(or)
            } else {
                Chunk::Conflict { base: br, older: or, newer: nr }
            });
        }
        if len == 0 {
            return out;
        }
        out.push(Chunk::Newer(ns..ns + len));
        (b, o, n) = (bs + len, os + len, ns + len);
        // Step past matches that are used up.
        while mo.get(io).is_some_and(|m| m.0 + m.2 <= b) {
            io += 1;
        }
        while mn.get(inn).is_some_and(|m| m.0 + m.2 <= b) {
            inn += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::plain;
    use serde_json::json;

    fn doc(paragraphs: &[&str]) -> Value {
        json!({"type":"doc","content": paragraphs.iter().map(|p| {
            json!({"type":"paragraph","content":[{"type":"text","text":p}]})
        }).collect::<Vec<_>>()})
    }

    fn check(base: &[&str], older: &[&str], newer: &[&str], want: &[&str], conflicts: usize) {
        let merged = merge(&doc(base), &doc(older), &doc(newer));
        assert_eq!(plain(&merged.doc), want.join("\n"));
        assert_eq!(merged.conflicts, conflicts);
    }

    #[test]
    fn keeps_edits_to_different_paragraphs() {
        check(&["a", "b", "c"], &["a!", "b", "c"], &["a", "b", "c?"], &["a!", "b", "c?"], 0);
        check(&["a", "b", "c"], &["b", "c"], &["a", "b", "c", "d"], &["b", "c", "d"], 0);
        check(&["a", "b"], &["a", "x", "b"], &["a", "b", "y"], &["a", "x", "b", "y"], 0);
    }

    #[test]
    fn keeps_both_additions_in_the_same_place() {
        check(&["a"], &["a", "from laptop"], &["a", "from desktop"], &["a", "from laptop", "from desktop"], 0);
        check(&["a"], &["a", "same"], &["a", "same"], &["a", "same"], 0);
        check(&["a"], &["a", "one", "both"], &["a", "both", "two"], &["a", "one", "both", "two"], 0);
        check(&[], &["x"], &["y"], &["x", "y"], 0);
    }

    #[test]
    fn merges_words_inside_a_paragraph() {
        check(
            &["The rain fell on the old harbour all night."],
            &["The cold rain fell on the old harbour all night."],
            &["The rain fell on the old harbour until dawn."],
            &["The cold rain fell on the old harbour until dawn."],
            0,
        );
    }

    #[test]
    fn reports_a_clash_and_keeps_the_newer_words() {
        check(&["He ran."], &["He walked."], &["He crawled."], &["He crawled."], 1);
        check(&["a", "b"], &["a1", "a2", "b1"], &["z"], &["z"], 1);
    }

    /// A paragraph as importers write it, or as the editors do.
    fn linked(text: &str, by_editor: bool) -> Value {
        let mut link = json!({"href":"https://example.org/"});
        let mut block = json!({"type":"paragraph"});
        if by_editor {
            block["attrs"] = json!({"textAlign":null});
            for name in ["target", "rel", "class", "title"] {
                link[name] = Value::Null;
            }
        }
        block["content"] = json!([
            {"type":"text","text":"See "}, {"type":"text","text":text,"marks":[{"type":"link","attrs":link}]}]);
        block
    }

    #[test]
    fn spelling_out_what_is_usual_is_no_change() {
        let page = |lines: [&str; 4], by_editor: bool| {
            let blocks = lines.iter().map(|line| linked(line, by_editor)).collect::<Vec<_>>();
            json!({"type":"doc","content":blocks})
        };
        // Both devices edited a note as it came from a file. Their editors wrote every
        // attribute of it, also where nobody touched anything.
        let base = page(["one", "two", "rain at night", "four"], false);
        let older = page(["one!", "two", "cold rain at night", "four"], true);
        let newer = page(["one", "two", "rain at dawn", "four?"], true);
        let merged = merge(&base, &older, &newer);
        assert_eq!(merged.conflicts, 0);
        assert_eq!(plain(&merged.doc), "See one!\nSee two\nSee cold rain at dawn\nSee four?");
        // The other device may not have an editor open at all.
        let merged = merge(&base, &base, &newer);
        assert_eq!((merged.conflicts, &merged.doc), (0, &newer));
    }

    #[test]
    fn a_deletion_against_an_edit_is_a_clash() {
        check(&["a", "He ran.", "c"], &["a", "c"], &["a", "He ran home.", "c"], &["a", "He ran home.", "c"], 1);
    }
}
