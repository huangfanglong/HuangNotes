//! The settings, a section at a time.

mod appearance;
mod clipper;
mod library;
mod license;
mod protection;
mod setup;
mod shortcuts;
mod sync;
mod telegram;
mod text;

use huangnotes_base::fonts::{NORMAL, STRONG, T3, T4, T6, ui};
use huangnotes_base::ui::{R2, heading};
use huangnotes_base::{Id, Window};
use rune::{Color, Cx, El, Tx, col, row, text as words};

use crate::views::lines::Lines;
use crate::views::parts::{measure, scroller};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Appearance,
    Text,
    Sync,
    Protection,
    Clipper,
    Library,
    Shortcuts,
    License,
}

const SECTIONS: [(Section, &str, &str); 8] = [
    (Section::Appearance, "section-appearance", "Appearance"),
    (Section::Text, "section-text", "Text"),
    (Section::Sync, "section-sync", "Sync"),
    (Section::Protection, "section-protection", "Protected notes"),
    (Section::Clipper, "section-clipper", "Web clipper"),
    (Section::Library, "section-library", "Library and backups"),
    (Section::Shortcuts, "section-shortcuts", "Shortcuts"),
    (Section::License, "section-license", "License"),
];

pub struct SettingsPage {
    section: Section,
    /// What was asked for from outside last.
    asked: Option<Section>,
    lines: Id<Lines>,
    sync: sync::Sync,
    protection: protection::State,
    clipper: clipper::State,
    library: library::State,
    license: license::State,
}

impl SettingsPage {
    pub fn new(w: &mut Window, section: Option<Section>) -> Self {
        Self {
            section: section.unwrap_or_default(),
            asked: section,
            lines: w.add(Lines::default()),
            sync: sync::Sync::default(),
            protection: protection::State::default(),
            clipper: clipper::State::default(),
            library: library::State::default(),
            license: license::State::default(),
        }
    }
}

pub fn close(w: &mut Window, id: Id<SettingsPage>) {
    license::close(w, id);
    if let Some(page) = w.remove(id) {
        w.remove(page.lines);
    }
}

pub fn follow(w: &mut Window, id: Id<SettingsPage>, asked: Option<Section>, tx: &mut Tx) {
    let Some(page) = w.get_mut(id) else { return };
    if asked.is_some() && page.asked != asked {
        page.section = asked.unwrap_or_default();
    }
    page.asked = asked;
    let (section, lines) = (page.section, page.lines);
    if section != Section::License {
        license::close(w, id);
    }
    match section {
        Section::Text => text::follow(w, lines),
        Section::Sync => sync::follow(w, id, tx),
        Section::Protection => protection::follow(w, id),
        Section::Clipper => clipper::follow(w, id),
        Section::Library => library::follow(w, id),
        Section::License => license::follow(w, id),
        Section::Appearance | Section::Shortcuts => {}
    }
}

/// What a section consists of, one below another.
fn rows() -> El {
    col().w_full().gap(18.0)
}

fn title(w: &Window, name: &str) -> El {
    heading(&w.theme, name, T4).pt(18.0)
}

fn prose(w: &Window, text: &str) -> El {
    huangnotes_base::ui::words(&w.theme, text).color(w.theme.ink_2).max_w(measure(60.0))
}

fn problem(w: &Window, text: &str) -> El {
    prose(w, text).key("problem").role("alert").color(w.theme.bad)
}

fn buttons(all: impl IntoIterator<Item = El>) -> El {
    row().w_full().flex_wrap().gap(8.0).children(all)
}

pub fn view(w: &Window, id: Id<SettingsPage>, width: f32, cx: &mut Cx<Window>) -> El {
    let t = &w.theme;
    let Some(page) = w.get(id) else { return col() };
    let narrow = width <= 760.0;
    let names = SECTIONS.iter().map(|&(section, key, name)| {
        let on = page.section == section;
        let base = row()
            .key(key)
            .role("button")
            .label(name)
            .focusable(true)
            .press_on_return()
            .min_h(32.0)
            .px(10.0)
            .py(5.0)
            .items_center()
            .radius(R2)
            .fill(if on { t.tint } else { Color::TRANSPARENT })
            .a11y_selected(on);
        let base = if on { base } else { base.hover_fill(t.panel) };
        let style = ui(T3, if on { STRONG } else { NORMAL });
        base.child(words(name).font(style).color(if on { t.ink } else { t.ink_2 }).a11y_hidden()).on_press(
            move |w: &mut Window| {
                if let Some(page) = w.get_mut(id) {
                    page.section = section;
                }
            },
        )
    });
    let list = if narrow {
        row().w_full().px(12.0).py(8.0).scroll_x()
    } else {
        col().w(196.0).h_full().pl(20.0).pr(8.0).py(24.0)
    };
    let list = list.role("navigation").label("Settings").gap(1.0).children(names);
    let name = SECTIONS.iter().find(|(section, ..)| *section == page.section).map_or("", |(.., name)| name);
    // Each section begins at its top.
    let key = format!("settings-{}-{name}", id.number());
    // The license is a long text, with tables.
    let widest = if page.section == Section::License { 720.0 } else { 560.0 };
    let wide = width - if narrow { 40.0 } else { 260.0 };
    let content = match page.section {
        Section::Appearance => appearance::view(w),
        Section::Text => text::view(w, page.lines, wide.min(widest)),
        Section::Sync => sync::view(w, id),
        Section::Protection => protection::view(w, id),
        Section::Clipper => clipper::view(w, id),
        Section::Library => library::view(w, id),
        Section::Shortcuts => shortcuts::view(w),
        Section::License => license::view(w, id, wide.min(widest), &key, cx),
    };
    let content = col().w_full().max_w(widest).gap(20.0).child(heading(t, name, T6)).child(content);
    let content = if narrow { content.max_w(widest.max(600.0)) } else { content };
    let body = col().w_full().px(if narrow { 20.0 } else { 32.0 }).pt(if narrow { 12.0 } else { 24.0 }).pb(80.0);
    let body = scroller(&w.theme, key, body.child(content)).shrink().min_w(0.0);
    let base = if narrow { col() } else { row() };
    base.w_full().grow(1.0).min_h(0.0).child(list).child(body)
}
