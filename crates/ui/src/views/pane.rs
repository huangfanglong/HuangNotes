//! One page of a tab: what is built for its view, and the line above it.

use huangnotes_base::fonts::{NORMAL, T2, ui};
use huangnotes_base::types::{Kind, Row};
use huangnotes_base::ui::menu::{At, Entry};
use huangnotes_base::ui::{On, R1, icon_button, off, with_keys};
use huangnotes_base::{Id, Window, attempt};
use rune::{Cx, El, Tx, col, el, row, text};

use crate::editors::{Connections, Editor};
use crate::state::library::{ROOT, library, parent_of};
use crate::state::session::{self, Session};
use crate::state::settings::{change, settings};
use crate::state::workspace::{self, Open, Pane, Tab, View, Where, open, workspace, workspace_mut};
use crate::views::find::FindPage;
use crate::views::note::NotePage;
use crate::views::parts::pressable;
use crate::views::read::ReadPage;
use crate::views::recent::RecentPage;
use crate::views::settings::SettingsPage;
use crate::views::shell::{self, frame};
use crate::views::trash::TrashPage;
use crate::views::{dialogs, note, status, strip, text_panel};
use crate::{commands, rowmenu};

/// What is on a page. Each has a state of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    Note(Id<NotePage>),
    Read(Id<ReadPage>),
    Graph(Connections),
    Find(Id<FindPage>),
    Trash(Id<TrashPage>),
    Settings(Id<SettingsPage>),
    Recent(Id<RecentPage>),
}

/// What was built for the view of a pane.
pub struct Page {
    view: View,
    /// The note it is about.
    pub session: Option<Id<Session>>,
    body: Body,
    /// How often its note had been read when its line of the tree was looked for.
    located: Option<u64>,
    editor: Option<Editor>,
}

impl Page {
    fn build(w: &mut Window, view: View) -> Self {
        let session = view.id().map(|id| session::open(w, id));
        let body = match (&view, session) {
            (View::Note(_), Some(session)) => {
                let page = NotePage::new(w, session);
                Body::Note(w.add(page))
            }
            (View::Read(_), Some(session)) => {
                let page = ReadPage::new(w, session);
                Body::Read(w.add(page))
            }
            (View::Graph(id), _) => Body::Graph(Connections::open(w, id)),
            (View::Find(id), _) => Body::Find(w.add(FindPage::new(id))),
            (View::Trash, _) => Body::Trash(w.add(TrashPage::default())),
            (View::Settings(section), _) => {
                let page = SettingsPage::new(w, *section);
                Body::Settings(w.add(page))
            }
            _ => Body::Recent(w.add(RecentPage::default())),
        };
        Self { view, session, body, located: None, editor: None }
    }

    /// Lets go of everything. What is still unsaved was read before.
    pub fn close(self, w: &mut Window) {
        match self.body {
            Body::Note(id) => note::close(w, id),
            Body::Read(id) => crate::views::read::close(w, id),
            Body::Graph(graph) => graph.close(w),
            Body::Find(id) => drop(w.remove(id)),
            Body::Trash(id) => drop(w.remove(id)),
            Body::Settings(id) => crate::views::settings::close(w, id),
            Body::Recent(id) => drop(w.remove(id)),
        }
        if let Some(session) = self.session {
            session::close(w, session);
        }
    }

    pub fn editor(&self) -> Option<Editor> {
        self.editor
    }

    pub fn body(&self) -> Body {
        self.body
    }
}

/// Builds what the panes that can be seen need, and keeps it in step with their notes.
pub fn follow(w: &mut Window, tx: &mut Tx) -> bool {
    let mut changed = false;
    for page in workspace_mut(w).take_left() {
        page.close(w);
    }
    let front = workspace(w).tab().number;
    if workspace_mut(w).turned() {
        let behind = workspace(w).tabs().iter().filter(|tab| tab.number != front).flat_map(|tab| &tab.panes);
        for page in behind.filter_map(|pane| pane.page.as_ref()) {
            page.editor.into_iter().for_each(|editor| editor.rest(w));
            if let Body::Read(id) = page.body {
                crate::views::read::rest(w, id);
            }
        }
    }
    let seen = workspace(w).tabs().iter().filter(|tab| tab.seen);
    let panes: Vec<(u64, bool, bool)> = seen
        .flat_map(|tab| {
            let there = tab.number == front;
            tab.panes.iter().enumerate().map(move |(at, pane)| (pane.number, there, there && at == tab.active))
        })
        .collect();
    for (pane, front, active) in panes {
        changed |= follow_pane(w, pane, front, active, tx);
    }
    changed
}

