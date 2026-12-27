//! Finding words in a text, whatever marks they carry.

pub use huangnotes_doc::find::Query;
use huangnotes_doc::find::matches;

use crate::edit::Edit;
use crate::model::{Kind, Node};

/// All places, in reading order.
pub fn find(doc: &Node, query: &Query) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    if query.text.is_empty() {
        return out;
    }
    let (mut letters, mut places) = (Vec::new(), Vec::new());
    doc.descendants(&mut |node, pos, _| {
        if !node.kind().is_textblock() {
            return true;
        }
        letters.clear();
        places.clear();
        let mut at = pos + 1;
        for child in node.content().iter() {
            match child.text() {
                Some(text) => {
                    letters.extend(text.chars());
                    places.extend(text.char_indices().map(|(i, _)| at + i));
                }
                None => {
                    letters.push(if child.kind() == Kind::HardBreak { '\n' } else { '\u{fffc}' });
                    places.push(at);
                }
            }
            at += child.size();
        }
        places.push(at);
        out.extend(matches(&letters, query).into_iter().map(|(from, to)| (places[from], places[to])));
        false
    });
    out
}

/// Writes something else in all these places. The new words are marked like the old ones.
pub fn replace_all(e: &mut Edit, places: &[(usize, usize)], with: &str) -> bool {
    for (from, to) in places.iter().rev() {
        e.write_at(with, *from, *to);
    }
    !places.is_empty()
}
