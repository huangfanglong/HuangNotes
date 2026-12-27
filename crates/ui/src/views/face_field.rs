//! A button with the name of a typeface, and the list that it opens. A name shows in its
//! own font, and the one under the pointer is tried out in the text.

use std::time::Duration;

use huangnotes_base::face::{FACES, Face, Installed, OwnFace};
use huangnotes_base::fonts::{self, NORMAL, STRONG, T1, T4, family, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::tasks::{Timer, ms, sleep};
use huangnotes_base::ui::bars::fitted;
use huangnotes_base::ui::{R2, bare_field, floating, line};
use huangnotes_base::{Window, api, attempt, with};
use rune::tok::TextStyle;
use rune::{
    Align, Color, Cx, El, GrowthSpec, HasPopup, Key, KeyEvent, PointerEvent, Side, TextEdit, Tx, col, el, row, text,
};
use serde_json::{Value, json};

use crate::views::look_fields::{Target, set, try_out};

const LINE: f32 = 32.0;

#[derive(Clone, Debug)]
struct Entry {
    face: Face,
    name: String,
    /// Its name in its own script.
    native: Option<String>,
    /// On this computer only, so far.
    font: Option<Installed>,
}

#[derive(Clone, Debug)]
enum Item {
    Group(&'static str),
    One(usize),
}

/// The list while it is open. There is one for the whole window.
pub struct FaceList {
    target: Target,
    query: TextEdit,
    /// The line that is marked, and the one that shows in the text. A search moves the
    /// first without the second.
    at: Option<usize>,
    shown: Option<usize>,
    /// The one in use when the list was opened, whatever is tried out meanwhile.
    before: Face,
    installed: Vec<Installed>,
    used: Vec<OwnFace>,
    busy: bool,
    trying: Timer,
}

#[derive(Default)]
pub struct Faces(Option<FaceList>);

fn opened(w: &mut Window) -> Option<&mut FaceList> {
    w.the_mut::<Faces>().0.as_mut()
}

impl FaceList {
    fn groups(&self) -> (Vec<Item>, Vec<Entry>) {
        let words = self.query.text.trim().to_lowercase();
        let fits = |entry: &Entry| {
            let native = entry.native.as_deref().unwrap_or_default();
            entry.name.to_lowercase().contains(&words) || native.to_lowercase().contains(&words)
        };
        let included = FACES.iter().map(|face| Entry {
            face: Face::Included(face),
            name: face.name.into(),
            native: None,
            font: None,
        });
        let here = |name: &str| self.installed.iter().any(|font| font.name == name);
        let elsewhere = self.used.iter().filter(|own| !here(&own.name)).map(|own| Entry {
            face: Face::Own(own.clone()),
            name: own.name.clone(),
            native: None,
            font: None,
        });
        let installed = self.installed.iter().map(|font| Entry {
            face: Face::Own(font.own(Vec::new())),
            name: font.name.clone(),
            native: font.native.clone(),
            font: Some(font.clone()),
        });
        let (mut items, mut entries) = (Vec::new(), Vec::new());
        let groups: [(&str, Vec<Entry>); 3] = [
            ("Included", included.collect()),
            ("From your other devices", elsewhere.collect()),
            ("On this computer", installed.collect()),
        ];
        for (label, group) in groups {
            let fitting: Vec<Entry> = group.into_iter().filter(fits).collect();
            if !fitting.is_empty() {
                items.push(Item::Group(label));
            }
            for entry in fitting {
                items.push(Item::One(entries.len()));
                entries.push(entry);
            }
        }
        (items, entries)
    }

    fn entry(&self, at: usize) -> Option<Entry> {
        self.groups().1.into_iter().nth(at)
    }
}

fn row_key(at: usize) -> String {
    format!("face-{at}")
}

fn open(w: &mut Window, target: Target, tx: &mut Tx) {
    let before = target.look(w).face;
    w.the_mut::<Faces>().0 = Some(FaceList {
        target,
        query: TextEdit::new(""),
        at: None,
        shown: None,
        before,
        installed: Vec::new(),
        used: Vec::new(),
        busy: false,
        trying: Timer::default(),
    });
    tx.focus_when_shown("face-query", false);
    attempt(async {
        let installed: Vec<Installed> = if api::core().desktop() {
            api::call("font.list", json!({})).await?
        } else {
            // A page in a browser isn't told.
            Vec::new()
        };
        let used: Vec<Value> = api::call("font.used", json!({})).await?;
        with(move |w, tx| {
            let Some(list) = opened(w) else { return };
            list.installed = installed;
            list.used = own_faces(&used);
            if list.query.text.is_empty() {
                let (items, entries) = list.groups();
                list.at = entries.iter().position(|entry| entry.face.same(&list.before));
                let row = items.iter().position(|item| matches!(item, Item::One(at) if Some(*at) == list.at));
                if let Some(row) = row {
                    tx.scroll_center_in_instant("face-rows", row_key(row));
                }
            }
        })
        .await;
        Ok(())
    });
}

/// Fonts that came into the library with some note, each once.
fn own_faces(found: &[Value]) -> Vec<OwnFace> {
    let mut all: Vec<OwnFace> = Vec::new();
    for value in found {
        if let Some(Face::Own(own)) = Face::read(value)
            && !all.iter().any(|known| known.name == own.name)
        {
            all.push(own);
        }
    }
    all.sort_by_key(|own| own.name.to_lowercase());
    all
}

fn close(w: &mut Window, tx: &mut Tx) {
    if let Some(list) = w.the_mut::<Faces>().0.take() {
        list.trying.stop();
        try_out(w, list.target, None);
        tx.focus(list.target.key("face"), false);
    }
}

/// Marks a line and shows it in the text, but not every one the pointer passes on its way.
fn look(w: &mut Window, at: usize, after: Duration) {
    let Some(list) = opened(w) else { return };
    (list.at, list.shown) = (Some(at), Some(at));
    let target = list.target;
    list.trying.set(after, async move {
        with(move |w, _| {
            let Some(entry) = opened(w).and_then(|list| list.entry(at)) else { return };
            try_out(w, target, Some(Box::new(move |own| own.face = Some(entry.face.clone()))));
        })
        .await;
    });
}

fn choose(w: &mut Window, at: usize, tx: &mut Tx) {
    let Some(list) = opened(w).filter(|list| !list.busy) else { return };
    let Some(entry) = list.entry(at) else { return };
    let target = list.target;
    list.trying.stop();
    let Some(font) = entry.font else {
        set(w, target, move |own| own.face = Some(entry.face.clone()));
        close(w, tx);
        return;
    };
    list.busy = true;
    attempt(async move {
        let taken = take(font).await;
        with(|w, _| opened(w).into_iter().for_each(|list| list.busy = false)).await;
        let face = Face::Own(taken?);
        with(move |w, tx| {
            set(w, target, move |own| own.face = Some(face.clone()));
            close(w, tx);
        })
        .await;
        Ok(())
    });
}

/// Copies an installed font into the library, if its maker allows it and other devices
/// could show it.
async fn take(font: Installed) -> api::Result<OwnFace> {
    let files: Vec<huangnotes_base::face::FontFile> = api::call("font.take", json!({ "name": font.name })).await?;
    if files.is_empty() {
        return Ok(font.own(files));
    }
    // Windows is content with files that this app can't read. One of them is enough for
    // other devices to show some of the letters wrong.
    let readable = || files.iter().all(|file| !fonts::stored(std::slice::from_ref(file)).is_empty());
    for _ in 0..100 {
        if readable() {
            return Ok(font.own(files));
        }
        sleep(ms(20)).await;
    }
    Ok(font.own(Vec::new()))
}

fn on_key(w: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(list) = opened(w) else { return false };
    let (items, entries) = list.groups();
    let (count, now) = (entries.len(), list.at);
    let next = match event.key {
        Key::Down if count > 0 => now.map_or(0, |at| (at + 1) % count),
        Key::Up if count > 0 => now.map_or(count - 1, |at| (at + count - 1) % count),
        Key::Enter => {
            if let Some(at) = now {
                choose(w, at, tx);
            }
            return true;
        }
        Key::Escape => {
            close(w, tx);
            return true;
        }
        _ => return false,
    };
    look(w, next, ms(60));
    if let Some(row) = items.iter().position(|item| matches!(item, Item::One(at) if *at == next)) {
        tx.scroll_into_view_in("face-rows", row_key(row));
    }
    true
}

fn one(w: &Window, list: &FaceList, entry: &Entry, at: usize) -> El {
    let t = &w.theme;
    let marked = list.at == Some(at);
    let used = entry.face.same(&list.before);
    // Fonts have very different heights. The lines have one.
    let style = TextStyle { family: family(&entry.face), line_height: LINE, ..TextStyle::new(T4, NORMAL) };
    let native = entry.native.as_ref().map(|native| text(native.clone()).font(style).color(t.ink_3));
    row()
        .role("option")
        .label(entry.name.clone())
        .a11y_selected(marked)
        .w_full()
        .h(LINE)
        .pl(6.0)
        .pr(10.0)
        .gap(6.0)
        .items_center()
        .radius(R2)
        .clip_y()
        .fill(if marked { t.tint } else { Color::TRANSPARENT })
        .child(el().w(16.0).children(used.then(|| glyph("check", 15.0, t.ink_2))))
        .child(text(entry.name.clone()).font(style).color(t.ink).truncate().a11y_hidden())
        .children(native)
        .on_pointer_move_local(move |w: &mut Window, _: PointerEvent, tx: &mut Tx| {
            if list_shown(w) == Some(at) {
                tx.live_only();
            } else {
                look(w, at, ms(160));
            }
        })
        .on_press(move |w: &mut Window, tx: &mut Tx| choose(w, at, tx))
        .focusable(false)
}

fn list_shown(w: &Window) -> Option<usize> {
    w.the::<Faces>().0.as_ref()?.shown
}

/// The list, above everything else.
pub fn popup(w: &Window, cx: &mut Cx<Window>) -> Option<El> {
    let list = w.the::<Faces>().0.as_ref()?;
    let t = &w.theme;
    let anchor = list.target.key("face");
    let width = cx.layout_size(&anchor).map_or(300.0, |[width, _]| width.max(300.0));
    let field = bare_field(t, &list.query, "Search fonts")
        .key("face-query")
        .role("combobox")
        .label("Typeface")
        // A long list below it may not press it together.
        .min_h(40.0)
        .px(14.0)
        .on_edit_opt(|w: &mut Window| Some(&mut opened(w)?.query))
        .on_input_change(|w: &mut Window, _: &mut Tx| {
            if let Some(list) = opened(w) {
                list.at = (!list.query.text.is_empty()).then_some(0);
                list.shown = None;
            }
        })
        .on_key_preview(on_key);
    let (items, entries) = list.groups();
    let rows: El = if items.is_empty() {
        text("No font has that name.").font(ui(T1, STRONG)).color(t.ink_3).px(10.0).pt(10.0).pb(4.0)
    } else {
        let count = items.len();
        col().w_full().growth(GrowthSpec::default()).virtual_rows(
            count,
            LINE,
            |_: &Window, at| row_key(at).into(),
            move |w: &Window, at| match &items[at] {
                Item::Group(label) => {
                    text(*label).font(ui(T1, STRONG)).color(w.theme.ink_3).w_full().px(10.0).pt(10.0).pb(4.0)
                }
                Item::One(index) => match &w.the::<Faces>().0 {
                    Some(list) => one(w, list, &entries[*index], *index),
                    None => el(),
                },
            },
        )
    };
    let rows = fitted(t, "face-rows", col().role("listbox").label("Typeface").w_full().padding(4.0).child(rows));
    let sheet = floating(t, col().key("face-list")).w(width).max_h(460.0).clip_rounded(10.0);
    let sheet = sheet.child(field).child(line(t)).child(rows).busy(list.busy);
    Some(sheet.modal_tx(true, close).anchored_fit(anchor, Side::Bottom, Align::Start, 4.0))
}

/// The button.
pub fn view(w: &Window, target: Target) -> El {
    let t = &w.theme;
    // What is tried out from the list doesn't count here.
    let open_here = w.the::<Faces>().0.as_ref().filter(|list| list.target == target);
    let face = open_here.map_or_else(|| target.look(w).face, |list| list.before.clone());
    let style = TextStyle { family: family(&face), line_height: 32.0, ..TextStyle::new(T4, NORMAL) };
    let key = target.key("face");
    row()
        .key(key)
        .role("button")
        .label(format!("Typeface: {}", face.name()))
        .has_popup(HasPopup::Dialog)
        .expanded(open_here.is_some())
        .focusable(true)
        .press_on_return()
        .w_full()
        .h(34.0)
        .px(10.0)
        .gap(8.0)
        .items_center()
        .radius(R2)
        .clip_y()
        .fill(t.page)
        .hover_fill(t.panel)
        .border(1.0, t.line_strong)
        .child(text(face.name().to_owned()).font(style).color(t.ink).truncate().grow(1.0).a11y_hidden())
        .child(glyph("caret-down", 14.0, t.ink_2))
        .on_press(move |w: &mut Window, tx: &mut Tx| open(w, target, tx))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn installed(name: &str, native: Option<&str>) -> Installed {
        Installed { name: name.into(), native: native.map(Into::into), scale: 1.0, ..Installed::default() }
    }

    fn list(query: &str) -> FaceList {
        FaceList {
            target: Target::Defaults,
            query: TextEdit::new(query),
            at: None,
            shown: None,
            before: Face::default(),
            installed: vec![installed("Georgia", None), installed("SimSun", Some("宋体"))],
            used: own_faces(&[json!({ "name": "Hand" }), json!({ "name": "Georgia" }), json!({ "name": "Hand" })]),
            busy: false,
            trying: Timer::default(),
        }
    }

    fn names(query: &str) -> Vec<String> {
        list(query).groups().1.into_iter().map(|entry| entry.name).collect()
    }

    #[test]
    fn a_font_is_listed_once_where_it_is() {
        let (items, entries) = list("").groups();
        let groups = items.iter().filter_map(|item| if let Item::Group(label) = item { Some(*label) } else { None });
        assert_eq!(groups.collect::<Vec<_>>(), ["Included", "From your other devices", "On this computer"]);
        assert_eq!(entries.len(), 7 + 1 + 2);
        assert_eq!(names("")[7..], ["Hand", "Georgia", "SimSun"]);
    }

    #[test]
    fn a_font_is_found_by_either_of_its_names() {
        assert_eq!(
            (names("geor"), names("宋"), names("nothing")),
            (vec!["Georgia".into()], vec!["SimSun".into()], vec![])
        );
    }
}
