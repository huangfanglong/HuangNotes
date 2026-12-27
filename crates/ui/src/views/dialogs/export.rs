use huangnotes_base::fonts::{STRONG, T3, ui};
use huangnotes_base::types::Kind;
use huangnotes_base::ui::dialog::Dialog;
use huangnotes_base::ui::{R2, words};
use huangnotes_base::{Window, attempt, with};
use rune::{El, Tx, col, text};

use super::{close, export_part};
use crate::files;
use crate::state::library::library;
use crate::state::session;
use crate::state::workspace::{View, Where, workspace_mut};
use crate::views::parts::pressable;

pub struct Export {
    id: String,
    book: bool,
    /// The format that is being written.
    busy: Option<&'static str>,
}

type Format = (&'static str, &'static str, &'static str);

const EPUB: Format =
    ("epub", "E-book", "EPUB with cover, pictures, animations and video. For readers, shops and phones.");
const PDF: Format = ("pdf", "PDF or paper", "Opens the reading view, from where you print or save a PDF.");
const HTML: Format = ("html", "Web page", "One file with everything in it.");
const MARKDOWN: Format = ("markdown", "Markdown", "Plain files that any editor opens, with a folder for the pictures.");
const TEXT: Format = ("text", "Plain text", "Only the words.");
const OF_BOOK: [Format; 7] = [
    EPUB,
    ("docx", "Word", "Laid out like a printed book."),
    (
        "manuscript",
        "Word, for submission",
        "Double spaced, with a header on every page, the way agents and publishers ask for it.",
    ),
    PDF,
    HTML,
    MARKDOWN,
    TEXT,
];
const OF_NOTE: [Format; 6] = [("docx", "Word", "A document to edit or to send."), PDF, HTML, MARKDOWN, TEXT, EPUB];

impl Export {
    pub fn new(w: &Window, id: &str) -> Self {
        let kind = session::find(w, id).and_then(|session| session.kind());
        let kind = kind.or_else(|| library(w).find(id).map(|row| row.kind));
        Self { id: id.into(), book: kind == Some(Kind::Book), busy: None }
    }

    pub fn view(&self, w: &Window) -> El {
        let t = &w.theme;
        let formats: &[Format] = if self.book { &OF_BOOK } else { &OF_NOTE };
        let lines = formats.iter().map(|&(format, name, about)| {
            let content = col()
                .w_full()
                .shrink()
                .child(text(name).font(ui(T3, STRONG)).color(t.ink).a11y_hidden())
                .child(words(t, about).color(t.ink_2));
            let line = pressable(name)
                .key(format!("export-{format}"))
                .w_full()
                .px(12.0)
                .py(9.0)
                .radius(R2)
                .child(content)
                .busy(self.busy == Some(format));
            if self.busy.is_some() {
                line.disabled(true).opacity(if self.busy == Some(format) { 1.0 } else { 0.5 })
            } else {
                line.hover_fill(t.tint).on_press(move |w: &mut Window, tx: &mut Tx| run(w, format, tx))
            }
        });
        let body = col().role("list").mx(-10.0).children(lines);
        Dialog::new("export", "Export").width(500.0).build(t, body, Vec::new(), close)
    }
}

fn run(w: &mut Window, format: &'static str, tx: &mut Tx) {
    let Some(export) = export_part(w).filter(|export| export.busy.is_none()) else { return };
    export.busy = Some(format);
    let id = export.id.clone();
    if format == "pdf" {
        close(w, tx);
    }
    attempt(async move {
        session::flush_all().await;
        if format == "pdf" {
            with(move |w, _| workspace_mut(w).show(View::Read(id), Where::Here, None)).await;
            return Ok(());
        }
        let done = files::export(&id, format).await;
        with(move |w, tx| {
            if let Some(export) = export_part(w) {
                export.busy = None;
            }
            if done? {
                close(w, tx);
                w.toast("Exported.");
            }
            Ok(())
        })
        .await
    });
}
