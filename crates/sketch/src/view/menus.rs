//! The menu of the sketch, and the one at the pointer.

use huangnotes_base::ui::menu::{At, Entry, Item};
use huangnotes_base::{Id, Window};
use rune::{PointerEvent, Tx};

use super::colours::For;
use super::{act, key, keys};
use crate::clipboard;
use crate::math::pt;
use crate::select::Among;
use crate::state::Sketch;

fn item(
    id: Id<Sketch>,
    label: &str,
    keys: Option<&str>,
    run: impl Fn(&mut Sketch, &mut Window, &mut Tx) + 'static,
) -> Item {
    Item::new(label).shortcut(keys).run(move |w, tx| act(id, w, tx, &run))
}

/// Groups of items with a line between them. Empty ones leave nothing behind.
fn grouped(groups: Vec<Vec<Item>>) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for group in groups.into_iter().filter(|group| !group.is_empty()) {
        if !out.is_empty() {
            out.push(Entry::Line);
        }
        out.extend(group.into_iter().map(Entry::Item));
    }
    out
}

impl Sketch {
    /// What can be switched on and off.
    fn switches(&self, id: Id<Self>) -> Vec<Item> {
        let mut all =
            vec![item(id, "Grid", Some("Mod+'"), |sketch, _, _| sketch.grid = !sketch.grid).checked(self.grid)];
        if !self.readonly {
            all.push(
                item(id, "Snap to other elements", Some("Alt+S"), |sketch, _, _| sketch.snap = !sketch.snap)
                    .checked(self.snap),
            );
        }
        all.push(
            item(id, "Only the canvas", Some("Alt+Z"), |sketch, _, _| sketch.ui.zen = !sketch.ui.zen)
                .checked(self.ui.zen),
        );
        let numbers =
            item(id, "Size and place in numbers", Some("Alt+/"), |sketch, _, _| sketch.ui.numbers = !sketch.ui.numbers);
        all.push(numbers.checked(self.ui.numbers));
        all
    }
}

/// The menu in the corner.
pub fn main(id: Id<Sketch>, sketch: &Sketch, at: At, w: &mut Window, tx: &mut Tx) {
    let empty = sketch.scene.live().next().is_none();
    let first = vec![
        item(id, "Save as a picture…", Some("Mod+Shift+E"), move |sketch, _, tx| sketch.open_save(id, tx))
            .icon("export")
            .off(empty),
        item(id, "Find in this sketch…", Some("Mod+F"), move |sketch, _, tx| sketch.open_search(id, tx))
            .icon("magnifying-glass"),
    ];
    let mut second = Vec::new();
    if !sketch.readonly {
        second.push(
            item(id, "Colour of the canvas…", None, move |sketch, _, tx| sketch.open_colours(id, For::Canvas, tx))
                .icon("palette"),
        );
        let clear = item(id, "Clear the canvas…", Some("Mod+Delete"), move |_, _, _| keys::ask_to_clear(id));
        second.push(clear.icon("trash").danger().off(empty));
    }
    let entries = grouped(vec![first, sketch.switches(id), second]);
    w.open_menu_for(key(id, "canvas"), at, entries, tx);
}

/// The menu at the pointer: for what is there, or for the canvas.
pub fn on_canvas(id: Id<Sketch>, sketch: &mut Sketch, at: &PointerEvent, w: &mut Window, tx: &mut Tx) {
    let place = pt(at.x.into(), at.y.into());
    let p = sketch.eye.to_sketch(place);
    sketch.ui.at = Some(place);
    if sketch.multi.is_some() {
        return sketch.finish_line(false, sketch.ui.keys);
    }
    if sketch.writing.is_some() {
        sketch.end_writing(false);
    }
    let hit = sketch.hit_preferring(p, Among { labels: false, locked: true }, true);
    if let Some(hit) = &hit
        && !sketch.picked.contains(&hit.id)
        && !sketch.readonly
    {
        sketch.pick([hit.id.clone()]);
    }
    let on_element = hit.is_some() || sketch.in_common_box(p);
    let entries = if on_element && !sketch.readonly { for_elements(id, sketch) } else { for_canvas(id, sketch) };
    let at = At::Point(at.window_x, at.window_y);
    w.open_menu_for(key(id, "canvas"), at, entries, tx);
}

