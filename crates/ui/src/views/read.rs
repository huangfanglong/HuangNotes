//! A book from beginning to end, or any other note with all that is inside it.

use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;

use huangnotes_base::fonts::{NORMAL, STRONG};
use huangnotes_base::look::{Look, OwnLook, SIZE};
use huangnotes_base::types::Changes;
use huangnotes_base::ui::{On, Plain, R2, button, icon_button, words};
use huangnotes_base::{CallError, Id, Window, api, attempt, tasks, with};
use huangnotes_doc::{attr, children, is_textblock, kind};
use rune::{Align, Cx, El, GrowthSpec, Tx, col, el, row};
use serde_json::{Value, json};

use crate::editors::{Around, Still, StillSetting};
use crate::print::{self, Printed};
use crate::reader::{self, Reader, Said};
use crate::state::session::{Session, set_look};
use crate::state::settings::change;
use crate::state::workspace::{Open, open, workspace};
use crate::underway;
use crate::views::dialogs;
use crate::views::edges::{self, Edges};
use crate::views::pane::Body;
use crate::views::parts::scroller;
use crate::views::prose::{Prose, footnotes};
use huangnotes_base::pictures::picture;

/// What stands on the page, one below another. Only what is in view is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Title,
    /// The printed title of a part.
    Heading(usize),
    /// A pause between two scenes.
    Break(usize),
    /// The text of a part.
    Text(usize),
    /// Stands for a text that hasn't arrived from another device yet.
    Underway(usize),
    Footnotes(usize),
    Empty,
}

/// Something that can be read aloud: a line of the page, or a block of the text in one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Line(usize),
    Block(usize, usize),
}

struct Text {
    doc: Value,
    look: OwnLook,
    footnotes: Vec<String>,
    /// The number of the first one.
    first: usize,
    /// About how many letters there are in each block, to know its height before it is set.
    letters: Vec<usize>,
}

/// The texts of so many lines beside those in view are set already, and so many parts of the
/// book stay so when somebody reads on.
const NEAR: usize = 4;
const KEPT: usize = 12;

struct Book {
    printed: Printed,
    texts: Vec<Text>,
    lines: Vec<Line>,
}

pub struct ReadPage {
    session: Id<Session>,
    book: Option<Rc<Book>>,
    problem: Option<CallError>,
    asked: bool,
    /// Something came that was missing in the book.
    arrived: bool,
    edges: Id<Edges>,
    seen: Range<usize>,
    /// The parts of the book that are set.
    open: BTreeMap<usize, Still>,
}

fn page_key(id: Id<ReadPage>) -> String {
    format!("reading-{}", id.number())
}

/// The name of a line, for scrolling to it.
pub fn line_key(id: Id<ReadPage>, line: usize) -> String {
    format!("reading-{}-{line}", id.number())
}

impl ReadPage {
    pub fn new(w: &mut Window, session: Id<Session>) -> Self {
        let edges = w.add(Edges::new(session));
        Self {
            session,
            book: None,
            problem: None,
            asked: false,
            arrived: false,
            edges,
            seen: 0..0,
            open: BTreeMap::new(),
        }
    }
}

pub fn close(w: &mut Window, id: Id<ReadPage>) {
    if w.the::<Reader>().place(id).is_some() {
        w.the_mut::<Reader>().stop();
    }
    if let Some(page) = w.remove(id) {
        w.remove(page.edges);
        page.open.into_values().for_each(|text| text.close(w));
    }
}

/// Nobody looks at it any more, so nothing on it goes on playing.
pub fn rest(w: &Window, id: Id<ReadPage>) {
    if let Some(page) = w.get(id) {
        page.open.values().for_each(|text| text.rest(w));
    }
}

pub fn follow(w: &mut Window, id: Id<ReadPage>, _: &mut Tx) {
    // What is read aloud goes by the lines of the book, so those stay until it is done.
    let aloud = w.the::<Reader>().place(id).is_some();
    let Some(page) = w.get_mut(id) else { return };
    let (asked, edges) = (std::mem::replace(&mut page.asked, true), page.edges);
    let again = !aloud && std::mem::take(&mut page.arrived);
    edges::follow(w, edges);
    if !asked || again {
        load(w, id);
    }
    set_near(w, id);
}

