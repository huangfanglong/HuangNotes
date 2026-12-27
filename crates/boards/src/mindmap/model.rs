//! The topics of a mind map. Every edit returns a new tree and leaves the old one to undo.

use std::collections::HashSet;
use std::rc::Rc;

use serde_json::{Map, Value, json};

use crate::board::ids::new_id;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Topic {
    pub id: String,
    pub text: String,
    /// Only the topics next to the root have a side.
    pub side: Option<Side>,
    /// The number of a marker, counted from 1.
    pub color: Option<u8>,
    pub folded: bool,
    pub note: Option<String>,
    pub children: Vec<Rc<Topic>>,
    /// Fields that this version doesn't know.
    pub more: Map<String, Value>,
}

/// A place in the tree: in front of a topic, or last.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub parent: String,
    pub before: Option<String>,
    pub side: Option<Side>,
}

impl Slot {
    pub fn last_in(parent: &str) -> Self {
        Self { parent: parent.into(), before: None, side: None }
    }
}

const KNOWN: [&str; 7] = ["id", "text", "side", "color", "folded", "note", "children"];

impl Topic {
    pub fn new(text: impl Into<String>) -> Self {
        Self { id: new_id(), text: text.into(), ..Self::default() }
    }

    fn read(value: &Value, depth: usize, seen: &mut HashSet<String>) -> Self {
        let field = |name: &str| value.get(name);
        let text = |name: &str| field(name)?.as_str().map(str::to_owned);
        let id = text("id").filter(|id| !id.is_empty() && !seen.contains(id)).unwrap_or_else(new_id);
        seen.insert(id.clone());
        let side = match field("side").and_then(Value::as_str) {
            Some("left") if depth == 1 => Some(Side::Left),
            Some("right") if depth == 1 => Some(Side::Right),
            _ => None,
        };
        let color = field("color").and_then(Value::as_f64);
        let children = field("children").and_then(Value::as_array).into_iter().flatten();
        let mut more = value.as_object().cloned().unwrap_or_default();
        KNOWN.iter().for_each(|name| drop(more.remove(*name)));
        Self {
            id,
            text: text("text").unwrap_or_default(),
            side,
            color: (1..=4).find(|mark| Some(f64::from(*mark)) == color),
            // A folded root would leave nothing to unfold it with.
            folded: depth > 0 && field("folded") == Some(&Value::Bool(true)),
            note: text("note"),
            children: children.map(|child| Rc::new(Self::read(child, depth + 1, seen))).collect(),
            more,
        }
    }

    fn write(&self) -> Value {
        let mut out = self.more.clone();
        let mut put = |name: &str, value: Value| drop(out.insert(name.into(), value));
        put("id", json!(self.id));
        put("text", json!(self.text));
        put("children", self.children.iter().map(|child| child.write()).collect());
        if let Some(side) = self.side {
            put("side", json!(if side == Side::Left { "left" } else { "right" }));
        }
        if let Some(color) = self.color {
            put("color", json!(color));
        }
        if self.folded {
            put("folded", json!(true));
        }
        if let Some(note) = &self.note {
            put("note", json!(note));
        }
        Value::Object(out)
    }

    /// How many topics are inside this one, at any depth.
    pub fn count(&self) -> usize {
        self.children.iter().map(|child| 1 + child.count()).sum()
    }

    /// The children of the root on one side, or all children of any other topic.
    pub fn on_side(&self, side: Option<Side>) -> Vec<&Rc<Self>> {
        self.children.iter().filter(|child| side.is_none() || child.side == side).collect()
    }

    /// Lines a topic takes up, which is what makes a side heavy.
    fn weight(&self) -> usize {
        if self.folded || self.children.is_empty() {
            return 1;
        }
        self.children.iter().map(|child| child.weight()).sum()
    }

    /// A copy that can live next to the original.
    pub fn renewed(&self) -> Self {
        let children = self.children.iter().map(|child| Rc::new(child.renewed())).collect();
        Self { id: new_id(), side: None, children, ..self.clone() }
    }
}

/// Reads stored content.
pub fn read(content: &Value) -> Rc<Topic> {
    let root = content.get("root").unwrap_or(&Value::Null);
    with_sides(Rc::new(Topic::read(root, 0, &mut HashSet::new())))
}

/// `before` is what was stored, for whatever else is in there.
pub fn write(root: &Rc<Topic>, before: &Value) -> Value {
    let mut out = before.as_object().cloned().unwrap_or_default();
    out.insert("type".into(), json!("mindmap"));
    out.insert("root".into(), root.write());
    out.insert("notes".into(), json!(notes_in(root)));
    Value::Object(out)
}

