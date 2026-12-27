//! The small window in which a comment or a footnote is written.

use huangnotes_base::fonts::{NORMAL, T2, T3, ui};
use huangnotes_base::theme::Theme;
use huangnotes_base::ui::{On, floating, icon_button};
use huangnotes_base::{Id, Window, time};
use rune::text::Affinity;
use rune::{Align, Key, KeyEvent, Side, TextEdit, Tx, col, row, text, text_input};
use serde_json::json;

use super::act::on;
use super::bars::{Bar, is_in_text};
use super::flow::Flow;
use super::text::Text;
use crate::commands::set_mark;
use crate::edit::Edit;
use crate::model::{Fragment, Kind, Mark, MarkKind, Node};
use crate::select::Selection;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum About {
    /// The same words can have more than one, so it says which.
    Comment(String),
    Footnote,
}

impl About {
    fn name(&self) -> &'static str {
        if matches!(self, Self::Comment(_)) { "Comment" } else { "Footnote" }
    }
}

pub(super) struct Margin {
    pub about: About,
    pub pos: usize,
    field: TextEdit,
    /// Marks the changes made here, which are taken back in one step.
    turn: u32,
}

impl Margin {
    fn key(part: &Text) -> String {
        format!("{}-margin-field", part.key())
    }

    /// What the text holds, or nothing once it is gone from there.
    fn read(&self, doc: &Node) -> Option<String> {
        match &self.about {
            About::Footnote => {
                let node = doc.node_at(self.pos).filter(|node| node.kind() == Kind::Footnote)?;
                Some(node.attrs().text("text").to_owned())
            }
            About::Comment(id) => commented(doc, id).first().map(|(_, _, mark)| mark.attrs.text("text").to_owned()),
        }
    }
}

/// Everything that has this comment.
fn commented(doc: &Node, id: &str) -> Vec<(usize, usize, Mark)> {
    let mut all = Vec::new();
    doc.descendants(&mut |node, pos, _| {
        if let Some(mark) =
            node.marks().iter().find(|mark| mark.kind == MarkKind::Comment && mark.attrs.text("id") == id)
        {
            all.push((pos, pos + node.size(), mark.clone()));
        }
        true
    });
    all
}

/// Opens the window for something that is in the text.
pub(super) fn open(part: &mut Text, about: About, pos: usize, tx: &mut Tx) {
    part.composed += 1;
    let mut margin = Margin { about, pos, field: TextEdit::new(""), turn: part.composed };
    let Some(words) = margin.read(part.state.doc()) else { return };
    // Words with a comment may have been pressed to change the words, so the caret stays there.
    let stays = matches!(margin.about, About::Comment(_)) && !words.is_empty();
    margin.field = TextEdit::new(&words);
    margin.field.set_selection(words.len(), words.len());
    part.margin = Some(margin);
    if !stays {
        tx.focus_when_shown(Margin::key(part), false);
    }
}

pub(super) fn add_comment(id: Id<Text>, w: &mut Window, tx: &mut Tx) {
    on(id, w, |part, _| {
        if !is_in_text(part) || part.is_readonly() {
            return;
        }
        let (from, to) = (part.state.selection().from(part.state.doc()), part.state.selection().to(part.state.doc()));
        // What is selected may begin at the very end of the paragraph before.
        let mut pos = to;
        part.state.doc().between(from, to, &mut |node, at, _| {
            if node.is_text() {
                pos = pos.min(at.max(from));
            }
            true
        });
        let name = format!("{:08x}", time::now() as u32 ^ (pos as u32).rotate_left(16) ^ part.composed);
        let attrs = json!({ "id": name, "text": "", "at": time::now() });
        part.run(id, tx, |e| {
            set_mark(e.begin(), MarkKind::Comment, &attrs);
            // The caret goes behind the words. Still selected, they would give way to what
            // is written next.
            e.select(Selection::caret(to));
            true
        });
        open(part, About::Comment(name), pos, tx);
    });
}

pub(super) fn add_footnote(part: &mut Text, id: Id<Text>, tx: &mut Tx) {
    part.run(id, tx, |e| {
        e.begin().insert_here(vec![Node::with(Kind::Footnote, &json!({ "text": "" }), Fragment::default())]);
        true
    });
    let pos = part.state.selection().from(part.state.doc()).saturating_sub(1);
    open(part, About::Footnote, pos, tx);
}

fn save(id: Id<Text>, w: &mut Window, tx: &mut Tx) {
    on(id, w, |part, _| {
        let Some(margin) = &part.margin else { return };
        let (about, pos, turn) = (margin.about.clone(), margin.pos, margin.turn);
        let words = margin.field.text.trim().to_owned();
        part.run(id, tx, |e| {
            e.stay().composing = Some(turn);
            write(e, &about, pos, &words)
        });
    });
}

