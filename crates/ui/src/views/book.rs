//! The page of a book: its cover, how it is getting on, its chapters, and what is kept
//! beside the manuscript.

use huangnotes_base::fonts::{FIRM, NORMAL, T2, T3, T4, T5, T7, heading as heading_style, numeral, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::theme::{Cloth, Theme};
use huangnotes_base::time::today;
use huangnotes_base::types::{Kind, OutlineRow, Place, Row, Status, WritingDay};
use huangnotes_base::ui::menu::{At, Entry, Item};
use huangnotes_base::ui::{
    On, Plain, R1, R2, Solid, bare_field, heading, icon_button, icon_text_button, line as rule, shadows, status_mark,
};
use huangnotes_base::words::{number, pages, plural};
use huangnotes_base::{Id, Window, api, attempt, with};
use rune::tok::TextStyle;
use rune::{Align, El, Key, KeyEvent, PayloadHover, TextEdit, Tx, col, el, row, text, text_input};
use serde_json::{Value, json};

use crate::commands::{create, show_aside};
use crate::files::add_picture;
use crate::icons::row_icon;
use crate::rowmenu;
use crate::state::library::{self, NewNote, library, one};
use crate::state::outline::{self, outline};
use crate::state::read::{Fault, Reading, read};
use crate::state::session::{self, Session};
use crate::state::settings::{AsideTab, settings};
use crate::state::workspace::{Open, View, Where, open, workspace_mut};
use crate::views::days::{self, Date};
use crate::views::details::whole;
use crate::views::lines::{self, Lines};
use crate::views::note::{self, NotePage};
use crate::views::parts::{fitting, pressable, scroller, underlined};
use crate::views::{cover, dialogs, strip};

pub struct BookPage {
    session: Id<Session>,
    lines: Id<Lines>,
    days: Reading<Vec<WritingDay>>,
    /// The chapter on which another one is held.
    over: Option<String>,
    /// The notes beside the manuscript whose children were asked for.
    asked: Vec<String>,
}

/// A chapter that is taken somewhere else.
#[derive(Clone, Debug, PartialEq)]
struct Carried {
    id: String,
    parent: String,
}

impl BookPage {
    pub fn new(w: &mut Window, session: Id<Session>) -> Self {
        let lines = w.add(Lines::default());
        Self { session, lines, days: Reading::default(), over: None, asked: Vec::new() }
    }
}

pub fn close(w: &mut Window, id: Id<BookPage>) {
    if let Some(page) = w.remove(id) {
        w.remove(page.lines);
    }
}

fn from() -> Date {
    Date::read(&today()).unwrap_or_else(|| Date::read("1970-01-01").expect("a date")).later(1 - days::DAYS)
}

pub fn follow(w: &mut Window, id: Id<BookPage>) {
    let Some(page) = w.get(id) else { return };
    let Some(session) = w.get(page.session) else { return };
    let (book, lines) = (session.id.clone(), page.lines);
    let goal = session.meta.number("goal").filter(|goal| *goal > 0.0).map_or(String::new(), |goal| number(goal as u64));
    let author = session.meta.text("author").unwrap_or_default().to_owned();
    let rows = outline(w, &book).map(|outline| outline.rows.clone()).unwrap_or_default();
    if let Some(lines) = w.get_mut(lines) {
        lines.show("book-author", &author);
        lines.show("book-goal", &goal);
        for row in rows.iter().filter(|row| !row.outside) {
            lines.show(&synopsis_key(&row.id), row.synopsis.as_deref().unwrap_or_default());
        }
    }
    let (day, revision) = (today(), library(w).revision);
    let args = json!({ "from": from().write(), "to": day });
    read(w, move |w| Some(&mut w.get_mut(id)?.days), (day, revision), Fault::Ignore, "writing.days", || args);

    // What is kept beside the manuscript, two levels deep: shelves and their notes.
    let beside: Vec<String> = beside(&rows).map(|row| row.id.clone()).collect();
    if w.get(id).is_some_and(|page| page.asked != beside) {
        if let Some(page) = w.get_mut(id) {
            page.asked.clone_from(&beside);
        }
        attempt(async move {
            library::load_missing(beside.clone()).await?;
            let inner = with(move |w, _| {
                let rows = beside.iter().filter_map(|id| library(w).children(id)).flat_map(|rows| rows.iter());
                rows.filter(|row| row.has_children).map(|row| row.id.clone()).collect::<Vec<_>>()
            })
            .await;
            library::load_missing(inner).await
        });
    }
}

fn synopsis_key(id: &str) -> String {
    format!("synopsis-{id}")
}

fn chapters(rows: &[OutlineRow]) -> impl Iterator<Item = &OutlineRow> {
    rows.iter().filter(|row| !row.outside)
}

fn beside(rows: &[OutlineRow]) -> impl Iterator<Item = &OutlineRow> {
    rows.iter().filter(|row| row.outside && row.depth == 1)
}

/// Where writing went on last; an empty chapter only if there is no other.
fn latest(rows: &[OutlineRow]) -> Option<&OutlineRow> {
    let mut all: Vec<&OutlineRow> = chapters(rows).filter(|row| row.kind == Kind::Text).collect();
    all.sort_by_key(|row| std::cmp::Reverse(row.edited_at));
    all.iter().find(|row| row.words > 0).or(all.last()).copied()
}

/// Continues the way the chapters are named so far.
fn next_title(rows: &[OutlineRow]) -> String {
    let Some(last) = chapters(rows).filter(|row| row.depth == 1).last() else { return "Chapter 1".into() };
    let title = &last.title;
    // A number with up to two signs after it, such as a dot or a bracket.
    let Some(end) = title.rfind(|c: char| c.is_ascii_digit()).map(|at| at + 1) else { return String::new() };
    if title[end..].chars().count() > 2 {
        return String::new();
    }
    let start = title[..end].rfind(|c: char| !c.is_ascii_digit());
    let start = start.map_or(0, |at| at + title[at..].chars().next().map_or(1, char::len_utf8));
    match title[start..end].parse::<u64>() {
        Ok(number) => format!("{}{}{}", &title[..start], number + 1, &title[end..]),
        Err(_) => String::new(),
    }
}

fn add_chapter(w: &mut Window, book: String) {
    let rows = outline(w, &book).map(|outline| outline.rows.clone()).unwrap_or_default();
    let last = chapters(&rows).filter(|row| row.depth == 1).last().map(|row| row.id.clone());
    let new = NewNote::new(&book, Kind::Text, next_title(&rows)).at(last.map_or(Place::First, Place::After));
    attempt(async move {
        let id = new.create().await?;
        with(move |w, _| open(w, &id, Open::default())).await;
        Ok(())
    });
}

fn choose_cover(id: Id<Session>) {
    attempt(async move {
        if let Some(file) = add_picture().await? {
            with(move |w, _| session::set(w, id, one("cover", file.hash))).await;
        }
        Ok(())
    });
}

fn press_cover(w: &mut Window, id: Id<Session>, tx: &mut Tx) {
    if w.get(id).is_some_and(|session| session.meta.text("cover").is_none()) {
        return choose_cover(id);
    }
    let entries = vec![
        Item::new("Choose another picture").icon("image").run(move |_, _| choose_cover(id)).into(),
        Item::new("Remove the picture")
            .icon("trash")
            .run(move |w, _| session::set(w, id, one("cover", Value::Null)))
            .into(),
    ];
    w.open_menu(At::Below("book-cover".into()), entries, tx);
}

fn move_to(book: &str, what: Carried, parent: String, place: Place) {
    let book = book.to_owned();
    attempt(async move {
        let args = json!({ "id": what.id, "from": what.parent, "to": parent, "place": place });
        api::tell("note.move", args).await?;
        // Whoever presses the key again means the new neighbours.
        outline::load(book).await;
        Ok(())
    });
}

/// Moves a chapter among its neighbours.
fn shift(w: &mut Window, book: &str, id: &str, down: bool) {
    let Some(outline) = outline(w, book) else { return };
    let Some(row) = chapters(&outline.rows).find(|row| row.id == id) else { return };
    let siblings: Vec<&OutlineRow> = chapters(&outline.rows).filter(|other| other.parent == row.parent).collect();
    let Some(at) = siblings.iter().position(|other| other.id == id) else { return };
    let to = if down { at + 1 } else { at.wrapping_sub(1) };
    let Some(other) = siblings.get(to).map(|other| other.id.clone()) else { return };
    let place = if down { Place::After(other) } else { Place::Before(other) };
    move_to(book, Carried { id: row.id.clone(), parent: row.parent.clone() }, row.parent.clone(), place);
}

/// Dropped on a chapter below, it goes after that one; above, before it.
fn goes_down(rows: &[OutlineRow], what: &str, to: &str) -> bool {
    let at = |id: &str| chapters(rows).position(|row| row.id == id);
    at(what) < at(to)
}

fn drop_on(w: &mut Window, page: Id<BookPage>, book: &str, target: &str, what: &Carried) {
    if let Some(page) = w.get_mut(page) {
        page.over = None;
    }
    let Some(outline) = outline(w, book).filter(|_| what.id != target) else { return };
    let Some(row) = chapters(&outline.rows).find(|row| row.id == target) else { return };
    let down = goes_down(&outline.rows, &what.id, target);
    let place = if down { Place::After(row.id.clone()) } else { Place::Before(row.id.clone()) };
    move_to(book, what.clone(), row.parent.clone(), place);
}

fn chapter_menu(w: &mut Window, book: &str, id: &str, tx: &mut Tx) {
    let rows = outline(w, book).map(|outline| outline.rows.clone()).unwrap_or_default();
    let Some(row) = rows.iter().find(|row| row.id == id) else { return };
    let step = |down: bool| {
        let (book, id) = (book.to_owned(), id.to_owned());
        move |w: &mut Window, _: &mut Tx| shift(w, &book, &id, down)
    };
    let (parent, out) = (id.to_owned(), id.to_owned());
    let gone = Row {
        id: row.id.clone(),
        parent: row.parent.clone(),
        title: row.title.clone(),
        kind: row.kind,
        places: 1,
        ..Row::default()
    };
    let entries: Vec<Entry> = vec![
        Item::new("New below").icon("plus").items(rowmenu::kinds(&row.parent, Some(id), true)).into(),
        Item::new("New scene inside").icon("plus").run(move |_, _| create(parent.clone(), Kind::Text, None)).into(),
        Entry::Line,
        Item::new("Move up").shortcut(Some("Alt+ArrowUp")).run(step(false)).into(),
        Item::new("Move down").shortcut(Some("Alt+ArrowDown")).run(step(true)).into(),
        Item::new("Keep out of the manuscript")
            .icon("eye-slash")
            .run(move |_, _| {
                let id = out.clone();
                attempt(async move { library::set_meta(&id, one("include", false)).await });
            })
            .into(),
        Entry::Line,
        Item::new("Move to trash").icon("trash").danger().run(move |_, _| rowmenu::remove(gone.clone())).into(),
    ];
    w.open_menu(At::BelowRight(format!("chapter-more-{id}")), entries, tx);
}

/// How wide the columns of the list of chapters are.
struct Columns {
    synopsis: f32,
    view: bool,
    when: bool,
}

const COUNT: f32 = 96.0;
const SIDE: f32 = 104.0;

fn cell(content: El, width: f32) -> El {
    el().w(width).pr(10.0).child(content)
}

fn synopsis_field(t: &Theme, edit: &TextEdit, _: &str) -> El {
    let style = TextStyle { line_height: T2 * 1.45, ..ui(T2, NORMAL) };
    text_input(edit, style)
        .label("What happens")
        .placeholder("…", t.ink_3)
        .color(t.ink_2)
        .caret(t.accent, t.selection())
        .w_full()
        .px(6.0)
        .py(3.0)
        .ml(-6.0)
        .radius(R1)
        .hover_fill(t.panel)
        .focus_fill(t.page)
        .focus_ring(1.0, 0.0, t.accent)
}

fn chapter(w: &Window, id: Id<BookPage>, page: &BookPage, book: &str, row_: &OutlineRow, columns: &Columns) -> El {
    let t = &w.theme;
    let title = rowmenu::name(&row_.title, row_.locked);
    let rows = &outline(w, book).map(|outline| outline.rows.clone()).unwrap_or_default();
    let (status_id, now) = (row_.id.clone(), row_.status);
    let status_key = format!("chapter-status-{}", row_.id);
    let status = el()
        .key(status_key.clone())
        .role("button")
        .label(format!("Status: {}", Status::label(now)))
        .focusable(true)
        .press_on_return()
        .size(26.0, 26.0)
        .center()
        .radius(R2)
        .hover_fill(t.well)
        .child(status_mark(now, 13.0, t.ink_2))
        .on_press(move |w: &mut Window, tx: &mut Tx| {
            let id = status_id.clone();
            let entries = rowmenu::statuses(now, move |_, status, _| rowmenu::set_status(&id, status));
            w.open_menu(At::Below(status_key.clone()), entries, tx);
        });
    let (opens, moves, of) = (row_.id.clone(), row_.id.clone(), book.to_owned());
    let name = pressable(title)
        .key(format!("chapter-open-{}", row_.id))
        .shrink()
        .min_w(0.0)
        .on_press(move |w: &mut Window, tx: &mut Tx| open(w, &opens, Open::at(Where::of(tx.mods()))))
        .on_key(move |w: &mut Window, event: &KeyEvent, _: &mut Tx| {
            let down = match event.key {
                Key::Down if event.mods.alt => true,
                Key::Up if event.mods.alt => false,
                _ => return false,
            };
            shift(w, &of, &moves, down);
            true
        })
        .children(underlined(text(title.to_owned()).font(ui(T3, FIRM)).color(t.ink).wrap(), ui(T3, FIRM), t.ink));
    let first = row().w_full().pl((row_.depth.saturating_sub(1)) as f32 * 18.0).gap(5.0).items_center();
    let first = first.key("title").child(status).child(name);
    let count = row()
        .justify_end()
        .child(text(number(row_.words)).font(numeral(T3, NORMAL)).color(t.ink))
        .children(row_.goal.map(|goal| text(format!(" / {}", number(goal))).font(numeral(T3, NORMAL)).color(t.ink_3)));
    let words =
        |words: &Option<String>| text(words.clone().unwrap_or_default()).font(ui(T3, NORMAL)).color(t.ink).wrap();
    let (menu_of, menu_id) = (book.to_owned(), row_.id.clone());
    let more = icon_button(t, On::Page, "dots-three", "More", 18.0, false)
        .key(format!("chapter-more-{}", row_.id))
        .on_press(move |w: &mut Window, tx: &mut Tx| chapter_menu(w, &menu_of, &menu_id, tx));

    let synopsis = (columns.synopsis > 0.0).then(|| {
        let of = row_.id.clone();
        let keep = move |_: &mut Window, words: String, _: &mut Tx| {
            let (id, words) = (of.clone(), words.trim().to_owned());
            let value = if words.is_empty() { Value::Null } else { json!(words) };
            attempt(async move { library::set_meta(&id, one("synopsis", value)).await });
        };
        let key = synopsis_key(&row_.id);
        cell(lines::multi(w, page.lines, &key, synopsis_field, keep), columns.synopsis).key("synopsis")
    });
    let line = row()
        .w_full()
        .min_h(38.0)
        .py(5.0)
        .items_center()
        .child(first.grow(1.0).shrink().min_w(0.0).pr(10.0))
        .children(synopsis)
        .children(columns.view.then(|| cell(words(&row_.point_of_view), SIDE).key("view")))
        .children(columns.when.then(|| cell(words(&row_.story_time), SIDE).key("when")))
        .child(cell(count.w_full(), COUNT).key("count"))
        .child(el().key("tools").w(34.0).items_center().justify_end().child(more.group_opacity(0.0, 1.0)));

    let carried = Carried { id: row_.id.clone(), parent: row_.parent.clone() };
    let (hovered, target, of) = (row_.id.clone(), row_.id.clone(), book.to_owned());
    let taken = page.over.as_ref().is_some_and(|over| over.starts_with(&format!("{} ", row_.id)));
    let mark = page.over.as_ref().and_then(|over| {
        let (what, _) = over.split_once(' ').filter(|(what, to)| *to == row_.id && *what != row_.id)?;
        let down = goes_down(rows, what, &row_.id);
        let (top, bottom) = if down { (None, Some(-1.0)) } else { (Some(-1.0), None) };
        Some(el().key("mark").pin(Some(0.0), top, Some(0.0), bottom).h(2.0).fill(t.accent))
    });
    col()
        .key(format!("chapter-row-{}", row_.id))
        .role("row")
        .label(title)
        .w_full()
        .hover_group()
        .opacity(if taken { 0.4 } else { 1.0 })
        .child(line)
        .child(rule(t))
        .children(mark)
        .drag_payload(carried)
        .drag_preview_label(title)
        .accepts_payload(|_: &Window, payload| payload.is::<Carried>())
        .on_payload_hover(move |w: &mut Window, hover: &PayloadHover, _: &mut Tx| {
            let Some(what) = hover.payload().downcast_ref::<Carried>() else { return };
            let now = format!("{} {hovered}", what.id);
            let Some(page) = w.get_mut(id) else { return };
            if !hover.left() {
                page.over = Some(now);
            } else if page.over.as_ref() == Some(&now) {
                page.over = None;
            }
        })
        .on_payload_drop_as(move |w: &mut Window, what: &Carried, _, _: &mut Tx| drop_on(w, id, &of, &target, what))
}

fn author_field(t: &Theme, edit: &TextEdit, _: &str) -> El {
    bare_field(t, edit, "Author").label("Author").font(ui(T4, NORMAL)).color(t.ink_2)
}

fn goal_field(t: &Theme, edit: &TextEdit, _: &str) -> El {
    let field = bare_field(t, edit, "none").label("Goal").font(numeral(T3, NORMAL)).align(Align::End).w(72.0).h(22.0);
    field.border_sides([0.0, 0.0, 1.0, 0.0], t.line_strong)
}

fn actions(w: &Window, book: &str, rows: &[OutlineRow]) -> El {
    let t = &w.theme;
    let button = |key: &str, icon: &str, label: &str| icon_text_button(t, Plain, Some(icon), label).key(key.to_owned());
    let mut all = row().flex_wrap().gap(8.0).pt(16.0);
    let id = book.to_owned();
    if let Some(latest) = latest(rows) {
        let words =
            if latest.title.is_empty() { "Continue".into() } else { format!("Continue “{}”", latest.title) };
        let (chapter, read, export) = (latest.id.clone(), id.clone(), id.clone());
        let short = fitting(&words, ui(T3, FIRM), 260.0);
        let go_on = icon_text_button(t, Solid, Some("pencil-simple"), &short).key("continue").label(words);
        all = all
            .child(go_on.on_press(move |w: &mut Window| open(w, &chapter, Open::default())))
            .child(button("read-book", "book-open-text", "Read").on_press(move |w: &mut Window| {
                workspace_mut(w).show(View::Read(read.clone()), Where::Here, None);
            }))
            .child(
                button("export-book", "export", "Export").on_press(move |w: &mut Window| dialogs::export(w, &export)),
            );
    } else {
        let first = icon_text_button(t, Solid, Some("plus"), "Write the first chapter").key("first-chapter");
        all = all.child(first.on_press(move |w: &mut Window| add_chapter(w, id.clone())));
    }
    let details = button("book-details", "info", "Book details");
    all.child(details.on_press(|w: &mut Window| show_aside(w, AsideTab::Details)))
}

fn about(w: &Window, page: &BookPage, session: &Session, rows: &[OutlineRow], title: El) -> El {
    let t = &w.theme;
    let id = page.session;
    let words: u32 = outline(w, &session.id).map_or(0, |outline| outline.words());
    let top = chapters(rows).filter(|row| row.depth == 1).count();
    let keep_author = move |w: &mut Window, words: String, _: &mut Tx| {
        let words = words.trim();
        session::set(w, id, one("author", if words.is_empty() { Value::Null } else { json!(words) }));
    };
    let keep_goal = move |w: &mut Window, words: String, _: &mut Tx| {
        let goal = whole(&words);
        session::set(w, id, one("goal", if goal == 0 { Value::Null } else { json!(goal) }));
    };
    let plain = |words: String| text(words).font(numeral(T3, NORMAL)).color(t.ink);
    let facts = format!(
        "{}, {}, {}",
        plural(words, "word"),
        plural(pages(words.into()), "page"),
        plural(top as u64, "chapter")
    );
    let goal = session.meta.number("goal").unwrap_or(0.0) as u32;
    let to_go = (goal > words)
        .then(|| text(format!("{} to go", number(goal - words))).font(numeral(T3, NORMAL)).color(t.ink_3).pl(8.0));
    let goal = row()
        .gap(6.0)
        .items_center()
        .child(plain("Goal".into()))
        .child(lines::line(w, page.lines, "book-goal", goal_field, "", keep_goal))
        .child(plain("words".into()))
        .children(to_go);
    col()
        .grow(1.0)
        .shrink()
        .justify_center()
        .gap(5.0)
        .child(title)
        .child(lines::line(w, page.lines, "book-author", author_field, "", keep_author))
        .child(plain(facts).pt(12.0))
        .child(goal)
        .child(actions(w, &session.id, rows))
}

fn manuscript(w: &Window, id: Id<BookPage>, page: &BookPage, book: &str, rows: &[OutlineRow], width: f32) -> El {
    let t = &w.theme;
    let columns = Columns {
        synopsis: if width > 700.0 - 64.0 { (width * 0.42).floor() } else { 0.0 },
        view: chapters(rows).any(|row| row.point_of_view.is_some()),
        when: chapters(rows).any(|row| row.story_time.is_some()),
    };
    let title = |words: &str| text(words.to_owned()).font(ui(T2, FIRM)).color(t.ink_3);
    let head = row()
        .w_full()
        .py(6.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.line_strong)
        .child(title("Chapter").grow(1.0))
        .children((columns.synopsis > 0.0).then(|| cell(title("What happens"), columns.synopsis)))
        .children(columns.view.then(|| cell(title("Point of view"), SIDE)))
        .children(columns.when.then(|| cell(title("When"), SIDE)))
        .child(cell(row().w_full().justify_end().child(title("Words")), COUNT))
        .child(el().w(34.0));
    let find = icon_text_button(t, Plain, Some("arrows-clockwise"), "Find and replace").key("find-in-book");
    let (of_find, of_add) = (book.to_owned(), book.to_owned());
    let find = find.on_press(move |w: &mut Window| {
        workspace_mut(w).show(View::Find(of_find.clone()), Where::Here, None);
    });
    let add = pressable("Add a chapter")
        .key("add-chapter")
        .self_start()
        .h(40.0)
        .ml(5.0)
        .gap(8.0)
        .hover_group()
        .child(glyph("plus", 16.0, t.ink_2).group_color(t.accent))
        .child(text("Add a chapter").font(ui(T3, NORMAL)).color(t.ink_2).group_color(t.accent).a11y_hidden())
        .on_press(move |w: &mut Window| add_chapter(w, of_add.clone()));
    let heading =
        row().w_full().pb(8.0).items_center().justify_between().child(heading(t, "Manuscript", T5)).child(find);
    let lines = chapters(rows).map(|row| chapter(w, id, page, book, row, &columns));
    col().key("chapters").w_full().child(heading).child(head).children(lines).child(add)
}

/// What is kept beside the manuscript, as shelves with their notes.
fn shelves<'a>(w: &'a Window, rows: &'a [OutlineRow]) -> Vec<(&'a str, &'a str, Vec<&'a Row>)> {
    let mut out = Vec::new();
    let library = library(w);
    for top in beside(rows) {
        let inside = library.children(&top.id).map_or(&[][..], |rows| rows);
        let loose = |row: &&Row| !library.holds(&row.id) && !row.has_children && row.icon.is_none();
        for row in inside.iter().filter(|row| !loose(row)) {
            let notes = library.children(&row.id).map_or(&[][..], |rows| rows);
            out.push((&row.id[..], rowmenu::name(&row.title, row.locked), notes.iter().collect()));
        }
        let loose: Vec<&Row> = inside.iter().filter(loose).collect();
        if !loose.is_empty() || inside.is_empty() {
            out.push((&top.id, rowmenu::name(&top.title, top.locked), loose));
        }
    }
    out
}