fn follow_pane(w: &mut Window, number: u64, front: bool, active: bool, tx: &mut Tx) -> bool {
    let mut changed = false;
    let Some(pane) = workspace(w).find(number) else { return false };
    let stale = pane.page.as_ref().is_none_or(|page| !page.view.same(&pane.view));
    let graph = match (&pane.view, pane.page.as_ref().map(Page::body)) {
        (View::Graph(note), Some(Body::Graph(graph))) if stale => Some((graph, note.clone())),
        _ => None,
    };
    if let Some((graph, note)) = graph {
        walk(w, number, graph, &note);
        changed = true;
    } else if stale {
        let view = pane.view.clone();
        if let Some(old) = workspace_mut(w).find_mut(number).and_then(|pane| pane.page.take()) {
            old.close(w);
        }
        let page = Page::build(w, view);
        if let Some(pane) = workspace_mut(w).find_mut(number) {
            pane.page = Some(page);
        }
        changed = true;
    }
    let Some(pane) = workspace(w).find(number) else { return changed };
    let Some(page) = &pane.page else { return changed };
    let (body, session, section) = (page.body, page.session, settings_section(&pane.view));
    match body {
        Body::Note(id) => {
            let editor = note::follow(w, id, number, active, tx);
            if let Some(page) = workspace_mut(w).find_mut(number).and_then(|pane| pane.page.as_mut()) {
                changed |= std::mem::replace(&mut page.editor, editor) != editor;
            }
        }
        // Lists in tabs behind are read again when somebody looks at them.
        _ if !front => {}
        Body::Read(id) => crate::views::read::follow(w, id, tx),
        Body::Find(id) => crate::views::find::follow(w, id, tx),
        Body::Trash(id) => crate::views::trash::follow(w, id),
        Body::Settings(id) => crate::views::settings::follow(w, id, section, tx),
        Body::Recent(id) => crate::views::recent::follow(w, id, tx),
        Body::Graph(_) => {}
    }
    changed | follow_note(w, number, active, session)
}

/// Another note goes to the middle of a graph. The notes that are there already move along.
fn walk(w: &mut Window, number: u64, graph: Connections, note: &str) {
    let session = session::open(w, note);
    graph.centre(w, note);
    let page = workspace_mut(w).find_mut(number).and_then(|pane| pane.page.as_mut());
    let old = page.and_then(|page| {
        page.view = View::Graph(note.to_owned());
        page.located = None;
        page.session.replace(session)
    });
    if let Some(old) = old {
        session::close(w, old);
    }
}

fn settings_section(view: &View) -> Option<crate::views::settings::Section> {
    if let View::Settings(section) = view { *section } else { None }
}

/// Title and icon of the tab, and the line of the tree, follow the note.
fn follow_note(w: &mut Window, number: u64, active: bool, session: Option<Id<Session>>) -> bool {
    let known = session.and_then(|id| w.get(id)).and_then(|session| Some((session, session.note.clone()?)));
    let Some((session, note)) = known else {
        if active && session.is_none() {
            workspace_mut(w).book = None;
        }
        return false;
    };
    let (title, loads, book) = (session.title.clone(), session.loads, session.book().map(str::to_owned));
    if active && workspace(w).book != book {
        workspace_mut(w).book = book;
    }
    let Some(pane) = workspace_mut(w).find_mut(number) else { return false };
    let before = (pane.title.clone(), pane.icon.clone());
    pane.label(&note);
    if !note.locked {
        // While it is being typed, it isn't in the note yet.
        pane.title = title;
    }
    let changed = (&pane.title, &pane.icon) != (&before.0, &before.1);
    if let Some(page) = pane.page.as_mut()
        && active
        && page.located != Some(loads)
    {
        page.located = Some(loads);
        attempt(workspace::locate(number, note));
    } else if !active && let Some(page) = pane.page.as_mut() {
        page.located = None;
    }
    changed
}

/// The note as the tree would show it, for its menu.
fn as_row(w: &Window, session: &Session) -> Option<Row> {
    let note = session.note.as_ref()?;
    let by_line = workspace(w).selected().and_then(parent_of);
    let parent = by_line.or(session.path().last().map(|crumb| &crumb.id[..])).unwrap_or(ROOT);
    Some(Row {
        id: note.id.clone(),
        parent: parent.into(),
        title: session.title.clone(),
        kind: note.kind,
        has_children: library(w).find(&note.id).is_none_or(|row| row.has_children),
        places: note.places.len() as u32,
        protected: note.protected,
        locked: note.locked,
        icon: session.meta.icon().map(str::to_owned),
        color: session.meta.text("color").map(str::to_owned),
        status: session.meta.status(),
        outside: !session.meta.included(),
        words: note.words,
    })
}

