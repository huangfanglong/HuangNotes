//! The page of a note: its icon and title, and the editor for what it holds.

use huangnotes_base::fonts::{NORMAL, STRONG, T3, T5, family, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::look::Look;
use huangnotes_base::time::{left, now};
use huangnotes_base::types::Kind;
use huangnotes_base::ui::{self as controls, Plain, R2, Solid, button, icon_text_button};
use huangnotes_base::{Id, Window, api, attempt};
use rune::tok::TextStyle;
use rune::{Color, Cx, El, Key, KeyEvent, TextEdit, Tx, col, el, row, text, text_input};
use serde_json::json;

use crate::editors::{self, Editor, Setting};
use crate::icons::list_icon;
use crate::state::library::{self, library, one};
use crate::state::session::{self, Session};
use crate::state::settings::settings;
use crate::state::workspace::{Pane, workspace, workspace_mut};
use crate::views::book::{self, BookPage};
use crate::views::edges::{self, Edges};
use crate::views::parts::scroller;
use crate::views::version::{self, VersionPage};
use crate::views::{dialogs, inside};

/// What is printed between scenes unless a note says something else.
pub const SCENE_BREAK: &str = "* * *";

pub struct NotePage {
    pub session: Id<Session>,
    editor: Option<Editor>,
    /// The version of the content that the editor shows, and the edits that were noticed.
    seen: u64,
    edits: u64,
    setting: Option<Setting>,
    title: TextEdit,
    book: Option<Id<BookPage>>,
    version: Option<Id<VersionPage>>,
    edges: Id<Edges>,
    /// Asked for the notes inside.
    opened: bool,
}

pub fn title_key(pane: u64) -> String {
    format!("title-{pane}")
}

fn scroller_key(pane: u64) -> String {
    format!("page-{pane}")
}

impl NotePage {
    pub fn new(w: &mut Window, session: Id<Session>) -> Self {
        let edges = w.add(Edges::new(session));
        Self {
            session,
            editor: None,
            seen: 0,
            edits: 0,
            setting: None,
            title: TextEdit::new(""),
            book: None,
            version: None,
            edges,
            opened: false,
        }
    }

    /// Opens the editor, gives it what came from elsewhere, and notices what was written.
    fn edit(&mut self, w: &mut Window, tx: &mut Tx) {
        let Some(session) = w.get(self.session) else { return };
        let Some(note) = session.note.clone() else { return };
        // What isn't saved of a note that is gone stays to be read.
        if note.locked || session.underway() || session.missing && !session.dirty() {
            if let Some(editor) = self.editor.take() {
                // What isn't saved yet waits until the note is unlocked again.
                editor.finish(w);
                session::collect(w, self.session, editor);
                editor.close(w);
            }
            return;
        }
        let (version, content, title) = (session.version, session.content.clone(), session.title.clone());
        let fixed = session.fixed();
        if self.editor.is_none() && version > 0 {
            // Another page may show more than what is saved.
            let content = session::latest(w, self.session).unwrap_or_default();
            self.editor = Editor::open(w, note.kind, &note.id, &note.title, &content, fixed);
            self.seen = version;
            self.edits = self.editor.map_or(0, |editor| editor.edits(w));
            self.setting = None;
        }
        let Some(editor) = self.editor else { return };
        if self.seen != version {
            self.seen = version;
            editor.replace(w, &content);
            self.edits = editor.edits(w);
        }
        let edits = editor.edits(w);
        if self.edits != edits {
            self.edits = edits;
            session::edited(w, self.session, editor, tx.clock());
        }
        editor.set_readonly(w, fixed);
        if let Some(spelling) = w.get(self.session).map(|session| session.spelling(w)) {
            editor.set_spelling(w, spelling);
        }
        editor.set_title(w, &title);
        self.set(w, editor);
        if let Some(count) = editor.count(w)
            && let Some(session) = w.get_mut(self.session)
        {
            (session.words, session.chars) = (count.words, count.chars);
        }
    }

    /// Tells a text how it looks now, if that has changed.
    fn set(&mut self, w: &mut Window, editor: Editor) {
        let Some(session) = w.get(self.session).filter(|session| session.kind() == Some(Kind::Text)) else { return };
        let setting = Setting {
            look: session.look(w),
            in_book: session.chapter(),
            scene_break: session.meta.text("sceneBreak").unwrap_or(SCENE_BREAK).into(),
            language: session.language().map(str::to_owned),
            readonly: session.fixed(),
            typewriter: settings(w).typewriter || workspace(w).focus,
            dim: settings(w).dim,
            print: editors::print(settings(w)),
            followed: !session.chapter() && library(w).holds(&session.id),
        };
        if self.setting.as_ref() != Some(&setting) {
            editor.set(w, setting.clone());
            self.setting = Some(setting);
        }
    }
}

pub fn follow(w: &mut Window, id: Id<NotePage>, pane: u64, active: bool, tx: &mut Tx) -> Option<Editor> {
    w.lend(id, |page, w| {
        page.edit(w, tx);
        let session = w.get(page.session)?;
        let (note, kind) = (session.id.clone(), session.kind());
        if page.title.text != session.title {
            page.title.replace_text(&session.title);
        }
        if kind == Some(Kind::Book) {
            let book = page.book.unwrap_or_else(|| {
                let book = BookPage::new(w, page.session);
                w.add(book)
            });
            page.book = Some(book);
            if active {
                book::follow(w, book);
            }
        }
        let shown = workspace(w).find(pane).and_then(|pane| pane.version.clone()).filter(|_| active);
        version::follow(w, &mut page.version, page.session, shown);
        edges::follow(w, page.edges);
        if kind.is_some() && !std::mem::replace(&mut page.opened, true) {
            attempt(library::load_missing(vec![note.clone()]));
        }
        if kind.is_some() && workspace(w).name_next.as_ref() == Some(&note) && active {
            workspace_mut(w).name_next = None;
            let end = page.title.text.len();
            page.title.set_selection(0, end);
            tx.focus_when_shown(title_key(pane), false);
        }
        if let Some(editor) = page.editor
            && active
            && workspace(w).jump.as_ref().is_some_and(|jump| jump.id == note)
            && let Some(jump) = workspace_mut(w).jump.take()
        {
            editor.find(w, &jump.text, tx);
        }
        page.editor
    })
    .flatten()
}

pub fn close(w: &mut Window, id: Id<NotePage>) {
    let Some(page) = w.remove(id) else { return };
    if let Some(editor) = page.editor {
        editor.finish(w);
        session::collect(w, page.session, editor);
        editor.close(w);
    }
    if let Some(book) = page.book {
        book::close(w, book);
    }
    if let Some(shown) = page.version {
        version::close(w, shown);
    }
    w.remove(page.edges);
}

/// The icon of the note, which opens the list of all icons.
fn sign(w: &Window, id: Id<Session>, pane: u64, size: f32) -> El {
    let t = &w.theme;
    let Some(session) = w.get(id) else { return el() };
    let holds = !session.chapter() && library(w).holds(&session.id);
    let icon = list_icon(session.kind().unwrap_or_default(), session.meta.icon(), holds);
    let label = "Change the icon";
    let button = el()
        .key(format!("sign-{pane}"))
        .role("button")
        .label(label)
        .help(label)
        .size(36.0, 36.0)
        .center()
        .radius(R2)
        .child(glyph(&icon, size, t.ink_3));
    if session.fixed() {
        return button;
    }
    button.focusable(true).press_on_return().hover_fill(t.panel).on_press(move |w: &mut Window| {
        let now = w.get(id).and_then(|session| session.meta.icon()).map(str::to_owned);
        dialogs::icon(w, now, move |w, icon, _| session::set(w, id, one("icon", json!(icon))));
    })
}

/// The title as a field. Enter goes on to what the note holds.
pub fn title(w: &Window, id: Id<NotePage>, pane: u64, style: TextStyle) -> El {
    let t = &w.theme;
    let Some((page, session)) = w.get(id).and_then(|page| Some((page, w.get(page.session)?))) else { return el() };
    let placeholder = if session.kind() == Some(Kind::Text) { "Title" } else { "Name" };
    let owner = page.session;
    text_input(&page.title, style)
        .key(title_key(pane))
        .label("Title")
        .placeholder(placeholder, t.ink_3.alpha(0.75))
        .color(t.ink)
        .caret(t.accent, t.selection())
        .no_focus_ring()
        .w_full()
        .read_only(session.fixed())
        .on_edit_opt(move |w: &mut Window| Some(&mut w.get_mut(id)?.title))
        .on_input_change(move |w: &mut Window, _: &mut Tx| {
            let Some(page) = w.get_mut(id) else { return };
            // Lines are for texts. Pasted ones become one.
            if page.title.text.contains(['\n', '\r']) {
                let (words, caret) = (page.title.text.replace(['\n', '\r'], " "), page.title.focus);
                page.title.replace_text(&words);
                page.title.set_caret(caret);
            }
            let title = page.title.text.clone();
            session::rename(w, owner, title);
        })
        .on_focus_lost(move |_: &mut Window, _: &mut Tx| huangnotes_base::tasks::spawn(session::flush(owner)))
        .on_key_preview(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| {
            let Some(page) = w.get(id) else { return false };
            let at_end = page.title.focus == page.title.text.len();
            if event.key != Key::Enter && !(event.key == Key::Down && at_end) {
                return false;
            }
            match page.editor {
                Some(editor) => editor.enter(w, tx),
                None => tx.blur(),
            }
            true
        })
}

/// Where a text of this look begins at the left of a page.
pub fn gutter(look: &Look, width: f32) -> f32 {
    (width - look.text_width(width)) / 2.0
}

fn message(w: &Window, title: &str, words: &str, action: Option<El>) -> El {
    let content = col()
        .w_full()
        .max_w(460.0)
        .padding(24.0)
        .gap(12.0)
        .items_start()
        .child(controls::heading(&w.theme, title, T5))
        .child(controls::words(&w.theme, words).color(w.theme.ink_2))
        .children(action);
    el().w_full().grow(1.0).center().child(content)
}

/// A line above the page about its state.
fn notice(ground: Color) -> El {
    row().w_full().gap(12.0).items_center().justify_between().radius(R2).fill(ground)
}

fn notices(w: &Window, owner: Id<Session>, session: &Session) -> Vec<El> {
    let t = &w.theme;
    let mut all = Vec::new();
    if session.missing {
        let keep = button(t, Plain, "Keep it as a new note").key("keep-anew");
        let keep = keep.on_press(move |_: &mut Window, _: &mut Tx| attempt(session::keep_anew(owner)));
        let words = "This note was deleted for good. What you see here isn't saved any more.";
        let words = text(words).role("alert").font(ui(T3, NORMAL)).color(t.bad).wrap();
        let line = notice(t.bad_tint).pl(14.0).pr(6.0).py(6.0).child(words.shrink()).child(keep);
        all.push(el().key("gone").w_full().px(16.0).py(6.0).child(line));
        return all;
    }
    if session.trashed() {
        let goes = session.note.as_ref().and_then(|note| note.goes_at).and_then(|at| left(at, now()));
        let staying = goes.map_or(String::new(), |left| format!(", {left}"));
        let id = session.id.clone();
        let back = button(t, Plain, "Take it out").key("restore").on_press(move |_: &mut Window, _: &mut Tx| {
            let args = json!({ "id": id });
            attempt(async move { api::tell("trash.restore", args).await });
        });
        let words = controls::words(t, &format!("This note is in the trash{staying}."));
        let line = notice(t.tint).pl(14.0).pr(6.0).py(6.0).child(words.shrink()).child(back);
        all.push(el().key("in-trash").w_full().px(16.0).py(6.0).child(line));
    }
    if let Some(why) = &session.failed {
        let words = format!("Not saved yet: {why} Trying again.");
        let words = text(words).role("alert").font(ui(T3, NORMAL)).color(t.bad).wrap();
        let line = notice(t.bad_tint).px(14.0).py(10.0).child(words.shrink());
        all.push(el().key("not-saved").w_full().px(16.0).py(6.0).child(line));
    }
    all
}

/// The title in the letters of the text.
fn title_style(look: &Look) -> TextStyle {
    let size = look.text_size() * 1.72;
    TextStyle {
        family: family(&look.face),
        line_height: size * 1.2,
        tracking: -0.012 * size,
        ..TextStyle::new(size, STRONG)
    }
}

fn text_page(w: &Window, id: Id<NotePage>, page: &NotePage, pane: u64, width: f32, cx: &mut Cx<Window>) -> El {
    let Some(session) = w.get(page.session) else { return el() };
    let look = session.look(w);
    let (gutter, em, height) = (gutter(&look, width), look.text_size(), cx.window_height());
    let chapter = session.chapter();
    let holds = !chapter && library(w).holds(&session.id);
    // The icon is in the margin, so that the title begins where the text does. A narrow
    // page has less of a margin, and the title makes room.
    let out = if chapter { 0.0 } else { (6.0 - gutter).max(-42.0) };
    let top = if chapter { height * 0.09 } else { (height * 0.05).clamp(24.0, 56.0) };
    let icon = (!chapter).then(|| sign(w, page.session, pane, 24.0).fill(w.theme.page).mt(em * 0.06).mr(6.0));
    let title = title(w, id, pane, title_style(&look)).pb(em * 1.72 * 0.18);
    let head = row()
        .w_full()
        .pl(gutter + out)
        .pr(gutter)
        .pt(top)
        .pb(em * 0.8)
        .items_start()
        .children(icon)
        .child(title.grow(1.0).shrink());
    let text = page
        .editor
        .map(|editor| el().key("canvas").w_full().child(editor.view(w, cx, width, &scroller_key(pane)).w_full()));
    let inside = holds.then(|| {
        el().key("inside").w_full().px(gutter).pb(80.0).child(inside::view(w, &session.id, width - 2.0 * gutter))
    });
    let edges = (!session.fixed()).then(|| edges::view(w, page.edges, &look, width)).flatten();
    // The icon is above the line at the edge, which runs through its place.
    let content = col().w_full().children(edges).child(head.paint_order(2)).children(text).children(inside);
    let scroller = scroller(&w.theme, scroller_key(pane), content);
    let find = page.editor.and_then(|editor| editor.find_bar(w)).map(|bar| bar.pin(None, Some(8.0), Some(24.0), None));
    edges::watch(col().w_full().grow(1.0).min_h(0.0), page.edges).child(scroller).children(find)
}

fn tool_page(w: &Window, id: Id<NotePage>, page: &NotePage, pane: u64, width: f32, cx: &mut Cx<Window>) -> El {
    let t = &w.theme;
    let style = TextStyle { line_height: T5 * 1.2, ..ui(T5, STRONG) };
    let bar = row()
        .w_full()
        .pl(12.0)
        .pr(20.0)
        .pb(8.0)
        .gap(6.0)
        .items_center()
        .child(sign(w, page.session, pane, 20.0))
        .child(title(w, id, pane, style).grow(1.0).shrink());
    let content = match page.editor {
        Some(editor) => editor.view(w, cx, width, "").w_full().h_full(),
        None if w.get(page.session).is_some_and(|session| session.version > 0) => {
            let words = "A newer HuangNotes made this kind of note. Update this one to open it.";
            el().padding(24.0).child(controls::words(t, words).color(t.ink_2))
        }
        None => el(),
    };
    let canvas = el().key("canvas").w_full().grow(1.0).min_h(0.0).border_sides([1.0, 0.0, 0.0, 0.0], t.line);
    col().w_full().grow(1.0).min_h(0.0).child(bar).child(canvas.child(content))
}

pub fn view(w: &Window, id: Id<NotePage>, pane: &Pane, width: f32, cx: &mut Cx<Window>) -> El {
    let Some((page, session)) = w.get(id).and_then(|page| Some((page, w.get(page.session)?))) else { return el() };
    if session.missing && !session.dirty() {
        let words = "It was deleted for good, here or on another device.";
        return message(w, "This note is no longer in the library", words, None);
    }
    let Some(kind) = session.kind() else { return el().grow(1.0) };
    if session.locked() {
        let words = match session.dirty() {
            true => "What you wrote last isn't saved yet. Unlock your protected notes, so that it can be.",
            false => "Its text is encrypted. Unlock your protected notes to read it.",
        };
        let unlock = icon_text_button(&w.theme, Solid, Some("lock-simple-open"), "Unlock").key("unlock-here");
        let unlock = unlock.on_press(|w: &mut Window| dialogs::unlock(w, |_, _| {}));
        return message(w, "This note is protected", words, Some(unlock));
    }
    // A book shows the notes inside it. It holds nothing itself.
    if session.underway() && kind != Kind::Book {
        let words = "What it holds is still on its way from your other device. It shows here after the next sync.";
        return message(w, "This note hasn't fully arrived yet", words, None);
    }
    let content = match (page.version, kind, page.book) {
        (Some(version), ..) => version::view(w, version, pane.number, width, cx),
        (_, Kind::Book, Some(book)) => book::view(w, book, id, pane.number, width),
        (_, Kind::Book, None) => el(),
        (_, Kind::Text, _) => text_page(w, id, page, pane.number, width, cx),
        _ => tool_page(w, id, page, pane.number, width, cx),
    };
    let content = content.key("note").w_full().grow(1.0).min_h(0.0);
    col().key("note-page").w_full().grow(1.0).min_h(0.0).children(notices(w, page.session, session)).child(content)
}
