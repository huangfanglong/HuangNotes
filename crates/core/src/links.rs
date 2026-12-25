//! How notes connect: links in the text, relations drawn by hand, names that
//! turn up in other notes, and the tree itself.

use std::collections::{HashMap, HashSet, VecDeque};

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;

use crate::ROOT;
use crate::crypto::Keyring;
use crate::error::{Error, Result};
use crate::ids::new_id;
use crate::library::{Entity, Library, Write, exists};
use crate::notes::{Crumb, open_title, path};
use crate::search::Piece;

/// Another note seen from this one.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Backlink {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub has_children: bool,
    pub icon: Option<String>,
    pub path: Vec<Crumb>,
    pub excerpt: Vec<Piece>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Relation {
    pub id: String,
    pub label: String,
    /// This note is where the relation starts.
    pub outgoing: bool,
    pub note: Backlink,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Connections {
    pub links_to: Vec<Backlink>,
    pub linked_from: Vec<Backlink>,
    pub relations: Vec<Relation>,
    /// Notes that use this note's title or another of its names in their text.
    pub mentions: Vec<Backlink>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphNode {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub color: Option<String>,
    pub icon: Option<String>,
    /// Hash of its cover picture.
    pub cover: Option<String>,
    pub words: u32,
    pub locked: bool,
    /// Steps from the note in the middle.
    pub depth: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphEdge {
    /// Set for relations, which can be renamed and removed.
    pub id: Option<String>,
    pub from: String,
    pub to: String,
    /// `link`, `relation` or `inside`.
    pub kind: &'static str,
    pub label: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Graph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    /// There were more notes than the limit allows.
    pub more: bool,
}

const OPEN: &str = "n.trashed_at IS NULL AND n.purged = 0";

fn ids(db: &Connection, sql: &str, id: &str) -> Result<Vec<String>> {
    Ok(db.prepare_cached(sql)?.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?)
}

fn look(db: &Connection, key: Option<&Keyring>, id: String, excerpt: Vec<Piece>) -> Result<Backlink> {
    let mut path = path(db, key, &id)?;
    let Crumb { title, kind, has_children, icon, .. } = path.pop().unwrap_or_default();
    Ok(Backlink { id, title, kind, has_children, icon, path, excerpt })
}

impl Library {
    /// `mentions` also looks for the note's names in the text of all others.
    pub fn connections(&self, id: &str, mentions: bool) -> Result<Connections> {
        let (db, key) = (self.read()?, self.key());
        let key = key.as_ref();
        let look_all = |ids: Vec<String>| -> Result<Vec<Backlink>> {
            ids.into_iter().map(|id| look(&db, key, id, Vec::new())).collect()
        };
        let links_to = ids(
            &db,
            &format!(
                "SELECT l.to_id FROM links l JOIN notes n ON n.id = l.to_id WHERE l.from_id = ? AND {OPEN} ORDER BY n.title"
            ),
            id,
        )?;
        let linked_from = ids(
            &db,
            &format!(
                "SELECT l.from_id FROM links l JOIN notes n ON n.id = l.from_id WHERE l.to_id = ? AND {OPEN} ORDER BY n.edited_at DESC LIMIT 200"
            ),
            id,
        )?;
        let mut relations = Vec::new();
        for (own, other, outgoing) in [("from_id", "to_id", true), ("to_id", "from_id", false)] {
            let rows: Vec<(String, String, String)> = db
                .prepare_cached(&format!(
                    "SELECT r.id, r.label, r.{other} FROM relations r JOIN notes n ON n.id = r.{other}
                     WHERE r.{own} = ? AND r.deleted = 0 AND {OPEN} ORDER BY r.label, n.title"
                ))?
                .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<Result<_, _>>()?;
            for (relation, label, note) in rows {
                relations.push(Relation { id: relation, label, outgoing, note: look(&db, key, note, Vec::new())? });
            }
        }
        let names = if mentions { self.names(&db, id)? } else { Vec::new() };
        let mentions = self
            .find_names(&db, &names, id, 60)?
            .into_iter()
            .map(|(note, excerpt)| look(&db, key, note, excerpt))
            .collect::<Result<_>>()?;
        Ok(Connections { links_to: look_all(links_to)?, linked_from: look_all(linked_from)?, relations, mentions })
    }

    /// The title and the other names a note goes by.
    fn names(&self, db: &Connection, id: &str) -> Result<Vec<String>> {
        let row: Option<(String, String)> = db
            .prepare_cached("SELECT title, meta FROM notes WHERE id = ? AND protected = 0")?
            .query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let Some((title, meta)) = row else { return Ok(Vec::new()) };
        let meta: Value = serde_json::from_str(&meta)?;
        let mut names = vec![title];
        names.extend(
            meta.get("aliases")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned),
        );
        names.retain(|n| !n.trim().is_empty());
        Ok(names)
    }

    pub fn relate(&self, from: &str, to: &str, label: &str) -> Result<String> {
        if from == to {
            return Err(Error::invalid("A note can't have a relation to itself."));
        }
        self.write(|w| {
            exists(&w.tx, from)?;
            exists(&w.tx, to)?;
            let id = new_id();
            w.put_relation(&id, from, to, label.trim())?;
            Ok(id)
        })
    }

    pub fn relabel(&self, relation: &str, label: &str) -> Result<()> {
        self.write(|w| {
            let (from, to) = w.relation_ends(relation)?;
            w.put_relation(relation, &from, &to, label.trim())
        })
    }

    pub fn unrelate(&self, relation: &str) -> Result<()> {
        self.write(|w| {
            let (from, to) = w.relation_ends(relation)?;
            w.tx.execute("UPDATE relations SET deleted = 1, clock = ? WHERE id = ?", params![w.stamp(), relation])?;
            w.changed_note(&from);
            w.changed_note(&to);
            w.mark(Entity::Relation, relation)
        })
    }

    /// Labels used so far, most used first.
    pub fn relation_labels(&self) -> Result<Vec<String>> {
        let db = self.read()?;
        let mut query = db.prepare_cached(
            "SELECT label FROM relations WHERE deleted = 0 AND label <> '' GROUP BY label ORDER BY COUNT(*) DESC, label LIMIT 50",
        )?;
        Ok(query.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?)
    }

    /// The notes around one note, nearest first.
    pub fn graph(&self, center: &str, depth: u32, limit: usize, with_tree: bool) -> Result<Graph> {
        let (db, key) = (self.read()?, self.key());
        exists(&db, center)?;
        let mut depths = HashMap::from([(center.to_owned(), 0u32)]);
        let mut queue = VecDeque::from([center.to_owned()]);
        let mut order = vec![center.to_owned()];
        let mut more = false;
        while let Some(id) = queue.pop_front() {
            let at = depths[&id];
            if at >= depth {
                continue;
            }
            for next in neighbours(&db, &id, with_tree)? {
                if next == ROOT || depths.contains_key(&next) {
                    continue;
                }
                if order.len() >= limit {
                    more = true;
                    continue;
                }
                depths.insert(next.clone(), at + 1);
                order.push(next.clone());
                queue.push_back(next);
            }
        }
        let mut graph = assemble(&db, key.as_ref(), &order, &depths, with_tree)?;
        graph.more = more;
        Ok(graph)
    }

    /// The connections among a chosen set of notes, for a relation map.
    pub fn graph_of(&self, notes: &[String]) -> Result<Graph> {
        let (db, key) = (self.read()?, self.key());
        assemble(&db, key.as_ref(), notes, &HashMap::new(), false)
    }
}

fn neighbours(db: &Connection, id: &str, with_tree: bool) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for sql in [
        "SELECT to_id FROM relations r JOIN notes n ON n.id = to_id WHERE from_id = ? AND deleted = 0",
        "SELECT from_id FROM relations r JOIN notes n ON n.id = from_id WHERE to_id = ? AND deleted = 0",
        "SELECT to_id FROM links JOIN notes n ON n.id = to_id WHERE from_id = ?",
        "SELECT from_id FROM links JOIN notes n ON n.id = from_id WHERE to_id = ?",
    ] {
        out.extend(ids(db, &format!("{sql} AND {OPEN}"), id)?);
    }
    if with_tree {
        for sql in [
            "SELECT b.parent_id FROM branches b JOIN notes n ON n.id = b.parent_id WHERE b.note_id = ? AND b.deleted = 0",
            "SELECT b.note_id FROM branches b JOIN notes n ON n.id = b.note_id WHERE b.parent_id = ? AND b.deleted = 0",
        ] {
            out.extend(ids(db, &format!("{sql} AND {OPEN}"), id)?);
        }
    }
    Ok(out)
}

fn assemble(
    db: &Connection,
    key: Option<&Keyring>,
    order: &[String],
    depths: &HashMap<String, u32>,
    with_tree: bool,
) -> Result<Graph> {
    let chosen: HashSet<&str> = order.iter().map(String::as_str).collect();
    let mut graph = Graph::default();
    let mut node = db.prepare_cached(&format!(
        "SELECT n.title, n.sealed_title, n.kind, n.meta, n.words FROM notes n WHERE n.id = ? AND {OPEN}"
    ))?;
    for id in order {
        let found = node
            .query_row([id], |r| {
                let (title, locked) = open_title(key, id, r.get(0)?, r.get(1)?);
                let meta: Value = serde_json::from_str(r.get_ref(3)?.as_str()?).unwrap_or_default();
                let text = |name: &str| meta.get(name).and_then(Value::as_str).map(str::to_owned);
                Ok(GraphNode {
                    id: id.clone(),
                    title,
                    kind: r.get(2)?,
                    color: text("color"),
                    icon: text("icon"),
                    cover: text("cover"),
                    words: r.get(4)?,
                    locked,
                    depth: depths.get(id).copied().unwrap_or(0),
                })
            })
            .optional()?;
        graph.nodes.extend(found);
    }
    let mut relations =
        db.prepare_cached("SELECT id, to_id, label FROM relations WHERE from_id = ? AND deleted = 0")?;
    let mut links = db.prepare_cached("SELECT to_id FROM links WHERE from_id = ?")?;
    let mut inside = db.prepare_cached("SELECT note_id FROM branches WHERE parent_id = ? AND deleted = 0")?;
    for from in order {
        let rows = relations.query_map([from], |r| {
            Ok(GraphEdge { id: r.get(0)?, from: from.clone(), to: r.get(1)?, kind: "relation", label: r.get(2)? })
        })?;
        graph.edges.extend(rows.collect::<Result<Vec<_>, _>>()?);
        let mut plain = |query: &mut rusqlite::CachedStatement, kind: &'static str| -> Result<()> {
            let rows = query.query_map([from], |r| {
                Ok(GraphEdge { id: None, from: from.clone(), to: r.get(0)?, kind, label: String::new() })
            })?;
            graph.edges.extend(rows.collect::<Result<Vec<_>, _>>()?);
            Ok(())
        };
        plain(&mut links, "link")?;
        if with_tree {
            plain(&mut inside, "inside")?;
        }
    }
    graph.edges.retain(|e| chosen.contains(e.to.as_str()) && e.from != e.to);
    Ok(graph)
}