/// Reads the book again if something came that was missing in it. Other changes wait until
/// somebody opens it anew.
pub fn changed(w: &mut Window, id: Id<ReadPage>, changes: &Changes) {
    let Some(page) = w.get_mut(id) else { return };
    let mut missing = page.book.iter().flat_map(|book| &book.printed.parts).filter(|part| part.underway.is_some());
    if missing.any(|part| changes.everything || changes.content.contains_key(&part.id)) {
        page.arrived = true;
    }
}

/// Sets the parts of the book that are in view or near it, and lets go of those far away. Says
/// whether there are new ones.
fn set_near(w: &mut Window, id: Id<ReadPage>) -> bool {
    let Some((page, book)) = w.get(id).and_then(|page| Some((page, page.book.clone()?))) else { return false };
    let near = page.seen.start.saturating_sub(NEAR)..(page.seen.end + NEAR).min(book.lines.len());
    let parts: Vec<usize> = book.lines[near].iter().filter_map(|line| line.part()).collect();
    let (Some(first), Some(last)) = (parts.first().copied(), parts.last().copied()) else { return false };
    let missing: Vec<usize> = (first..=last).filter(|part| !page.open.contains_key(part)).collect();
    let far = |part: &usize| *part + KEPT < first || *part > last + KEPT;
    let far: Vec<usize> = page.open.keys().copied().filter(far).collect();
    let said = w.the::<Reader>().place(id);
    let Some(look) = w.get(page.session).map(|session| session.look(w)) else { return false };
    let any = !missing.is_empty();
    for part in missing {
        let text = &book.texts[part];
        let still = Still::open(w, &book.printed.parts[part].id, &text.doc, setting(&book, part, &look));
        if let Some(page) = w.get_mut(id) {
            page.open.insert(part, still);
        }
    }
    for part in far {
        if let Some(text) = w.get_mut(id).and_then(|page| page.open.remove(&part)) {
            text.close(w);
        }
    }
    let open: Vec<(usize, Still)> =
        w.get(id).into_iter().flat_map(|page| &page.open).map(|(part, text)| (*part, *text)).collect();
    for (part, text) in open {
        text.set(w, setting(&book, part, &look));
        let own = |line: usize| matches!(book.lines[line], Line::Text(of) if of == part);
        text.say(
            w,
            said.and_then(
                |place| if let Place::Block(line, block) = place { own(line).then_some(block) } else { None },
            ),
        );
    }
    any
}

fn setting(book: &Book, part: usize, look: &Look) -> StillSetting {
    let text = &book.texts[part];
    StillSetting {
        look: look.clone().with(&text.look),
        scene_break: Some(book.printed.scene_break.clone()),
        language: Some(book.printed.language.clone()),
        first_note: text.first,
        deeper: 2,
    }
}

fn load(w: &mut Window, id: Id<ReadPage>) {
    let Some(page) = w.get_mut(id) else { return };
    page.problem = None;
    let session = page.session;
    let Some(note) = w.get(session).map(|session| session.id.clone()) else { return };
    tasks::spawn(async move {
        let found = read(note).await;
        with(move |w, _| {
            let Some(page) = w.get_mut(id) else { return };
            match found {
                Ok(book) => page.book = Some(Rc::new(book)),
                Err(error) => page.problem = Some(error),
            }
            // It may be read again, because a chapter had to be unlocked.
            let old = std::mem::take(&mut page.open);
            old.into_values().for_each(|text| text.close(w));
            set_near(w, id);
        })
        .await;
    });
}

async fn read(id: String) -> api::Result<Book> {
    let mut printed: Printed = api::call("book.texts", json!({ "id": id })).await?;
    let mut texts = Vec::new();
    let mut first = 1;
    for part in &mut printed.parts {
        let mut doc = std::mem::take(&mut part.doc);
        only_the_book(&mut doc);
        let text = Text::new(doc, OwnLook::read(part.look.as_ref()), first);
        first += text.footnotes.len();
        texts.push(text);
    }
    Ok(Book::new(printed, texts))
}

