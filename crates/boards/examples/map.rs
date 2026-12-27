//! A relation map on one page: `cargo run -p huangnotes-boards --example map -- --scene dark --settle --snap map.png`
use huangnotes_base::theme::{Accent, Theme};
use huangnotes_base::ui::{self, help_look};
use huangnotes_base::{Id, Window, fonts, testing};
use huangnotes_boards::map::{self, RelationMap};
use rune::{Cx, El, col};
use serde_json::{Value, json};

#[allow(dead_code)]
#[path = "../src/testing/library.rs"]
mod library;
#[path = "../src/testing/png.rs"]
mod png;

struct Shown(Id<RelationMap>);

/// A portrait, as far as a few colours can be one.
fn portrait() -> Vec<u8> {
    png::png(120, 180, |x, y| {
        let (dx, dy) = (x - 60.0, y - 58.0);
        if dx * dx + dy * dy * 0.7 < 1100.0 {
            [214, 178, 150]
        } else if y > 100.0 && dx.abs() < (y - 96.0) * 1.3 + 14.0 {
            [62, 78, 92]
        } else {
            [150 + (y / 3.0) as u8, 170 + (y / 4.0) as u8, 178]
        }
    })
}

fn content() -> Value {
    json!({ "type": "map", "notes": [], "places": [
        { "note": "mai", "x": -260, "y": -60 }, { "note": "jo", "x": 60, "y": -130 },
        { "note": "ferry", "x": 40, "y": 110 }, { "note": "gone", "x": 330, "y": 20 },
        { "note": "long", "x": -250, "y": 170 }],
        "texts": [{ "id": "t", "x": 240, "y": -190, "text": "The harbour" }] })
}

fn page(w: &Window, cx: &mut Cx<Window>) -> El {
    cx.help_look(help_look(&w.theme));
    let base = col().w_full().h_full().fill(w.theme.page).child(map::view(w.the::<Shown>().0, w, cx));
    base.children(ui::overlays(w))
}

fn begin(w: &mut Window, dark: bool, content: &Value) {
    fonts::register();
    fonts::load("Archivo SemiBold");
    let library = library::Library::open();
    library
        .note("mai", "Mai Trần", json!({ "cover": "face", "icon": "user" }))
        .note("jo", "Jo", json!({ "color": "oxblood" }))
        .note("ferry", "The ferry left without her", json!({ "kind": "book" }))
        .note("long", "The night in which nobody at the harbour said a word about it", json!({ "locked": false }));
    library
        .relation("mai", "jo", "sister of")
        .relation("jo", "mai", "owes money to")
        .relation("mai", "ferry", "missed");
    library.relation("jo", "ferry", "").relation("long", "mai", "is told by");
    library.picture("face", portrait());
    w.theme = Theme::new(dark, Accent::Pine);
    let map = w.add(RelationMap::new(content, "The ferry", false));
    w.set(Shown(map));
}

fn main() {
    let mut spec = testing::spec(page, (1100.0, 700.0));
    spec.scenes = &[
        ("light", |w| begin(w, false, &content())),
        ("dark", |w| begin(w, true, &content())),
        ("empty", |w| begin(w, false, &json!({}))),
    ];
    spec.init = || {
        let mut w = Window::new(page);
        begin(&mut w, false, &content());
        w
    };
    rune::App::new(spec).run();
}