fn more(w: &mut Window, session: Id<Session>, pane: u64, tx: &mut Tx) {
    let Some(row) = w.get(session).and_then(|session| as_row(w, session)) else { return };
    let mut entries: Vec<Entry> = vec![commands::CONNECTIONS.item().into(), commands::KEEP.item().into(), Entry::Line];
    let key = workspace(w).selected().unwrap_or(&row.id).to_owned();
    entries.extend(rowmenu::row(w, &row, &key, move |_, tx| tx.focus(note::title_key(pane), false)));
    w.open_menu(At::BelowRight(format!("more-{pane}")), entries, tx);
}

fn way(w: &Window, pane: &Pane, session: Option<&Session>, active: bool) -> El {
    let t = &w.theme;
    let mut way = row().role("navigation").label("Where this note is").grow(1.0).shrink().min_w(0.0).px(8.0).gap(5.0);
    way = way.items_center().clip_x();
    let Some(session) = session else { return way };
    for crumb in session.path() {
        let id = crumb.id.clone();
        let name = rowmenu::name(&crumb.title, crumb.title.is_empty()).to_owned();
        let link = pressable(name.clone())
            .key(format!("crumb-{}-{id}", pane.number))
            .shrink_by(4.0)
            .min_w(34.0)
            .radius(R1)
            .hover_group()
            .on_press(move |w: &mut Window| open(w, &id, Open::default()))
            .child(text(name).font(ui(T2, NORMAL)).color(t.ink_3).group_color(t.ink).truncate().a11y_hidden());
        way = way.child(link).child(text("/").font(ui(T2, NORMAL)).color(t.ink_3).a11y_hidden());
    }
    let title = match &session.note {
        Some(note) => rowmenu::name(&session.title, note.locked),
        None => "",
    };
    let ink = if active { t.ink } else { t.ink_2 };
    way.child(text(title.to_owned()).font(ui(T2, NORMAL)).color(ink).truncate().min_w(52.0))
}

fn head(w: &Window, tab: &Tab, at: usize, width: f32) -> El {
    let t = &w.theme;
    let pane = &tab.panes[at];
    let number = pane.number;
    let id = pane.page.as_ref().and_then(|page| page.session);
    let session = id.and_then(|id| w.get(id));
    let note = session.and_then(|session| session.note.as_ref());
    let several = tab.panes.len() > 1;
    let narrow = frame(w).narrow();
    let button = |name: &str, icon: &str, label: &str, keys: Option<&str>, on: bool| {
        with_keys(icon_button(t, On::Page, icon, label, 18.0, on), keys).key(format!("{name}-{number}"))
    };
    let step = |name, icon, label, keys, none: bool, go: fn(&mut Pane)| {
        let button = button(name, icon, label, Some(keys), false).on_press(move |w: &mut Window| {
            if let Some(pane) = workspace_mut(w).find_mut(number) {
                go(pane);
            }
        });
        off(button, none)
    };
    let back = step("back", "arrow-left", "Back", "Alt+ArrowLeft", pane.back.is_empty(), Pane::step_back);
    let forward =
        step("forward", "arrow-right", "Forward", "Alt+ArrowRight", pane.forward.is_empty(), Pane::step_forward);

    let mut tools = row().gap(2.0).items_center();
    let sets = session.is_some_and(|session| {
        let kinds = matches!(session.kind(), Some(Kind::Text | Kind::Book));
        !session.locked() && !session.fixed() && kinds && note_or_read(&pane.view)
    });
    if let Some(id) = id.filter(|_| sets) {
        let label = "Typeface, size and page width";
        let text = button("text", "text-aa", label, None, false);
        tools = tools.child(text.on_press(move |w: &mut Window, tx: &mut Tx| text_panel::open(w, number, id, tx)));
    }
    if let (true, Some(id), Some(_)) = (pane.view.is_note(), id, note) {
        tools =
            tools.child(button("focus", "corners-out", "Focus mode", Some("F11"), false).on_press(commands::FOCUS.run));
        if !several && !narrow {
            let view = pane.view.clone();
            let beside = button("beside", "square-split-horizontal", "Open a second page beside", None, false);
            tools = tools.child(beside.on_press(move |w: &mut Window| {
                workspace_mut(w).show(view.clone(), Where::Beside, None);
            }));
        }
        if !narrow {
            let aside = button("aside", "info", "Side panel", Some("Mod+Alt+B"), settings(w).aside);
            tools = tools.child(aside.on_press(|w: &mut Window| change(w, |all| all.aside = !all.aside)));
        }
        let more_ = button("more", "dots-three", "More", None, false);
        tools = tools.child(more_.on_press(move |w: &mut Window, tx: &mut Tx| more(w, id, number, tx)));
    }
    if several {
        let close = button("close-pane", "x", "Close this page", None, false);
        tools = tools.child(close.on_press(move |w: &mut Window| workspace_mut(w).close(number)));
    }
    // Beside another page there may be room for little more than the buttons.
    let steps = (width > 200.0).then(|| row().gap(2.0).child(back).child(forward));
    let active = several && at == tab.active;
    let middle = if width > 300.0 { way(w, pane, session, active) } else { el().grow(1.0) };
    row().w_full().h(44.0).px(10.0).gap(2.0).items_center().children(steps).child(middle).child(tools)
}

