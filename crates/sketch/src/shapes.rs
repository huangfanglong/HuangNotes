//! Shapes that are kept for all sketches, what Excalidraw calls its library. They are settings
//! of the notes, one for each shape, so every device has them.

use std::path::Path;
use std::rc::Rc;

use huangnotes_base::{CallError, Window, api, attempt, time, with};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::chance;
use crate::element::Element;
use crate::export::Part;
use crate::format;
use crate::state::Sketch;

/// The names of the settings begin with this.
pub const SETTING: &str = "shape:";
/// What a file with shapes of Excalidraw says of itself, which is also the end of its name.
const FILE: &str = "excalidrawlib";

type Elements = Vec<Rc<Element>>;

/// Something that was kept.
pub struct Shape {
    pub key: String,
    /// When, in milliseconds. The newest comes first.
    created: i64,
    pub part: Part,
}

/// All of them, once somebody wanted to see them.
#[derive(Default)]
pub struct Shapes(pub Vec<Shape>);

#[derive(Deserialize)]
struct Setting {
    key: String,
    value: Value,
}

impl Setting {
    fn shape(self) -> Option<Shape> {
        let elements = format::read_all(self.value.get("elements"));
        let created = self.value.get("created").and_then(Value::as_i64).unwrap_or_default();
        (!elements.is_empty()).then(|| Shape { key: self.key, created, part: Part::new(elements) })
    }
}

/// Reads them from the library.
async fn read() -> api::Result<()> {
    let all: Vec<Setting> = api::call("setting.list", json!({ "begin": SETTING })).await?;
    with(move |w, _| {
        let mut all: Vec<Shape> = all.into_iter().filter_map(Setting::shape).collect();
        all.sort_by(|a, b| b.created.cmp(&a.created).then_with(|| a.key.cmp(&b.key)));
        w.set(Shapes(all));
    })
    .await;
    Ok(())
}

/// Has them at hand from now on.
pub fn load(w: &mut Window) {
    if !w.has::<Shapes>() {
        w.set(Shapes::default());
        attempt(read());
    }
}

/// Some setting is another one, as when a device has kept something.
pub fn follow(w: &Window, changed: &[String], everything: bool) {
    if w.has::<Shapes>() && (everything || changed.iter().any(|key| key.starts_with(SETTING))) {
        attempt(read());
    }
}

async fn write(key: &str, value: Value) -> api::Result<()> {
    api::call("setting.set", json!({ "key": key, "value": value })).await
}

/// Keeps each of these as a shape, the first one in front.
async fn keep(all: Vec<Elements>) -> api::Result<()> {
    let (now, count) = (time::now(), all.len() as i64);
    for (at, elements) in all.into_iter().enumerate() {
        let elements: Vec<Value> = elements.iter().map(|one| format::write(one)).collect();
        let shape = json!({ "created": now + count - at as i64, "elements": elements });
        write(&format!("{SETTING}{}", chance::id()), shape).await?;
    }
    read().await
}

/// Lets go of one, which can be taken back.
pub fn remove(w: &mut Window, key: &str) {
    let shapes = &mut w.the_mut::<Shapes>().0;
    let Some(at) = shapes.iter().position(|shape| shape.key == key) else { return };
    let shape = shapes.remove(at);
    let elements: Vec<Value> = shape.part.scene.live().map(|one| format::write(one)).collect();
    let (key, before) = (shape.key, json!({ "created": shape.created, "elements": elements }));
    let gone = key.clone();
    attempt(async move { write(&gone, Value::Null).await });
    w.offer("Removed from the shapes.", "Undo", move |_, _| {
        let (key, before) = (key.clone(), before.clone());
        attempt(async move {
            write(&key, before).await?;
            read().await
        });
    });
}

/// The shapes in a file of Excalidraw, in the way that it writes them now or the one before.
fn shapes_in(text: &str) -> Option<Vec<Elements>> {
    let value: Value = serde_json::from_str(text).ok()?;
    if value.get("type").and_then(Value::as_str) != Some(FILE) {
        return None;
    }
    let list = |name: &str| value.get(name).and_then(Value::as_array).cloned().unwrap_or_default();
    let now = list("libraryItems").into_iter().map(|shape| shape["elements"].clone());
    let all = now.chain(list("library")).map(|elements| format::read_all(Some(&elements)));
    Some(all.filter(|elements| !elements.is_empty()).collect())
}

pub fn is_file(path: &Path) -> bool {
    path.extension().is_some_and(|end| end.eq_ignore_ascii_case(FILE))
}

/// Keeps all shapes of a file.
pub async fn take_file(path: &Path) -> api::Result<()> {
    let wrong = |message: &str| CallError::new("file", message);
    let text = std::fs::read_to_string(path).map_err(|_| wrong("The file can't be read."))?;
    let mut all = shapes_in(&text).ok_or_else(|| wrong("There are no shapes in this file."))?;
    let found = all.len();
    all.retain(|elements| !elements.iter().any(|one| one.is_image()));
    let (kept, left) = (all.len(), found - all.len());
    keep(all).await?;
    with(move |w, _| {
        let words = if kept == 1 { "1 shape was added.".into() } else { format!("{kept} shapes were added.") };
        w.toast(if left == 0 { words } else { format!("{words} {left} with pictures were left out.") });
    })
    .await;
    Ok(())
}

impl Sketch {
    /// Keeps what is selected, with its texts, for all sketches.
    pub(crate) fn keep_shape(&self, w: &mut Window) {
        let all = self.chosen_company();
        if all.iter().any(|one| one.is_image()) {
            return w.fail(&CallError::new("shape", "Shapes with pictures can't be kept for other sketches."));
        }
        let here = |name: &crate::element::Name| all.iter().any(|one| one.id == *name);
        let free = all.iter().map(|one| {
            let mut one = (**one).clone();
            one.frame = one.frame.filter(here);
            Rc::new(one)
        });
        let elements: Elements = free.collect();
        load(w);
        attempt(async move {
            keep(vec![elements]).await?;
            with(|w, _| w.toast("Kept. It is among the shapes of every sketch now.")).await;
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_are_found_in_files() {
        let one = json!({ "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 10, "height": 10 });
        let count = |text: Value| shapes_in(&text.to_string()).map(|all| all.iter().map(Vec::len).collect::<Vec<_>>());
        let now = json!({ "type": "excalidrawlib", "version": 2, "libraryItems": [
            { "id": "x", "status": "published", "elements": [one, one] }, { "id": "y", "elements": [] }] });
        assert_eq!(count(now), Some(vec![2]));
        assert_eq!(
            count(json!({ "type": "excalidrawlib", "version": 1, "library": [[one], [one, one]] })),
            Some(vec![1, 2])
        );
        assert_eq!(count(json!({ "type": "excalidraw", "elements": [one] })), None);
        assert_eq!(shapes_in("words").map(|all| all.len()), None);
        assert!(is_file(Path::new("a/Boats.ExcalidrawLib")) && !is_file(Path::new("a/excalidrawlib")));
    }
}
