use huangnotes_base::theme::Cloth;
use huangnotes_base::types::{Kind, Place};
use huangnotes_base::ui::dialog::Dialog;
use huangnotes_base::ui::{Plain, Solid, button, labelled};
use huangnotes_base::{Window, api, attempt, with};
use rune::{El, TextEdit, Tx, col};
use serde_json::json;

use super::{book_part, close};
use crate::state::library::{self, NewNote, ROOT, library};
use crate::state::workspace::{Open, open};
use crate::views::details::swatches;
use crate::views::parts::{busy, field, name, toggle};

pub struct NewBook {
    parent: String,
    after: Option<String>,
    title: TextEdit,
    author: TextEdit,
    cloth: Cloth,
    /// With notes for people, places and research.
    shelf: bool,
    busy: bool,
}

impl NewBook {
    pub fn new(w: &Window, parent: &str, after: Option<&str>) -> Self {
        // A colour that no book has yet makes the new one easy to tell apart.
        let rows = library(w).children(ROOT);
        let taken = |name: &str| rows.is_some_and(|rows| rows.iter().any(|row| row.color.as_deref() == Some(name)));
        let free = Cloth::ALL.iter().find(|(_, key, _)| !taken(key)).map(|(cloth, ..)| *cloth);
        attempt(async {
            let name: Option<String> = api::call("setting.get", json!({ "key": "author" })).await.unwrap_or_default();
            with(move |w, _| {
                if let Some(book) = book_part(w).filter(|book| book.author.text.is_empty()) {
                    book.author.replace_text(name.unwrap_or_default());
                }
            })
            .await;
            Ok(())
        });
        Self {
            parent: parent.into(),
            after: after.map(str::to_owned),
            title: TextEdit::new(""),
            author: TextEdit::new(""),
            cloth: free.unwrap_or(Cloth::Slate),
            shelf: true,
            busy: false,
        }
    }

    pub fn view(&self, w: &Window) -> El {
        let t = &w.theme;
        let title = field(t, &self.title, "")
            .key("book-title")
            .label("Title")
            .autofocus()
            .on_edit_opt(|w: &mut Window| Some(&mut book_part(w)?.title))
            .on_submit(|w: &mut Window, _: &mut Tx| create(w));
        let author = field(t, &self.author, "")
            .key("book-author-name")
            .label("Author")
            .on_edit_opt(|w: &mut Window| Some(&mut book_part(w)?.author))
            .on_submit(|w: &mut Window, _: &mut Tx| create(w));
        let cloths = swatches(w, self.cloth, |w, cloth| {
            if let Some(book) = book_part(w) {
                book.cloth = cloth;
            }
        });
        let shelf = self.shelf;
        let help = Some("They stay out of the manuscript.");
        let notes = toggle(t, shelf, "Add notes for people, places and research", help).key("book-shelf");
        let notes = notes.on_press(move |w: &mut Window| {
            if let Some(book) = book_part(w) {
                book.shelf = !shelf;
            }
        });
        let body = col()
            .w_full()
            .gap(16.0)
            .child(labelled(t, "Title", title, Some("A working title is fine."), None))
            .child(labelled(t, "Author", author, None, None))
            .child(col().w_full().gap(7.0).child(name(t, "Cover")).child(cloths))
            .child(notes);
        let cancel = button(t, Plain, "Cancel").key("book-cancel").on_press(close);
        let make = busy(button(t, Solid, "Create").key("book-create"), self.busy);
        let make = make.on_press(|w: &mut Window| create(w));
        Dialog::new("new-book", "New book").build(t, body, vec![cancel, make], close)
    }
}

fn create(w: &mut Window) {
    let Some(book) = book_part(w).filter(|book| !book.busy) else { return };
    book.busy = true;
    let title = match book.title.text.trim() {
        "" => "Untitled book".to_owned(),
        title => title.to_owned(),
    };
    let author = book.author.text.trim().to_owned();
    let (parent, place) = (book.parent.clone(), book.after.clone().map_or(Place::Last, Place::After));
    let (cloth, shelf) = (book.cloth.name(), book.shelf);
    attempt(async move {
        let made = make(&parent, title, author, place, cloth, shelf).await;
        with(move |w, tx| {
            match &made {
                Ok(first) => {
                    close(w, tx);
                    open(w, first, Open::default());
                }
                Err(_) => {
                    if let Some(book) = book_part(w) {
                        book.busy = false;
                    }
                }
            }
            made.map(drop)
        })
        .await
    });
}

/// Makes the book and what belongs in it, and answers with its first chapter.
async fn make(
    parent: &str,
    title: String,
    author: String,
    place: Place,
    cloth: &str,
    shelf: bool,
) -> api::Result<String> {
    let mut new = NewNote::new(parent, Kind::Book, title).at(place).meta("color", cloth);
    if !author.is_empty() {
        api::tell("setting.set", json!({ "key": "author", "value": author })).await?;
        new = new.meta("author", author);
    }
    let book = new.create().await?;
    let first = NewNote::new(&book, Kind::Text, "Chapter 1").create().await?;
    if shelf {
        let notes = NewNote::new(&book, Kind::Text, "Story notes").meta("include", false).meta("icon", "archive");
        let notes = notes.create().await?;
        for (title, icon) in [("People", "users"), ("Places", "map-pin"), ("Research", "lightbulb")] {
            NewNote::new(&notes, Kind::Text, title).meta("icon", icon).create().await?;
        }
    }
    library::load(vec![parent.to_owned(), book]).await?;
    Ok(first)
}
