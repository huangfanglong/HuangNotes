//! Fields whose words belong to something else, such as a property of a note. They show
//! that until somebody types, and give back what was typed when the field is left.

use std::collections::HashMap;

use huangnotes_base::theme::Theme;
use huangnotes_base::{Id, Window};
use rune::{El, TextEdit, Tx};

use crate::views::parts;

#[derive(Default)]
struct Line {
    edit: TextEdit,
    /// What it belongs to says this.
    known: String,
}

#[derive(Default)]
pub struct Lines(HashMap<String, Line>);

impl Lines {
    /// Shows this unless somebody is typing something else.
    pub fn show(&mut self, name: &str, value: &str) {
        if !self.0.contains_key(name) {
            self.0.insert(name.to_owned(), Line { edit: TextEdit::new(value), known: value.to_owned() });
        }
        let Some(line) = self.0.get_mut(name).filter(|line| line.known != value) else { return };
        if line.edit.text == line.known || !line.edit.focused {
            line.edit.replace_text(value);
        }
        line.known = value.to_owned();
    }

    fn edit(&mut self, name: &str) -> Option<&mut TextEdit> {
        Some(&mut self.0.get_mut(name)?.edit)
    }

    /// What was typed, if that is something else than before.
    fn take(&mut self, name: &str) -> Option<String> {
        let line = self.0.get_mut(name)?;
        (line.edit.text != line.known).then(|| {
            line.known.clone_from(&line.edit.text);
            line.edit.text.clone()
        })
    }
}

/// Binds a field to its line. `keep` gets what was typed.
fn bound(field: El, lines: Id<Lines>, name: &str, keep: impl Fn(&mut Window, String, &mut Tx) + 'static) -> El {
    let (edit, left) = (name.to_owned(), name.to_owned());
    field.on_edit_opt(move |w: &mut Window| w.get_mut(lines)?.edit(&edit)).on_focus_lost(
        move |w: &mut Window, tx: &mut Tx| {
            if let Some(words) = w.get_mut(lines).and_then(|lines| lines.take(&left)) {
                keep(w, words, tx);
            }
        },
    )
}

/// How a field for a line of text looks.
pub type Field = fn(&Theme, &TextEdit, &str) -> El;

pub fn line(
    w: &Window,
    lines: Id<Lines>,
    name: &str,
    look: Field,
    placeholder: &str,
    keep: impl Fn(&mut Window, String, &mut Tx) + Clone + 'static,
) -> El {
    let Some(line) = w.get(lines).and_then(|lines| lines.0.get(name)) else { return rune::el() };
    let (entered, done) = (name.to_owned(), keep.clone());
    let field = look(&w.theme, &line.edit, placeholder).key(name.to_owned());
    bound(field, lines, name, keep).on_submit(move |w: &mut Window, tx: &mut Tx| {
        if let Some(words) = w.get_mut(lines).and_then(|lines| lines.take(&entered)) {
            done(w, words, tx);
        }
    })
}

/// The same for a field with a look of its own that can have several lines.
pub fn multi(
    w: &Window,
    lines: Id<Lines>,
    name: &str,
    look: Field,
    keep: impl Fn(&mut Window, String, &mut Tx) + 'static,
) -> El {
    let Some(line) = w.get(lines).and_then(|lines| lines.0.get(name)) else { return rune::el() };
    bound(look(&w.theme, &line.edit, "").key(name.to_owned()), lines, name, keep)
}

/// The same for several lines of text in a box.
pub fn area(
    w: &Window,
    lines: Id<Lines>,
    name: &str,
    height: f32,
    keep: impl Fn(&mut Window, String, &mut Tx) + 'static,
) -> El {
    let Some(line) = w.get(lines).and_then(|lines| lines.0.get(name)) else { return rune::el() };
    bound(parts::area(&w.theme, &line.edit, "", height).key(name.to_owned()), lines, name, keep)
}