/// Takes out what isn't part of the book: comments, notes that are shown in the text, and links
/// to other notes.
fn only_the_book(node: &mut Value) {
    if let Some(marks) = node.get_mut("marks").and_then(Value::as_array_mut) {
        let to_note = |mark: &Value| attr(mark, "href").as_str().is_some_and(|href| href.starts_with("note:"));
        marks.retain(|mark| kind(mark) != "comment" && !(kind(mark) == "link" && to_note(mark)));
    }
    let has_blocks = !is_textblock(node);
    if let Some(content) = node.get_mut("content").and_then(Value::as_array_mut) {
        content.retain(|child| kind(child) != "noteEmbed");
        if content.is_empty() && has_blocks {
            content.push(json!({ "type": "paragraph" }));
        }
        content.iter_mut().for_each(only_the_book);
    }
}

impl Text {
    fn new(doc: Value, look: OwnLook, first: usize) -> Self {
        let long = |node: &Value| {
            if kind(node) == "figure" { 1200 } else { huangnotes_doc::text::plain(node).len() }
        };
        let letters = children(&doc).iter().map(long).collect();
        Self { footnotes: footnotes(&doc), doc, look, first, letters }
    }
}

impl Line {
    fn part(self) -> Option<usize> {
        match self {
            Self::Heading(part)
            | Self::Break(part)
            | Self::Text(part)
            | Self::Underway(part)
            | Self::Footnotes(part) => Some(part),
            Self::Title | Self::Empty => None,
        }
    }
}

impl Book {
    fn new(printed: Printed, texts: Vec<Text>) -> Self {
        let mut lines = vec![Line::Title];
        for (at, (part, text)) in printed.parts.iter().zip(&texts).enumerate() {
            if part.title.is_some() {
                lines.push(Line::Heading(at));
            } else if at > 0 {
                lines.push(Line::Break(at));
            }
            lines.push(if part.underway.is_some() { Line::Underway(at) } else { Line::Text(at) });
            if !text.footnotes.is_empty() {
                lines.push(Line::Footnotes(at));
            }
        }
        if printed.parts.is_empty() {
            lines.push(Line::Empty);
        }
        Self { printed, texts, lines }
    }

    /// About how high a line is, before it is drawn. `letters` go into a line of text, and
    /// those are `high`.
    fn guess(&self, line: usize, letters: f32, high: f32) -> f32 {
        let rows = |count: usize| (count as f32 / letters).ceil().max(1.0) * high;
        match self.lines.get(line) {
            None | Some(Line::Title) => 8.0 * high,
            Some(Line::Text(part)) => self.texts[*part].letters.iter().map(|count| rows(*count)).sum(),
            Some(Line::Footnotes(part)) => self.texts[*part].footnotes.iter().map(|note| rows(note.len())).sum(),
            Some(_) => 3.0 * high,
        }
    }

    /// What stands where the text of a part is missing.
    fn gap(&self, part: usize) -> String {
        underway::gap(self.printed.parts[part].underway.as_deref().unwrap_or_default())
    }

    /// What there is to be read aloud from this place on.
    fn said(&self, from: Place) -> Vec<Said> {
        let (first, skip) = match from {
            Place::Line(line) => (line, 0),
            Place::Block(line, block) => (line, block),
        };
        let mut all = Vec::new();
        for (at, line) in self.lines.iter().enumerate().skip(first) {
            match line {
                Line::Heading(part) => {
                    all.push((Place::Line(at), self.printed.parts[*part].title.clone().unwrap_or_default()));
                }
                Line::Underway(part) => all.push((Place::Line(at), self.gap(*part))),
                Line::Text(part) => {
                    let blocks = children(&self.texts[*part].doc).iter().enumerate();
                    let blocks = blocks.skip(if at == first { skip } else { 0 });
                    let read = blocks.filter(|(_, node)| kind(node) != "codeBlock");
                    all.extend(read.map(|(block, node)| (Place::Block(at, block), spoken(node))));
                }
                _ => {}
            }
        }
        all.into_iter()
            .map(|(place, words)| (place, words.trim().to_owned()))
            .filter(|(_, words)| !words.is_empty())
            .collect()
    }
}

