//! Copying, pasting, and what is dropped on the page.

use std::path::{Path, PathBuf};
use std::time::Duration;

use huangnotes_base::types::{FileInfo, Kind as NoteKind};
use huangnotes_base::{Id, Window, api, outside, tasks, time, with};
use huangnotes_doc::ImportedSource;
use rune::{ClipboardContent, DragAutoScroll, Tx};
use serde_json::json;

use super::act::{move_selected, on};
use super::flow::Under;
use super::text::Text;
use crate::clip::{self, drop_point};
use crate::commands::insert_figures;
use crate::edit::Edit;
use crate::model::{Fragment, Kind, Mark, MarkKind, Marks, Node};

/// The ends of the names of files that a text can show.
const MEDIA: [&str; 18] = [
    "png", "jpg", "jpeg", "gif", "webp", "avif", "svg", "bmp", "mp4", "m4v", "mov", "webm", "mp3", "m4a", "ogg",
    "opus", "wav", "flac",
];

/// How often a page is moved on while something is held at its edge.
const EVERY: Duration = Duration::from_millis(16);

const ONLY_MEDIA: &str = "Only pictures, video and sound can go into a text.";

fn is_media(path: &Path) -> bool {
    let end = path.extension().and_then(|end| end.to_str()).unwrap_or_default().to_ascii_lowercase();
    MEDIA.contains(&end.as_str())
}

/// Takes what is selected to the clipboard, and with `cut` out of the text.
pub(super) fn copy(text: &mut Text, id: Id<Text>, cut: bool, tx: &mut Tx) -> bool {
    let Some(copied) = clip::copy(&text.state) else { return false };
    copied.keep(false);
    tx.copy_rich(ClipboardContent::new(copied.text).with_html(copied.html));
    if cut && !text.is_readonly() {
        text.run(id, tx, |e| {
            e.begin().delete_selection();
            true
        });
    }
    true
}

/// Office programs add a picture of the text to the text itself.
fn has_text(html: &str) -> bool {
    let html = html.to_ascii_lowercase();
    ["<p", "<div", "<table", "<li", "<h1", "<h2", "<h3", "<h4", "<h5", "<h6"].iter().any(|tag| {
        html.match_indices(tag).any(|(at, _)| !html[at + tag.len()..].starts_with(|c: char| c.is_ascii_alphanumeric()))
    })
}

pub(super) fn on_paste(id: Id<Text>, w: &mut Window, content: &ClipboardContent, plain: bool, tx: &mut Tx) {
    let Some(text) = w.get(id).filter(|text| !text.is_readonly()) else { return };
    let doc = text.state.doc();
    let at = text.state.selection().from(doc);
    let in_code = doc.resolve(at).parent().kind() == Kind::CodeBlock;
    if !in_code && !plain && !content.html().is_some_and(has_text) {
        if !content.files().is_empty() {
            return add_files(id, w, content.files(), None);
        }
        if let Some(picture) = content.image() {
            let bytes = picture.png().to_vec();
            // A pasted screenshot comes without a name.
            let name = format!("Picture {}.png", time::date_time(time::now()).replace(':', "."));
            tasks::spawn(async move {
                match api::store(&name, bytes).await {
                    Ok(file) => put(id, vec![file], None).await,
                    Err(error) => with(move |w, _| w.fail(&error)).await,
                }
            });
            return;
        }
    }
    let Some((found, foreign)) = clip::read(&text.state, at, content.text(), content.html(), plain) else { return };
    let code = found.slice.content.first().filter(|_| found.code).cloned();
    on(id, w, |text, _| {
        text.run(id, tx, |e| clip::paste(e, &found.slice, foreign));
        for (name, source) in found.pictures {
            fetch(id, text, &name, Some(source));
        }
    });
    if let Some(code) = code {
        ask_language(id, code, 0, tx);
    }
}

/// Asks the clipboard in which language the code is that was just pasted. The answer comes a
/// moment later.
fn ask_language(id: Id<Text>, code: Node, name: usize, tx: &mut Tx) {
    let Some(name_there) = clip::WEB_DATA.get(name) else { return };
    tx.read_clipboard_format(*name_there, move |w: &mut Window, data, tx| match data {
        Some(data) => {
            if let Some(language) = clip::language(&data) {
                on(id, w, |text, _| name_language(text, &code, &language));
            }
        }
        None => ask_language(id, code, name + 1, tx),
    });
}

