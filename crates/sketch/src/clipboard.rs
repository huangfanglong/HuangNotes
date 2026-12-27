//! Copying and pasting, dropping files on a sketch, and choosing a picture for it. On the
//! clipboard elements are as Excalidraw 0.18 (MIT) puts them there, so that they can go
//! from one to the other.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use huangnotes_base::types::FileInfo;
use huangnotes_base::ui::keys;
use huangnotes_base::{CallError, Id, Window, api, attempt, tasks, with};
use rune::{ClipboardContent, ClipboardImage, FileDialogOptions, Tx};
use serde_json::{Map, Value, json};

use crate::element::{Element, Name};
use crate::export::Part;
use crate::insert::{self, PICTURES, Place, add_bytes, add_files, is_picture};
use crate::math::Point;
use crate::pictures::{Picture, Pictures};
use crate::state::Sketch;
use crate::tool::Tool;
use crate::view::act;
use crate::{base64, embed, fonts, format, shapes, table, text};

/// What elements on the clipboard are called.
const ELEMENTS: &str = "excalidraw/clipboard";
/// The name of the file that a chosen drawing can be in.
const DRAWING: &str = "excalidraw";

/// It was said once that several lines can stay together.
struct ToldOfLines;

/// Pictures as addresses that hold them, with the name that the library has for them.
pub(crate) async fn files_of(pictures: Vec<(Name, Picture)>) -> Value {
    let mut out = Map::new();
    for (id, picture) in pictures {
        if let Ok(bytes) = api::file(&picture.hash, None).await {
            let address = base64::address(&picture.mime, &bytes);
            let file =
                json!({ "id": &*id, "mimeType": picture.mime, "dataURL": address, "created": 1, "hash": picture.hash });
            out.insert(id.to_string(), file);
        }
    }
    Value::Object(out)
}

/// The pictures of what was pasted or dropped, as far as they are in the library.
async fn take_files(files: Option<Value>) -> HashMap<Name, Picture> {
    let mut out = HashMap::new();
    for (id, file) in files.as_ref().and_then(Value::as_object).into_iter().flatten() {
        let text = |name: &str| file.get(name).and_then(Value::as_str).unwrap_or_default();
        let (hash, mime) = (text("hash"), text("mimeType"));
        // It may come from this library, or from another one.
        let known = hash.len() == 64 && api::file(hash, None).await.is_ok();
        let picture = if known {
            Some(Picture { hash: hash.into(), mime: mime.into() })
        } else {
            match base64::file_of(text("dataURL")) {
                Some((mime, bytes)) if mime.starts_with("image/") => {
                    let mime = mime.to_owned();
                    api::store("Picture in a sketch", bytes).await.ok().map(|info| Picture { hash: info.hash, mime })
                }
                _ => None,
            }
        };
        out.extend(picture.map(|picture| (id.as_str().into(), picture)));
    }
    out
}

/// The elements in some JSON, if it is from the clipboard or a file of Excalidraw.
fn elements_of(text: &str) -> Option<(Vec<Rc<Element>>, Option<Value>)> {
    let value: Value = serde_json::from_str(text).ok()?;
    let name = value.get("type").and_then(Value::as_str)?;
    if name != ELEMENTS && name != DRAWING {
        return None;
    }
    value.get("elements").filter(|all| all.is_array())?;
    let elements = format::read_all(value.get("elements"));
    Some((elements, value.get("files").filter(|files| files.is_object()).cloned()))
}

/// Addresses of the pictures in a part of a web page, but nothing if it has none.
fn pictures_in(html: &str) -> Vec<String> {
    let small = html.to_ascii_lowercase();
    let mut out = Vec::new();
    for (at, _) in small.match_indices("<img") {
        let end = small[at..].find('>').map_or(small.len(), |end| at + end);
        let tag = &small[at..end];
        let Some(from) = tag.find("src=") else { continue };
        let value = &html[at + from + 4..end];
        let address = match value.chars().next() {
            Some(quote @ ('"' | '\'')) => value[1..].split(quote).next().unwrap_or_default(),
            _ => value.split_ascii_whitespace().next().unwrap_or_default(),
        };
        if address.starts_with("http") {
            out.push(address.replace("&amp;", "&"));
        }
    }
    out
}

impl Sketch {
    /// What is selected, with its texts and what is in its frames, as text.
    fn written_out(&self) -> (Value, Vec<(Name, Picture)>) {
        let all = self.chosen_company();
        let ids: HashSet<&Name> = all.iter().map(|one| &one.id).collect();
        let free = |one: &Rc<Element>| {
            let mut one = (**one).clone();
            // The frame stays behind if it isn't copied as well.
            one.frame = one.frame.filter(|frame| ids.contains(frame));
            format::write(&one)
        };
        let names = all.iter().filter_map(|one| one.image()?.file.clone());
        let pictures = names.filter_map(|name| Some((name.clone(), self.pictures.0.get(&name)?.clone()))).collect();
        (json!({ "type": ELEMENTS, "elements": all.iter().map(free).collect::<Vec<_>>() }), pictures)
    }