fn shelf(w: &Window, id: &str, name: &str, notes: &[&Row]) -> El {
    let t = &w.theme;
    let opens = |id: &str| {
        let id = id.to_owned();
        move |w: &mut Window, tx: &mut Tx| open(w, &id, Open::at(Where::of(tx.mods())))
    };
    let heading = pressable(name).key(format!("shelf-{id}")).w(170.0).on_press(opens(id));
    let heading = heading.child(text(name.to_owned()).font(ui(T3, FIRM)).color(t.ink).wrap().a11y_hidden());
    let notes = notes.iter().map(|row_| {
        let name = rowmenu::name(&row_.title, row_.locked);
        pressable(name)
            .key(format!("beside-{}", row_.id))
            .h(32.0)
            .pl(8.0)
            .pr(10.0)
            .gap(8.0)
            .radius(R2)
            .hover_fill(t.panel)
            .on_press(opens(&row_.id))
            .child(glyph(&row_icon(row_), 17.0, t.ink_2))
            .child(text(name.to_owned()).font(ui(T3, NORMAL)).color(t.ink).a11y_hidden())
    });
    let parent = id.to_owned();
    let add = icon_button(t, On::Page, "plus", &format!("New note in {name}"), 16.0, false);
    let add = add.key(format!("shelf-add-{id}"));
    let add = add.on_press(move |_: &mut Window, _: &mut Tx| create(parent.clone(), Kind::Text, None));
    let list = row().grow(1.0).shrink().flex_wrap().gap(2.0).items_center().children(notes).child(add);
    row().w_full().py(5.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], t.line).child(heading).child(list)
}