/// The topic and all inside it, from the top down.
pub fn walk(from: &Rc<Topic>) -> Vec<&Rc<Topic>> {
    let mut out = vec![from];
    from.children.iter().for_each(|child| out.extend(walk(child)));
    out
}

/// The notes the topics point to, each once.
pub fn notes_in(root: &Rc<Topic>) -> Vec<String> {
    let mut seen = HashSet::new();
    let notes = walk(root).into_iter().filter_map(|topic| topic.note.as_ref());
    notes.filter(|note| !note.is_empty() && seen.insert(*note)).cloned().collect()
}

/// The topics from the root down to this one, or nothing if it isn't there.
pub fn trail<'a>(root: &'a Rc<Topic>, id: &str) -> Vec<&'a Rc<Topic>> {
    if root.id == id {
        return vec![root];
    }
    for child in &root.children {
        let mut rest = trail(child, id);
        if !rest.is_empty() {
            rest.insert(0, root);
            return rest;
        }
    }
    Vec::new()
}

pub fn find<'a>(root: &'a Rc<Topic>, id: &str) -> Option<&'a Rc<Topic>> {
    trail(root, id).pop()
}

pub fn parent_of<'a>(root: &'a Rc<Topic>, id: &str) -> Option<&'a Rc<Topic>> {
    trail(root, id).into_iter().rev().nth(1)
}

fn changed(from: &Rc<Topic>, id: &str, edit: &mut dyn FnMut(&mut Topic)) -> Option<Rc<Topic>> {
    if from.id == id {
        let mut next = Topic::clone(from);
        edit(&mut next);
        return Some(Rc::new(next));
    }
    let mut inside = from.children.iter().enumerate();
    let (at, child) = inside.find_map(|(at, child)| Some((at, changed(child, id, edit)?)))?;
    let mut next = Topic::clone(from);
    next.children[at] = child;
    Some(Rc::new(next))
}

/// Changes one topic. Everything not on the way to it is shared with the old tree.
pub fn change(root: &Rc<Topic>, id: &str, mut edit: impl FnMut(&mut Topic)) -> Rc<Topic> {
    changed(root, id, &mut edit).unwrap_or_else(|| root.clone())
}

pub fn remove(root: &Rc<Topic>, id: &str) -> Rc<Topic> {
    match parent_of(root, id) {
        Some(parent) => change(root, &parent.id, |from| from.children.retain(|child| child.id != id)),
        None => root.clone(),
    }
}

/// Puts topics into a place and opens it, so that they can be seen.
pub fn insert(root: &Rc<Topic>, slot: &Slot, topics: Vec<Topic>) -> Rc<Topic> {
    // One more goes to the lighter side, while many are shared out over both.
    let side = slot.side.or_else(|| (topics.len() == 1).then(|| lighter_side(root)));
    let side = if slot.parent == root.id { side } else { None };
    let mut placed: Vec<Rc<Topic>> = topics.into_iter().map(|one| Rc::new(Topic { side, ..one })).collect();
    let next = change(root, &slot.parent, |from| {
        let before = from.children.iter().position(|child| Some(&child.id) == slot.before.as_ref());
        let at = before.unwrap_or(from.children.len());
        from.children.splice(at..at, placed.drain(..));
        from.folded = false;
    });
    with_sides(next)
}

/// Moves a topic with everything inside it. It can't go into itself.
pub fn moved(root: &Rc<Topic>, id: &str, slot: &Slot) -> Rc<Topic> {
    match find(root, id) {
        Some(from)
            if !Rc::ptr_eq(from, root) && find(from, &slot.parent).is_none() && slot.before.as_deref() != Some(id) =>
        {
            insert(&remove(root, id), slot, vec![Topic::clone(from)])
        }
        _ => root.clone(),
    }
}

pub fn lighter_side(root: &Topic) -> Side {
    let total = |side| root.on_side(Some(side)).iter().map(|child| child.weight()).sum::<usize>();
    if total(Side::Left) < total(Side::Right) { Side::Left } else { Side::Right }
}

