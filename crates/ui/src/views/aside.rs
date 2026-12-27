//! The panel at the side: details, links, history and comments of the note.

use huangnotes_base::fonts::{T2, ui};
use huangnotes_base::types::Kind;
use huangnotes_base::ui::R2;
use huangnotes_base::{Id, Window};
use rune::{Color, Cx, El, col, el, row, text};

use crate::state::session::{self, Session};
use crate::state::settings::{AsideTab, change, settings};
use crate::state::workspace::workspace;
use crate::views::comments;
use crate::views::details::{self, Details};
use crate::views::history::{self, History};
use crate::views::links::{self, Links};
use crate::views::parts::scroller;
use crate::views::shell::frame;

pub const WIDTH: f32 = 316.0;

/// What is open in the panel. It goes with the note it is about.
struct Open {
    session: Id<Session>,
    details: Id<Details>,
    links: Id<Links>,
    history: Id<History>,
}

#[derive(Default)]
pub struct Aside(Option<Open>);

const TABS: [(AsideTab, &str, &str); 4] = [
    (AsideTab::Details, "aside-details", "Details"),
    (AsideTab::Links, "aside-links", "Links"),
    (AsideTab::History, "aside-history", "History"),
    (AsideTab::Comments, "aside-comments", "Comments"),
];

pub fn shown(w: &Window) -> bool {
    let workspace = workspace(w);
    !workspace.focus && !frame(w).narrow() && settings(w).aside && workspace.pane().view.is_note()
}

/// Only a text has comments.
fn tabs(session: Option<&Session>) -> impl Iterator<Item = &'static (AsideTab, &'static str, &'static str)> {
    let text = session.is_some_and(|session| session.kind() == Some(Kind::Text));
    TABS.iter().filter(move |(tab, ..)| text || *tab != AsideTab::Comments)
}

fn tab(w: &Window, session: Option<&Session>) -> AsideTab {
    let chosen = settings(w).aside_tab;
    if tabs(session).any(|(tab, ..)| *tab == chosen) { chosen } else { AsideTab::Details }
}

pub fn follow(w: &mut Window) -> bool {
    let wanted = workspace(w).note().filter(|_| shown(w)).map(str::to_owned);
    let open = w.the::<Aside>().0.as_ref().and_then(|open| w.get(open.session)).map(|session| session.id.clone());
    let changed = wanted != open;
    if changed {
        if let Some(old) = w.the_mut::<Aside>().0.take() {
            w.remove(old.links);
            w.remove(old.history);
            details::close(w, old.details);
            session::close(w, old.session);
        }
        if let Some(id) = wanted {
            let session = session::open(w, &id);
            let details = details::open(w, session);
            let (links, history) = (w.add(Links::new(session)), w.add(History::new(session)));
            w.the_mut::<Aside>().0 = Some(Open { session, details, links, history });
        }
    }
    let Some(open) = &w.the::<Aside>().0 else { return changed };
    let (session, details, links, history) = (open.session, open.details, open.links, open.history);
    let ready = w.get(session).filter(|session| session.note.is_some() && !session.locked());
    match ready.map(|session| tab(w, Some(session))) {
        Some(AsideTab::Details) => details::follow(w, details),
        Some(AsideTab::Links) => links::follow(w, links),
        Some(AsideTab::History) => history::follow(w, history),
        Some(AsideTab::Comments) | None => {}
    }
    changed
}

pub fn view(w: &Window, cx: &mut Cx<Window>) -> El {
    let t = &w.theme;
    let open = w.the::<Aside>().0.as_ref();
    let session = open.and_then(|open| w.get(open.session));
    let now = tab(w, session);
    let head = tabs(session).map(|(tab, key, label)| {
        let on = *tab == now;
        let base = el()
            .key(*key)
            .role("tab")
            .label(*label)
            .a11y_selected(on)
            .focus_selected(on)
            .focusable(true)
            .h(28.0)
            .px(9.0)
            .center()
            .radius(R2)
            .fill(if on { t.page } else { Color::TRANSPARENT })
            .on_press(move |w: &mut Window| change(w, |all| all.aside_tab = *tab));
        let base = if on { base.border(1.0, t.line) } else { base.hover_fill(t.well) };
        base.child(text(*label).font(ui(T2, 540.0)).color(if on { t.ink } else { t.ink_2 }).a11y_hidden())
    });
    let head = row()
        .key("aside-tabs")
        .role("tablist")
        .focus_group()
        .focus_follows()
        .w_full()
        .h(44.0)
        .px(10.0)
        .gap(2.0)
        .items_center()
        .children(head);
    let content = open.filter(|_| session.is_some_and(|session| session.note.is_some() && !session.locked()));
    let content = content.map(|open| {
        let content = match now {
            AsideTab::Details => details::view(w, open.details, cx),
            AsideTab::Links => links::view(w, open.links),
            AsideTab::History => history::view(w, open.history),
            AsideTab::Comments => comments::view(w),
        };
        content.key(format!("{now:?}-{}", open.session.number()))
    });
    let body = el().w_full().px(18.0).pt(8.0).pb(40.0).children(content);
    col()
        .key("aside")
        .role("complementary")
        .label("About this note")
        .w(WIDTH)
        .h_full()
        .fill(t.panel)
        .border_sides([0.0, 0.0, 0.0, 1.0], t.line)
        .child(head)
        .child(scroller(&w.theme, "aside-body", body))
}
