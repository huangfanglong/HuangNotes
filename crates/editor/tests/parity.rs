//! Replays what the former editor (TipTap) did with random texts, keys and commands, and
//! compares every document and selection that came out of it.

use huangnotes_editor::commands::*;
use huangnotes_editor::edit::Edit;
use huangnotes_editor::keys::{Press, press, takes_tab};
use huangnotes_editor::model::{Kind, MarkKind, Node, Slice};
use huangnotes_editor::select::Selection;
use huangnotes_editor::state::State;
use huangnotes_editor::table::{self, Header};
use huangnotes_editor::typing::{self, Print};
use serde_json::{Value, json};

fn show(selection: &Selection) -> Value {
    match selection {
        Selection::Text { anchor, head } => json!({ "text": [anchor, head] }),
        Selection::Node(pos) => json!({ "node": pos }),
        Selection::Gap(pos) => json!({ "gap": pos }),
        Selection::Cells { anchor, head } => json!({ "cells": [anchor, head] }),
        Selection::All => json!({ "all": true }),
    }
}

/// The recordings count in units of UTF-16.
fn in_bytes(doc: &Node, pos: &Value) -> usize {
    fn inside(node: &Node, mut left: usize) -> usize {
        let mut at = 0;
        for child in node.content().iter() {
            let size = match child.text() {
                Some(text) => text.encode_utf16().count(),
                None => count(child),
            };
            if left < size {
                return at
                    + match child.text() {
                        Some(text) => text
                            .char_indices()
                            .scan(0, |n, (i, c)| {
                                let own = *n;
                                *n += c.len_utf16();
                                Some((own, i))
                            })
                            .find(|(n, _)| *n >= left)
                            .map_or(text.len(), |(_, i)| i),
                        None if left == 0 => 0,
                        None => 1 + inside(child, left - 1),
                    };
            }
            left -= size;
            at += child.size();
        }
        at + left
    }
    fn count(node: &Node) -> usize {
        match node.text() {
            Some(text) => text.encode_utf16().count(),
            None if node.kind().is_leaf() => 1,
            None => 2 + node.content().iter().map(count).sum::<usize>(),
        }
    }
    inside(doc, pos.as_u64().unwrap() as usize)
}

fn read(doc: &Node, selection: &Value) -> Selection {
    let pair = |name: &str| selection[name].as_array().map(|ends| (in_bytes(doc, &ends[0]), in_bytes(doc, &ends[1])));
    if let Some((anchor, head)) = pair("text") {
        Selection::Text { anchor, head }
    } else if let Some((anchor, head)) = pair("cells") {
        Selection::Cells { anchor, head }
    } else if selection["node"].is_u64() {
        Selection::Node(in_bytes(doc, &selection["node"]))
    } else if selection["gap"].is_u64() {
        Selection::Gap(in_bytes(doc, &selection["gap"]))
    } else {
        Selection::All
    }
}

fn mark(name: &str) -> Option<MarkKind> {
    let name = name.strip_prefix("toggle")?;
    MarkKind::read(&(name[..1].to_lowercase() + &name[1..]))
}

fn run(state: &mut State, name: &str, given: &Value) {
    match name {
        "undo" | "redo" => {
            state.undo(name == "redo");
            return;
        }
        _ => {}
    }
    state.run(|e: &mut Edit| {
        if let Some(kind) = mark(name) {
            return toggle_mark(e, kind, given);
        }
        match name {
            "toggleHeading" => toggle_kind(e, Kind::Heading, given),
            "setParagraph" => set_kind(e, Kind::Paragraph, &Value::Null),
            "toggleCodeBlock" => toggle_kind(e, Kind::CodeBlock, &Value::Null),
            "toggleBlockquote" => toggle_wrap(e, Kind::Blockquote),
            "toggleBulletList" => toggle_list(e, Kind::BulletList),
            "toggleOrderedList" => toggle_list(e, Kind::OrderedList),
            "toggleTaskList" => toggle_list(e, Kind::TaskList),
            "setTextAlign" => set_align(e, given.as_str().unwrap()),
            "unsetTextAlign" => unset_align(e),
            "setHorizontalRule" => insert_rule(e),
            "unsetAllMarks" => unset_all_marks(e),
            "clearNodes" => clear_nodes(e),
            "setLink" => set_link(e, given["href"].as_str().unwrap()),
            "unsetLink" => unset_link(e),
            "insertTable" => table::insert_table(e, 2, 2, true),
            "insertFigures" => {
                let attrs = json!({ "file": given[0]["hash"], "media": "image", "width": given[0]["width"], "height": given[0]["height"], "alt": "" });
                insert_figures(e, vec![Node::with(Kind::Figure, &attrs, Vec::new().into())], None)
            }
            "deleteSelection" => delete_selection(e),
            "selectAll" => select_all(e),
            "addColumnBefore" => table::add_column(e, false),
            "addColumnAfter" => table::add_column(e, true),
            "deleteColumn" => table::delete_column(e),
            "addRowBefore" => table::add_row(e, false),
            "addRowAfter" => table::add_row(e, true),
            "deleteRow" => table::delete_row(e),
            "toggleHeaderRow" => table::toggle_header(e, Header::Row),
            "toggleHeaderColumn" => table::toggle_header(e, Header::Column),
            "toggleHeaderCell" => table::toggle_header(e, Header::Cell),
            "mergeCells" => table::merge_cells(e),
            "splitCell" => table::split_cell(e),
            "deleteTable" => table::delete_table(e),
            "goToNextCell" => table::next_cell(e, true),
            "goToPreviousCell" => table::next_cell(e, false),
            _ => panic!("what is {name}?"),
        }
    });
}

