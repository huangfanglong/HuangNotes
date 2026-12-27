//! A graph on one page: `cargo run -p huangnotes-boards --example connections -- --scene dark --settle --snap graph.png`
use huangnotes_base::theme::{Accent, Theme};
use huangnotes_base::ui::{self, help_look};
use huangnotes_base::{Id, Window, fonts, testing};
use huangnotes_boards::Host;
use huangnotes_boards::connections::{self, Connections};
use rune::{Cx, El, col};
use serde_json::json;

#[allow(dead_code)]
#[path = "../src/testing/library.rs"]
mod library;

struct Shown(Id<Connections>);

fn page(w: &Window, cx: &mut Cx<Window>) -> El {
    cx.help_look(help_look(&w.theme));
    let base = col().w_full().h_full().fill(w.theme.page).child(connections::view(w.the::<Shown>().0, w, cx));
    base.children(ui::overlays(w))
}

fn fill(library: &library::Library) {
    let notes = [
        ("mai", "Mai Trần", json!({ "icon": "user", "color": "ink", "words": 2400 })),
        ("jo", "Jo", json!({ "icon": "user", "words": 900 })),
        ("hoa", "Hoa", json!({ "words": 300 })),
        ("ferry", "The ferry left without her", json!({ "kind": "book", "words": 84000 })),
        ("night", "The night at the harbour", json!({ "words": 5200 })),
        ("harbour", "Harbour", json!({ "color": "oxblood", "words": 640 })),
        ("island", "The island", json!({ "words": 120 })),
        ("winter", "Winter 1987", json!({ "words": 60 })),
        ("secret", "What Mai doesn't know", json!({ "locked": true })),
        ("captain", "The old captain", json!({ "words": 1500 })),
        ("map", "Who knows whom", json!({ "kind": "map" })),
        ("light", "Lighthouse", json!({ "words": 210 })),
    ];
    for (id, title, more) in notes {
        library.note(id, title, more);
    }
    library.relation("mai", "jo", "sister of").relation("mai", "jo", "owes money to").relation(
        "jo",
        "captain",
        "works for",
    );
    library.relation("mai", "harbour", "lives at").relation("captain", "island", "");
    library
        .link("night", "mai")
        .link("night", "harbour")
        .link("winter", "night")
        .link("mai", "hoa")
        .link("mai", "secret");
    library.link("map", "mai").link("light", "island").link("hoa", "winter");
    library.inside("ferry", "night").inside("ferry", "mai").inside("ferry", "map").inside("harbour", "light");
}

fn begin(w: &mut Window, dark: bool, note: &str) {
    fonts::register();
    fonts::load("Archivo SemiBold");
    let library = library::Library::open();
    fill(&library);
    library.note("alone", "A note on its own", json!({}));
    w.theme = Theme::new(dark, Accent::Pine);
    let graph = w.add(Connections::new(note));
    w.set(Shown(graph));
    let centre = |w: &mut Window, note: &str, _: &mut rune::Tx| connections::centre(w.the::<Shown>().0, w, note);
    w.set(Host::new(|_, _, _, _| {}, centre));
}

fn main() {
    let mut spec = testing::spec(page, (1100.0, 700.0));
    spec.scenes = &[
        ("light", |w| begin(w, false, "mai")),
        ("dark", |w| begin(w, true, "mai")),
        ("alone", |w| begin(w, false, "alone")),
    ];
    spec.init = || {
        let mut w = Window::new(page);
        begin(&mut w, false, "mai");
        w
    };
    rune::App::new(spec).run();
}
