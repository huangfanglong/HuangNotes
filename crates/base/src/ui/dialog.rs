//! Dialogs: a sheet in the middle of the window. Nothing else can be used meanwhile.

use rune::{El, Tx, col, el, row};

use crate::Window;
use crate::fonts::T5;
use crate::theme::Theme;
use crate::ui::bars::fitted;
use crate::ui::{On, R2, floating, heading, icon_button, line};

pub struct Dialog {
    pub key: &'static str,
    pub title: String,
    pub width: f32,
}

impl Dialog {
    pub fn new(key: &'static str, title: impl Into<String>) -> Self {
        Self { key, title: title.into(), width: 460.0 }
    }

    pub fn width(self, width: f32) -> Self {
        Self { width, ..self }
    }

    /// `close` runs for Escape, the cross, and a press beside the dialog.
    pub fn build(
        self,
        t: &Theme,
        body: El,
        actions: Vec<El>,
        close: impl Fn(&mut Window, &mut Tx) + Clone + 'static,
    ) -> El {
        let cross = icon_button(t, On::Page, "x", "Close", 18.0, false)
            .key(format!("{}-close", self.key))
            .on_press(close.clone());
        let head = row().w_full().pl(22.0).pr(14.0).pt(14.0).pb(4.0).items_center().justify_between();
        let head = head.child(heading(t, &self.title, T5).grow(1.0).shrink()).child(cross);
        let body = col().w_full().px(22.0).pt(8.0).pb(20.0).child(body);
        let mut sheet = col().w_full().child(head).child(fitted(t, format!("{}-body", self.key), body));
        if !actions.is_empty() {
            sheet =
                sheet.child(line(t)).child(row().w_full().px(22.0).py(12.0).gap(8.0).justify_end().children(actions));
        }
        let sheet = floating(t, sheet.key(self.key).role("dialog").label(self.title))
            .max_w(self.width)
            .max_h_full()
            .radius(R2 + 4.0);
        let sheet = sheet.modal_tx(true, close.clone()).on_escape(close);
        let veil = el().key(format!("{}-veil", self.key)).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).fill(t.veil);
        veil.padding(32.0).center().child(sheet)
    }
}