/// The words of a block, with a pause between its paragraphs.
fn spoken(node: &Value) -> String {
    let inner = children(node);
    let blocks = inner.iter().any(|child| !matches!(kind(child), "text" | "hardBreak" | "footnote"));
    if blocks {
        let parts = inner.iter().map(spoken).filter(|words| !words.trim().is_empty());
        return parts.collect::<Vec<_>>().join("\n");
    }
    let words = inner.iter().map(|child| match kind(child) {
        "text" => child["text"].as_str().unwrap_or_default(),
        "hardBreak" => "\n",
        _ => "",
    });
    words.collect()
}

/// Goes to a chapter.
pub fn scroll_to(w: &mut Window, pane: u64, chapter: &str, tx: &mut Tx) {
    let page = workspace(w).find(pane).and_then(|pane| pane.page.as_ref());
    let Some(Body::Read(id)) = page.map(|page| page.body()) else { return };
    let Some(book) = w.get(id).and_then(|page| page.book.as_ref()) else { return };
    let its = |line: &Line| line.part().is_some_and(|at| book.printed.parts[at].id == chapter);
    let line = book.lines.iter().position(its);
    if let Some(line) = line {
        tx.scroll_key_to(line_key(id, line), 24.0);
    }
}

/// Brings what is being read aloud into view.
pub fn show(w: &mut Window, id: Id<ReadPage>, place: Place, tx: &mut Tx) {
    set_near(w, id);
    let text = w.get(id).and_then(|page| match place {
        Place::Block(line, _) => page.open.get(&page.book.as_ref()?.lines.get(line)?.part()?).copied(),
        Place::Line(_) => None,
    });
    match (text, place) {
        (Some(text), _) => text.show_said(w, tx),
        (None, Place::Line(line) | Place::Block(line, _)) => tx.scroll_center(line_key(id, line)),
    }
}

/// Changes the size of the book if it has its own, otherwise that of all texts.
fn resize(w: &mut Window, session: Id<Session>, by: f32) {
    let Some(open) = w.get(session) else { return };
    let size = (open.look(w).size + by).clamp(SIZE.0, SIZE.1);
    if open.meta.look().size.is_none() {
        change(w, |all| all.size = size);
    } else {
        set_look(w, session, |own| own.size = Some(size));
    }
}

fn aloud(w: &mut Window, id: Id<ReadPage>) {
    if w.the::<Reader>().place(id).is_some() {
        return w.the_mut::<Reader>().stop();
    }
    let Some((page, book)) = w.get(id).and_then(|page| Some((page, page.book.clone()?))) else { return };
    let first = page.seen.start;
    let from = match book.lines.get(first).and_then(|line| page.open.get(&line.part()?)) {
        Some(text) if matches!(book.lines[first], Line::Text(_)) => Place::Block(first, text.first_in_sight(w)),
        _ => Place::Line(first),
    };
    reader::start(w, id, book.said(from), &book.printed.language);
}

fn print(w: &Window, id: Id<ReadPage>) {
    let Some(session) = w.get(id).filter(|page| page.book.is_some()).and_then(|page| w.get(page.session)) else {
        return;
    };
    let (note, look) = (session.id.clone(), session.look(w));
    attempt(async move {
        if !underway::agreed(&note, "Print").await? {
            return Ok(());
        }
        let book: Printed = api::call("book.read", json!({ "id": note })).await?;
        let html = print::page(&book, &look).await?;
        // Where the system has nothing for it, the page is in a file, and a browser prints it.
        let path: Option<String> = api::call("print.page", json!({ "html": html, "title": book.title })).await?;
        let Some(path) = path else { return Ok(()) };
        with(move |w, tx| {
            if let Err(error) = tx.open_path(&path) {
                w.fail(&CallError::new("print", format!("The page for printing can't be opened ({error}).")));
            }
        })
        .await;
        Ok(())
    });
}

