//! Find and replace over the text of a document, whatever marks it carries.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{children, is_textblock, kind};

#[derive(Clone, Debug, Deserialize)]
pub struct Query {
    pub text: String,
    #[serde(default)]
    pub case: bool,
    /// Only whole words.
    #[serde(default)]
    pub word: bool,
}

/// One match. Hits of a document are numbered in reading order from zero.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Hit {
    pub before: String,
    pub text: String,
    pub after: String,
}

const CONTEXT: usize = 48;

pub fn find(doc: &Value, query: &Query) -> Vec<Hit> {
    let mut hits = Vec::new();
    each_textblock(doc, &mut |block| {
        let text = block_chars(block);
        for (start, end) in matches(&text, query) {
            hits.push(Hit {
                before: before(&text[..start]),
                text: text[start..end].iter().collect(),
                after: after(&text[end..]),
            });
        }
    });
    hits
}

/// The end of a text, from the start of a word.
fn before(text: &[char]) -> String {
    let from = text.len().saturating_sub(CONTEXT);
    if from == 0 {
        return text.iter().collect();
    }
    let word = text[from..].iter().position(|c| c.is_whitespace()).map_or(0, |i| i + 1);
    std::iter::once('…').chain(text[from + word..].iter().copied()).collect()
}

/// The start of a text, up to the end of a word.
fn after(text: &[char]) -> String {
    if text.len() <= CONTEXT {
        return text.iter().collect();
    }
    let word = text[..CONTEXT].iter().rposition(|c| c.is_whitespace()).unwrap_or(CONTEXT);
    text[..word].iter().copied().chain(std::iter::once('…')).collect()
}

/// Replaces every hit whose number is not in `skip`. The new text takes the
/// marks of the first character it replaces. Returns the number replaced.
pub fn replace(doc: &mut Value, query: &Query, with: &str, skip: &HashSet<usize>) -> usize {
    let (mut number, mut done) = (0, 0);
    replace_in(doc, query, with, skip, &mut number, &mut done);
    done
}

fn each_textblock<'a>(node: &'a Value, visit: &mut dyn FnMut(&'a Value)) {
    if is_textblock(node) {
        visit(node);
    } else {
        for child in children(node) {
            each_textblock(child, visit);
        }
    }
}

/// The block's characters. An inline node takes one place, as in the editor.
fn block_chars(block: &Value) -> Vec<char> {
    let mut out = Vec::new();
    for child in children(block) {
        match kind(child) {
            "text" => out.extend(child["text"].as_str().unwrap_or("").chars()),
            "hardBreak" => out.push('\n'),
            _ => out.push('\u{FFFC}'),
        }
    }
    out
}

