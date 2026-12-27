//! The properties of a note, by what it is.

use huangnotes_base::fonts::{NORMAL, T2, numeral, ui};
use huangnotes_base::theme::Cloth;
use huangnotes_base::time::date_time;
use huangnotes_base::types::{Crumb, Kind, Status};
use huangnotes_base::ui::{R1, labelled, line as rule};
use huangnotes_base::words::number;
use huangnotes_base::{Id, Window};
use rune::{Cx, El, Tx, col, row, text};
use serde_json::{Value, json};

use crate::editors::Editor;
use crate::files::open_outside;
use crate::state::library::one;
use crate::state::session::{self, Session};
use crate::state::workspace::{Open, open as open_note, workspace};
use crate::views::lines::{self, Lines};
use crate::views::note::SCENE_BREAK;
use crate::views::parts::{field, link, name, pressable, select, swatch, toggle};

pub struct Details {
    session: Id<Session>,
    lines: Id<Lines>,
}

const LANGUAGES: [(&str, &str); 10] = [
    ("en", "English"),
    ("vi", "Tiếng Việt"),
    ("zh-Hans", "简体中文"),
    ("zh-Hant", "繁體中文"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("pt", "Português"),
];

pub fn open(w: &mut Window, session: Id<Session>) -> Id<Details> {
    let lines = w.add(Lines::default());
    w.add(Details { session, lines })
}

pub fn close(w: &mut Window, id: Id<Details>) {
    if let Some(details) = w.remove(id) {
        w.remove(details.lines);
    }
}

/// Names of properties that are plain text, and the field for each.
const TEXTS: [&str; 6] = ["subtitle", "author", "description", "synopsis", "pointOfView", "storyTime"];
const LISTS: [&str; 2] = ["tags", "aliases"];

/// A whole number out of what somebody typed.
pub fn whole(words: &str) -> u64 {
    words.chars().filter(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)
}

/// The items of a line, separated by commas, each once.
fn items(words: &str) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for item in words.split(',').map(str::trim).filter(|item| !item.is_empty()) {
        if !all.iter().any(|known| known == item) {
            all.push(item.into());
        }
    }
    all
}

pub fn follow(w: &mut Window, id: Id<Details>) {
    let Some((details, session)) = w.get(id).and_then(|details| Some((details, w.get(details.session)?))) else {
        return;
    };
    let (lines, meta) = (details.lines, &session.meta);
    let mut all: Vec<(&str, String)> =
        TEXTS.iter().map(|name| (*name, meta.text(name).unwrap_or_default().to_owned())).collect();
    all.extend(LISTS.iter().map(|name| (*name, meta.list(name).join(", "))));
    all.push((
        "goal",
        meta.number("goal").filter(|goal| *goal > 0.0).map_or(String::new(), |goal| number(goal as u64)),
    ));
    let scene = meta.0.get("sceneBreak").and_then(Value::as_str).unwrap_or(SCENE_BREAK);
    all.push(("sceneBreak", scene.to_owned()));
    if let Some(lines) = w.get_mut(lines) {
        all.iter().for_each(|(name, value)| lines.show(name, value));
    }
}

/// The value of a property that a field gives back.
fn value(name: &str, words: &str) -> Value {
    match name {
        "tags" | "aliases" => match items(words) {
            all if all.is_empty() => Value::Null,
            all => json!(all),
        },
        "goal" => match whole(words) {
            0 => Value::Null,
            goal => json!(goal),
        },
        "sceneBreak" if words == SCENE_BREAK => Value::Null,
        "sceneBreak" => json!(words),
        _ => match words.trim() {
            "" => Value::Null,
            words => json!(words),
        },
    }
}