fn title(w: &Window, prose: &Prose, book: &Printed, height: f32) -> El {
    let t = &w.theme;
    let em = prose.look.text_size();
    let cover = book.cover.as_deref().and_then(|cover| picture(w, cover, 960)).and_then(|image| {
        let [iw, ih] = image.intrinsic_size()?;
        let (most, high) = ((prose.column() * 0.7).min(320.0), height * 0.62);
        let scale = (most / iw).min(high / ih).min(1.0);
        let picture = el().role("img").label("Cover").size(iw * scale, ih * scale).pixels(image.pixels());
        Some(picture.mb(em * 1.6))
    });
    let line = |words: &str| prose.letters(words.into(), Vec::new(), prose.style(1.0, prose.look.leading, NORMAL));
    let heading = prose.letters(book.title.clone(), Vec::new(), prose.style(2.0, 1.2, STRONG)).role("heading");
    let below = [&book.subtitle, &book.author].into_iter().flatten();
    col()
        .w_full()
        .items_center()
        .gap(em * 0.3)
        .mb(em * 5.0)
        .children(cover)
        .child(heading.w_full().align(Align::Center))
        .children(below.map(|words| line(words).w_full().align(Align::Center).color(t.ink_2)))
}

fn heading(w: &Window, prose: &Prose, book: &Book, part: usize) -> El {
    let of = &book.printed.parts[part];
    let (times, words) = (if of.level > 1 { 1.25 } else { 1.5 }, of.title.clone().unwrap_or_default());
    let em = prose.look.text_size();
    let id = of.id.clone();
    let edit = icon_button(&w.theme, On::Page, "pencil-simple", "Edit this chapter", 16.0, false)
        .key(format!("edit-{id}"))
        .on_press(move |w: &mut Window| open(w, &id, Open::default()));
    let edit = el().pin(None, Some(0.0), Some(0.0), Some(0.0)).center().child(edit).group_opacity(0.0, 1.0);
    let line = prose.letters(words, Vec::new(), prose.style(times, 1.2, STRONG)).role("heading");
    let line = el().w_full().child(line.w_full().align(Align::Center)).child(edit);
    el().w_full().pt(em * 3.4).pb(em * times * 1.5).child(line)
}

fn notes(w: &Window, prose: &Prose, text: &Text) -> El {
    let t = &w.theme;
    let em = prose.look.text_size() * 0.82;
    let style = prose.style(0.82, 1.5, NORMAL);
    let lines = text.footnotes.iter().enumerate().map(|(at, note)| {
        let number = prose.letters(format!("{}.", text.first + at), Vec::new(), style).color(t.ink_2);
        let number = row().w(em * 2.0).pr(em * 0.45).justify_end().child(number);
        let note = prose.letters(note.clone(), Vec::new(), style).grow(1.0).shrink();
        row().w_full().items_start().child(number).child(note)
    });
    let list = col().w_full().pt(em * 0.9).border_sides([1.0, 0.0, 0.0, 0.0], t.line).children(lines);
    el().w_full().pt(em * 2.4).child(list)
}

/// What a line needs to know of the page it is on.
#[derive(Clone)]
struct Sheet {
    width: f32,
    height: f32,
    around: Around,
    /// The name of what scrolls it.
    within: Rc<str>,
}

fn line(w: &Window, id: Id<ReadPage>, at: usize, sheet: &Sheet) -> El {
    let t = &w.theme;
    let found = w.get(id).and_then(|page| Some((page, page.book.as_ref()?, w.get(page.session)?)));
    let Some((page, book, session)) = found else { return el() };
    let (own, look) = (book.lines[at], session.look(w));
    let look = own.part().map_or(look.clone(), |part| look.with(&book.texts[part].look));
    let prose = Prose { scene: Some(&book.printed.scene_break), ..Prose::new(w, look, sheet.width) };
    let gutter = prose.gutter();
    let content = match own {
        Line::Title => title(w, &prose, &book.printed, sheet.height),
        Line::Heading(part) => heading(w, &prose, book, part),
        Line::Break(_) => prose.scene_break(),
        Line::Text(part) => {
            let content = match page.open.get(&part) {
                Some(text) => text.view(w, &sheet.around, sheet.width, &sheet.within),
                // It is set as soon as it comes near.
                None => el().h(book.guess(at, prose.letters_in_line(), prose.line_height())),
            };
            return el().w_full().child(content).hover_group_shared(format!("part-{}-{part}", id.number()));
        }
        Line::Underway(part) => {
            let words = prose.letters(book.gap(part), Vec::new(), prose.style(1.0, prose.look.leading, NORMAL));
            words.w_full().align(Align::Center).color(t.ink_2)
        }
        Line::Footnotes(part) => notes(w, &prose, &book.texts[part]),
        Line::Empty => words(t, "Nothing has been written yet.").color(t.ink_3),
    };
    let said = w.the::<Reader>().place(id) == Some(Place::Line(at));
    let glow = prose.look.text_size() * 0.35;
    let ground = said.then(|| {
        let beside = Some(gutter - glow);
        el().key("said").pin(beside, Some(0.0), beside, Some(0.0)).radius(R2).fill(t.tint)
    });
    let base = el().w_full().px(gutter).children(ground).child(content.w_full());
    match own.part() {
        // The pencil beside a title shows wherever the pointer is in its chapter.
        Some(part) => base.hover_group_shared(format!("part-{}-{part}", id.number())),
        None => base,
    }
}