    pub(crate) fn copy(&self, tx: &mut Tx) {
        if self.picked.is_empty() {
            return;
        }
        let (mut content, pictures) = self.written_out();
        if pictures.is_empty() {
            return tx.copy(content.to_string());
        }
        tasks::spawn(async move {
            content["files"] = files_of(pictures).await;
            with(move |_, tx| tx.copy(content.to_string())).await;
        });
    }

    /// The words of what is selected.
    pub(crate) fn copy_words(&self, tx: &mut Tx) {
        let all = self.chosen_company();
        tx.copy(text::words_of(all.iter().map(|one| &**one)));
    }

    /// Copies a picture of what is selected, or of everything.
    pub(crate) fn copy_picture(&self, _: &mut Window) {
        self.copy_as_picture(self.part(true));
    }

    /// The same for what was chosen to be saved.
    pub(crate) fn copy_part(&self, _: &mut Window) {
        self.copy_as_picture(self.part(self.ui.save.picked));
    }

    fn copy_as_picture(&self, part: Part) {
        if part.is_empty() {
            return;
        }
        let how = self.export;
        attempt(async move {
            let png = part.png(&how).await?;
            with(move |w, tx| {
                if let Some(image) = ClipboardImage::from_png(png) {
                    tx.copy_rich(ClipboardContent::default().with_image(image));
                    w.toast("Copied as a picture.");
                }
            })
            .await;
            Ok(())
        });
    }

    pub(crate) fn copy_svg(&self) {
        let part = self.part(true);
        if part.is_empty() {
            return;
        }
        let how = self.export;
        tasks::spawn(async move {
            let svg = part.svg(&how).await;
            with(move |w, tx| {
                tx.copy(svg);
                w.toast("Copied as SVG.");
            })
            .await;
        });
    }

    /// Everything that is here goes, and what is in a file comes.
    fn load(&mut self, scene: &Value, pictures: HashMap<Name, Picture>) {
        let elements = format::read_all(scene.get("elements"));
        let old: Vec<Name> = self.scene.live().map(|one| one.id.clone()).collect();
        for id in old {
            self.scene.change(&id, |one| one.deleted = true);
        }
        self.pictures.0.extend(pictures);
        for one in elements {
            self.scene.put(one);
        }
        let all: Vec<Name> = self.scene.live().map(|one| one.id.clone()).collect();
        let order = self.scene.all().to_vec();
        self.scene.arrange(order, Some(&all.into_iter().collect()));
        if let Some(background) = scene.pointer("/appState/viewBackgroundColor").and_then(Value::as_str) {
            self.background = background.into();
            self.scene.paper = self.background.clone();
        }
        self.pick_nothing();
        self.tool = Tool::Select;
        self.settle();
        self.zoom_to_fit(false, 1.0);
    }
}

/// Takes what is on the clipboard. `plain` keeps words together as one text.
pub fn on_paste(id: Id<Sketch>, w: &mut Window, content: &ClipboardContent, plain: bool, _: &mut Tx) {
    let Some(sketch) = w.get_mut(id).filter(|sketch| !sketch.readonly) else { return };
    let at = sketch.pointed();
    let words = content.text().trim().to_owned();
    let numbers = if plain { None } else { table::read(&words) };
    // Office programs add a picture of a table to the table itself.
    if numbers.is_none() {
        let files: Vec<PathBuf> = content.files().to_vec();
        if !files.is_empty() {
            return take_paths(id, files, at);
        }
        if let Some(image) = content.image() {
            return add_bytes(id, "image/png", image.png().to_vec(), at);
        }
    }
    if let Some((elements, files)) = elements_of(&words) {
        if files.is_none() {
            return sketch.put_elements(elements, HashMap::new(), at, plain);
        }
        tasks::spawn(async move {
            let pictures = take_files(files).await;
            with(move |w, _| {
                if let Some(sketch) = w.get_mut(id) {
                    sketch.put_elements(elements, pictures, at, plain);
                }
            })
            .await;
        });
        return;
    }
    if !plain && words.starts_with("<svg") && words.ends_with("</svg>") {
        return add_bytes(id, "image/svg+xml", words.into_bytes(), at);
    }
    let addresses = content.html().filter(|_| !plain).map(pictures_in).unwrap_or_default();
    if !addresses.is_empty() {
        return fetch(id, addresses, at);
    }
    if let Some(numbers) = numbers {
        sketch.ui.table = Some((numbers, at));
        sketch.ui.open = Some(crate::view::Open::Table);
        return;
    }
    let count = sketch.add_words(&words, at, plain);
    if count > 1 && !plain && !w.has::<ToldOfLines>() {
        w.set(ToldOfLines);
        w.toast(format!("{} keeps the lines together in one text.", keys::write("Mod+Shift+V")));
    }
}

