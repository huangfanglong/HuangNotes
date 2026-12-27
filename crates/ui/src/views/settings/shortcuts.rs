use huangnotes_base::Window;
use huangnotes_base::fonts::{MONO, NORMAL, T2, T3, ui};
use huangnotes_base::ui::{keys, words};
use rune::tok::TextStyle;
use rune::{El, col, row, text};

use super::{rows, title};
use crate::commands;

const IN_TEXT: [(&str, &str); 10] = [
    ("Bold", "Mod+B"),
    ("Italic", "Mod+I"),
    ("Underline", "Mod+U"),
    ("Strike through", "Mod+Shift+S"),
    ("Marker", "Mod+Shift+H"),
    ("Comment", "Mod+Alt+M"),
    ("Find in this note", "Mod+F"),
    ("Undo", "Mod+Z"),
    ("Redo", "Mod+Y"),
    ("Open a link in the text", "Mod+Click"),
];
const TYPED: [(&str, &str); 7] = [
    ("/", "Insert a picture, list, table, footnote and more"),
    ("@", "Link another note"),
    ("---", "Line across the page; in a book, a scene break"),
    ("#, ##, ###", "Heading, followed by a space"),
    (">", "Quotation, followed by a space"),
    ("- or 1.", "List, followed by a space"),
    ("**bold**, *italic*", "As in Markdown"),
];

fn table<'a>(w: &Window, all: impl Iterator<Item = (&'a str, &'a str)>) -> El {
    let t = &w.theme;
    let line = |(label, shortcut): (&str, &str)| {
        let keys = text(keys::write(shortcut)).font(ui(T3, NORMAL)).color(t.ink_2);
        let line = row().w_full().py(6.0).gap(16.0).justify_between().border_sides([0.0, 0.0, 1.0, 0.0], t.line);
        line.child(words(t, label).shrink()).child(keys)
    };
    col().w_full().gap(1.0).children(all.map(line))
}

pub fn view(w: &Window) -> El {
    let t = &w.theme;
    let general = commands::ALL.iter().filter_map(|command| Some((command.label, command.shortcut?)));
    let style = TextStyle { family: MONO, line_height: T3 * 1.45, ..TextStyle::new(T2, NORMAL) };
    let typed = TYPED.map(|(what, does)| {
        let line = row().w_full().py(6.0).items_start().border_sides([0.0, 0.0, 1.0, 0.0], t.line);
        let what = text(what).font(style).color(t.ink).w(170.0);
        line.child(what).child(words(t, does).color(t.ink_2).grow(1.0).shrink())
    });
    rows()
        .child(title(w, "Everywhere").pt(0.0))
        .child(table(w, general))
        .child(title(w, "In a text"))
        .child(table(w, IN_TEXT.into_iter()))
        .child(title(w, "Typed in a text"))
        .child(col().w_full().gap(1.0).children(typed))
}
