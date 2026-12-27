//! Which license the app has, and which the parts by others in it.

use huangnotes_base::look::{Look, Measure, page_for};
use huangnotes_base::ui::{segment, segments};
use huangnotes_base::{Id, Window};
use rune::{Cx, El};
use serde_json::{Value, json};

use super::{SettingsPage, buttons, prose, rows};
use crate::editors::{Around, Still, StillSetting};
use crate::state::read::{Fault, Reading, read};
use crate::state::settings::settings;

#[derive(Default)]
pub struct State {
    /// The parts by others are shown instead of the license.
    parts: bool,
    doc: Reading<Value>,
    text: Option<Still>,
}

fn setting(w: &Window) -> StillSetting {
    let look = Look { size: 15.0, measure: Measure::Full, justify: false, spelling: false, ..settings(w).look(false) };
    StillSetting { look, scene_break: None, language: Some("en".into()), first_note: 1, deeper: 1 }
}

fn doc(w: &mut Window, id: Id<SettingsPage>) -> Option<&mut Reading<Value>> {
    Some(&mut w.get_mut(id)?.license.doc)
}

/// Sets the text that is to be read.
pub fn follow(w: &mut Window, id: Id<SettingsPage>) {
    let setting = setting(w);
    let Some(state) = w.get(id).map(|page| &page.license) else { return };
    if let Some(text) = state.text {
        return text.set(w, setting);
    }
    let parts = state.parts;
    read(w, move |w| doc(w, id), parts, Fault::Tell, "license.text", || json!({ "parts": parts }));
    let Some(doc) = doc(w, id).and_then(|doc| doc.value.take()) else { return };
    let text = Still::open(w, if parts { "parts" } else { "license" }, &doc, setting);
    if let Some(page) = w.get_mut(id) {
        page.license.text = Some(text);
    }
}

/// Nobody reads it any more.
pub fn close(w: &mut Window, id: Id<SettingsPage>) {
    let Some(state) = w.get_mut(id).map(|page| &mut page.license) else { return };
    state.doc = Reading::default();
    if let Some(text) = state.text.take() {
        text.close(w);
    }
}

/// `within` is the key of what scrolls the page.
pub fn view(w: &Window, id: Id<SettingsPage>, width: f32, within: &str, cx: &mut Cx<Window>) -> El {
    let Some(state) = w.get(id).map(|page| &page.license) else { return rows() };
    let terms = "HuangNotes is free software under the GNU Affero General Public License, version 3. You may use it for \
                 anything, change it and pass it on, also for money. If you give others a changed version, or let them \
                 use one over a network, they must be able to get its code under the same license. There is no \
                 warranty.";
    let choose = |key: &'static str, label: &str, parts: bool| {
        segment(&w.theme, label, state.parts == parts).key(key).on_press(move |w: &mut Window| {
            close(w, id);
            if let Some(page) = w.get_mut(id) {
                page.license.parts = parts;
            }
        })
    };
    let which = [choose("read-license", "The license", false), choose("read-parts", "Parts by others", true)];
    // It begins where everything else here does, so the free edges of its page lie outside.
    let page = page_for(width);
    let text = state.text.map(|text| text.view(w, &Around::of(cx, within), page, within).mx((width - page) / 2.0));
    rows()
        .child(prose(w, "Copyright © 2026 Huang Fang Long"))
        .child(prose(w, terms))
        .child(prose(w, "This is about the app only. What you write with it is yours."))
        .child(buttons([segments(&w.theme, "What to read", which)]))
        .children(text)
}
