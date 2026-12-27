//! What changed between two versions, for the history view.

use serde::Serialize;
use serde_json::Value;
use similar::{Algorithm, DiffOp, capture_diff_slices};

use crate::inline::{Token, tokens};
use crate::text::block_text;
use crate::{bare, canonical, children, is_textblock, kind};

#[derive(Debug, Serialize)]
#[serde(tag = "change", rename_all = "lowercase")]
pub enum DiffBlock {
    Same { block: Value },
    Added { block: Value },
    Removed { block: Value },
    Edited { kind: String, spans: Vec<Span> },
}

#[derive(Debug, Serialize)]
pub struct Span {
    pub op: Op,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    Same,
    Add,
    Del,
}

pub fn diff(old: &Value, new: &Value) -> Vec<DiffBlock> {
    let (old, new) = (children(old), children(new));
    let keys = |blocks: &[Value]| blocks.iter().map(|block| canonical(&bare(block))).collect::<Vec<_>>();
    let (a, b) = (keys(old), keys(new));
    let mut out = Vec::new();
    for op in capture_diff_slices(Algorithm::Myers, &a, &b) {
        match op {
            DiffOp::Equal { new_index, len, .. } => {
                out.extend(new[new_index..new_index + len].iter().map(|b| DiffBlock::Same { block: b.clone() }))
            }
            DiffOp::Delete { old_index, old_len, .. } => removed(&old[old_index..][..old_len], &mut out),
            DiffOp::Insert { new_index, new_len, .. } => added(&new[new_index..][..new_len], &mut out),
            DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                replaced(&old[old_index..][..old_len], &new[new_index..][..new_len], &mut out);
            }
        }
    }
    out
}

fn removed(blocks: &[Value], out: &mut Vec<DiffBlock>) {
    out.extend(blocks.iter().map(|b| DiffBlock::Removed { block: b.clone() }));
}

fn added(blocks: &[Value], out: &mut Vec<DiffBlock>) {
    out.extend(blocks.iter().map(|b| DiffBlock::Added { block: b.clone() }));
}

/// Pairs each new block with the first old one that reads alike, so an edited
/// paragraph shows its changed words and a rewritten one shows both texts.
fn replaced(old: &[Value], new: &[Value], out: &mut Vec<DiffBlock>) {
    let mut from = 0;
    for block in new {
        let twin = (from..old.len()).take(12).find(|&i| alike(&old[i], block));
        let Some(i) = twin else {
            out.push(DiffBlock::Added { block: block.clone() });
            continue;
        };
        removed(&old[from..i], out);
        out.push(DiffBlock::Edited { kind: kind(block).to_owned(), spans: spans(&old[i], block) });
        from = i + 1;
    }
    removed(&old[from..], out);
}

fn alike(a: &Value, b: &Value) -> bool {
    if kind(a) != kind(b) || !is_textblock(a) {
        return false;
    }
    let (a, b) = (block_text(a), block_text(b));
    // Spaces are alike in any two texts and say nothing.
    let words = |text| crate::inline::split(text).into_iter().filter(|w| !w.trim().is_empty()).collect::<Vec<_>>();
    similar::TextDiff::from_slices(&words(&a), &words(&b)).ratio() > 0.45
}

fn spans(old: &Value, new: &Value) -> Vec<Span> {
    let text =
        |tokens: Vec<Token>| tokens.into_iter().map(|t| if t.text.is_empty() { "\n".into() } else { t.text }).collect();
    let (a, b): (Vec<String>, Vec<String>) = (text(tokens(old)), text(tokens(new)));
    // What stayed, and what was taken out and put in between.
    let mut hunks: Vec<(bool, String, String)> = Vec::new();
    for op in capture_diff_slices(Algorithm::Myers, &a, &b) {
        let same = matches!(op, DiffOp::Equal { .. });
        let (old, new) = (a[op.old_range()].concat(), b[op.new_range()].concat());
        // A single word left standing between two changes reads as part of them.
        let island = same && new.split_whitespace().count() < 2 && hunks.last().is_some_and(|h| !h.0);
        match hunks.last_mut() {
            Some((false, from, to)) if !same || island => {
                from.push_str(&old);
                to.push_str(&new);
            }
            _ => hunks.push((same, old, new)),
        }
    }
    let mut out = Vec::new();
    for (same, old, new) in hunks {
        if same {
            out.push(Span { op: Op::Same, text: new });
            continue;
        }
        // An island at the very end, or folded in for nothing, is still the same.
        let kept = common_end(&old, &new);
        let (cut, tail) = (old.len() - kept, new[new.len() - kept..].to_owned());
        for (op, text) in [(Op::Del, &old[..cut]), (Op::Add, &new[..new.len() - kept]), (Op::Same, tail.as_str())] {
            if !text.is_empty() {
                out.push(Span { op, text: text.to_owned() });
            }
        }
    }
    out
}

/// How many bytes two texts share at their end, in whole characters.
fn common_end(a: &str, b: &str) -> usize {
    a.chars().rev().zip(b.chars().rev()).take_while(|(x, y)| x == y).map(|(c, _)| c.len_utf8()).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn p(text: &str) -> Value {
        json!({"type":"paragraph","content":[{"type":"text","text":text}]})
    }

    #[test]
    fn shows_edited_words_and_whole_blocks() {
        let old = json!({"type":"doc","content":[p("One."), p("The rain fell on the harbour."), p("Gone.")]});
        let new = json!({"type":"doc","content":[p("One."), p("The snow fell on the harbour."), p("A wholly different line, longer than before.")]});
        let got = serde_json::to_value(diff(&old, &new)).unwrap();
        assert_eq!(got[0]["change"], "same");
        assert_eq!(
            got[1]["spans"],
            json!([{"op":"same","text":"The "},{"op":"del","text":"rain"},{"op":"add","text":"snow"},{"op":"same","text":" fell on the harbour."}])
        );
        assert_eq!(got[2]["change"], "added");
        assert_eq!(got[3]["change"], "removed");
    }

    #[test]
    fn what_the_editor_spells_out_is_no_change() {
        let mut new = p("One.");
        new["attrs"] = json!({"textAlign":null});
        let doc = |block: Value| json!({"type":"doc","content":[block]});
        assert!(matches!(diff(&doc(p("One.")), &doc(new)).as_slice(), [DiffBlock::Same { .. }]));
    }

    fn marked(old: &str, new: &str) -> String {
        spans(&p(old), &p(new))
            .iter()
            .map(|s| match s.op {
                Op::Same => s.text.clone(),
                Op::Add => format!("+{}+", s.text),
                Op::Del => format!("-{}-", s.text),
            })
            .collect()
    }

    #[test]
    fn changes_close_together_are_shown_as_one() {
        assert_eq!(
            marked("He ran up the old stairs.", "He crept up a dark stairs."),
            "He -ran up the old-+crept up a dark+ stairs."
        );
        assert_eq!(marked("One two three four.", "One two three four five."), "One two three four+ five+.");
        assert_eq!(marked("Tuấn đi.", "Tùng đi."), "-Tuấn-+Tùng+ đi.");
    }

    #[test]
    fn a_rewritten_paragraph_shows_both_texts() {
        let old = p(
            "Rain had taken the ink off the first page. The road went up through the pines and stopped being a road.",
        );
        let new = p("Snow took the road in the night, and with it the last of her good sense.");
        assert!(!alike(&old, &new));
    }
}
