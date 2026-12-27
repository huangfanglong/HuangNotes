//! A library that knows some notes and what connects them, for tests and pictures.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use huangnotes_base::api::{CallError, Core, Done, connect};
use huangnotes_base::types::FileInfo;
use serde_json::{Value, json};

#[derive(Default)]
struct State {
    /// As the core sends them in a graph.
    notes: Vec<Value>,
    /// Relations and links, with the ids of the former.
    edges: Vec<Value>,
    next: u32,
    /// Commands that fail from now on.
    broken: HashSet<String>,
    pictures: Vec<(String, Vec<u8>)>,
}

#[derive(Clone, Default)]
pub struct Library(Arc<Mutex<State>>);

fn text<'a>(value: &'a Value, name: &str) -> &'a str {
    value[name].as_str().unwrap_or_default()
}

impl Library {
    /// The library for this thread from now on.
    pub fn open() -> Self {
        let library = Self::default();
        connect(Arc::new(library.clone()));
        library
    }

    pub fn note(&self, id: &str, title: &str, more: Value) -> &Self {
        let mut note = json!({ "id": id, "title": title, "kind": "text", "color": null, "icon": null, "cover": null,
            "words": 0, "locked": false, "depth": 0 });
        note.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap_or_default());
        self.0.lock().unwrap().notes.push(note);
        self
    }

    pub fn relation(&self, from: &str, to: &str, label: &str) -> &Self {
        self.edge("relation", from, to, label);
        self
    }

    pub fn link(&self, from: &str, to: &str) -> &Self {
        self.edge("link", from, to, "");
        self
    }

    pub fn inside(&self, from: &str, to: &str) -> &Self {
        self.edge("inside", from, to, "");
        self
    }

    fn edge(&self, kind: &str, from: &str, to: &str, label: &str) -> Value {
        let mut state = self.0.lock().unwrap();
        state.next += 1;
        let id = if kind == "relation" { json!(format!("rel{}", state.next)) } else { Value::Null };
        state.edges.push(json!({ "id": id, "from": from, "to": to, "kind": kind, "label": label }));
        id
    }

    /// Takes a note out of it.
    pub fn delete(&self, id: &str) {
        let mut state = self.0.lock().unwrap();
        state.notes.retain(|note| note["id"] != id);
        state.edges.retain(|edge| edge["from"] != id && edge["to"] != id);
    }

    pub fn picture(&self, hash: &str, bytes: Vec<u8>) {
        self.0.lock().unwrap().pictures.push((hash.into(), bytes));
    }

    /// Lets a command fail, or work again.
    pub fn breaks(&self, command: &str, broken: bool) {
        let mut state = self.0.lock().unwrap();
        if broken {
            state.broken.insert(command.into())
        } else {
            state.broken.remove(command)
        };
    }

    /// The relations as sentences.
    pub fn said(&self) -> Vec<String> {
        let state = self.0.lock().unwrap();
        let relations = state.edges.iter().filter(|edge| edge["kind"] == "relation");
        relations.map(|edge| format!("{} {} {}", text(edge, "from"), text(edge, "label"), text(edge, "to"))).collect()
    }

    fn answer(&self, command: &str, args: &Value) -> Result<Value, CallError> {
        let mut state = self.0.lock().unwrap();
        if state.broken.contains(command) {
            return Err(CallError::new("library", "The disk is full."));
        }
        let known = |state: &State, id: &str| state.notes.iter().any(|note| note["id"] == id);
        match command {
            "graph.of" => {
                let ids: Vec<&str> = args["notes"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
                let within = |edge: &&Value| ids.contains(&text(edge, "from")) && ids.contains(&text(edge, "to"));
                let nodes: Vec<&Value> = state.notes.iter().filter(|note| ids.contains(&text(note, "id"))).collect();
                Ok(
                    json!({ "nodes": nodes, "edges": state.edges.iter().filter(within).collect::<Vec<_>>(), "more": false }),
                )
            }
            "graph.around" => Ok(around(&state, args)),
            "relation.add" => {
                if !known(&state, text(args, "from")) || !known(&state, text(args, "to")) {
                    return Err(CallError::new("library", "That note no longer exists."));
                }
                drop(state);
                Ok(self.edge("relation", text(args, "from"), text(args, "to"), text(args, "label")))
            }
            "relation.remove" | "relation.rename" => {
                let at = state.edges.iter().position(|edge| edge["id"] == args["id"]);
                let Some(at) = at else { return Err(CallError::new("library", "That relation no longer exists.")) };
                if command == "relation.remove" {
                    state.edges.remove(at);
                } else {
                    state.edges[at]["label"] = args["label"].clone();
                }
                Ok(Value::Null)
            }
            "relation.labels" => {
                let mut labels: Vec<&str> = state.edges.iter().map(|edge| text(edge, "label")).collect();
                labels.retain(|label| !label.is_empty());
                labels.dedup();
                Ok(json!(labels))
            }
            "search.titles" => {
                let query = text(args, "query").to_lowercase();
                let fits = |note: &&Value| text(note, "title").to_lowercase().contains(&query);
                let found = |note: &Value| {
                    json!({ "id": note["id"], "title": note["title"], "kind": note["kind"], "icon": note["icon"],
                        "path": [{ "id": "book", "title": "The ferry", "kind": "book" }] })
                };
                Ok(state.notes.iter().filter(fits).map(found).collect())
            }
            _ => Err(CallError::new("call", format!("There is no command {command}."))),
        }
    }
}

/// The notes so many steps around one, the nearest first.
fn around(state: &State, args: &Value) -> Value {
    let (tree, limit) = (args["tree"] == true, args["limit"].as_u64().unwrap() as usize);
    let edges: Vec<&Value> = state.edges.iter().filter(|edge| tree || edge["kind"] != "inside").collect();
    let mut found = vec![(text(args, "id").to_owned(), 0)];
    let mut at = 0;
    while let Some((id, depth)) = found.get(at).cloned() {
        at += 1;
        for edge in edges.iter().filter(|_| depth < args["depth"].as_u64().unwrap()) {
            let other = match (text(edge, "from"), text(edge, "to")) {
                (from, to) if from == id => to,
                (from, to) if to == id => from,
                _ => continue,
            };
            if !found.iter().any(|(id, _)| id == other) {
                found.push((other.to_owned(), depth + 1));
            }
        }
    }
    let more = found.len() > limit;
    found.truncate(limit);
    let node = |(id, depth): &(String, u64)| {
        let mut note = state.notes.iter().find(|note| note["id"] == **id)?.clone();
        note["depth"] = json!(depth);
        Some(note)
    };
    let ends = |edge: &&&Value| ["from", "to"].iter().all(|end| found.iter().any(|(id, _)| id == text(edge, end)));
    let nodes: Vec<Value> = found.iter().filter_map(node).collect();
    json!({ "nodes": nodes, "edges": edges.iter().filter(ends).collect::<Vec<_>>(), "more": more })
}

impl Core for Library {
    fn call(&self, command: &str, args: Value, done: Done<Value>) {
        done.send(self.answer(command, &args));
    }

    fn file(&self, hash: &str, _: Option<u32>, done: Done<Vec<u8>>) {
        let state = self.0.lock().unwrap();
        let found = state.pictures.iter().find(|(own, _)| own == hash).map(|(_, bytes)| bytes.clone());
        done.send(found.ok_or_else(|| CallError::new("library", "That file isn't here.")));
    }

    fn store(&self, _: &str, _: Vec<u8>, done: Done<FileInfo>) {
        done.send(Err(CallError::new("library", "Nothing is stored here.")));
    }
}
