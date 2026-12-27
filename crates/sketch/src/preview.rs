//! A sketch as other notes show it, without the tools.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
use std::rc::Rc;

use huangnotes_base::Window;
use rune::{El, col, el, memo, memo::layout_size};
use serde_json::Value;

use crate::fonts;
use crate::format;
use crate::math::Bounds;
use crate::paint::{Eye, Painter};
use crate::pictures::{Pictures, State};
use crate::scene::Scene;
use crate::svg;

/// The highest that a sketch gets in a note.
const HIGHEST: f64 = 420.0;
/// Around it, and between the edge and what is drawn.
const AROUND: f64 = 12.0;
const MARGIN: f64 = 12.0;

struct Drawing {
    scene: Scene,
    pictures: Pictures,
    area: Bounds,
}

impl Drawing {
    fn new(content: &Value) -> Self {
        fonts::learn(content.get("fonts"));
        let mut scene = Scene::new(format::read_all(content.get("elements")));
        scene.paper = "#ffffff".into();
        let live: Vec<_> = scene.live().cloned().collect();
        let area = svg::area(&scene, &live).grown(MARGIN);
        Self { scene, pictures: Pictures::read(content.get("images")), area }
    }

    /// How many of its pictures have come so far.
    fn here(&self) -> usize {
        let files = self.scene.live().filter_map(|one| one.image()?.file.as_ref());
        files.filter(|file| !matches!(self.pictures.state(Some(file)), State::Asked)).count()
    }

    fn draw(&self, zoom: f64, dark: bool) -> El {
        let eye = Eye { scroll: -self.area.start(), zoom };
        let nothing = HashSet::new();
        let painter = Painter::new(&self.scene, &self.pictures, eye, dark, &nothing);
        let (width, height) = (self.area.width() * zoom, self.area.height() * zoom);
        el().size(width as f32, height as f32).children(painter.all(self.area)).inert()
    }
}

/// Sketches that were read before, by the hash of their contents. Notes are drawn with
/// every letter that is typed into them.
fn known(hash: u64, content: &Value) -> Rc<Drawing> {
    thread_local! {
        static KNOWN: RefCell<HashMap<u64, Rc<Drawing>>> = RefCell::default();
    }
    KNOWN.with_borrow_mut(|known| {
        if known.len() > 40 && !known.contains_key(&hash) {
            known.clear();
        }
        known.entry(hash).or_insert_with(|| Rc::new(Drawing::new(content))).clone()
    })
}

/// As large as it was drawn, or smaller if there is no room for that.
pub fn preview(content: &Value, w: &Window) -> El {
    let hash = BuildHasherDefault::<DefaultHasher>::default().hash_one(content);
    let (drawing, key) = (known(hash, content), format!("sketch-picture-{hash:x}"));
    let base = col().key(key.clone()).role("img").label("Sketch").w_full().items_center();
    if drawing.scene.live().next().is_none() {
        return base;
    }
    let area = drawing.area;
    let room = layout_size(&key).map_or(area.width(), |[width, _]| f64::from(width) - 2.0 * AROUND);
    let zoom = (room / area.width()).min((HIGHEST - 2.0 * AROUND) / area.height()).clamp(0.01, 1.0);
    let looks = (zoom.to_bits(), w.theme.dark, rune::text::font_epoch(), drawing.here());
    let dark = w.theme.dark;
    base.padding(AROUND as f32).child(memo("drawing", looks, || drawing.draw(zoom, dark)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use huangnotes_base::testing;
    use rune::Cx;
    use serde_json::json;

    #[test]
    fn a_sketch_fits_into_a_note() {
        fn root(w: &Window, _: &mut Cx<Window>) -> El {
            let one = json!({ "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 976, "height": 176, "strokeWidth": 0 });
            let shown = preview(&json!({ "elements": [one] }), w);
            el().child(col().w(536.0).child(shown).child(preview(&json!({}), w)))
        }
        let rt = testing::open(root, (800.0, 600.0), |_| {});
        // 24 pixels around the thousand that it is wide get lost, so half of it is left.
        let drawn = rt
            .elements()
            .into_iter()
            .map(|one| one.rect)
            .find(|[_, _, w, h]| (*w - 512.0).abs() < 2.0 && (*h - 102.4).abs() < 2.0);
        assert!(drawn.is_some(), "{:?}", rt.elements().iter().map(|one| one.rect).collect::<Vec<_>>());
    }
}