pub fn view(w: &Window, id: Id<BookPage>, note: Id<NotePage>, pane: u64, width: f32) -> El {
    let t = &w.theme;
    let found = w.get(id).and_then(|page| Some((page, w.get(page.session)?)));
    let Some((page, session)) = found else { return el() };
    let book = &session.id;
    let rows = outline(w, book).map(|outline| outline.rows.clone()).unwrap_or_default();
    let inner = width.min(1020.0) - 64.0;
    let owner = page.session;

    let style = TextStyle { line_height: T7 * 1.15, tracking: -0.015 * T7, weight: 680.0, ..heading_style(T7) };
    let title = note::title(w, note, pane, style).pb(T7 * 0.12);
    let picture = session.meta.text("cover");
    let label = if picture.is_some() { "Change the cover" } else { "Add a cover picture" };
    let author = session.meta.text("author").unwrap_or_default();
    let drawn = cover::view(w, &session.title, author, Cloth::read(session.meta.text("color")), picture, 172.0);
    let cover = shadows(t, el().key("book-cover").role("button").label(label).focusable(true).press_on_return())
        .w(172.0)
        .self_start()
        .radius(3.0)
        .child(drawn)
        .on_press(move |w: &mut Window, tx: &mut Tx| press_cover(w, owner, tx));
    let about = about(w, page, session, &rows, title);
    let wide = width > 700.0;
    let head = if wide { row().w_full().gap(36.0) } else { col().w_full().gap(20.0) }.key("book-head");

    let mut all = col().w_full().px(32.0).pt(36.0).pb(96.0).gap(40.0).child(head.child(cover).child(about));
    if chapters(&rows).next().is_some() {
        let goal = session.meta.number("goal").unwrap_or(0.0) as u64;
        let legend = row().flex_wrap().gap(18.0).pt(10.0).children(Status::ALL.map(|(status, label)| {
            let label = text(label).font(ui(T2, NORMAL)).color(t.ink_3);
            row().gap(6.0).items_center().child(status_mark(Some(status), 12.0, t.ink_3)).child(label)
        }));
        all = all
            .child(col().key("book-strip").w_full().children(strip::tall(w, book, goal, inner)).child(legend))
            .child(manuscript(w, id, page, book, &rows, inner));
        let days: Vec<WritingDay> = page.days.value.iter().flatten().filter(|day| day.book == *book).cloned().collect();
        all = all.children(days::view(t, &days::bars(&days, from(), days::DAYS), settings(w).daily_goal));
    }
    let shelves = shelves(w, &rows);
    if !shelves.is_empty() {
        let list = col().w_full().mt(10.0).border_sides([1.0, 0.0, 0.0, 0.0], t.line);
        let list = list.children(shelves.iter().map(|(id, name, notes)| shelf(w, id, name, notes)));
        all = all.child(col().key("beside").w_full().child(heading(t, "Beside the manuscript", T5)).child(list));
    }
    let middle = row().w_full().justify_center().child(all.max_w(1020.0));
    scroller(&w.theme, format!("book-{pane}"), middle)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(titles: &[&str]) -> Vec<OutlineRow> {
        let row = |title: &&str| OutlineRow { title: (*title).into(), depth: 1, ..OutlineRow::default() };
        titles.iter().map(row).collect()
    }

    #[test]
    fn a_new_chapter_is_named_like_the_others() {
        let next = |titles: &[&str]| next_title(&rows(titles));
        assert_eq!(next(&[]), "Chapter 1");
        assert_eq!(next(&["Chapter 1", "Chapter 9"]), "Chapter 10");
        assert_eq!([next(&["Chương 2:"]), next(&["第3章"]), next(&["7."])], ["Chương 3:", "第4章", "8."]);
        assert_eq!([next(&["The harbour"]), next(&["1984 and after"])], ["", ""]);
    }

    #[test]
    fn writing_goes_on_where_it_was_left() {
        let mut all = rows(&["One", "Two", "Three"]);
        for (row, (edited_at, words)) in all.iter_mut().zip([(1, 10), (2, 20), (3, 0)]) {
            (row.edited_at, row.words) = (edited_at, words);
        }
        assert_eq!(latest(&all).unwrap().title, "Two");
        all.iter_mut().for_each(|row| row.words = 0);
        assert_eq!(latest(&all).unwrap().title, "One");
        assert!(latest(&[]).is_none());
    }
}
