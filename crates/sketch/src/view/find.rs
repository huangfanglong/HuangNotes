//! Finding words in the texts of a sketch.

use huangnotes_base::fonts::{NORMAL, STRONG, T2, ui};
use huangnotes_base::ui::bars::fitted;
use huangnotes_base::ui::{On, R2, R3, bare_field, icon_button, line, with_keys};
use huangnotes_base::{Id, Window};
use rune::{Color, El, Key, KeyEvent, Tx, col, row, text};

use super::bar::EDGE;
use super::{Does, act, key};
use crate::search::Search;
use crate::state::Sketch;

impl Sketch {
    pub(super) fn open_search(&mut self, id: Id<Self>, tx: &mut Tx) {
        let query = self.search.take().map(|search| search.query).unwrap_or_default();
        self.search = Some(Search { query, ..Search::default() });
        self.find();
        tx.focus_when_shown(key(id, "find"), true);
    }

    fn close_search(&mut self, id: Id<Self>, tx: &mut Tx) {
        self.search = None;
        tx.focus(key(id, "canvas"), false);
    }
}

pub fn view(id: Id<Sketch>, sketch: &Sketch, w: &Window) -> Option<El> {
    let search = sketch.search.as_ref()?;
    let t = &w.theme;
    let field = bare_field(t, &search.query, "Find in this sketch")
        .key(key(id, "find"))
        .role("searchbox")
        .label("Find in this sketch");
    let field = field
        .min_h(36.0)
        .px(12.0)
        .on_edit_opt(move |w: &mut Window| Some(&mut w.get_mut(id)?.search.as_mut()?.query))
        .on_input_change(move |w: &mut Window, tx: &mut Tx| act(id, w, tx, |sketch, _, _| sketch.find()))
        .on_key_preview(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| {
            let back = match event.key {
                Key::Enter => event.mods.shift,
                Key::Down => false,
                Key::Up => true,
                Key::Escape => {
                    act(id, w, tx, |sketch, _, tx| sketch.close_search(id, tx));
                    return true;
                }
                _ => return false,
            };
            act(id, w, tx, |sketch, _, _| sketch.find_next(back));
            true
        });
    let count = match (search.at, search.found.len()) {
        (Some(at), count) => format!("{} of {count}", at + 1),
        _ if search.query.text.trim().is_empty() => String::new(),
        _ => "Nothing found".into(),
    };
    let button = |icon: &str, label: &str, keys: &str, name: &str| {
        with_keys(icon_button(t, On::Page, icon, label, 16.0, false), Some(keys)).key(key(id, name))
    };
    let before = button("caret-up", "The one before", "Shift+Enter", "find-before")
        .does(id, |sketch, _, _| sketch.find_next(true));
    let next =
        button("caret-down", "The next one", "Enter", "find-next").does(id, |sketch, _, _| sketch.find_next(false));
    let close = button("x", "Close", "Escape", "find-close").does(id, move |sketch, _, tx| sketch.close_search(id, tx));
    let count = text(count).key(key(id, "find-count")).role("status").font(ui(T2, NORMAL)).color(t.ink_3);
    let head = row()
        .w_full()
        .pr(4.0)
        .items_center()
        .child(field.grow(1.0).shrink())
        .child(count)
        .child(before)
        .child(next)
        .child(close);
    let found = search.found.iter().enumerate().map(|(at, found)| {
        let chosen = search.at == Some(at);
        let part = |words: &str, weight: f32, colour: Color| text(words.to_owned()).font(ui(T2, weight)).color(colour);
        let (before, rest) = found.words.split_at(found.at.start);
        let (own, after) = rest.split_at(found.at.len());
        let words = row().w_full().clip_y().children([
            part(before, NORMAL, t.ink_2),
            part(own, STRONG, t.ink),
            part(after, NORMAL, t.ink_2).truncate(),
        ]);
        let base =
            row().key(key(id, &format!("found-{at}"))).role("option").label(found.words.clone()).a11y_selected(chosen);
        let base = base.w_full().h(30.0).px(10.0).items_center().radius(R2);
        let base = if chosen { base.fill(t.tint) } else { base.hover_fill(t.well) };
        base.child(words.a11y_hidden()).does(id, move |sketch, _, _| {
            if let Some(search) = &mut sketch.search {
                search.at = Some(at);
            }
            sketch.show_found();
        })
    });
    let base = col().key(key(id, "search")).role("search").w(300.0).hit().radius(R3).border(1.0, t.line).fill(t.page);
    let mut base = base.pin(None, Some(62.0), Some(EDGE), None).clip_rounded(R3).child(head);
    if !search.found.is_empty() {
        let rows = col().role("listbox").label("Found").w_full().padding(4.0).children(found);
        base = base.child(line(t)).child(col().w_full().max_h(260.0).child(fitted(t, key(id, "found"), rows)));
    }
    Some(base)
}
