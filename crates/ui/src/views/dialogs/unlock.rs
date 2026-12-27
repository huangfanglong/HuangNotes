use std::rc::Rc;

use huangnotes_base::types::Protection;
use huangnotes_base::ui::dialog::Dialog;
use huangnotes_base::ui::toast::Run;
use huangnotes_base::ui::{Plain, Solid, button, labelled, words};
use huangnotes_base::{Window, api, tasks, with};
use rune::{El, TextEdit, Tx, col};
use serde_json::json;

use super::{close, unlock_part};
use crate::state::library::{Library, library};
use crate::views::parts::{busy, field};

pub struct Unlock {
    /// There is no password yet.
    first: bool,
    password: TextEdit,
    again: TextEdit,
    problem: Option<String>,
    busy: bool,
    then: Run,
}

impl Unlock {
    pub fn new(w: &Window, then: impl Fn(&mut Window, &mut Tx) + 'static) -> Self {
        Self {
            first: library(w).protection == Protection::Unset,
            password: TextEdit::new(""),
            again: TextEdit::new(""),
            problem: None,
            busy: false,
            then: Rc::new(then),
        }
    }

    pub fn view(&self, w: &Window) -> El {
        let t = &w.theme;
        let line = |key: &'static str, label: &'static str, edit: &TextEdit, of: fn(&mut Unlock) -> &mut TextEdit| {
            field(t, edit, "")
                .key(key)
                .label(label)
                .secure()
                .on_edit_opt(move |w: &mut Window| Some(of(unlock_part(w)?)))
                .on_submit(|w: &mut Window, _: &mut Tx| submit(w))
        };
        let problem = self.problem.as_deref();
        let password = line("password", "Password", &self.password, |unlock| &mut unlock.password).autofocus();
        let about = "One password opens all protected notes, on every device. Nobody can recover it, so write it down.";
        let help = self.first.then_some("At least 8 characters.");
        let body = col()
            .w_full()
            .gap(14.0)
            .children(self.first.then(|| words(t, about).color(t.ink_2)))
            .child(labelled(t, "Password", password, help, problem.filter(|_| !self.first)))
            .children(self.first.then(|| {
                let again = line("password-again", "Type it again", &self.again, |unlock| &mut unlock.again);
                labelled(t, "Type it again", again, None, problem)
            }));
        let cancel = button(t, Plain, "Cancel").key("unlock-cancel").on_press(close);
        let label = if self.first { "Set password" } else { "Unlock" };
        let go = busy(button(t, Solid, label).key("unlock-go"), self.busy).on_press(|w: &mut Window| submit(w));
        let title = if self.first { "Password for protected notes" } else { "Unlock protected notes" };
        Dialog::new("unlock-dialog", title).width(420.0).build(t, body, vec![cancel, go], close)
    }
}

fn submit(w: &mut Window) {
    let Some(unlock) = unlock_part(w).filter(|unlock| !unlock.busy && !unlock.password.text.is_empty()) else { return };
    if unlock.first && unlock.password.text != unlock.again.text {
        unlock.problem = Some("The two passwords differ.".into());
        return;
    }
    (unlock.busy, unlock.problem) = (true, None);
    let command = if unlock.first { "protect.set" } else { "protect.unlock" };
    let args = json!({ "password": unlock.password.text });
    tasks::spawn(async move {
        let answer = api::call::<Protection>(command, args).await;
        with(move |w, tx| match answer {
            Ok(status) => {
                w.the_mut::<Library>().protection = status;
                let then = unlock_part(w).map(|unlock| unlock.then.clone());
                if let Some(then) = then {
                    close(w, tx);
                    then(w, tx);
                }
            }
            Err(error) => {
                if let Some(unlock) = unlock_part(w) {
                    (unlock.busy, unlock.problem) = (false, Some(error.message));
                }
            }
        })
        .await;
    });
}
