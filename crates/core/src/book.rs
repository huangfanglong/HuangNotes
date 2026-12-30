//! A book is a note whose children, in tree order, are its manuscript. Notes
//! marked as outside (people, places, research) stay out of it.

use std::collections::{HashMap, HashSet};

use huangnotes_doc::find::{Hit, Query, find, replace};
use huangnotes_doc::{Book, Section, html, text};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::ROOT;
use crate::crypto::Keyring;
use crate::error::{Error, Result};
use crate::history::Reason;
use crate::library::{Library, exists};
use crate::notes::{goes_inside, open_title, subtree};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutlineRow {
    pub id: String,
    pub parent: String,
    /// 1 for a direct child of the book.
    pub depth: u32,
    pub title: String,
    pub kind: String,
    pub words: u32,
    pub status: Option<String>,
    pub synopsis: Option<String>,
    pub goal: Option<u32>,
    pub point_of_view: Option<String>,
    pub story_time: Option<String>,
    pub locked: bool,
    pub outside: bool,
    /// The title is a working title and is not printed.
    pub untitled: bool,
    pub has_children: bool,
    pub edited_at: i64,
    /// How its text is set, where that differs from the book.
    #[serde(skip)]
    pub(crate) look: Map<String, Value>,
}

/// Matches in one note.
#[derive(Clone, Debug, Serialize)]
pub struct FindResult {
    pub id: String,
    pub title: String,
    pub hits: Vec<Hit>,
}

/// A part of the book as the reading view shows it.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadingPart {
    pub id: String,
    pub title: Option<String>,
    pub level: u8,
    pub html: String,
    pub footnotes: Vec<String>,
    pub words: u32,
    /// How its text is set, where that differs from the book.
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub look: Map<String, Value>,
    /// What the note is called, if its text hasn't arrived from another device yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub underway: Option<String>,
}

/// The same with the text as it is stored, for an interface that sets it itself.
#[derive(Clone, Debug)]
pub struct TextPart {
    pub id: String,
    pub title: Option<String>,
    pub level: u8,
    pub doc: Value,
    pub look: Map<String, Value>,
    pub underway: Option<String>,
}

/// The note behind a section of a compiled book.
struct Origin {
    id: String,
    look: Map<String, Value>,
    /// Its title, if the note is known here, but not yet what it says. The section is empty then,
    /// and whoever shows it has to say why.
    underway: Option<String>,
}