/// Plays one recording. Gives what was different, and what had led to it.
fn play(set: &Value) -> Result<(), String> {
    let doc = Node::read(&set["doc"]).expect("the document can be read");
    let mut state = State::new(doc);
    let mut last = set["doc"].clone();
    let mut now = 1_000_010;
    state.set_now(now);
    if show(state.selection()) != set["begin"] {
        return Err(format!("begins with {} instead of {}", show(state.selection()), set["begin"]));
    }
    for (i, step) in set["steps"].as_array().unwrap().iter().enumerate() {
        if step.get("failed").is_some() {
            break;
        }
        let before = state.clone();
        if let Some(selection) = step.get("select") {
            let mut edit = state.edit();
            edit.select(read(&state.doc().clone(), selection));
            state.apply(edit);
        } else if let Some(wait) = step.get("wait") {
            now += wait.as_u64().unwrap();
        } else if let Some(text) = step.get("type") {
            for c in text.as_str().unwrap().chars() {
                typing::write(&mut state, &c.to_string(), Print::default());
            }
        } else if let Some(content) = step.get("outside") {
            state.show(Node::read(content).unwrap());
        } else if let Some(paste) = step.get("paste") {
            state.run(|e| e.paste(&Slice::read(paste).unwrap()));
        } else if let Some(key) = step.get("key") {
            let key = match key.as_str().unwrap() {
                "Enter" => Press::Enter,
                "Shift+Enter" | "Mod+Enter" => Press::Break,
                "Backspace" => Press::Backspace,
                "Delete" => Press::Delete,
                "Tab" => Press::Tab,
                "Shift+Tab" => Press::BackTab,
                other => panic!("what is {other}?"),
            };
            if !matches!(key, Press::Tab | Press::BackTab) || takes_tab(&state) {
                press(&mut state, key);
            }
        } else {
            run(&mut state, step["run"][0].as_str().unwrap(), &step["run"][1]);
        }
        now += 1;
        state.set_now(now);
        let what = ["select", "wait", "outside", "paste", "type", "key", "run"]
            .iter()
            .find_map(|k| step.get(k).map(|v| format!("{k} {v}")))
            .unwrap();
        let tell = |problem: String| {
            format!(
                "step {i}, {what}:\n  {problem}\n  selection before: {}\n  before: {:?}\n",
                show(before.selection()),
                before.doc()
            )
        };
        if !state.doc().is_valid() {
            return Err(tell(format!("the document isn't valid any more: {:?}", state.doc())));
        }
        // Nothing is noted where the text stays as it is.
        let after = step.get("after").unwrap_or(&last);
        if state.doc().write() != *after {
            let expected = Node::read(after).unwrap();
            let same = format!("{expected:?}") == format!("{:?}", state.doc());
            let more = if same { format!("\n  {after}\n  {}", state.doc().write()) } else { String::new() };
            return Err(tell(format!("gives   {:?}\n  instead {expected:?}{more}", state.doc())));
        }
        let expected = read(state.doc(), &step["selection"]);
        if *state.selection() != expected {
            return Err(tell(format!(
                "selects {} instead of {} in {:?}",
                show(state.selection()),
                show(&expected),
                state.doc()
            )));
        }
        last = after.clone();
    }
    Ok(())
}

#[test]
fn does_the_same_as_the_former_editor() {
    let path = std::env::var("PARITY")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/tests/former-editor.json").into());
    let sets: Vec<Value> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let play = |set: &Value| {
        std::panic::catch_unwind(|| play(set)).unwrap_or_else(|e| {
            let text = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()));
            Err(format!("panics: {}", text.unwrap_or_default()))
        })
    };
    let wrong: Vec<String> =
        sets.iter().enumerate().filter_map(|(i, set)| play(set).err().map(|e| format!("{i}: {e}"))).collect();
    let show = std::env::var("SHOW").ok().and_then(|n| n.parse().ok()).unwrap_or(8);
    assert!(
        wrong.is_empty(),
        "{} of {} are different:\n{}",
        wrong.len(),
        sets.len(),
        wrong.iter().take(show).cloned().collect::<Vec<_>>().join("\n")
    );
}