fn write(e: &mut Edit, about: &About, pos: usize, words: &str) -> bool {
    match about {
        About::Footnote => {
            let selection = e.selection();
            e.set_attrs(pos, &json!({ "text": words }));
            e.select(selection);
        }
        About::Comment(id) => {
            for (from, to, mark) in commented(&e.doc, id) {
                let mut attrs = mark.attrs.value();
                attrs["text"] = json!(words);
                e.remove_marks(from, to, &|own| *own == mark);
                e.add_mark(from, to, &Mark::with(MarkKind::Comment, &attrs));
            }
        }
    }
    e.changed()
}

/// Closes the window. Left empty, what it is about was a slip and goes as well.
pub(super) fn close(part: &mut Text, id: Id<Text>, remove: bool, tx: &mut Tx) {
    let Some(margin) = part.margin.take() else { return };
    if !remove && !margin.field.text.trim().is_empty() {
        return;
    }
    if margin.read(part.state.doc()).is_none() {
        return;
    }
    part.run(id, tx, |e| {
        e.stay().composing = Some(margin.turn);
        match &margin.about {
            About::Footnote => e.delete(margin.pos, margin.pos + 1),
            About::Comment(name) => {
                for (from, to, mark) in commented(&e.doc, name) {
                    e.remove_marks(from, to, &|own| *own == mark);
                }
            }
        }
        true
    });
}

impl Text {
    /// Takes the window along when the text around it changes, and closes it when what it is
    /// about is gone.
    pub(super) fn follow_margin(&mut self, moved: impl Fn(usize) -> usize) {
        let Some(margin) = &mut self.margin else { return };
        margin.pos = moved(margin.pos);
        if margin.read(self.state.doc()).is_none() {
            self.margin = None;
        }
    }
}

pub(super) fn bar(id: Id<Text>, part: &Text, flow: &Flow, t: &Theme) -> Option<Bar> {
    let margin = part.margin.as_ref().filter(|_| !part.is_readonly())?;
    let at = flow.caret(margin.pos.min(part.state.doc().content().size()), Affinity::Downstream)?;
    let name = margin.about.name();
    let hint = if name == "Comment" { "A note to yourself. It is never printed." } else { "Text of the footnote" };
    let field = text_input(&margin.field, ui(T3, NORMAL))
        .key(Margin::key(part))
        .label(name)
        .placeholder(hint.to_owned(), t.ink_3)
        .return_inserts_newline(true)
        .color(t.ink)
        .caret(t.accent, t.selection())
        .no_focus_ring()
        .w_full()
        .min_h(74.0)
        .max_h(260.0)
        .px(6.0)
        .py(4.0)
        .on_edit_opt(move |w: &mut Window| Some(&mut w.get_mut(id)?.margin.as_mut()?.field))
        .on_input_change(move |w: &mut Window, tx: &mut Tx| save(id, w, tx))
        .on_input_key(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| {
            let done = event.key == Key::Escape || (event.key == Key::Enter && (event.mods.cmd || event.mods.ctrl));
            if done {
                on(id, w, |part, _| {
                    close(part, id, false, tx);
                    tx.focus(part.key(), false);
                });
            }
            done
        })
        .on_focus_change(move |w: &mut Window, focused: bool, tx: &mut Tx| {
            on(id, w, |part, _| {
                // If the whole window lost the keyboard, somebody is only looking something up.
                let empty = part.margin.as_ref().is_some_and(|margin| margin.field.text.trim().is_empty());
                if !focused && empty && part.in_front.get() {
                    close(part, id, false, tx);
                }
            });
        });
    let label = if name == "Comment" { "Remove comment" } else { "Remove footnote" };
    let remove = icon_button(t, On::Page, "trash", label, 16.0, false)
        .key("margin-remove")
        .preserve_focus_on_press(true)
        .keyboard_focus_only();
    let remove = remove.on_press(move |w: &mut Window, tx: &mut Tx| {
        on(id, w, |part, _| {
            close(part, id, true, tx);
            tx.focus(part.key(), false);
        });
    });
    let foot = row().w_full().pl(6.0).items_center().justify_between();
    let foot = foot.child(text(name).font(ui(T2, NORMAL)).color(t.ink_3)).child(remove);
    let sheet = col().role("dialog").label(name).w(320.0).pt(8.0).px(8.0).pb(2.0).child(field).child(foot);
    Some(Bar { name: "margin", at, side: Side::Bottom, align: Align::Center, gap: 8.0, content: floating(t, sheet) })
}