/// Gives a side to the main topics without one: the first half goes right.
pub fn with_sides(root: Rc<Topic>) -> Rc<Topic> {
    if root.children.iter().all(|child| child.side.is_some()) {
        return root;
    }
    let total: usize = root.children.iter().map(|child| child.weight()).sum();
    let mut passed = 0;
    let mut next = Topic::clone(&root);
    for child in &mut next.children {
        let weight = child.weight();
        // Its middle decides, so one long topic doesn't tip everything over.
        let side = if 2 * passed + weight <= total || total < 3 { Side::Right } else { Side::Left };
        passed += weight;
        if child.side.is_none() {
            *child = Rc::new(Topic { side: Some(side), ..Topic::clone(child) });
        }
    }
    Rc::new(next)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    type More = fn(&mut Topic);

    /// `a(b c(d))` as a tree whose ids are its texts. `more` changes some of them.
    pub fn tree(text: &str, more: &[(&str, More)]) -> Rc<Topic> {
        fn one(rest: &mut &str, more: &[(&str, More)]) -> Rc<Topic> {
            let end = rest.find(['(', ')', ' ']).unwrap_or(rest.len());
            let (name, after) = rest.split_at(end);
            *rest = after;
            let mut topic = Topic { id: name.into(), text: name.into(), ..Topic::default() };
            if let Some(inside) = rest.strip_prefix('(') {
                *rest = inside;
                while !rest.starts_with(')') {
                    topic.children.push(one(rest, more));
                    *rest = rest.trim_start();
                }
                *rest = &rest[1..];
            }
            more.iter().filter(|(id, _)| *id == name).for_each(|(_, change)| change(&mut topic));
            Rc::new(topic)
        }
        one(&mut &text[..], more)
    }

    pub const RIGHT: More = |topic| topic.side = Some(Side::Right);
    pub const LEFT: More = |topic| topic.side = Some(Side::Left);

    fn shape(from: &Topic) -> String {
        let inside: Vec<String> = from.children.iter().map(|child| shape(child)).collect();
        if inside.is_empty() { from.id.clone() } else { format!("{}({})", from.id, inside.join(" ")) }
    }

    fn slot(parent: &str, before: Option<&str>, side: Option<Side>) -> Slot {
        Slot { parent: parent.into(), before: before.map(Into::into), side }
    }

    fn one(name: &str) -> Topic {
        Topic { id: name.into(), text: name.into(), ..Topic::default() }
    }

    #[test]
    fn a_new_note_starts_with_an_empty_root() {
        let root = read(&json!({}));
        assert_eq!((&root.text[..], root.children.len()), ("", 0));
        assert_ne!(root.id, "");
    }

    #[test]
    fn damaged_content_is_survived() {
        let twin = json!({ "id": "r", "text": "twin", "color": 9, "folded": "no", "note": 3 });
        let root = read(&json!({ "root": { "id": "r", "text": 7, "children": [null, twin, "x"] } }));
        assert_eq!((&root.text[..], root.children.len()), ("", 3));
        assert_eq!(walk(&root).iter().map(|topic| &topic.id).collect::<HashSet<_>>().len(), 4);
        let twin = &root.children[1];
        assert_eq!(**twin, Topic { id: twin.id.clone(), side: twin.side, ..one("twin") });
        for content in [json!(null), json!([1]), json!({ "root": [] }), json!({ "root": { "children": 5 } })] {
            assert_eq!(read(&content).children.len(), 0, "{content}");
        }
    }

    #[test]
    fn a_map_never_opens_with_everything_folded_away() {
        assert!(!read(&json!({ "root": { "id": "r", "text": "R", "folded": true, "children": [] } })).folded);
    }

    #[test]
    fn what_is_not_known_is_kept_and_linked_notes_are_listed_once() {
        let content = json!({ "type": "mindmap", "later": 1, "root": {
            "id": "r", "text": "R", "shape": "cloud", "children": [
                { "id": "a", "text": "A", "side": "left", "note": "n1", "children": [
                    { "id": "b", "text": "B", "side": "left", "note": "n1", "children": [] }] }] } });
        let root = read(&content);
        assert_eq!(
            **find(&root, "b").unwrap(),
            Topic { note: Some("n1".into()), ..Topic { id: "b".into(), ..one("B") } }
        );
        let out = write(&root, &content);
        assert_eq!((&out["type"], &out["later"], &out["notes"]), (&json!("mindmap"), &json!(1), &json!(["n1"])));
        assert_eq!(out["root"]["shape"], json!("cloud"));
        assert_eq!(
            out["root"]["children"][0]["children"][0],
            json!({ "id": "b", "text": "B", "note": "n1", "children": [] })
        );
    }

    #[test]
    fn the_way_down_to_a_topic_is_known() {
        let root = tree("r(a(b c) d)", &[]);
        assert_eq!(trail(&root, "c").iter().map(|topic| &topic.id[..]).collect::<Vec<_>>(), ["r", "a", "c"]);
        assert!(trail(&root, "x").is_empty());
        assert_eq!(parent_of(&root, "d").unwrap().id, "r");
        assert!(parent_of(&root, "r").is_none());
        assert_eq!(root.count(), 4);
    }

    #[test]
    fn an_edit_shares_what_it_leaves_alone() {
        let root = tree("r(a(b) c)", &[]);
        let next = change(&root, "b", |topic| topic.text = "B".into());
        assert_eq!((&find(&next, "b").unwrap().text[..], &find(&root, "b").unwrap().text[..]), ("B", "b"));
        assert!(Rc::ptr_eq(&next.children[1], &root.children[1]));
        assert!(Rc::ptr_eq(&change(&root, "missing", |topic| topic.text.clear()), &root));
    }

    #[test]
    fn topics_go_in_front_of_another_or_last_and_unfold_their_parent() {
        let folded: More = |topic| (topic.side, topic.folded) = (Some(Side::Right), true);
        let root = tree("r(a(b c))", &[("a", folded)]);
        assert_eq!(shape(&insert(&root, &slot("a", Some("c"), None), vec![one("x")])), "r(a(b x c))");
        let left = Topic { side: Some(Side::Left), ..one("x") };
        let next = insert(&root, &Slot::last_in("a"), vec![left]);
        assert_eq!(shape(&next), "r(a(b c x))");
        assert!(!find(&next, "a").unwrap().folded);
        assert_eq!(find(&next, "x").unwrap().side, None);
    }

    #[test]
    fn a_branch_moves_but_never_into_itself() {
        let root = tree("r(a(b) c)", &[("a", RIGHT), ("c", LEFT)]);
        let next = moved(&root, "a", &Slot::last_in("c"));
        assert_eq!((&shape(&next)[..], find(&next, "a").unwrap().side), ("r(c(a(b)))", None));
        let next = moved(&root, "b", &slot("r", Some("c"), Some(Side::Left)));
        assert_eq!(find(&next, "b").unwrap().side, Some(Side::Left));
        assert!(Rc::ptr_eq(&moved(&root, "a", &Slot::last_in("b")), &root));
        assert!(Rc::ptr_eq(&moved(&root, "r", &Slot::last_in("a")), &root));
    }

    #[test]
    fn a_branch_can_be_removed_but_not_the_root() {
        let root = tree("r(a(b) c)", &[]);
        assert_eq!(shape(&remove(&root, "a")), "r(c)");
        assert!(Rc::ptr_eq(&remove(&root, "r"), &root));
    }

    #[test]
    fn copies_have_ids_of_their_own() {
        let copy = tree("a(b)", &[("a", LEFT), ("b", |topic| topic.color = Some(2))]).renewed();
        assert_eq!((&copy.text[..], copy.side), ("a", None));
        assert_eq!((&copy.children[0].text[..], copy.children[0].color), ("b", Some(2)));
        assert!(copy.id != "a" && copy.children[0].id != "b");
    }

    #[test]
    fn the_notes_in_use_are_collected() {
        let x: More = |topic| topic.note = Some("x".into());
        let y: More = |topic| topic.note = Some("y".into());
        assert_eq!(notes_in(&tree("r(a b(c))", &[("a", x), ("b", y), ("c", x)])), ["x", "y"]);
    }

    #[test]
    fn the_next_main_topic_goes_to_the_lighter_side() {
        assert_eq!(lighter_side(&tree("r", &[])), Side::Right);
        assert_eq!(lighter_side(&tree("r(a)", &[("a", RIGHT)])), Side::Left);
        assert_eq!(lighter_side(&tree("r(a b(c d))", &[("a", RIGHT), ("b", LEFT)])), Side::Right);
        let next = insert(&tree("r(a)", &[("a", RIGHT)]), &Slot::last_in("r"), vec![one("b")]);
        assert_eq!(find(&next, "b").unwrap().side, Some(Side::Left));
    }

    #[test]
    fn many_at_once_are_shared_out_by_their_weight() {
        let sides = |text: &str| {
            let side = |topic: &Rc<Topic>| if topic.side == Some(Side::Left) { 'l' } else { 'r' };
            with_sides(tree(text, &[])).children.iter().map(side).collect::<String>()
        };
        assert_eq!([sides("r(a b c d)"), sides("r(a(x y z) b c d)"), sides("r(a)")], ["rrll", "rlll", "r"]);
    }

    #[test]
    fn the_sides_that_were_chosen_are_kept() {
        let root = tree("r(a b)", &[("a", LEFT), ("b", LEFT)]);
        assert!(Rc::ptr_eq(&with_sides(root.clone()), &root));
    }
}
