//! A field over a list that gets shorter with every letter.

use rune::{El, Key, KeyEvent, TextEdit, Tx, col, el, row, text, text_input};

use crate::Window;
use crate::fonts::{NORMAL, T2, T3, T4, ui};
use crate::icons::glyph;
use crate::theme::Theme;
use crate::ui::bars::fitted;
use crate::ui::{R2, floating, line, pointed};

pub struct Choice {
    pub key: String,
    pub icon: String,
    pub label: String,
    pub detail: String,
}

/// What such a list is called and how it is reached. `S` is the part that has it.
pub struct Choices<'a> {
    pub key: &'static str,
    pub label: &'a str,
    pub placeholder: &'a str,
    pub query: &'a TextEdit,
    pub at: usize,
    pub list: &'a [Choice],
}

/// What somebody does with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Go(usize),
    /// A line was pressed, maybe with Control held, for a new tab.
    Choose(usize, bool),
    /// Enter means what was typed, even if the list for it isn't there yet.
    Enter(bool),
    Close,
}

impl Choices<'_> {
    pub fn build(
        self,
        t: &Theme,
        edit: impl for<'a> Fn(&'a mut Window) -> Option<&'a mut TextEdit> + 'static,
        act: impl Fn(&mut Window, Act, &mut Tx) + Clone + 'static,
    ) -> El {
        let (count, at, key) = (self.list.len(), self.at, self.key);
        let keys = {
            let act = act.clone();
            move |w: &mut Window, e: &KeyEvent, tx: &mut Tx| {
                let next = match e.key {
                    Key::Down if count > 0 => Act::Go((at + 1) % count),
                    Key::Up if count > 0 => Act::Go((at + count - 1) % count),
                    Key::Enter => Act::Enter(e.mods.cmd),
                    Key::Escape => Act::Close,
                    _ => return false,
                };
                act(w, next, tx);
                true
            }
        };
        let field = text_input(self.query, ui(T4, NORMAL))
            .key(format!("{key}-query"))
            .role("combobox")
            .label(self.label.to_owned())
            .single_line();
        let field = field
            .placeholder(self.placeholder.to_owned(), t.ink_3)
            .color(t.ink)
            .caret(t.accent, t.selection())
            .align_y(rune::Align::Center);
        let field = field.w_full().h(52.0).px(20.0).no_focus_ring().autofocus().on_edit_opt(edit).on_key_preview(keys);
        let mut list = col().w_full().padding(6.0);
        if self.list.is_empty() {
            list = list.child(text("No note has that title.").font(ui(T3, NORMAL)).color(t.ink_3).padding(14.0));
        }
        for (i, choice) in self.list.iter().enumerate() {
            let (go, choose) = (act.clone(), act.clone());
            let mut one = row()
                .key(format!("{key}-{}", choice.key))
                .role("option")
                .label(choice.label.clone())
                .w_full()
                .h(37.0)
                .px(13.0)
                .gap(11.0)
                .items_center();
            one = one.radius(R2).fill(if i == at { t.tint } else { rune::Color::TRANSPARENT }).a11y_selected(i == at);
            one = one.child(glyph(&choice.icon, 18.0, t.ink_2));
            one = one.child(
                text(choice.label.clone()).font(ui(T3, NORMAL)).color(t.ink).truncate().max_w_frac(0.62).a11y_hidden(),
            );
            one = one.child(
                text(choice.detail.clone())
                    .font(ui(T2, NORMAL))
                    .color(t.ink_3)
                    .truncate()
                    .grow(1.0)
                    .align(rune::Align::End),
            );
            let one = pointed(one, i == at, move |w: &mut Window, tx: &mut Tx| go(w, Act::Go(i), tx));
            list = list
                .child(one.on_press(move |w: &mut Window, tx: &mut Tx| choose(w, Act::Choose(i, tx.mods().cmd), tx)));
        }
        let list = fitted(t, format!("{key}-list"), list.role("listbox"));
        let sheet = col().key(key).role("dialog").label(self.label.to_owned()).w_full().max_w(620.0).max_h(560.0);
        let sheet = floating(t, sheet).child(field).child(line(t)).child(list);
        let sheet = sheet.modal_tx(true, move |w: &mut Window, tx: &mut Tx| act(w, Act::Close, tx));
        let veil = col().key(format!("{key}-veil")).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).fill(t.veil);
        veil.px(16.0).items_center().child(el().h_frac(0.11)).child(sheet)
    }
}