fn fold(c: char) -> char {
    // One character in, one out, so positions hold. That leaves out the few
    // capitals whose lower case is two characters long.
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

/// Where a query is found in one stretch of text.
pub fn matches(text: &[char], query: &Query) -> Vec<(usize, usize)> {
    let needle: Vec<char> = query.text.chars().map(|c| if query.case { c } else { fold(c) }).collect();
    if needle.is_empty() || text.len() < needle.len() {
        return Vec::new();
    }
    let same = |a: char, b: char| (if query.case { a } else { fold(a) }) == b;
    let word = |i: usize| text.get(i).is_some_and(|c| c.is_alphanumeric() && !crate::text::is_cjk(*c));
    let mut out = Vec::new();
    let mut at = 0;
    while at + needle.len() <= text.len() {
        let end = at + needle.len();
        let hit = text[at..end].iter().zip(&needle).all(|(&a, &b)| same(a, b))
            && (!query.word || !(at > 0 && word(at - 1) && word(at)) && !(word(end) && word(end - 1)));
        if hit {
            out.push((at, end));
            at = end;
        } else {
            at += 1;
        }
    }
    out
}

fn replace_in(
    node: &mut Value,
    query: &Query,
    with: &str,
    skip: &HashSet<usize>,
    number: &mut usize,
    done: &mut usize,
) {
    if !is_textblock(node) {
        if let Some(content) = node.get_mut("content").and_then(Value::as_array_mut) {
            for child in content {
                replace_in(child, query, with, skip, number, done);
            }
        }
        return;
    }
    let found = matches(&block_chars(node), query);
    let mut chosen = Vec::new();
    for range in found {
        if !skip.contains(number) {
            chosen.push(range);
        }
        *number += 1;
    }
    if chosen.is_empty() {
        return;
    }
    *done += chosen.len();
    let Some(content) = node.get_mut("content").and_then(Value::as_array_mut) else { return };
    let mut out: Vec<Value> = Vec::with_capacity(content.len());
    let mut at = 0;
    let mut next = chosen.into_iter().peekable();
    for mut child in content.drain(..) {
        if kind(&child) != "text" {
            // Dropped only if a match runs across it.
            let covered = next.peek().is_some_and(|&(s, e)| s <= at && at < e);
            at += 1;
            if !covered {
                out.push(child);
            }
            while next.peek().is_some_and(|&(_, e)| e <= at) {
                next.next();
            }
            continue;
        }
        let mut text = String::new();
        for c in child["text"].as_str().unwrap_or("").chars() {
            match next.peek() {
                Some(&(s, e)) if at >= s => {
                    if at == s {
                        text.push_str(with);
                    }
                    if at + 1 == e {
                        next.next();
                    }
                }
                _ => text.push(c),
            }
            at += 1;
        }
        if !text.is_empty() {
            child["text"] = text.into();
            out.push(child);
        }
    }
    *content = out;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::plain;
    use serde_json::json;

    fn query(text: &str, case: bool, word: bool) -> Query {
        Query { text: text.into(), case, word }
    }

    fn sample() -> Value {
        json!({"type":"doc","content":[
            {"type":"paragraph","content":[
                {"type":"text","text":"Ann met Jo"},
                {"type":"text","text":"anne","marks":[{"type":"bold"}]},
                {"type":"text","text":" and ann again."}]},
            {"type":"figure","attrs":{"file":"x"},"content":[{"type":"text","text":"ANN, aged nine"}]}]})
    }

    #[test]
    fn finds_across_marks() {
        let doc = sample();
        assert_eq!(find(&doc, &query("joanne", false, false)).len(), 1);
        assert_eq!(find(&doc, &query("ann", false, false)).len(), 4);
        assert_eq!(find(&doc, &query("ann", false, true)).len(), 3);
        assert_eq!(find(&doc, &query("ann", true, true)).len(), 1);
        assert_eq!(find(&doc, &query("", false, false)).len(), 0);
        let hit = &find(&doc, &query("Joanne", true, true))[0];
        assert_eq!((hit.before.as_str(), hit.after.as_str()), ("Ann met ", " and ann again."));
    }

    #[test]
    fn replaces_and_keeps_marks() {
        let mut doc = sample();
        assert_eq!(replace(&mut doc, &query("joanne", false, true), "Beatrice", &HashSet::new()), 1);
        assert_eq!(plain(&doc), "Ann met Beatrice and ann again.\nANN, aged nine");
        assert_eq!(doc["content"][0]["content"][0]["text"], "Ann met Beatrice");

        let mut doc = sample();
        assert_eq!(replace(&mut doc, &query("ann", false, true), "Mai", &HashSet::from([1])), 2);
        assert_eq!(plain(&doc), "Mai met Joanne and ann again.\nMai, aged nine");
    }

    #[test]
    fn context_is_cut_between_words() {
        let line = format!("{}Mai{}", "one two three ".repeat(9), " four five six".repeat(9));
        let doc = json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":line}]}]});
        let hit = &find(&doc, &query("Mai", true, true))[0];
        assert!(hit.before.starts_with("…t") || hit.before.starts_with("…o"), "{}", hit.before);
        assert!(hit.after.ends_with(['e', 'r', 'x']) || hit.after.ends_with("…"), "{}", hit.after);
        assert!(!hit.after.trim_end_matches('…').ends_with(' '));
    }

    #[test]
    fn whole_words_work_in_scripts_without_spaces() {
        let doc =
            json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"小龙女看着龙"}]}]});
        assert_eq!(find(&doc, &query("龙", false, true)).len(), 2);
    }
}