fn note_or_read(view: &View) -> bool {
    matches!(view, View::Note(_) | View::Read(_))
}

fn body(w: &Window, pane: &Pane, page: &Page, width: f32, cx: &mut Cx<Window>) -> El {
    match page.body {
        Body::Note(id) => note::view(w, id, pane, width, cx),
        Body::Read(id) => crate::views::read::view(w, id, pane.number, width, cx),
        Body::Graph(graph) => graph.view(w, cx).w_full().grow(1.0).min_h(0.0),
        Body::Find(id) => crate::views::find::view(w, id, page.session),
        Body::Trash(id) => crate::views::trash::view(w, id, width),
        Body::Settings(id) => crate::views::settings::view(w, id, width, cx),
        Body::Recent(id) => crate::views::recent::view(w, id, width),
    }
}

pub fn view(tab: &Tab, at: usize, w: &Window, cx: &mut Cx<Window>) -> El {
    let pane = &tab.panes[at];
    let number = pane.number;
    let focus = workspace(w).focus;
    let width = shell::page_width(w);
    let session = pane.page.as_ref().and_then(|page| page.session).and_then(|id| w.get(id));
    let title = session.map_or(pane.view.face().0, |session| &session.title);
    let mut all = col().role("region").label(title.to_owned());
    if !focus {
        all = all.child(head(w, tab, at, width).key("head"));
        let of_chapter = session.filter(|session| pane.view.is_note() && session.chapter());
        let of_reading =
            session.filter(|session| matches!(pane.view, View::Read(_)) && session.kind() == Some(Kind::Book));
        if let Some(session) = of_chapter
            && let Some(book) = session.book()
        {
            all = all.children(strip::view(w, book, Some(&session.id), number, width));
        } else if let Some(session) = of_reading {
            all = all.children(strip::for_reading(w, &session.id, number, width));
        }
    }
    let Some(page) = &pane.page else { return all };
    all = all.child(body(w, pane, page, width, cx));
    if !focus && pane.view.is_note() {
        let shown = page.session.filter(|id| w.get(*id).is_some_and(|s| s.note.is_some() && !s.locked()));
        all = all.children(shown.and_then(|id| status::view(w, id, page.editor, width)));
    }
    if focus && at == tab.active {
        let leave = with_keys(
            icon_button(&w.theme, On::Page, "corners-in", "Back to the whole window", 18.0, false),
            Some("Escape"),
        );
        let leave = leave.key("leave-focus").on_press(commands::FOCUS.run);
        let corner = el().key("focus-corner").pin(None, Some(8.0), Some(10.0), None).hover_group();
        all = all.child(corner.child(leave.group_opacity(0.0, 1.0)));
    }
    // Whatever is used on a page makes it the active one.
    all.on_layout(move |w: &mut Window, area: [f32; 4]| {
        if let Some(pane) = workspace(w).find(number) {
            pane.area.set(area);
        }
    })
    .on_focus_within_change(move |w: &mut Window, there: bool, _: &mut Tx| {
        if there {
            workspace_mut(w).enter(number);
        }
    })
}

/// A press on a page makes it the active one, even if the keyboard is there already.
pub fn press(w: &mut Window, x: f32, y: f32) {
    if dialogs::busy(w) || text_panel::is_open(w) {
        return;
    }
    let inside = |pane: &&Pane| {
        let [left, top, width, height] = pane.area.get();
        (left..left + width).contains(&x) && (top..top + height).contains(&y)
    };
    if let Some(pane) = workspace(w).tab().panes.iter().find(inside).map(|pane| pane.number) {
        workspace_mut(w).enter(pane);
    }
}