fn put(id: Id<Session>, name: &'static str) -> impl Fn(&mut Window, String, &mut Tx) + Clone + 'static {
    move |w, words, _| session::set(w, id, one(name, value(name, &words)))
}

fn line(w: &Window, details: &Details, name: &'static str) -> El {
    lines::line(w, details.lines, name, field, "", put(details.session, name))
}

fn area(w: &Window, details: &Details, name: &'static str, height: f32) -> El {
    lines::area(w, details.lines, name, height, put(details.session, name))
}

fn of_book(w: &Window, details: &Details, session: &Session) -> Vec<El> {
    let t = &w.theme;
    let (id, meta) = (details.session, &session.meta);
    let with = |label: &str, control: El, help: Option<&str>| labelled(t, label, control, help, None);
    let language = meta.text("language").unwrap_or("en").to_owned();
    let languages = LANGUAGES.map(|(value, label)| (value.to_owned(), label.to_owned()));
    let language = select(t, "language", "Language", languages, &language, move |w, value, _| {
        session::set(w, id, one("language", value));
    });
    let built = [
        (None, "Told by the titles"),
        (Some(false), "Chapters, with scenes inside"),
        (Some(true), "Parts, with chapters inside"),
    ];
    let built = built.map(|(value, label)| (value, label.to_owned()));
    let parts = select(t, "parts", "How the book is built", built, &meta.flag("parts"), move |w, value, _| {
        session::set(w, id, one("parts", json!(value)));
    });
    let cover = swatches(w, Cloth::read(meta.text("color")), move |w, cloth| {
        session::set(w, id, one("color", cloth.name()));
    });
    vec![
        with("Subtitle", line(w, details, "subtitle"), None),
        with("Author", line(w, details, "author"), None),
        with("Language", language, Some("For spelling, exported books and the voice that reads aloud.")),
        with("Description", area(w, details, "description", 4.0), Some("Goes into the e-book.")),
        with(
            "Between scenes",
            line(w, details, "sceneBreak"),
            Some("Printed where a scene ends. Leave it empty for blank space."),
        ),
        with("How the book is built", parts, None),
        col().gap(6.0).child(name(t, "Cover without a picture")).child(cover),
    ]
}

/// The colours of covers without a picture.
pub fn swatches(w: &Window, now: Cloth, choose: impl Fn(&mut Window, Cloth) + Clone + 'static) -> El {
    let t = &w.theme;
    let all = Cloth::ALL.map(|(cloth, key, label)| {
        let choose = choose.clone();
        let one = swatch(t, label, cloth.cover(), false, cloth == now);
        one.key(format!("cloth-{key}")).on_press(move |w: &mut Window| choose(w, cloth))
    });
    row().role("radiogroup").label("Colour of the cover").flex_wrap().gap(2.0).mx(-3.5).children(all)
}

fn of_text(w: &Window, details: &Details, session: &Session) -> Vec<El> {
    let t = &w.theme;
    let (id, meta) = (details.session, &session.meta);
    let with = |label: &str, control: El, help: Option<&str>| labelled(t, label, control, help, None);
    let pair =
        |a: El, b: El| row().w_full().gap(12.0).items_start().child(a.grow(1.0).shrink()).child(b.grow(1.0).shrink());
    let mut all = Vec::new();
    if session.chapter() {
        let mut states = vec![(None, "None".to_owned())];
        states.extend(Status::ALL.map(|(status, label)| (Some(status), label.to_owned())));
        let status = select(t, "status", "Status", states, &meta.status(), move |w, status, _| {
            session::set(w, id, one("status", json!(status)));
        });
        let printed = meta.flag("untitled") != Some(true);
        let print = toggle(t, printed, "Print the title", Some("Turn it off for a working title.")).key("untitled");
        all.extend([
            with("What happens", area(w, details, "synopsis", 4.0), None),
            pair(with("Status", status, None), with("Goal in words", line(w, details, "goal"), None)),
            pair(
                with("Point of view", line(w, details, "pointOfView"), None),
                with("When in the story", line(w, details, "storyTime"), None),
            ),
            print.on_press(move |w: &mut Window| {
                session::set(w, id, one("untitled", if printed { json!(true) } else { Value::Null }));
            }),
        ]);
    } else {
        all.extend([
            with("Summary", area(w, details, "synopsis", 3.0), None),
            with(
                "Other names",
                line(w, details, "aliases"),
                Some("Separated by commas. Texts that use one show up under Links."),
            ),
        ]);
    }
    all.push(with("Tags", line(w, details, "tags"), Some("Separated by commas.")));
    let places = session.note.iter().flat_map(|note| &note.places);
    let in_book = places.clone().any(|path| path.iter().any(|crumb| crumb.kind == Kind::Book));
    // Kept out by a note above, so the switch here would change nothing.
    let outside_above = places.clone().all(|path| path.iter().any(|crumb| crumb.outside));
    if in_book && !outside_above {
        let included = meta.included();
        let help = "Off for people, places and research. It goes for everything inside as well.";
        let part = toggle(t, included, "Part of the manuscript", Some(help)).key("include");
        all.push(part.on_press(move |w: &mut Window| {
            session::set(w, id, one("include", if included { json!(false) } else { Value::Null }));
        }));
    }
    if let Some(url) = meta.text("url") {
        let address = url.to_owned();
        let source = link(t, url).key("source");
        let source = source.on_press(move |w: &mut Window, tx: &mut Tx| open_outside(&address, w, tx));
        all.push(col().w_full().gap(6.0).child(name(t, "Source")).child(source));
    }
    all
}

/// Headings of a long text, for getting around in it.
fn headings(w: &Window, editor: Editor) -> Option<El> {
    let t = &w.theme;
    let all = editor.headings(w);
    let lines = all.iter().map(|heading| {
        let (block, words) = (heading.block, if heading.text.is_empty() { "Untitled" } else { &heading.text });
        pressable(words)
            .key(format!("heading-{block}"))
            .w_full()
            .ml(-6.0)
            .pl(6.0 + 12.0 * heading.level.saturating_sub(1) as f32)
            .pr(6.0)
            .py(4.0)
            .radius(R1)
            .hover_fill(t.well)
            .on_press(move |w: &mut Window, tx: &mut Tx| editor.go_to_heading(w, block, tx))
            .child(text(words.to_owned()).font(ui(T2 + 1.0, NORMAL)).color(t.ink_2).wrap().a11y_hidden())
    });
    (all.len() > 1).then(|| col().w_full().gap(6.0).child(name(t, "Headings")).child(col().w_full().children(lines)))
}

fn facts(w: &Window, session: &Session) -> Option<El> {
    let t = &w.theme;
    let note = session.note.as_ref()?;
    let term = |words: &str| text(words.to_owned()).font(ui(T2, NORMAL)).color(t.ink_3).w(76.0);
    let fact = |term_: &str, value: El| {
        row().w_full().gap(14.0).items_start().child(term(term_)).child(value.grow(1.0).shrink())
    };
    let words = |words: String| text(words).font(numeral(T2, NORMAL)).color(t.ink).wrap();
    let mut all = col().w_full().gap(5.0).pt(14.0);
    if note.places.len() > 1 {
        let places = note.places.iter().enumerate().map(|(at, path): (usize, &Vec<Crumb>)| {
            let way = path.iter().map(|crumb| &crumb.title[..]).collect::<Vec<_>>().join(" / ");
            let parent = path.last().map(|crumb| crumb.id.clone());
            let words = if way.is_empty() { "Top level" } else { &way };
            link(t, words).key(format!("place-{at}")).on_press(move |w: &mut Window| {
                if let Some(parent) = &parent {
                    open_note(w, parent, Open::default());
                }
            })
        });
        all = all.child(fact("Places", col().children(places)));
    }
    all = all.child(fact("Created", words(date_time(note.created_at))));
    all = all.child(fact("Last edited", words(date_time(note.edited_at))));
    if note.kind == Kind::Text {
        all = all.child(fact("Characters", words(number(session.chars))));
    }
    Some(col().w_full().child(rule(t)).child(all))
}

pub fn view(w: &Window, id: Id<Details>, _: &mut Cx<Window>) -> El {
    let found = w.get(id).and_then(|details| Some((details, w.get(details.session)?)));
    let Some((details, session)) = found else { return col() };
    let book = session.kind() == Some(Kind::Book);
    let fields = if book { of_book(w, details, session) } else { of_text(w, details, session) };
    let page = workspace(w).pane().page.as_ref().filter(|page| page.session == Some(details.session));
    let editor = page.and_then(|page| page.editor());
    col()
        .w_full()
        .gap(16.0)
        .children(fields)
        .children(editor.and_then(|editor| headings(w, editor)))
        .children(facts(w, session))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_typed_becomes_a_property() {
        assert_eq!(value("goal", "80,000 words"), json!(80000));
        assert_eq!([value("goal", "none"), value("author", "  ")], [Value::Null, Value::Null]);
        assert_eq!(value("tags", " sea, storm,, sea "), json!(["sea", "storm"]));
        assert_eq!([value("sceneBreak", "* * *"), value("sceneBreak", "")], [Value::Null, json!("")]);
    }
}