/// Pictures of a part of a web page that was copied.
fn fetch(id: Id<Sketch>, addresses: Vec<String>, at: Point) {
    attempt(async move {
        let mut at = at;
        let mut lost = false;
        for address in addresses {
            match api::call::<FileInfo>("file.fetch", json!({ "url": address })).await {
                Ok(info) => at = insert::put_stored(id, info, at).await,
                Err(_) => lost = true,
            }
        }
        if lost { Err(CallError::new("picture", "A picture on that page couldn't be fetched.")) } else { Ok(()) }
    });
}

/// Files that were dropped or pasted: pictures, or a drawing that takes the place of this one.
fn take_paths(id: Id<Sketch>, paths: Vec<PathBuf>, at: Point) {
    attempt(async move {
        if let [path] = &paths[..]
            && shapes::is_file(path)
        {
            with(move |w, tx| act(id, w, tx, |sketch, w, _| sketch.show_shapes(w, true))).await;
            return shapes::take_file(path).await;
        }
        if let [path] = &paths[..]
            && let Some(scene) = drawing_in(path).await
        {
            let pictures = take_files(scene.get("files").cloned()).await;
            with(move |w, _| {
                if let Some(sketch) = w.get_mut(id) {
                    fonts::learn(scene.get("fonts"));
                    sketch.load(&scene, pictures);
                }
            })
            .await;
            return Ok(());
        }
        let (pictures, others): (Vec<PathBuf>, Vec<PathBuf>) = paths.into_iter().partition(|path| is_picture(path));
        if !pictures.is_empty() {
            add_files(id, pictures, Place::At(at));
        }
        if others.is_empty() {
            Ok(())
        } else {
            Err(CallError::new("file", "Only pictures and drawings can go into a sketch."))
        }
    });
}

/// Reads a file that may be a drawing, beside the window.
async fn drawing_in(path: &Path) -> Option<Value> {
    let end = path.extension()?.to_str()?.to_ascii_lowercase();
    if !["excalidraw", "json", "png", "svg"].contains(&&*end) {
        return None;
    }
    let (reply, answer) = tasks::answer();
    let path = path.to_owned();
    let work = move || reply.send(std::fs::read(path).ok().and_then(|bytes| embed::scene_of(&bytes)));
    rune::task::spawn("drawing", work).ok()?;
    answer.await.flatten()
}

pub fn on_drop(id: Id<Sketch>, w: &mut Window, files: &[PathBuf], tx: &mut Tx) {
    let point = tx.drop_point();
    act(id, w, tx, |sketch, _, _| {
        if !sketch.readonly {
            let at = point
                .map_or_else(|| sketch.pointed(), |at| sketch.eye.to_sketch(crate::math::pt(at.x.into(), at.y.into())));
            take_paths(id, files.to_vec(), at);
        }
    });
}

/// Asks for a picture on the disk, which then goes to where the pointer is pressed.
pub fn choose_picture(id: Id<Sketch>) {
    tasks::spawn(async move {
        with(move |_, tx| {
            let options = FileDialogOptions::new().filter("Pictures", &PICTURES);
            tx.open_file(options, move |w: &mut Window, answer, _| match answer {
                Ok(Some(path)) => add_files(id, vec![path], Place::Hand),
                Ok(None) => {
                    if let Some(sketch) =
                        w.get_mut(id).filter(|sketch| sketch.tool == Tool::Image && sketch.in_hand.is_none())
                    {
                        sketch.tool = Tool::Select;
                    }
                }
                Err(error) => w.fail(&CallError::new("dialog", format!("The files couldn't be shown ({error})."))),
            });
        })
        .await;
    });
}

/// All pictures that a sketch shows, for a file that has the drawing in it.
pub(crate) fn pictures_of(pictures: &Pictures, elements: &[Rc<Element>]) -> Vec<(Name, Picture)> {
    let names = elements.iter().filter_map(|one| one.image()?.file.clone());
    names.filter_map(|name| Some((name.clone(), pictures.0.get(&name)?.clone()))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_in_pages_are_found() {
        let html = r#"<p>Quay</p><IMG alt="a" src="https://example.com/a.png?x=1&amp;y=2"><img src='data:image/png;base64,AA=='>"#;
        assert_eq!(pictures_in(html), ["https://example.com/a.png?x=1&y=2"]);
        assert!(pictures_in("<p>Quay").is_empty());
    }

    #[test]
    fn only_elements_are_taken_for_elements() {
        let one = json!({ "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 10, "height": 10 });
        for (name, count) in [("excalidraw/clipboard", Some(1)), ("excalidraw", Some(1)), ("excalidrawlib", None)] {
            let found = elements_of(&json!({ "type": name, "elements": [one] }).to_string());
            assert_eq!(found.map(|(all, _)| all.len()), count);
        }
        assert!(elements_of("[1, 2]").is_none() && elements_of("words").is_none());
    }
}