fn as_picture(id: Id<Sketch>) -> Vec<Item> {
    vec![
        item(id, "Copy as a picture", Some("Shift+Alt+C"), |sketch, w, _| sketch.copy_picture(w)).icon("image"),
        item(id, "Copy as SVG", None, |sketch, _, _| sketch.copy_svg()),
    ]
}

fn paste(id: Id<Sketch>) -> Item {
    Item::new("Paste").shortcut(Some("Mod+V")).run(move |_, tx| {
        tx.read_clipboard(move |w: &mut Window, content, tx| clipboard::on_paste(id, w, content, false, tx));
    })
}

fn for_canvas(id: Id<Sketch>, sketch: &Sketch) -> Vec<Entry> {
    let empty = sketch.scene.live().next().is_none();
    let pictures = if empty { Vec::new() } else { as_picture(id) };
    if sketch.readonly {
        return grouped(vec![pictures, sketch.switches(id)]);
    }
    let mut picks = vec![item(id, "Select everything", Some("Mod+A"), |sketch, _, _| sketch.pick_all()).off(empty)];
    if sketch.has_locked() {
        picks.push(item(id, "Unlock everything", None, |sketch, _, _| sketch.unlock_all()));
    }
    grouped(vec![vec![paste(id)], pictures, picks, sketch.switches(id)])
}

