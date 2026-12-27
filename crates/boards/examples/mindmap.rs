//! A mind map on one page: `cargo run -p huangnotes-boards --example mindmap -- --scene dark --settle --snap map.png`
use huangnotes_base::theme::{Accent, Theme};
use huangnotes_base::ui::{self, help_look};
use huangnotes_base::{Id, Window, fonts, testing};
use huangnotes_boards::mindmap::{self, Mindmap};
use rune::{Cx, El, col, el};
use serde_json::{Value, json};

#[allow(dead_code)]
#[path = "../src/testing/library.rs"]
mod library;

struct Shown {
    map: Id<Mindmap>,
    preview: bool,
}

fn content() -> Value {
    let topic = |id: &str, text: &str, children: Value| json!({ "id": id, "text": text, "children": children });
    let with = |mut topic: Value, more: Value| {
        topic.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        topic
    };
    let people = topic(
        "people",
        "People",
        json!([
            topic(
                "mai",
                "Mai Trần, who pilots the ferry and never sleeps",
                json!([topic("sister", "Her sister Hoa", json!([]))])
            ),
            with(topic("jo", "Jo", json!([])), json!({ "color": 2 })),
            with(topic("old", "The old captain 老船长", json!([])), json!({ "note": "captain" })),
        ]),
    );
    let places = topic(
        "places",
        "Places",
        json!([
            topic(
                "harbour",
                "The harbour",
                json!([topic("pier", "Pier 4", json!([])), topic("crane", "The crane", json!([]))])
            ),
            with(
                topic("island", "The island", json!([topic("x", "Cave", json!([])), topic("y", "Light", json!([]))])),
                json!({ "folded": true })
            ),
        ]),
    );
    let time = topic(
        "time",
        "Time",
        json!([topic("winter", "Winter 1987", json!([])), with(topic("now", "Now", json!([])), json!({ "color": 3 }))]),
    );
    let ideas =
        with(topic("ideas", "Ideas for the ending that nobody expects at all", json!([])), json!({ "color": 1 }));
    json!({ "type": "mindmap", "notes": [], "root": topic("root", "The ferry left without her", json!([
        with(people, json!({ "side": "right" })),
        with(places, json!({ "side": "left" })),
        with(time, json!({ "side": "right" })),
        with(ideas, json!({ "side": "left" })),
    ])) })
}

fn page(w: &Window, cx: &mut Cx<Window>) -> El {
    cx.help_look(help_look(&w.theme));
    let Shown { map, preview } = *w.the::<Shown>();
    let base = col().w_full().h_full().fill(w.theme.page);
    let base = if preview {
        base.items_center().child(el().w(620.0).child(mindmap::preview(&content(), w)))
    } else {
        base.child(mindmap::view(map, w, cx))
    };
    base.children(ui::overlays(w))
}

fn begin(w: &mut Window, dark: bool, content: &Value) {
    fonts::register();
    fonts::load("Archivo SemiBold");
    library::Library::open().note("captain", "The old captain", json!({ "icon": "user" }));
    w.theme = Theme::new(dark, Accent::Pine);
    let map = w.add(Mindmap::new(content, "The ferry", false));
    w.set(Shown { map, preview: false });
}

fn preview(w: &mut Window, dark: bool) {
    begin(w, dark, &content());
    w.the_mut::<Shown>().preview = true;
}

fn main() {
    let mut spec = testing::spec(page, (1100.0, 700.0));
    spec.scenes = &[
        ("light", |w| begin(w, false, &content())),
        ("dark", |w| begin(w, true, &content())),
        ("empty", |w| begin(w, false, &json!({}))),
        ("preview", |w| preview(w, false)),
        ("preview-dark", |w| preview(w, true)),
    ];
    spec.init = || {
        let mut w = Window::new(page);
        begin(&mut w, false, &content());
        w
    };
    rune::App::new(spec).run();
}