fn rows(db: &Connection, key: Option<&Keyring>, parent: &str, depth: u32) -> Result<Vec<OutlineRow>> {
    let mut query = db.prepare_cached(
        "SELECT n.id, n.title, n.sealed_title, n.kind, n.words, n.meta, n.edited_at,
           EXISTS(SELECT 1 FROM branches c JOIN notes k ON k.id = c.note_id
                  WHERE c.parent_id = n.id AND c.deleted = 0 AND k.trashed_at IS NULL AND k.purged = 0)
         FROM branches b JOIN notes n ON n.id = b.note_id
         WHERE b.parent_id = ? AND b.deleted = 0 AND n.trashed_at IS NULL AND n.purged = 0
         ORDER BY b.pos, b.note_id",
    )?;
    let rows = query.query_map([parent], |r| {
        let id: String = r.get(0)?;
        let (title, locked) = open_title(key, &id, r.get(1)?, r.get(2)?);
        let meta: Value = serde_json::from_str(r.get_ref(5)?.as_str()?).unwrap_or_default();
        let text = |name: &str| meta.get(name).and_then(Value::as_str).map(str::to_owned);
        Ok(OutlineRow {
            parent: parent.to_owned(),
            depth,
            title,
            locked,
            kind: r.get(3)?,
            words: r.get(4)?,
            status: text("status"),
            synopsis: text("synopsis"),
            goal: meta.get("goal").and_then(Value::as_u64).map(|n| n as u32),
            point_of_view: text("pointOfView"),
            story_time: text("storyTime"),
            outside: meta.get("include") == Some(&Value::Bool(false)),
            untitled: meta.get("untitled") == Some(&Value::Bool(true)),
            edited_at: r.get(6)?,
            has_children: r.get(7)?,
            look: meta.get("look").and_then(Value::as_object).cloned().unwrap_or_default(),
            id,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn walk(
    db: &Connection,
    key: Option<&Keyring>,
    parent: &str,
    depth: u32,
    look: &Map<String, Value>,
    above: &mut Vec<String>,
    out: &mut Vec<OutlineRow>,
) -> Result<()> {
    for mut row in rows(db, key, parent, depth)? {
        let (id, outside) = (row.id.clone(), row.outside);
        let own = std::mem::replace(&mut row.look, look.clone());
        let handed = goes_inside(&row.kind, &Value::Object(own.clone()));
        row.look.extend(own);
        let inside = if handed { row.look.clone() } else { look.clone() };
        out.push(row);
        // A clone may sit inside itself for a moment after a sync.
        if !outside && !above.contains(&id) {
            above.push(id.clone());
            walk(db, key, &id, depth + 1, &inside, above, out)?;
            above.pop();
        }
    }
    Ok(())
}

/// Whether chapters sit below parts. The writer can say so on the book;
/// otherwise the titles tell.
fn has_parts(meta: &Value, outline: &[OutlineRow]) -> bool {
    if let Some(parts) = meta.get("parts").and_then(Value::as_bool) {
        return parts;
    }
    let looks = |depth: u32, words: &[&str]| {
        outline.iter().filter(|r| r.depth == depth && !r.outside).any(|r| {
            let title = r.title.to_lowercase();
            words.iter().any(|w| title.starts_with(w))
        })
    };
    looks(1, &["part ", "book ", "volume ", "phần ", "quyển ", "tập ", "卷", "部"])
        || looks(1, &["第"]) && outline.iter().any(|r| r.depth == 1 && r.title.contains(['卷', '部']))
        || looks(2, &["chapter ", "chương ", "hồi ", "第"])
}

impl Library {
    /// The manuscript of a book, and the notes outside it that sit directly
    /// among its parts.
    pub fn outline(&self, id: &str) -> Result<Vec<OutlineRow>> {
        let (db, key) = (self.read()?, self.key());
        exists(&db, id)?;
        let mut out = Vec::new();
        walk(&db, key.as_ref(), id, 1, &Map::new(), &mut vec![id.to_owned()], &mut out)?;
        Ok(out)
    }

    /// Puts a book together. Any other note is taken as a book with one chapter. What is still
    /// underway is empty in it, see `underway_in`.
    pub fn compile(&self, id: &str) -> Result<Book> {
        let (mut book, origins) = self.compile_parts(id)?;
        let mut origins = origins.into_iter();
        // Without a title nothing would be left of it but a scene break.
        book.sections.retain(|section| origins.next().is_none_or(|o| o.underway.is_none() || section.title.is_some()));
        Ok(book)
    }

    /// The titles of the texts in a book that haven't arrived from another device yet, in their
    /// order.
    pub fn underway_in(&self, id: &str) -> Result<Vec<String>> {
        Ok(self.compile_parts(id)?.1.into_iter().filter_map(|origin| origin.underway).collect())
    }

    fn compile_parts(&self, id: &str) -> Result<(Book, Vec<Origin>)> {
        let note = self.note(id)?;
        if note.locked {
            return Err(Error::Locked);
        }
        let text =
            |name: &str| note.meta.get(name).and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_owned);
        let mut book = Book {
            title: note.title.clone(),
            subtitle: text("subtitle"),
            author: text("author").or_else(|| self.setting("author").ok()??.as_str().map(str::to_owned)),
            language: text("language").unwrap_or_else(|| "en".into()),
            description: text("description"),
            cover: text("cover"),
            scene_break: text("sceneBreak").unwrap_or_else(|| "* * *".into()),
            sections: Vec::new(),
        };
        let mut origins = Vec::new();
        let is_book = note.kind == "book";
        let has_text = |doc: &Value| !text::plain(doc).trim().is_empty() || !text::files(doc).is_empty();
        if note.kind == "text" {
            let underway = note.content.is_none().then(|| note.title.clone());
            let doc = note.content.unwrap_or_else(huangnotes_doc::empty);
            if underway.is_some() || has_text(&doc) {
                book.sections.push(Section { title: Some(note.title), level: 1, doc });
                origins.push(Origin { id: id.to_owned(), look: Map::new(), underway });
            }
        }
        let outline = self.outline(id)?;
        let titled = if has_parts(&note.meta, &outline) { 2 } else { 1 };
        let base = u32::from(!is_book && !origins.is_empty());
        let locked = outline.iter().filter(|r| r.locked && !r.outside).count();
        if locked > 0 {
            return Err(Error::Locked);
        }
        let db = self.read()?;
        for row in outline.into_iter().filter(|r| !r.outside && r.kind == "text") {
            let found = self.load(&db, &row.id)?.map(|(c, _)| (*c).clone());
            let underway = found.is_none().then(|| row.title.clone());
            let doc = found.unwrap_or_else(huangnotes_doc::empty);
            let print = !row.untitled && row.depth <= titled && !row.title.is_empty();
            if !print && underway.is_none() && !has_text(&doc) {
                continue;
            }
            book.sections.push(Section {
                title: print.then_some(row.title),
                level: (row.depth + base).min(6) as u8,
                doc,
            });
            origins.push(Origin { id: row.id, look: row.look, underway });
        }
        Ok((book, origins))
    }

    /// The texts of the book, part by part, for reading it through.
    pub fn read_texts(&self, id: &str) -> Result<(Book, Vec<TextPart>)> {
        let (mut book, origins) = self.compile_parts(id)?;
        let sections = std::mem::take(&mut book.sections);
        let parts = sections.into_iter().zip(origins).map(|(section, Origin { id, look, underway })| {
            let Section { title, level, doc } = section;
            TextPart { id, title, level, doc, look, underway }
        });
        let parts = parts.collect();
        Ok((book, parts))
    }

    /// The book as HTML, part by part, for reading it through.
    pub fn read_through(
        &self,
        id: &str,
        media_url: &dyn Fn(&str, &str) -> Option<String>,
    ) -> Result<(Book, Vec<ReadingPart>)> {
        let (book, origins) = self.compile_parts(id)?;
        let mut footnote = 1;
        let parts = book
            .sections
            .iter()
            .zip(origins)
            .map(|(section, Origin { id, look, underway })| {
                let options = html::HtmlOptions {
                    media_url,
                    note_url: &|_| None,
                    scene_break: &book.scene_break,
                    heading_shift: 2,
                    xhtml: false,
                    lazy: true,
                    footnote_start: footnote,
                };
                let rendered = html::render(&section.doc, &options);
                footnote += rendered.footnotes.len();
                ReadingPart {
                    id,
                    title: section.title.clone(),
                    level: section.level,
                    html: rendered.html,
                    footnotes: rendered.footnotes,
                    words: text::count_doc(&section.doc).words,
                    look,
                    underway,
                }
            })
            .collect();
        let head = Book { sections: Vec::new(), ..book };
        Ok((head, parts))
    }

    /// Finds text in a note and everything inside it, in tree order.
    pub fn find(&self, inside: &str, query: &Query) -> Result<Vec<FindResult>> {
        let (db, key) = (self.read()?, self.key());
        let mut out = Vec::new();
        let mut left = 5000usize;
        for id in self.in_order(&db, inside)? {
            let (kind, title, sealed): (String, String, Option<Vec<u8>>) = db
                .prepare_cached("SELECT kind, title, sealed_title FROM notes WHERE id = ?")?
                .query_row([&id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            if kind != "text" || left == 0 {
                continue;
            }
            let content = match self.load(&db, &id) {
                Ok(Some((content, _))) => content,
                Ok(None) | Err(Error::Locked) => continue,
                Err(e) => return Err(e),
            };
            let mut hits = find(&content, query);
            hits.truncate(left);
            left -= hits.len();
            if !hits.is_empty() {
                let title = open_title(key.as_ref(), &id, title, sealed).0;
                out.push(FindResult { id, title, hits });
            }
        }
        Ok(out)
    }

    /// Like `subtree`, in the order the tree shows.
    fn in_order(&self, db: &Connection, id: &str) -> Result<Vec<String>> {
        let mut seen = HashSet::new();
        let mut stack = vec![id.to_owned()];
        let mut out = Vec::new();
        while let Some(id) = stack.pop() {
            if !seen.insert(id.clone()) {
                continue;
            }
            stack.extend(rows(db, None, &id, 0)?.into_iter().rev().map(|r| r.id));
            if id != ROOT {
                out.push(id);
            }
        }
        Ok(out)
    }

    /// Replaces text in several notes at once. `skip` lists, for a note, the
    /// numbers of hits to leave alone. Each note's old version is kept.
    pub fn replace(&self, notes: &HashMap<String, HashSet<usize>>, query: &Query, with: &str) -> Result<usize> {
        self.write(|w| {
            let mut done = 0;
            for (id, skip) in notes {
                let Some((content, _)) = self.load(&w.tx, id)? else { continue };
                let mut next = (*content).clone();
                let count = replace(&mut next, query, with, skip);
                if count > 0 {
                    w.keep_version(id, Reason::Replace, "")?;
                    w.put_content(id, &next)?;
                    done += count;
                }
            }
            Ok(done)
        })
    }

    /// Words in a note and everything inside it that belongs to the manuscript.
    pub fn manuscript_words(&self, id: &str) -> Result<u32> {
        let own = self.note(id)?.words;
        Ok(own + self.outline(id)?.iter().filter(|r| !r.outside).map(|r| r.words).sum::<u32>())
    }

    /// How many notes are inside a note.
    pub fn count_inside(&self, id: &str) -> Result<usize> {
        Ok(subtree(&*self.read()?, id)?.len() - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NewNote;
    use crate::library::testing::*;
    use serde_json::json;

    fn book(lib: &TestLibrary) -> String {
        lib.create(NewNote {
            kind: "book".into(),
            title: "The Salt Road".into(),
            meta: json!({"author": "H. F. Long"}).as_object().unwrap().clone(),
            ..NewNote::default()
        })
        .unwrap()
    }

    fn sections(book: &Book) -> Vec<(Option<&str>, u8)> {
        book.sections.iter().map(|s| (s.title.as_deref(), s.level)).collect()
    }

    #[test]
    fn compiles_chapters_and_scenes() {
        let lib = library();
        let id = book(&lib);
        let one = lib.add_text(&id, "Chapter One", &["Opening."]);
        lib.add_text(&one, "Mai arrives", &["Scene."]);
        lib.add_text(&id, "Chapter Two", &["Later."]);
        let people = lib.add(&id, "People");
        lib.add_text(&people, "Mai", &["Tall."]);
        lib.set_meta(&people, json!({"include": false}).as_object().unwrap()).unwrap();

        let compiled = lib.compile(&id).unwrap();
        assert_eq!(compiled.author.as_deref(), Some("H. F. Long"));
        assert_eq!(sections(&compiled), [(Some("Chapter One"), 1), (None, 2), (Some("Chapter Two"), 1)]);
        assert_eq!(lib.manuscript_words(&id).unwrap(), 3);
        let outline = lib.outline(&id).unwrap();
        assert_eq!(outline.len(), 4);
        assert!(outline[3].outside);
    }

    #[test]
    fn prints_titles_of_chapters_inside_parts() {
        let lib = library();
        let id = book(&lib);
        let part = lib.add(&id, "Part One");
        let chapter = lib.add_text(&part, "Chapter 1", &["Text."]);
        lib.add_text(&chapter, "a scene", &["More."]);
        assert_eq!(sections(&lib.compile(&id).unwrap()), [(Some("Part One"), 1), (Some("Chapter 1"), 2), (None, 3)]);
        lib.set_meta(&id, json!({"parts": false}).as_object().unwrap()).unwrap();
        assert_eq!(sections(&lib.compile(&id).unwrap()), [(Some("Part One"), 1), (None, 2), (None, 3)]);
    }

    #[test]
    fn hands_over_the_texts_of_a_book() {
        let lib = library();
        let id = book(&lib);
        let one = lib.add_text(&id, "Chapter One", &["Opening."]);
        lib.add_text(&one, "Mai arrives", &["Scene."]);
        let people = lib.add(&id, "People");
        lib.add_text(&people, "Mai", &["Tall."]);
        lib.set_meta(&people, json!({"include": false}).as_object().unwrap()).unwrap();
        let (head, parts) = lib.read_texts(&id).unwrap();
        assert_eq!((head.title, head.sections.len()), (lib.note(&id).unwrap().title, 0));
        // The same parts as in the finished pages, with the texts as the notes have them.
        let (_, pages) = lib.read_through(&id, &|_, _| None).unwrap();
        let same = |part: &TextPart, page: &ReadingPart| {
            (&part.id, &part.title, part.level) == (&page.id, &page.title, page.level)
        };
        assert_eq!(parts.len(), 2);
        assert!(parts.iter().zip(&pages).all(|(part, page)| same(part, page)));
        assert!(parts.iter().all(|part| Some(&part.doc) == lib.note(&part.id).unwrap().content.as_ref()));
    }

    #[test]
    fn says_which_texts_are_still_underway() {
        let lib = library();
        let id = book(&lib);
        lib.add_text(&id, "Chapter One", &["Opening."]);
        let two = lib.add_text(&id, "Chapter Two", &["Middle."]);
        let scene = lib.add_text(&two, "Mai arrives", &["Scene."]);
        // One that nobody has written yet is whole.
        lib.add(&id, "Chapter Three");
        assert!(lib.underway_in(&id).unwrap().is_empty());

        lib.lose_text(&two);
        lib.lose_text(&scene);
        assert_eq!(lib.underway_in(&id).unwrap(), ["Chapter Two", "Mai arrives"]);
        assert_eq!(lib.underway_in(&two).unwrap(), ["Chapter Two", "Mai arrives"]);
        let gaps = [None, Some("Chapter Two"), Some("Mai arrives"), None];
        let (_, parts) = lib.read_texts(&id).unwrap();
        assert_eq!(parts.iter().map(|part| part.underway.as_deref()).collect::<Vec<_>>(), gaps);
        let (_, pages) = lib.read_through(&id, &|_, _| None).unwrap();
        assert_eq!(pages.iter().map(|page| page.underway.as_deref()).collect::<Vec<_>>(), gaps);
        // In a file nothing hints at a scene without its text.
        let titles = [(Some("Chapter One"), 1), (Some("Chapter Two"), 1), (Some("Chapter Three"), 1)];
        assert_eq!(sections(&lib.compile(&id).unwrap()), titles);
    }

    #[test]
    fn tells_which_chapters_are_set_differently() {
        let lib = library();
        let id = book(&lib);
        let look = |id: &str, look: Value| lib.set_meta(id, json!({ "look": look }).as_object().unwrap()).unwrap();
        look(&id, json!({ "face": "garamond" }));
        lib.add_text(&id, "One", &["As in the book."]);
        // A chapter speaks for its scenes only when it says so.
        let two = lib.add_text(&id, "Two", &["A letter."]);
        look(&two, json!({ "size": 21, "leading": 1.5, "inside": true }));
        let scene = lib.add_text(&two, "Scene", &["Its second page."]);
        look(&scene, json!({ "size": 16 }));
        let three = lib.add_text(&id, "Three", &["Alone."]);
        look(&three, json!({ "size": 30 }));
        lib.add_text(&three, "Scene", &["Usual again."]);

        let (_, parts) = lib.read_through(&id, &|_, _| None).unwrap();
        let sizes: Vec<_> = parts.iter().map(|p| (p.look.get("size"), p.look.get("leading"))).collect();
        let (small, large, own, tight) = (json!(16), json!(21), json!(30), json!(1.5));
        assert_eq!(
            sizes,
            [
                (None, None),
                (Some(&large), Some(&tight)),
                (Some(&small), Some(&tight)),
                (Some(&own), None),
                (None, None),
            ]
        );
        // What the whole book has is not repeated for each part.
        assert!(parts.iter().all(|p| !p.look.contains_key("face")));
    }

    #[test]
    fn replaces_a_name_across_the_book() {
        let lib = library();
        let id = book(&lib);
        let one = lib.add_text(&id, "One", &["Ann ran. Ann fell."]);
        let two = lib.add_text(&id, "Two", &["Annual report by Ann."]);
        let query = Query { text: "Ann".into(), case: true, word: true };
        let found = lib.find(&id, &query).unwrap();
        assert_eq!(
            found.iter().map(|f| (f.title.as_str(), f.hits.len())).collect::<Vec<_>>(),
            [("One", 2), ("Two", 1)]
        );

        let notes = HashMap::from([(one.clone(), HashSet::from([1])), (two.clone(), HashSet::new())]);
        assert_eq!(lib.replace(&notes, &query, "Mai").unwrap(), 2);
        assert_eq!(lib.text(&one), "Mai ran. Ann fell.");
        assert_eq!(lib.text(&two), "Annual report by Mai.");
        assert_eq!(lib.revisions(&two).unwrap()[0].reason, "replace");
    }
}