fn tools(w: &Window, id: Id<ReadPage>, session: Id<Session>, note: &str, top: f32) -> El {
    let t = &w.theme;
    let button = |key: &str, icon: &str, label: &str, on: bool| {
        icon_button(t, On::Page, icon, label, 18.0, on).key(format!("{key}-{}", id.number()))
    };
    let reads = w.the::<Reader>().place(id).is_some();
    let (sign, label) = if reads { ("pause", "Stop reading aloud") } else { ("speaker-high", "Read aloud from here") };
    let note = note.to_owned();
    // They can lie on a picture as wide as the window.
    col()
        .key("reading-tools")
        .pin(None, Some(top), Some(14.0), None)
        .gap(2.0)
        .radius(R2)
        .fill(t.page)
        .child(
            button("smaller", "minus", "Smaller text", false).on_press(move |w: &mut Window| resize(w, session, -1.0)),
        )
        .child(button("larger", "plus", "Larger text", false).on_press(move |w: &mut Window| resize(w, session, 1.0)))
        .child(button("aloud", sign, label, reads).on_press(move |w: &mut Window| aloud(w, id)))
        .child(button("print", "printer", "Print or save as PDF", false).on_press(move |w: &mut Window| print(w, id)))
        .child(button("export", "export", "Export", false).on_press(move |w: &mut Window| dialogs::export(w, &note)))
}

fn problem(w: &Window, id: Id<ReadPage>, error: &CallError) -> El {
    let t = &w.theme;
    let locked = error.message.contains("locked");
    let again = button(t, Plain, if locked { "Unlock" } else { "Try again" }).key("read-again");
    let again = again.on_press(
        move |w: &mut Window| {
            if locked { dialogs::unlock(w, move |w, _| load(w, id)) } else { load(w, id) }
        },
    );
    let content = col().w_full().max_w(440.0).px(24.0).gap(12.0).items_start();
    let content = content.child(words(t, &error.message).color(t.ink_2)).child(again);
    col().w_full().grow(1.0).items_center().child(el().h_frac(0.22)).child(content)
}

