//! Full-text search. The index holds no copy of the text, only words; excerpts
//! are cut from the notes themselves.

use rusqlite::{Connection, OptionalExtension, params, params_from_iter, types::Value as Sql};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use huangnotes_doc::text::is_cjk;

use crate::content::searchable;
use crate::crypto::Keyring;
use crate::error::Result;
use crate::library::{Library, Write};
use crate::notes::{Crumb, open_title, path};

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchOptions {
    /// Only this note and what is inside it.
    pub inside: Option<String>,
    pub kind: Option<String>,
    pub limit: Option<u32>,
    pub offset: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub has_children: bool,
    pub icon: Option<String>,
    pub words: u32,
    pub edited_at: i64,
    pub path: Vec<Crumb>,
    pub excerpt: Vec<Piece>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Piece {
    pub text: String,
    pub hit: bool,
}

/// Prepares text for the tokenizer, which only knows words with spaces between
/// them: Han and Kana characters become words of their own.
fn segment(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    for c in text.chars() {
        if is_cjk(c) {
            out.push(' ');
            out.push(c);
            out.push(' ');
        } else {
            // The tokenizer strips accents but đ is a letter of its own.
            out.push(match c {
                'đ' => 'd',
                'Đ' => 'D',
                c => c,
            });
        }
    }
    out
}

/// Text in lower case without accents, and for each character where it came from.
fn fold(text: &str) -> (Vec<char>, Vec<usize>) {
    let (mut chars, mut from) = (Vec::new(), Vec::new());
    for (i, c) in text.chars().enumerate() {
        for lower in c.to_lowercase() {
            unicode_normalization::char::decompose_canonical(lower, |d| {
                if !unicode_normalization::char::is_combining_mark(d) {
                    chars.push(if d == 'đ' { 'd' } else { d });
                    from.push(i);
                }
            });
        }
    }
    (chars, from)
}

#[derive(Debug, Default, PartialEq)]
struct Query {
    words: Vec<String>,
    without: Vec<String>,
    tags: Vec<String>,
    /// The last word is still being typed.
    open: bool,
}

/// Words, "exact phrases", -unwanted words and tag:names.
fn parse(text: &str) -> Query {
    let mut query = Query { open: !text.ends_with(char::is_whitespace), ..Query::default() };
    let mut rest = text.trim();
    while !rest.is_empty() {
        let (minus, tail) = rest.strip_prefix('-').map_or((false, rest), |t| (true, t));
        let (word, next, quoted) = if let Some(tail) = tail.strip_prefix(['"', '“', '”']) {
            let end = tail.find(['"', '“', '”']);
            let word = &tail[..end.unwrap_or(tail.len())];
            let after = end.map_or("", |e| tail[e..].trim_start_matches(['"', '“', '”']));
            (word, after, end.is_some())
        } else {
            let end = tail.find(char::is_whitespace).unwrap_or(tail.len());
            (&tail[..end], &tail[end..], false)
        };
        rest = next.trim_start();
        if rest.is_empty() && quoted {
            query.open = false;
        }
        if let Some(tag) = word.strip_prefix("tag:").filter(|t| !t.is_empty() && !quoted) {
            query.tags.push(tag.to_lowercase());
        } else if word.chars().any(char::is_alphanumeric) {
            if minus { &mut query.without } else { &mut query.words }.push(word.to_owned());
        }
    }
    query
}

impl Query {
    /// `None` when only tags are left to match.
    fn expression(&self) -> Option<String> {
        if self.words.is_empty() {
            return None;
        }
        let phrase = |word: &String| format!("\"{}\"", segment(word).replace('"', " "));
        let mut out = self.words.iter().map(phrase).collect::<Vec<_>>().join(" AND ");
        if self.open {
            out.push_str(" *");
        }
        if !self.without.is_empty() {
            let without = self.without.iter().map(phrase).collect::<Vec<_>>().join(" OR ");
            out = format!("({out}) NOT ({without})");
        }
        Some(out)
    }

    fn folded(&self) -> Vec<Vec<char>> {
        self.words.iter().map(|w| fold(w).0).filter(|w| !w.is_empty()).collect()
    }
}

/// Where a folded word stands in folded text. Words match from their start.
fn occurrences(text: &[char], word: &[char], limit: usize) -> Vec<usize> {
    let starts = |i: usize| i == 0 || !text[i - 1].is_alphanumeric() || is_cjk(text[i]) || is_cjk(text[i - 1]);
    (0..text.len().saturating_sub(word.len() - 1))
        .filter(|&i| starts(i) && text[i..].starts_with(word))
        .take(limit)
        .collect()
}

/// About two lines around the first match.
fn excerpt(text: &str, words: &[Vec<char>]) -> Vec<Piece> {
    const BEFORE: usize = 60;
    const LENGTH: usize = 220;
    let (folded, from) = fold(text);
    let first = words.iter().filter_map(|w| occurrences(&folded, w, 1).first().copied()).min();
    let chars: Vec<char> = text.chars().collect();
    let center = first.map_or(0, |i| from[i]);
    let mut start = center.saturating_sub(BEFORE);
    // Begin at a word, not in the middle of one.
    while start > 0 && start < center && !chars[start - 1].is_whitespace() && !is_cjk(chars[start]) {
        start += 1;
    }
    let end = (start + LENGTH).min(chars.len());
    let mut marked = vec![false; end - start];
    for word in words {
        for at in occurrences(&folded, word, 2000) {
            for i in &from[at..at + word.len()] {
                if (start..end).contains(i) {
                    marked[i - start] = true;
                }
            }
        }
    }
    let mut out: Vec<Piece> = Vec::new();
    if start > 0 {
        out.push(Piece { text: "…".into(), hit: false });
    }
    for (c, hit) in chars[start..end].iter().zip(marked) {
        let c = if *c == '\n' { ' ' } else { *c };
        match out.last_mut() {
            Some(last) if last.hit == hit => last.text.push(c),
            _ => out.push(Piece { text: c.into(), hit }),
        }
    }
    if end < chars.len() {
        out.push(Piece { text: "…".into(), hit: false });
    }
    out
}

struct Hit {
    id: String,
    title: String,
    sealed: Option<Vec<u8>>,
    kind: String,
    words: u32,
    edited_at: i64,
}

const HIT: &str = "n.id, n.title, n.sealed_title, n.kind, n.words, n.edited_at";

fn hits(db: &Connection, sql: &str, args: Vec<Sql>) -> Result<Vec<Hit>> {
    let mut query = db.prepare_cached(sql)?;
    let rows = query.query_map(params_from_iter(args), |r| {
        Ok(Hit {
            id: r.get(0)?,
            title: r.get(1)?,
            sealed: r.get(2)?,
            kind: r.get(3)?,
            words: r.get(4)?,
            edited_at: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

impl Library {
    pub fn search(&self, text: &str, options: &SearchOptions) -> Result<Vec<Found>> {
        let query = parse(text);
        let expression = query.expression();
        if expression.is_none() && query.tags.is_empty() {
            return Ok(Vec::new());
        }
        let (db, key) = (self.read()?, self.key());
        let mut args: Vec<Sql> = Vec::new();
        let mut filter = String::from("n.trashed_at IS NULL AND n.purged = 0");
        let from = match &expression {
            Some(expression) => {
                filter.insert_str(0, "search MATCH ? AND ");
                args.push(expression.clone().into());
                "search s JOIN notes n ON n.seq = s.rowid"
            }
            None => "notes n",
        };
        for tag in &query.tags {
            filter.push_str(" AND EXISTS(SELECT 1 FROM tags t WHERE t.tag = ? AND t.note_id = n.id)");
            args.push(tag.clone().into());
        }
        if let Some(kind) = &options.kind {
            filter.push_str(" AND n.kind = ?");
            args.push(kind.clone().into());
        }
        if let Some(inside) = &options.inside {
            filter.push_str(
                " AND n.id IN (WITH RECURSIVE down(id) AS (SELECT ? UNION
                   SELECT b.note_id FROM branches b JOIN down ON b.parent_id = down.id WHERE b.deleted = 0)
                 SELECT id FROM down)",
            );
            args.push(inside.clone().into());
        }
        let limit = options.limit.unwrap_or(50).min(500);
        args.push(i64::from(limit).into());
        args.push(i64::from(options.offset).into());
        // A word in the title says more about a note than one in its text.
        let order = if expression.is_some() { "bm25(search, 10.0, 1.0)" } else { "n.edited_at DESC" };
        let mut found =
            hits(&db, &format!("SELECT {HIT} FROM {from} WHERE {filter} ORDER BY {order} LIMIT ? OFFSET ?"), args)?;
        if options.offset == 0 && key.is_some() {
            found.extend(self.search_protected(&db, &query, options)?);
        }
        let words = query.folded();
        found.into_iter().map(|hit| self.found(&db, key.as_ref(), hit, Some(&words))).collect()
    }

    /// Protected notes stay out of the index. While they are unlocked, each is
    /// opened and read.
    fn search_protected(&self, db: &Connection, query: &Query, options: &SearchOptions) -> Result<Vec<Hit>> {
        let all = hits(
            db,
            &format!("SELECT {HIT} FROM notes n WHERE n.protected = 1 AND n.trashed_at IS NULL AND n.purged = 0"),
            Vec::new(),
        )?;
        let (words, without) = (query.folded(), query.without.iter().map(|w| fold(w).0).collect::<Vec<_>>());
        let key = self.key();
        let mut out = Vec::new();
        for hit in all {
            let wanted = options.kind.as_ref().is_none_or(|k| *k == hit.kind)
                && match &options.inside {
                    Some(inside) => crate::notes::is_within(db, &hit.id, inside)?,
                    None => true,
                };
            if !wanted || words.is_empty() {
                continue;
            }
            let (title, _) = open_title(key.as_ref(), &hit.id, hit.title.clone(), hit.sealed.clone());
            let content = self.load(db, &hit.id)?.map(|(c, _)| searchable(&hit.kind, &c)).unwrap_or_default();
            let text = fold(&format!("{title}\n{content}")).0;
            let has = |w: &Vec<char>| !occurrences(&text, w, 1).is_empty();
            if words.iter().all(has) && !without.iter().any(has) {
                out.push(hit);
            }
        }
        Ok(out)
    }

    /// Notes for the quick switcher: by title, newest first when nothing is typed.
    pub fn quick(&self, text: &str, limit: u32) -> Result<Vec<Found>> {
        let (db, key) = (self.read()?, self.key());
        let query = parse(text);
        let live = "n.trashed_at IS NULL AND n.purged = 0 AND n.kind <> 'root'";
        let found = match query.expression() {
            Some(expression) => hits(
                &db,
                &format!(
                    "SELECT {HIT} FROM search s JOIN notes n ON n.seq = s.rowid
                     WHERE search MATCH ? AND {live} ORDER BY bm25(search, 1.0, 0.0), n.edited_at DESC LIMIT ?"
                ),
                vec![format!("title : ({expression})").into(), i64::from(limit).into()],
            )?,
            None => hits(
                &db,
                &format!("SELECT {HIT} FROM notes n WHERE {live} ORDER BY n.edited_at DESC LIMIT ?"),
                vec![i64::from(limit).into()],
            )?,
        };
        found.into_iter().map(|hit| self.found(&db, key.as_ref(), hit, None)).collect()
    }

    fn found(&self, db: &Connection, key: Option<&Keyring>, hit: Hit, words: Option<&[Vec<char>]>) -> Result<Found> {
        let mut path = path(db, key, &hit.id)?;
        let Crumb { has_children, icon, .. } = path.pop().unwrap_or_default();
        let excerpt = match words {
            Some(words) => match self.load(db, &hit.id) {
                Ok(Some((content, _))) => excerpt(&searchable(&hit.kind, &content), words),
                _ => Vec::new(),
            },
            None => Vec::new(),
        };
        let (title, _) = open_title(key, &hit.id, hit.title, hit.sealed);
        Ok(Found {
            id: hit.id,
            title,
            kind: hit.kind,
            has_children,
            icon,
            words: hit.words,
            edited_at: hit.edited_at,
            path,
            excerpt,
        })
    }

    /// Every tag and how many notes have it.
    pub fn tags(&self) -> Result<Vec<(String, u32)>> {
        let db = self.read()?;
        let mut query = db.prepare_cached(
            "SELECT t.tag, COUNT(*) FROM tags t JOIN notes n ON n.id = t.note_id
             WHERE n.trashed_at IS NULL AND n.purged = 0 GROUP BY t.tag ORDER BY 2 DESC, 1",
        )?;
        Ok(query.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?)
    }

    /// Notes that use a name in their text without linking to it.
    pub(crate) fn find_names(
        &self,
        db: &Connection,
        names: &[String],
        except: &str,
        limit: u32,
    ) -> Result<Vec<(String, Vec<Piece>)>> {
        let names: Vec<&String> =
            names.iter().filter(|n| n.chars().filter(|c| c.is_alphanumeric()).count() >= 2).collect();
        if names.is_empty() {
            return Ok(Vec::new());
        }
        let phrases: Vec<String> = names.iter().map(|n| format!("\"{}\"", segment(n).replace('"', " "))).collect();
        let ids: Vec<(String, String)> = db
            .prepare_cached(
                "SELECT n.id, n.kind FROM search s JOIN notes n ON n.seq = s.rowid
                 WHERE search MATCH ? AND n.id <> ? AND n.trashed_at IS NULL AND n.purged = 0
                   AND NOT EXISTS(SELECT 1 FROM links l WHERE l.from_id = n.id AND l.to_id = ?2)
                 ORDER BY n.edited_at DESC LIMIT ?",
            )?
            .query_map(params![format!("body : ({})", phrases.join(" OR ")), except, limit], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?
            .collect::<Result<_, _>>()?;
        let words: Vec<Vec<char>> = names.iter().map(|n| fold(n).0).collect();
        ids.into_iter()
            .map(|(id, kind)| {
                let text = self.load(db, &id)?.map(|(c, _)| searchable(&kind, &c)).unwrap_or_default();
                Ok((id, excerpt(&text, &words)))
            })
            .collect()
    }
}

impl Write<'_> {
    /// Brings the search entry of a note up to date.
    pub fn index(&self, id: &str) -> Result<()> {
        let row: Option<(i64, String, String, String, bool)> = self
            .tx
            .prepare_cached(
                "SELECT seq, kind, title, meta, protected = 0 AND trashed_at IS NULL AND purged = 0 FROM notes WHERE id = ?",
            )?
            .query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            .optional()?;
        let Some((seq, kind, title, meta, visible)) = row else { return Ok(()) };
        if !visible {
            self.tx.prepare_cached("DELETE FROM search WHERE rowid = ?")?.execute([seq])?;
            return Ok(());
        }
        let mut text = match self.lib.load(&self.tx, id) {
            Ok(content) => content.map(|(c, _)| searchable(&kind, &c)).unwrap_or_default(),
            Err(crate::Error::Locked) => String::new(),
            Err(e) => return Err(e),
        };
        let meta: Value = serde_json::from_str(&meta)?;
        for name in ["synopsis", "description"] {
            if let Some(more) = meta.get(name).and_then(Value::as_str) {
                text.push('\n');
                text.push_str(more);
            }
        }
        for name in ["aliases", "tags"] {
            for more in meta.get(name).and_then(Value::as_array).into_iter().flatten() {
                text.push('\n');
                text.push_str(more.as_str().unwrap_or(""));
            }
        }
        self.tx
            .prepare_cached("INSERT OR REPLACE INTO search(rowid, title, body) VALUES (?, ?, ?)")?
            .execute(params![seq, segment(&title), segment(&text)])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ROOT;
    use crate::library::testing::*;
    use serde_json::json;

    fn titles(lib: &Library, query: &str) -> Vec<String> {
        let mut found: Vec<String> =
            lib.search(query, &SearchOptions::default()).unwrap().into_iter().map(|f| f.title).collect();
        found.sort();
        found
    }

    #[test]
    fn reads_queries() {
        assert_eq!(
            parse("storm \"old harbour\" -rain tag:Draft sea"),
            Query {
                words: vec!["storm".into(), "old harbour".into(), "sea".into()],
                without: vec!["rain".into()],
                tags: vec!["draft".into()],
                open: true
            }
        );
        assert!(!parse("\"old harbour\"").open);
        assert!(!parse("storm ").open);
        assert_eq!(parse(" - \" \" ... ").expression(), None);
    }

    #[test]
    fn finds_words_phrases_and_prefixes() {
        let lib = library();
        lib.add_text(ROOT, "Storm", &["The old harbour lay dark."]);
        lib.add_text(ROOT, "Calm", &["An old man left the harbour."]);
        assert_eq!(titles(&lib, "harb"), ["Calm", "Storm"]);
        assert_eq!(titles(&lib, "\"old harbour\""), ["Storm"]);
        assert_eq!(titles(&lib, "harbour -dark"), ["Calm"]);
        assert_eq!(titles(&lib, "stor"), ["Storm"]);
        assert!(titles(&lib, "arbour").is_empty());
        assert!(titles(&lib, "\" OR * ( NEAR").is_empty());
    }

    #[test]
    fn finds_vietnamese_and_chinese() {
        let lib = library();
        lib.add_text(ROOT, "Chương một", &["Đêm ấy trời đổ mưa trên bến cảng."]);
        lib.add_text(ROOT, "第一章", &["小龙女看着窗外的雨。"]);
        assert_eq!(titles(&lib, "dem ay"), ["Chương một"]);
        assert_eq!(titles(&lib, "bến cảng"), ["Chương một"]);
        assert_eq!(titles(&lib, "窗外"), ["第一章"]);
        assert_eq!(titles(&lib, "外窗"), Vec::<String>::new());
        assert_eq!(titles(&lib, "第一"), ["第一章"]);
    }

    #[test]
    fn marks_what_matched() {
        let long = format!("{} the lighthouse keeper slept. {}", "Before. ".repeat(40), "After. ".repeat(80));
        let pieces = excerpt(&long, &[fold("LIGHTHOUSE").0]);
        assert!(pieces.contains(&Piece { text: "lighthouse".into(), hit: true }));
        assert_eq!(pieces.first().unwrap().text.chars().next(), Some('…'));
        assert_eq!(pieces.last().unwrap().text, "…");
        let accents = excerpt("Trời đã sáng", &[fold("troi").0]);
        assert_eq!(accents[0], Piece { text: "Trời".into(), hit: true });
    }

    #[test]
    fn follows_titles_tags_trash_and_places() {
        let lib = library();
        let book = lib.add(ROOT, "Book");
        let a = lib.add_text(&book, "One", &["wind"]);
        lib.add_text(ROOT, "Two", &["wind"]);
        lib.set_meta(&a, json!({"tags": ["Draft"], "synopsis": "A quarrel"}).as_object().unwrap()).unwrap();
        assert_eq!(titles(&lib, "tag:draft"), ["One"]);
        assert_eq!(titles(&lib, "quarrel"), ["One"]);
        let inside = SearchOptions { inside: Some(book.clone()), ..Default::default() };
        assert_eq!(lib.search("wind", &inside).unwrap().len(), 1);
        lib.rename(&a, "Gale").unwrap();
        assert_eq!(lib.quick("gal", 10).unwrap()[0].path[0].title, "Book");
        lib.set_meta(&book, json!({"icon": "feather"}).as_object().unwrap()).unwrap();
        let found = lib.quick("book", 10).unwrap().remove(0);
        assert_eq!((found.icon.as_deref(), found.has_children), (Some("feather"), true));
        assert!(lib.quick("one", 10).unwrap().is_empty());
        lib.remove(&a, &book).unwrap();
        assert_eq!(titles(&lib, "wind"), ["Two"]);
        lib.restore(&a).unwrap();
        assert_eq!(titles(&lib, "wind"), ["Gale", "Two"]);
    }
}