fn for_elements(id: Id<Sketch>, sketch: &Sketch) -> Vec<Entry> {
    let chosen = sketch.chosen();
    let single = if let [one] = &chosen[..] { Some(one) } else { None };
    let frames = !chosen.is_empty() && chosen.iter().all(|one| one.is_frame());
    let clip = vec![
        item(id, "Cut", Some("Mod+X"), |sketch, _, tx| {
            sketch.copy(tx);
            sketch.delete_picked();
        })
        .icon("scissors"),
        item(id, "Copy", Some("Mod+C"), |sketch, _, tx| sketch.copy(tx)).icon("copy"),
        paste(id),
    ];
    let mut framing = Vec::new();
    if frames {
        framing.push(item(id, "Select what is in the frame", None, |sketch, _, _| sketch.pick_in_frame()));
        framing.push(item(id, "Take everything out of the frame", None, |sketch, _, _| sketch.empty_frame()));
        if let Some(frame) = single {
            let frame = frame.id.clone();
            framing.push(item(id, "Rename the frame", Some("Enter"), move |sketch, w, tx| {
                sketch.begin_naming(&frame);
                sketch.look_at_writing(id, w, tx);
            }));
        }
    } else if !chosen.iter().any(|one| one.is_frame()) {
        framing.push(
            item(id, "Wrap selection in frame", None, |sketch, _, _| sketch.wrap_in_frame()).icon("frame-corners"),
        );
    }
    let mut shape = Vec::new();
    if single.is_some_and(|one| one.is_image() && !one.locked) {
        shape.push(item(id, "Crop", Some("Enter"), |sketch, _, _| sketch.begin_cropping()).icon("crop"));
    }
    if single.is_some_and(|one| one.is_linear() && !one.is_elbow()) {
        shape.push(
            item(id, "Change the points", Some("Mod+Enter"), |sketch, _, _| sketch.open_line(true))
                .icon("bezier-curve"),
        );
    }
    let mut copies = as_picture(id);
    if sketch.chosen_company().iter().any(|one| one.is_text()) {
        copies.push(item(id, "Copy the words", None, |sketch, _, tx| sketch.copy_words(tx)));
    }
    let mut clip = clip;
    clip.push(Item::new("Copy as").items(grouped(vec![copies])));
    let styles = vec![
        item(id, "Copy the style", Some("Mod+Alt+C"), |sketch, w, _| sketch.copy_style(w)),
        item(id, "Paste the style", Some("Mod+Alt+V"), |sketch, w, _| sketch.paste_style(w)),
    ];
    let mut groups = vec![Item::new("Style").icon("palette").items(grouped(vec![styles]))];
    if sketch.can_group() {
        groups.push(item(id, "Group", Some("Mod+G"), |sketch, _, _| sketch.group()));
    }
    if !sketch.groups.is_empty() {
        groups.push(item(id, "Ungroup", Some("Mod+Shift+G"), |sketch, _, _| sketch.ungroup()));
    }
    let mut texts = Vec::new();
    if sketch.has_narrow_text() {
        texts.push(item(id, "Text as wide as it needs", None, |sketch, _, _| sketch.fit_texts()));
    }
    if sketch.can_unbind_text() {
        texts.push(item(id, "Take the text out of the shape", None, |sketch, _, _| sketch.unbind_text()));
    }
    if sketch.text_and_shape().is_some() {
        texts.push(item(id, "Put the text into the shape", None, |sketch, _, _| sketch.bind_text()));
    }
    if sketch.only_texts() {
        texts.push(item(id, "Put a shape around the text", None, |sketch, _, _| sketch.wrap_texts()));
    }
    let layers = vec![
        item(id, "Send backward", Some("Mod+["), |sketch, _, _| sketch.shift(false, false)),
        item(id, "Bring forward", Some("Mod+]"), |sketch, _, _| sketch.shift(true, false)),
        item(id, "Send to back", Some("Mod+Shift+["), |sketch, _, _| sketch.shift(false, true)),
        item(id, "Bring to front", Some("Mod+Shift+]"), |sketch, _, _| sketch.shift(true, true)),
    ];
    let flips = vec![
        item(id, "Flip horizontally", Some("Shift+H"), |sketch, _, _| sketch.flip(true)).icon("flip-horizontal"),
        item(id, "Flip vertically", Some("Shift+V"), |sketch, _, _| sketch.flip(false)).icon("flip-vertical"),
    ];
    let locked = sketch.is_locked();
    let mut rest = Vec::new();
    if let Some(one) = single {
        let label = if one.link.is_some() { "Change the link" } else { "Add a link" };
        rest.push(item(id, label, Some("Mod+K"), move |sketch, _, tx| sketch.open_link(id, tx)).icon("link-simple"));
    }
    if sketch.aim_of_link().is_some() {
        rest.push(item(id, "Copy a link to it", None, |sketch, w, tx| sketch.copy_link(w, tx)));
    }
    rest.push(item(id, "Keep for all sketches", None, |sketch, w, _| sketch.keep_shape(w)).icon("shapes"));
    rest.push(item(id, "Duplicate", Some("Mod+D"), |sketch, _, _| sketch.duplicate()));
    let (label, icon) = if locked { ("Unlock", "lock-simple-open") } else { ("Lock", "lock-simple") };
    rest.push(item(id, label, Some("Mod+Shift+L"), move |sketch, _, _| sketch.lock(!locked)).icon(icon));
    let delete = item(id, "Delete", Some("Delete"), |sketch, _, _| sketch.delete_picked()).icon("trash").danger();
    if locked {
        // Nothing else can be done with what is locked.
        return grouped(vec![vec![
            item(id, "Unlock", Some("Mod+Shift+L"), |sketch, _, _| sketch.lock(false)).icon("lock-simple-open"),
        ]]);
    }
    groups.insert(1, Item::new("Arrange").icon("rows").items(grouped(vec![layers, flips])));
    grouped(vec![clip, framing, shape, groups, texts, rest, vec![delete]])
}
