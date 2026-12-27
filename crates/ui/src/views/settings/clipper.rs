use huangnotes_base::fonts::{MONO, NORMAL, T2};
use huangnotes_base::ui::{Plain, R2, icon_text_button};
use huangnotes_base::{Id, Window, api, attempt, with};
use rune::tok::TextStyle;
use rune::{El, Tx, col, el, row, text};
use serde::Deserialize;
use serde_json::json;

use super::{SettingsPage, problem, prose, rows};
use crate::state::read::{Fault, Reading, read};
use crate::views::parts::{name, toggle};

/// What the program around the window says about it.
#[derive(Clone, Debug, Deserialize)]
struct Clipper {
    on: bool,
    code: Option<String>,
    problem: Option<String>,
}

#[derive(Default)]
pub struct State(Reading<Clipper>);

pub fn follow(w: &mut Window, id: Id<SettingsPage>) {
    read(w, move |w| Some(&mut w.get_mut(id)?.clipper.0), (), Fault::Tell, "clipper.status", || json!({}));
}

pub fn view(w: &Window, id: Id<SettingsPage>) -> El {
    let t = &w.theme;
    let about = "The clipper is a browser extension that saves an article, a selection or a picture into Clippings, \
                 together with its address. It is in the clipper folder of HuangNotes; the README says how to add it \
                 to your browser.";
    let mut all = rows().child(prose(w, about));
    let Some(clipper) = w.get(id).and_then(|page| page.clipper.0.value.as_ref()) else { return all };
    let on = clipper.on;
    let help = Some("Only programs on this computer that know the code can send something.");
    let switch = toggle(t, on, "Accept clippings from this computer", help).key("clipper");
    all = all.child(switch.on_press(move |_: &mut Window, _: &mut Tx| {
        attempt(async move {
            let now: Clipper = api::call("clipper.set", json!({ "on": !on })).await?;
            with(move |w, _| {
                if let Some(page) = w.get_mut(id) {
                    page.clipper.0.value = Some(now);
                }
            })
            .await;
            Ok(())
        });
    }));
    all = all.children(clipper.problem.as_deref().map(|words| problem(w, words)));
    if let Some(code) = clipper.code.clone().filter(|_| on) {
        let style = TextStyle { family: MONO, line_height: T2 * 1.45, ..TextStyle::new(T2, NORMAL) };
        let words = text(code.clone()).key("clipper-code").font(style).color(t.ink).wrap_anywhere().selectable(true);
        let words = el().grow(1.0).shrink().px(10.0).py(8.0).radius(R2).fill(t.panel).child(words);
        let copy = icon_text_button(t, Plain, Some("copy"), "Copy").key("copy-code");
        let copy = copy.on_press(move |w: &mut Window, tx: &mut Tx| {
            tx.copy(code.clone());
            w.toast("Copied.");
        });
        let line = row().w_full().gap(10.0).items_center().child(words).child(copy);
        all = all.child(col().w_full().gap(6.0).child(name(t, "Code for the extension")).child(line));
    }
    all
}
