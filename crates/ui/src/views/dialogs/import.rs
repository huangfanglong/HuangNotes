use huangnotes_base::fonts::{NORMAL, STRONG, T2, T3, ui};
use huangnotes_base::types::ImportReport;
use huangnotes_base::ui::bars::fitted;
use huangnotes_base::ui::dialog::Dialog;
use huangnotes_base::ui::{Plain, Solid, button, icon_text_button, quiet, words};
use huangnotes_base::words::plural;
use huangnotes_base::{Window, api, attempt, with};
use rune::{El, Tx, col, text};

use super::{close, import_part};
use crate::files::{self, Source};
use crate::state::library::{Library, library};
use crate::state::workspace::{Open, open};
use crate::views::parts::{busy, radio};

pub struct Import {
    parent: String,
    as_book: bool,
    busy: bool,
    report: Option<ImportReport>,
}

impl Import {
    pub fn new(parent: &str) -> Self {
        Self { parent: parent.into(), as_book: false, busy: false, report: None }
    }

    pub fn view(&self, w: &Window) -> El {
        let t = &w.theme;
        if let Some(report) = &self.report {
            let came = if report.notes > 0 {
                format!("{} with {} came in.", plural(report.notes, "note"), plural(report.words, "word"))
            } else {
                "Nothing was imported.".into()
            };
            let left = report
                .skipped
                .iter()
                .map(|line| text(line.clone()).font(ui(T2, NORMAL)).color(t.ink).wrap().w_full().py(4.0));
            let list = fitted(t, "left-out", col().role("list").w_full().children(left)).max_h(240.0);
            let body = col()
                .key("import-report")
                .w_full()
                .gap(6.0)
                .child(words(t, &came))
                .child(quiet(t, "Left out:").font(ui(T3, NORMAL)))
                .child(list);
            let done = button(t, Solid, "Done").key("import-done").on_press(close);
            return Dialog::new("import", "Import").build(t, body, vec![done], close);
        }
        let desktop = api::core().desktop();
        let so_far = library(w).importing;
        let state = if self.busy && so_far > 0 {
            format!("{} so far", plural(so_far, "note"))
        } else {
            "Word, EPUB, Markdown, HTML and plain text.".into()
        };
        let choice = |key: &str, name: &str, about: &str, as_book: bool| {
            let on = self.as_book == as_book;
            let about = col()
                .shrink()
                .child(text(name.to_owned()).font(ui(T3, STRONG)).color(t.ink).a11y_hidden())
                .child(quiet(t, about).font(ui(T3, NORMAL)));
            let line = radio(t, name, on).key(key.to_owned()).child(about);
            let line = line.on_press(move |w: &mut Window| {
                if let Some(import) = import_part(w) {
                    import.as_book = as_book;
                }
            });
            huangnotes_base::ui::off(line, self.busy)
        };
        let folder = if desktop { ", and a folder keeps its order and its links" } else { "" };
        let choices = col()
            .role("radiogroup")
            .label("What it becomes")
            .w_full()
            .pt(16.0)
            .gap(12.0)
            .child(choice("as-notes", "Notes", &format!("Each file becomes one note{folder}."), false))
            .child(choice("as-books", "Books", "Each file becomes a book. Its headings become chapters.", true));
        let state = quiet(t, &state).role("status").font(ui(T3, NORMAL));
        let body = col().key("import-choice").w_full().child(state).child(choices);
        let button = |make, key: &'static str, icon, label, source| {
            let button = icon_text_button(t, make, Some(icon), label).key(key);
            busy(button, self.busy).on_press(move |w: &mut Window, tx: &mut Tx| start(w, source, tx))
        };
        let mut actions = Vec::new();
        if desktop && !self.as_book {
            actions.push(button(Plain, "import-folder", "folder-open", "Choose a folder", Source::Folder));
        }
        actions.push(button(Solid, "import-files", "file-text", "Choose files", Source::Files));
        Dialog::new("import", "Import").build(t, body, actions, close)
    }
}

fn start(w: &mut Window, source: Source, _: &mut Tx) {
    let Some(import) = import_part(w).filter(|import| !import.busy) else { return };
    import.busy = true;
    let (parent, as_book) = (import.parent.clone(), import.as_book && source == Source::Files);
    w.the_mut::<Library>().importing = 0;
    attempt(async move {
        let found = files::import(source, parent, as_book).await;
        with(move |w, tx| {
            if let Some(import) = import_part(w) {
                import.busy = false;
            }
            let Some(report) = found? else { return Ok(()) };
            match report.created.first() {
                Some(first) if report.skipped.is_empty() => {
                    close(w, tx);
                    open(w, first, Open::default());
                }
                _ => {
                    if let Some(import) = import_part(w) {
                        import.report = Some(report);
                    }
                }
            }
            Ok(())
        })
        .await
    });
}