/// Notes the language of a block of code, the one of these closest to the caret.
fn name_language(text: &mut Text, code: &Node, language: &str) {
    let head = text.state.selection().head(text.state.doc());
    let mut found: Option<usize> = None;
    text.state.doc().descendants(&mut |node, pos, _| {
        let nearer = found.is_none_or(|found| pos.abs_diff(head) < found.abs_diff(head));
        if nearer && node == code {
            found = Some(pos);
        }
        !node.kind().is_textblock()
    });
    let Some(pos) = found.filter(|_| !text.is_readonly()) else { return };
    let mut edit = text.state.edit();
    edit.outside().set_attrs(pos, &json!({ "language": language }));
    text.state.apply(edit);
    text.noticed();
}

/// Pastes what the clipboard holds, for a menu.
pub(super) fn paste_now(id: Id<Text>, plain: bool, tx: &mut Tx) {
    tx.read_clipboard(move |w: &mut Window, content, tx| on_paste(id, w, content, plain, tx));
}

/// Stores files of the disk and puts them into the text.
pub(super) fn add_files(id: Id<Text>, w: &mut Window, files: &[PathBuf], at: Option<usize>) {
    let media: Vec<PathBuf> = files.iter().filter(|path| is_media(path)).cloned().collect();
    if media.len() < files.len() {
        w.toasts.show(ONLY_MEDIA.into(), None, true);
    }
    tasks::spawn(async move {
        let mut added = Vec::new();
        // One by one, so that the others are there even if one can't be read.
        for path in media {
            match api::call::<Vec<FileInfo>>("file.add", json!({ "paths": [path] })).await {
                Ok(files) => added.extend(files),
                Err(error) => with(move |w, _| w.fail(&error)).await,
            }
        }
        put(id, added, at).await;
    });
}

/// Puts stored files into the text, with room to go on writing below.
pub(super) async fn put(id: Id<Text>, files: Vec<FileInfo>, at: Option<usize>) {
    let figures: Vec<Node> = files.iter().filter_map(clip::figure).collect();
    let others = figures.len() < files.len();
    with(move |w, tx| {
        if others {
            w.toasts.show(ONLY_MEDIA.into(), None, true);
        }
        on(id, w, |text, _| text.run(id, tx, |e| insert_figures(e.begin(), figures, at)));
    })
    .await;
}

/// Gets a picture of a pasted page and puts the stored file in its place.
pub(super) fn fetch(id: Id<Text>, text: &mut Text, name: &str, source: Option<ImportedSource>) {
    if text.is_readonly() || !text.fetching.insert(name.to_owned()) {
        return;
    }
    let name = name.to_owned();
    tasks::spawn(async move {
        let file = match source {
            Some(ImportedSource::Bytes(bytes)) => api::store("Pasted picture", bytes).await,
            _ => {
                let address = name.strip_prefix(clip::FETCH).unwrap_or_default();
                api::call::<FileInfo>("file.fetch", json!({ "url": address })).await
            }
        };
        let file = file.ok();
        with(move |w, _| {
            on(id, w, |text, w| {
                text.fetching.remove(&name);
                let mut edit = text.state.edit();
                exchange(edit.outside(), &name, file.as_ref());
                if edit.changed() {
                    text.state.apply(edit);
                    text.noticed();
                }
                if file.is_none() {
                    w.toasts.show("A picture on that page couldn’t be fetched.".into(), None, true);
                }
            });
        })
        .await;
    });
}

fn exchange(e: &mut Edit, name: &str, file: Option<&FileInfo>) {
    let mut places = Vec::new();
    e.doc.descendants(&mut |node, pos, _| {
        if node.kind() == Kind::Figure && node.attrs().text("file") == name {
            places.push((pos, node.clone()));
        }
        true
    });
    for (pos, node) in places.into_iter().rev() {
        match file {
            Some(file) => {
                let mut attrs = node.attrs().value();
                attrs["file"] = json!(file.hash);
                (attrs["width"], attrs["height"]) = (json!(file.width), json!(file.height));
                e.set_attrs(pos, &attrs);
            }
            None => e.delete(pos, pos + node.size()),
        }
    }
}

/// A note that is held over the page.
#[derive(Clone, Debug)]
pub struct Dragged {
    pub id: String,
    pub title: String,
    pub kind: NoteKind,
}