pub fn view(w: &Window, id: Id<ReadPage>, _: u64, width: f32, cx: &mut Cx<Window>) -> El {
    let found = w.get(id).and_then(|page| Some((page, w.get(page.session)?)));
    let Some((page, session)) = found else { return el() };
    let base = el().w_full().grow(1.0).min_h(0.0);
    if let Some(error) = &page.problem {
        return base.child(problem(w, id, error));
    }
    let Some(book) = &page.book else { return base };
    let height = cx.window_height();
    let look = session.look(w);
    let key = page_key(id);
    let sheet = Sheet { width, height, around: Around::of(cx, &key), within: key.as_str().into() };
    let prose = Prose::new(w, look.clone(), width);
    let (count, letters, high) = (book.lines.len(), prose.letters_in_line(), prose.line_height());
    let guess = move |w: &Window, at: usize| {
        w.get(id).and_then(|page| page.book.as_ref()).map_or(high, |book| book.guess(at, letters, high))
    };
    let list = col()
        .key(format!("reading-lines-{}", id.number()))
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows(
            count,
            high * 10.0,
            move |_: &Window, at| line_key(id, at).into(),
            move |w: &Window, at| line(w, id, at, &sheet),
        )
        // The names are only numbers.
        .virtual_rows_version(id.number())
        .virtual_row_estimates(guess)
        .virtual_row_estimates_version((letters.to_bits(), high.to_bits(), Rc::as_ptr(book) as usize))
        // Chapters are long, and each draws only what is near by itself.
        .virtual_overscan(0.5, 0.25)
        .on_visible_rows(move |w: &mut Window, rows: Range<usize>| {
            if let Some(page) = w.get_mut(id) {
                page.seen = rows;
            }
            set_near(w, id)
        });
    let list = col().w_full().pt(height * 0.08).pb(height * 0.3).child(list);
    let content = col().w_full().children(edges::view(w, page.edges, &look, width)).child(list);
    let scroller = scroller(&w.theme, key, content);
    let top = if session.book() == Some(&session.id) { 9.0 } else { 22.0 };
    edges::watch(base, page.edges).child(scroller).child(tools(w, id, page.session, &session.id, top))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_book_is_read_aloud_from_the_line_in_view() {
        let part = |title: Option<&str>| print::Part { title: title.map(str::to_owned), ..print::Part::default() };
        let words = |text: &str| json!({ "type": "paragraph", "content": [{ "type": "text", "text": text }] });
        let text = |blocks: Vec<Value>| Text::new(json!({ "type": "doc", "content": blocks }), OwnLook::default(), 1);
        let list = json!({ "type": "bulletList", "content": [
            { "type": "listItem", "content": [words("salt")] }, { "type": "listItem", "content": [words("rope")] }] });
        let printed = Printed { parts: vec![part(Some("One")), part(None)], ..Printed::default() };
        let book = Book::new(printed, vec![text(vec![words("Dawn."), words(""), words("Rain.")]), text(vec![list])]);
        assert_eq!(book.lines, [Line::Title, Line::Heading(0), Line::Text(0), Line::Break(1), Line::Text(1)]);
        let (line, block) = (Place::Line, Place::Block);
        let all = [(line(1), "One"), (block(2, 0), "Dawn."), (block(2, 2), "Rain."), (block(4, 0), "salt\nrope")];
        let all = all.map(|(place, words)| (place, words.to_owned()));
        assert_eq!(book.said(line(0)), all);
        assert_eq!(book.said(block(2, 1)), all[2..]);
    }

    #[test]
    fn a_text_that_is_underway_is_not_passed_over() {
        let part = print::Part { title: Some("One".into()), underway: Some("One".into()), ..print::Part::default() };
        let printed = Printed { parts: vec![part], ..Printed::default() };
        let book = Book::new(printed, vec![Text::new(huangnotes_doc::empty(), OwnLook::default(), 1)]);
        assert_eq!(book.lines, [Line::Title, Line::Heading(0), Line::Underway(0)]);
        let gap = "The text of “One” is still on its way from your other device.";
        let all = [(Place::Line(1), "One".to_owned()), (Place::Line(2), gap.to_owned())];
        assert_eq!(book.said(Place::Line(0)), all);
    }

    #[test]
    fn what_only_the_writer_sees_is_left_out() {
        let words = |text: &str, marks: Value| json!({ "type": "text", "text": text, "marks": marks });
        let link = |href: &str| json!({ "type": "link", "attrs": { "href": href } });
        let mut doc = json!({ "type": "doc", "content": [
            { "type": "paragraph", "content": [words("Mai", json!([link("note:a"), { "type": "comment" }, { "type": "bold" }])),
                words(" ropes", json!([link("https://example.org/")]))] },
            { "type": "blockquote", "content": [{ "type": "noteEmbed", "attrs": { "note": "a" } }] },
            { "type": "noteEmbed", "attrs": { "note": "a" } }] });
        only_the_book(&mut doc);
        assert_eq!(
            doc,
            json!({ "type": "doc", "content": [
            { "type": "paragraph", "content": [words("Mai", json!([{ "type": "bold" }])),
                words(" ropes", json!([link("https://example.org/")]))] },
            { "type": "blockquote", "content": [{ "type": "paragraph" }] }] })
        );
    }
}
