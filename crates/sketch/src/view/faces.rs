//! The list of fonts for texts: those of the drawing tool and of the app, those that came
//! with other notes, and those of this computer. The one under the pointer shows in the
//! selected texts.

use std::time::Duration;

use huangnotes_base::face::{FACES, Face, FontFile, Installed, OwnFace};
use huangnotes_base::fonts::{self as base_fonts, NORMAL, STRONG, T1, T2, T4, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::tasks::{Timer, ms, sleep};
use huangnotes_base::ui::bars::fitted;
use huangnotes_base::ui::{R2, bare_field, floating, line};
use huangnotes_base::{Id, Window, api, attempt, with};
use rune::tok::TextStyle;
use rune::{
    Align, Color, Cx, El, GrowthSpec, HasPopup, Key, KeyEvent, PointerEvent, Side, TextEdit, Tx, col, el, row, text,
};
use serde_json::{Value, json};

use super::bar::aside;
use super::{Does, Open, act, key};
use crate::element::Font;
use crate::fonts;
use crate::scene::Scene;
use crate::state::Sketch;
use crate::style::Change;
use crate::tool::Tool;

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

/// The list while it is open.
pub struct FaceList {
    query: TextEdit,
    /// The line that is marked, and the one that shows in the texts. A search moves the
    /// first without the second.
    at: Option<usize>,
    shown: Option<usize>,
    /// The font in use when the list was opened, if there was only one.
    before: Option<Face>,
    installed: Vec<Installed>,
    used: Vec<OwnFace>,
    busy: bool,
    trying: Timer,
}

fn whole(face: &OwnFace) -> bool {
    !face.files.is_empty()
}

impl FaceList {
    fn groups(&self) -> (Vec<Item>, Vec<Entry>) {
        let words = self.query.text.trim().to_lowercase();
        let fits = |entry: &Entry| {
            let native = entry.native.as_deref().unwrap_or_default();
            entry.name.to_lowercase().contains(&words) || native.to_lowercase().contains(&words)
        };
        let plain = |face: Face| Entry { name: face.name().into(), face, native: None, font: None };
        let own = fonts::offered().map(Face::Own);
        let included = own.chain(FACES.iter().map(Face::Included)).map(plain);
        let here = |name: &str| self.installed.iter().any(|font| font.name == name);
        let elsewhere = self.used.iter().filter(|own| !here(&own.name)).map(|own| plain(Face::Own(own.clone())));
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

fn row_key(id: Id<Sketch>, at: usize) -> String {
    key(id, &format!("face-{at}"))
}

/// The font of a text for a typeface, which is asked for its files before.
async fn bring(face: Face) -> Font {
    if let Face::Own(own) = &face
        && whole(own)
    {
        for _ in 0..100 {
            if !base_fonts::stored(&own.files).is_empty() {
                break;
            }
            sleep(ms(20)).await;
        }
    }
    fonts::add(&face)
}

/// Copies an installed font into the library, if its maker allows it.
async fn take(font: Installed) -> api::Result<OwnFace> {
    let files: Vec<FontFile> = api::call("font.take", json!({ "name": font.name })).await?;
    let own = font.own(files);
    // Windows is content with files that this app can't read.
    for _ in 0..100 {
        if !whole(&own) || !base_fonts::stored(&own.files).is_empty() {
            return Ok(own);
        }
        sleep(ms(20)).await;
    }
    Ok(font.own(Vec::new()))
}

async fn installed() -> api::Result<Vec<Installed>> {
    // A page in a browser isn't told.
    if api::core().desktop() { api::call("font.list", json!({})).await } else { Ok(Vec::new()) }
}

/// Looks for the files of fonts that texts name without them, in other notes and then on
/// this computer.
pub fn find(faces: Vec<OwnFace>) {
    let lacking: Vec<OwnFace> = faces.into_iter().filter(|face| !whole(face)).collect();
    if lacking.is_empty() {
        return;
    }
    huangnotes_base::tasks::spawn(async move {
        let used: Vec<Value> = api::call("font.used", json!({})).await.unwrap_or_default();
        let (used, here) = (own_faces(&used), installed().await.unwrap_or_default());
        for face in lacking {
            let known = used.iter().find(|own| own.name == face.name && whole(own)).cloned();
            let found = match (known, here.iter().find(|font| font.name == face.name)) {
                (Some(known), _) => Some(known),
                (None, Some(font)) => take(font.clone()).await.ok(),
                _ => None,
            };
            if let Some(found) = found {
                fonts::add(&Face::Own(found));
            }
        }
    });
}

impl Sketch {
    fn face_now(&self) -> Option<Face> {
        let now = self.common(|one| Some(one.text()?.font.clone()), self.style.font.clone());
        now.same().map(|font| fonts::face(&font))
    }

    pub(super) fn open_faces(&mut self, id: Id<Self>, tx: &mut Tx) {
        let texts = self.targets().iter().any(|one| one.is_text());
        if !texts && self.tool != Tool::Text {
            return;
        }
        self.ui.faces = Some(FaceList {
            query: TextEdit::new(""),
            at: None,
            shown: None,
            before: self.face_now(),
            installed: Vec::new(),
            used: Vec::new(),
            busy: false,
            trying: Timer::default(),
        });
        self.ui.open = Some(Open::Faces);
        tx.focus_when_shown(key(id, "face-query"), false);
        attempt(async move {
            let here = installed().await?;
            let used: Vec<Value> = api::call("font.used", json!({})).await?;
            with(move |w, tx| {
                let Some(list) = w.get_mut(id).and_then(|sketch| sketch.ui.faces.as_mut()) else { return };
                (list.installed, list.used) = (here, own_faces(&used));
                if list.query.text.is_empty() {
                    let (items, entries) = list.groups();
                    let before = list.before.clone();
                    list.at =
                        entries.iter().position(|entry| before.as_ref().is_some_and(|before| entry.face.same(before)));
                    let row = items.iter().position(|item| matches!(item, Item::One(at) if Some(*at) == list.at));
                    if let Some(row) = row {
                        tx.scroll_center_in_instant(key(id, "face-rows"), row_key(id, row));
                    }
                }
            })
            .await;
            Ok(())
        });
    }

    /// Shows the texts in a font without changing the sketch for good.
    fn try_font(&mut self, font: Font) {
        let origin = self.trying.take().unwrap_or_else(|| (self.scene.copy(), self.style.font.clone()));
        self.scene = origin.0.copy();
        self.restyle_for_now(&Change::Font(font));
        self.trying = Some(origin);
    }

    /// Goes back to the fonts that the texts really have.
    pub(super) fn leave_font(&mut self) {
        if let Some((scene, font)) = self.trying.take() {
            (self.scene, self.style.font) = (scene, font);
        }
    }

    pub(super) fn close_faces(&mut self) {
        if let Some(list) = self.ui.faces.take() {
            list.trying.stop();
        }
        self.leave_font();
        self.ui.open = None;
    }
}

fn close(id: Id<Sketch>, w: &mut Window, tx: &mut Tx) {
    act(id, w, tx, |sketch, _, tx| {
        sketch.close_faces();
        let back = if sketch.writing.is_some() { "text" } else { "canvas" };
        tx.focus(key(id, back), false);
    });
}

/// Marks a line and shows it in the texts, but not every one the pointer passes on its way.
fn look(id: Id<Sketch>, w: &mut Window, at: usize, after: Duration) {
    let Some(list) = w.get_mut(id).and_then(|sketch| sketch.ui.faces.as_mut()) else { return };
    (list.at, list.shown) = (Some(at), Some(at));
    list.trying.set(after, async move {
        let face = with(move |w, _| Some(w.get(id)?.ui.faces.as_ref()?.entry(at)?.face)).await;
        let Some(face) = face else { return };
        let font = bring(face).await;
        with(move |w, _| {
            let Some(sketch) = w.get_mut(id) else { return };
            if sketch.ui.faces.as_ref().is_some_and(|list| list.shown == Some(at) && !list.busy) {
                sketch.try_font(font);
            }
        })
        .await;
    });
}

fn choose(id: Id<Sketch>, w: &mut Window, at: usize) {
    let Some(list) = w.get_mut(id).and_then(|sketch| sketch.ui.faces.as_mut()).filter(|list| !list.busy) else {
        return;
    };
    let Some(entry) = list.entry(at) else { return };
    list.trying.stop();
    list.busy = true;
    attempt(async move {
        let face = match entry.font {
            Some(font) => take(font).await.map(Face::Own),
            None => Ok(entry.face),
        };
        let font = match face {
            Ok(face) => Ok(bring(face).await),
            Err(error) => Err(error),
        };
        let failed = font.as_ref().err().cloned();
        with(move |w, tx| {
            if let Some(sketch) = w.get_mut(id) {
                sketch.leave_font();
                if let Ok(font) = font {
                    sketch.restyle(&Change::Font(font));
                }
            }
            close(id, w, tx);
        })
        .await;
        failed.map_or(Ok(()), Err)
    });
}

fn on_key(id: Id<Sketch>, w: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(list) = w.get(id).and_then(|sketch| sketch.ui.faces.as_ref()) else { return false };
    let (items, entries) = list.groups();
    let (count, now) = (entries.len(), list.at);
    let next = match event.key {
        Key::Down if count > 0 => now.map_or(0, |at| (at + 1) % count),
        Key::Up if count > 0 => now.map_or(count - 1, |at| (at + count - 1) % count),
        Key::Enter => {
            if let Some(at) = now {
                choose(id, w, at);
            }
            return true;
        }
        Key::Escape => {
            close(id, w, tx);
            return true;
        }
        _ => return false,
    };
    look(id, w, next, ms(60));
    if let Some(row) = items.iter().position(|item| matches!(item, Item::One(at) if *at == next)) {
        tx.scroll_into_view_in(key(id, "face-rows"), row_key(id, row));
    }
    true
}

/// How a typeface shows its own name.
fn style(face: &Face) -> TextStyle {
    let name = |own: &OwnFace| fonts::INCLUDED.iter().find(|font| font.name == own.name && !whole(own));
    match face {
        Face::Own(own) if let Some(font) = name(own) => {
            TextStyle { line_height: LINE, ..fonts::style(&Font::Own(font.id), 16.0, 2.0) }
        }
        _ => TextStyle { family: base_fonts::family(face), line_height: LINE, ..TextStyle::new(T4, NORMAL) },
    }
}

fn one(id: Id<Sketch>, w: &Window, list: &FaceList, entry: &Entry, at: usize) -> El {
    let t = &w.theme;
    let marked = list.at == Some(at);
    let used = list.before.as_ref().is_some_and(|before| entry.face.same(before));
    // Fonts have very different heights. The lines have one.
    let style = style(&entry.face);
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
            let shown = w.get(id).and_then(|sketch| sketch.ui.faces.as_ref()?.shown);
            if shown == Some(at) { tx.live_only() } else { look(id, w, at, ms(160)) }
        })
        .on_press(move |w: &mut Window, _: &mut Tx| choose(id, w, at))
        .focusable(false)
}

/// The list, beside the panel.
pub fn popup(id: Id<Sketch>, sketch: &Sketch, w: &Window, _: &mut Cx<Window>) -> Option<El> {
    let list = sketch.ui.faces.as_ref()?;
    let t = &w.theme;
    let field =
        bare_field(t, &list.query, "Search fonts").key(key(id, "face-query")).role("combobox").label("Font family");
    let field = field
        .min_h(40.0)
        .px(14.0)
        .on_edit_opt(move |w: &mut Window| Some(&mut w.get_mut(id)?.ui.faces.as_mut()?.query))
        .on_input_change(move |w: &mut Window, _: &mut Tx| {
            if let Some(list) = w.get_mut(id).and_then(|sketch| sketch.ui.faces.as_mut()) {
                list.at = (!list.query.text.is_empty()).then_some(0);
                list.shown = None;
            }
        })
        .on_key_preview(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| on_key(id, w, event, tx));
    let (items, entries) = list.groups();
    let rows: El = if items.is_empty() {
        text("No font has that name.").font(ui(T1, STRONG)).color(t.ink_3).px(10.0).pt(10.0).pb(4.0)
    } else {
        let count = items.len();
        col().w_full().growth(GrowthSpec::default()).virtual_rows(
            count,
            LINE,
            move |_: &Window, at| row_key(id, at).into(),
            move |w: &Window, at| match &items[at] {
                Item::Group(label) => {
                    text(*label).font(ui(T1, STRONG)).color(w.theme.ink_3).w_full().px(10.0).pt(10.0).pb(4.0)
                }
                Item::One(index) => match w.get(id).and_then(|sketch| sketch.ui.faces.as_ref()) {
                    Some(list) => one(id, w, list, &entries[*index], *index),
                    None => el(),
                },
            },
        )
    };
    let rows = col().role("listbox").label("Font family").w_full().padding(4.0).child(rows);
    let rows = fitted(t, key(id, "face-rows"), rows);
    let sheet = floating(t, col().key(key(id, "face-list"))).w(300.0).max_h(460.0).clip_rounded(10.0);
    let sheet = sheet.child(field).child(line(t)).child(rows).busy(list.busy);
    let sheet = sheet.modal_tx(false, move |w: &mut Window, tx: &mut Tx| close(id, w, tx));
    Some(sheet.anchored_fit(key(id, "face"), Side::Right, Align::Start, 14.0))
}

/// The button in the panel, with the name of the font.
pub fn button(id: Id<Sketch>, sketch: &Sketch, w: &Window) -> El {
    let t = &w.theme;
    // What is tried out from the list doesn't count here.
    let face = match &sketch.ui.faces {
        Some(list) => list.before.clone(),
        None => sketch.face_now(),
    };
    let name = face.as_ref().map_or("Several", Face::name).to_owned();
    let style = face.as_ref().map_or(ui(T2, NORMAL), style);
    let base =
        row().key(key(id, "face")).role("button").label(format!("Font family: {name}")).has_popup(HasPopup::Dialog);
    let base = aside(base.expanded(sketch.ui.faces.is_some()).focusable(true).press_on_return());
    let base = base.w_full().h(34.0).px(10.0).gap(8.0).items_center().radius(R2).clip_y();
    let base = base.fill(t.page).hover_fill(t.panel).border(1.0, t.line_strong);
    let base = base
        .child(text(name).font(style).color(t.ink).truncate().grow(1.0).a11y_hidden())
        .child(glyph("caret-right", 14.0, t.ink_2))
        .does(id, move |sketch, _, tx| sketch.open_faces(id, tx));
    // One that is only on this computer, which its maker doesn't want to be copied.
    let here_only = match &face {
        Some(Face::Own(own)) if !whole(own) && !fonts::INCLUDED.iter().any(|font| font.name == own.name) => Some(own),
        _ => None,
    };
    let note = here_only.map(|own| {
        let other = if own.sans { "Archivo" } else { "Literata" };
        text(format!("It can't be copied. Devices without it show {other}.")).font(ui(T1, NORMAL)).color(t.ink_3).wrap()
    });
    col().w_full().gap(6.0).child(base).children(note)
}

/// What the sketch looks like while a font is only tried out, and the font for new texts.
pub type Trying = Option<(Scene, Font)>;

impl Sketch {
    /// Whether the texts have the same font.
    #[cfg(test)]
    pub(crate) fn has_one_font(&self) -> bool {
        self.common(|one| Some(one.text()?.font.clone()), self.style.font.clone()) != crate::style::Common::Several
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(query: &str) -> FaceList {
        let installed = |name: &str, native: Option<&str>| Installed {
            name: name.into(),
            native: native.map(Into::into),
            scale: 1.0,
            ..Installed::default()
        };
        FaceList {
            query: TextEdit::new(query),
            at: None,
            shown: None,
            before: None,
            installed: vec![installed("Georgia", None), installed("SimSun", Some("宋体"))],
            used: own_faces(&[json!({ "name": "Hand" }), json!({ "name": "Georgia" }), json!({ "name": "Hand" })]),
            busy: false,
            trying: Timer::default(),
        }
    }

    #[test]
    fn a_font_is_listed_once_where_it_is() {
        let (items, entries) = list("").groups();
        let groups = items.iter().filter_map(|item| if let Item::Group(label) = item { Some(*label) } else { None });
        assert_eq!(groups.collect::<Vec<_>>(), ["Included", "From your other devices", "On this computer"]);
        let names: Vec<&str> = entries.iter().map(|entry| &*entry.name).collect();
        assert_eq!(names[..5], ["Excalifont", "Nunito", "Lilita One", "Comic Shanns", "Literata"]);
        assert_eq!(names[names.len() - 3..], ["Hand", "Georgia", "SimSun"]);
        assert_eq!(list("宋").groups().1[0].name, "SimSun");
        assert!(list("Quay").groups().1.is_empty());
    }
}