impl Text {
    /// Shows where something would go that is held over the page, in the window.
    pub fn hold_over(&mut self, at: Option<(f32, f32)>) {
        self.drop = at.and_then(|(x, y)| self.place_at(x - self.place.x, y - self.place.y));
    }

    /// Goes on with the page while something is held near its upper or lower edge.
    pub(super) fn drift(&mut self, id: Id<Self>, tx: &mut Tx) {
        let Some((x, y)) = self.held else { return };
        let sight = self.sight();
        let speed = DragAutoScroll::default().speed(y, sight.y, sight.bottom());
        if speed == 0.0 {
            return self.drifting.stop();
        }
        tx.scroll_by_f64(self.key(), None, Some(f64::from(speed * EVERY.as_secs_f32())));
        self.drifting.set(EVERY, async move {
            with(move |w, tx| {
                let Some(text) = w.get_mut(id).filter(|text| text.held.is_some()) else { return };
                text.drop = text.place_at(x - text.place.x, y - text.place.y);
                text.drift(id, tx);
            })
            .await;
        });
    }

    /// Where a point of the page is in the text.
    pub(super) fn place_at(&self, x: f32, y: f32) -> Option<usize> {
        let flow = self.flow.borrow();
        let gutter = flow.frame()?.gutter;
        match flow.hit(x - gutter, y) {
            Some(Under::Text { pos, .. } | Under::Node(pos)) => Some(pos),
            None => Some(self.state.doc().content().size()),
        }
    }

    /// Puts notes in where they were let go. Sheets and drawings are shown, others linked.
    pub fn drop_notes(&mut self, id: Id<Self>, notes: &[Dragged], tx: &mut Tx) {
        let Some(at) = self.drop.take().filter(|_| !self.is_readonly()) else { return };
        let nodes = notes.iter().map(|note| match note.kind {
            NoteKind::Sheet | NoteKind::Mindmap | NoteKind::Sketch | NoteKind::Map => {
                Node::with(Kind::NoteEmbed, &json!({ "note": note.id }), Fragment::default())
            }
            _ => {
                let title = if note.title.is_empty() { "Untitled" } else { &note.title };
                let link = Mark::with(MarkKind::Link, &json!({ "href": format!("note:{}", note.id) }));
                Node::text_with(title.into(), Marks::default().add(&link))
            }
        });
        let nodes: Vec<Node> = nodes.collect();
        self.run(id, tx, |e| {
            e.begin();
            for node in nodes.into_iter().rev() {
                e.insert_nodes(at, at, vec![node]);
            }
            true
        });
        tx.focus(self.key(), false);
    }
}

pub(super) fn on_drop_files(id: Id<Text>, w: &mut Window, files: &[PathBuf], tx: &mut Tx) {
    let Some(text) = w.get_mut(id) else { return };
    let at = tx.drop_point().and_then(|point| text.place_at(point.x, point.y)).or(text.drop);
    (text.drop, text.held) = (None, None);
    // Below the paragraph on which they were let go.
    let at = at.map(|at| {
        let place = text.state.doc().resolve(at);
        if place.depth() > 0 { place.after(1) } else { at }
    });
    if !text.is_readonly() {
        add_files(id, w, files, at);
    }
}

pub(super) fn on_drop_words(id: Id<Text>, w: &mut Window, words: &str, tx: &mut Tx) {
    let html = outside::dropped();
    on(id, w, |text, _| {
        let at = tx.drop_point().and_then(|point| text.place_at(point.x, point.y)).or(text.drop);
        (text.drop, text.held) = (None, None);
        let Some(at) = at.filter(|_| !text.is_readonly()) else { return };
        let lent = text.lent.take();
        if lent.is_some_and(|name| html.as_deref().is_some_and(|html| clip::is_named(html, &name))) {
            let copy = tx.mods().ctrl || tx.mods().alt;
            text.run(id, tx, |e| move_selected(e.begin(), at, copy));
        } else if let Some((found, foreign)) = clip::read(&text.state, at, words, html.as_deref(), false) {
            let at = drop_point(text.state.doc(), at, &found.slice);
            text.run(id, tx, |e| clip::put(e.begin(), at, &found.slice, foreign));
            for (name, source) in found.pictures {
                fetch(id, text, &name, Some(source));
            }
        }
        tx.focus(text.key(), false);
    });
}
