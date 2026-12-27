//! Short messages at the bottom of the window, which go by themselves.

use std::rc::Rc;

use rune::{El, Tx, col, el, row, text};

use crate::Window;
use crate::fonts::{NORMAL, STRONG, T3, ui};
use crate::icons::glyph;
use crate::theme::Theme;
use crate::ui::{CALM, R2, R3, shadows};

pub type Run = Rc<dyn Fn(&mut Window, &mut Tx)>;

pub struct Toast {
    id: u64,
    pub text: String,
    pub bad: bool,
    pub action: Option<(String, Run)>,
    until: Option<f64>,
}

#[derive(Default)]
pub struct Toasts {
    pub list: Vec<Toast>,
    next: u64,
}

impl Toasts {
    pub fn show(&mut self, text: String, action: Option<(String, Run)>, bad: bool) {
        self.next += 1;
        if self.list.len() > 3 {
            self.list.remove(0);
        }
        self.list.push(Toast { id: self.next, text, bad, action, until: None });
    }

    pub fn close(&mut self, id: u64) {
        self.list.retain(|toast| toast.id != id);
    }

    /// Takes away what was there long enough to be read, and for the button to be reached.
    pub(crate) fn fade(&mut self, now: f64, tx: &mut Tx) -> bool {
        let before = self.list.len();
        self.list.retain_mut(|toast| {
            let long = if toast.action.is_some() || toast.bad { 9.0 } else { 4.0 };
            let until = *toast.until.get_or_insert(now + long);
            tx.wake_at(until);
            until > now
        });
        self.list.len() != before
    }
}

pub(super) fn view(t: &Theme, w: &Window) -> Option<El> {
    if w.toasts.list.is_empty() {
        return None;
    }
    let one = |toast: &Toast| {
        let id = toast.id;
        let mut line =
            row().key(format!("toast-{id}")).role(if toast.bad { "alert" } else { "status" }).items_center().gap(12.0);
        line = line
            .max_w(560.0)
            .pl(16.0)
            .pr(8.0)
            .py(8.0)
            .radius(R3)
            .fill(if toast.bad { t.bad } else { t.ink })
            .motion(CALM);
        if toast.bad {
            line = line.child(glyph("warning", 18.0, t.page));
        }
        line = line.child(text(toast.text.clone()).font(ui(T3, NORMAL)).color(t.page).wrap().shrink());
        if let Some((label, run)) = &toast.action {
            let run = run.clone();
            let words = text(label.clone()).font(ui(T3, STRONG)).color(t.page).a11y_hidden();
            let button = el()
                .key(format!("toast-{id}-act"))
                .role("button")
                .label(label.clone())
                .focusable(true)
                .press_on_return();
            line = line.child(button.border_sides([0.0, 0.0, 1.0, 0.0], t.page).child(words).on_press(
                move |w: &mut Window, tx: &mut Tx| {
                    w.toasts.close(id);
                    run(w, tx);
                },
            ));
        }
        let close =
            el().key(format!("toast-{id}-close")).role("button").label("Dismiss").focusable(true).press_on_return();
        let close = close.size(26.0, 26.0).center().radius(R2).opacity(0.75).child(glyph("x", 14.0, t.page));
        shadows(t, line.child(close.on_press(move |w: &mut Window| w.toasts.close(id))))
    };
    let all = col().items_center().gap(8.0).children(w.toasts.list.iter().map(one));
    Some(col().key("toasts").pin(Some(0.0), None, Some(0.0), Some(44.0)).items_center().child(all))
}