impl Write<'_> {
    fn relation_ends(&self, id: &str) -> Result<(String, String)> {
        self.tx
            .query_row("SELECT from_id, to_id FROM relations WHERE id = ? AND deleted = 0", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?
            .ok_or_else(|| Error::invalid("That relation no longer exists."))
    }

    fn put_relation(&self, id: &str, from: &str, to: &str, label: &str) -> Result<()> {
        self.tx.execute(
            "INSERT INTO relations VALUES (?, ?, ?, ?, 0, ?)
             ON CONFLICT(id) DO UPDATE SET label = excluded.label, clock = excluded.clock",
            params![id, from, to, label, self.stamp()],
        )?;
        self.changed_note(from);
        self.changed_note(to);
        self.mark(Entity::Relation, id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::testing::*;
    use serde_json::json;

    #[test]
    fn collects_links_relations_and_mentions() {
        let lib = library();
        let mai = lib.add(ROOT, "Mai Trần");
        let jo = lib.add(ROOT, "Jo");
        lib.set_meta(&mai, json!({"aliases": ["the pilot"]}).as_object().unwrap()).unwrap();
        lib.add_text(ROOT, "One", &["Then mai trần laughed."]);
        lib.add_text(ROOT, "Two", &["Nobody saw The Pilot leave."]);
        lib.add_text(ROOT, "Three", &["Maintenance."]);
        let linked = lib.add(ROOT, "Four");
        let text = json!({"type":"doc","content":[{"type":"paragraph","content":[
            {"type":"text","text":"Mai Trần","marks":[{"type":"link","attrs":{"href":format!("note:{mai}")}}]}]}]});
        lib.save(&linked, text, lib.note(&linked).unwrap().hash.as_deref(), None).unwrap();
        let relation = lib.relate(&mai, &jo, "sister of").unwrap();

        let seen = lib.connections(&mai, true).unwrap();
        let titles = |list: &[Backlink]| {
            let mut titles: Vec<_> = list.iter().map(|b| b.title.clone()).collect();
            titles.sort();
            titles
        };
        assert_eq!(titles(&seen.mentions), ["One", "Two"]);
        assert_eq!(titles(&seen.linked_from), ["Four"]);
        assert_eq!((seen.relations[0].label.as_str(), seen.relations[0].outgoing), ("sister of", true));
        assert!(!lib.connections(&jo, false).unwrap().relations[0].outgoing);

        lib.unrelate(&relation).unwrap();
        assert!(lib.connections(&jo, false).unwrap().relations.is_empty());
    }

    #[test]
    fn walks_the_graph_outwards() {
        let lib = library();
        let ids: Vec<String> = (0..5).map(|i| lib.add(ROOT, &format!("n{i}"))).collect();
        for pair in ids.windows(2) {
            lib.relate(&pair[0], &pair[1], "knows").unwrap();
        }
        let near = lib.graph(&ids[1], 1, 100, true).unwrap();
        assert_eq!((near.nodes.len(), near.edges.len(), near.more), (3, 2, false));
        let all = lib.graph(&ids[0], 9, 100, true).unwrap();
        assert_eq!(all.nodes.last().unwrap().depth, 4);
        assert!(lib.graph(&ids[0], 9, 3, true).unwrap().more);
        assert_eq!(lib.graph_of(&ids[..2]).unwrap().edges.len(), 1);
    }
}
