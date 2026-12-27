//! What a writer does to a mind map. The view draws it and passes on keys.

use std::rc::Rc;

use serde_json::Value;

use super::model::{Side, Slot, Topic, change, find, insert, moved, parent_of, read, remove, trail, with_sides, write};
use crate::board::undo::Undo;
use crate::board::way::Way;

/// The tree, and the topic that is selected in it.
type State = (Rc<Topic>, String);

#[derive(Clone)]
pub struct Step {
    before: State,
    after: State,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    Inside,
    After,
}

pub struct Editing {
    pub root: Rc<Topic>,
    pub selected: String,
    /// The text while it is written into the selected topic.
    pub draft: Option<String>,
    pub undo: Undo<Step>,
    /// Rises with every change that has to be saved.
    pub edits: u64,
    /// As it was stored, for whatever else is in there.
    stored: Value,
    /// The topic that was just added. Left without text it goes away again.
    fresh: Option<String>,
}

/// Without the spaces at the ends of its lines, and without what is empty around it.
fn tidied(text: &str) -> String {
    text.split('\n').map(str::trim_end).collect::<Vec<_>>().join("\n").trim().to_owned()
}

impl Editing {
    pub fn new(content: &Value) -> Self {
        let root = read(content);
        let selected = root.id.clone();
        Self { root, selected, draft: None, undo: Undo::default(), edits: 0, stored: content.clone(), fresh: None }
    }

    /// Takes in content from the library and stays with the topic that was selected.
    pub fn replace(&mut self, content: &Value) {
        let way: Vec<String> = trail(&self.root, &self.selected).iter().rev().map(|one| one.id.clone()).collect();
        self.stored = content.clone();
        self.root = read(content);
        // Undoing further would take back what another device wrote.
        self.undo.clear();
        self.fresh = None;
        let still = way.iter().position(|id| find(&self.root, id).is_some());
        self.selected = still.map_or(&self.root.id, |at| &way[at]).clone();
        if self.draft.is_some() {
            self.draft = (still == Some(0)).then(|| self.topic().text.clone());
        }
    }

    /// The content to store, with the text that is still being written.
    pub fn content(&self) -> Value {
        match &self.draft {
            Some(text) => write(&change(&self.root, &self.selected, |from| from.text.clone_from(text)), &self.stored),
            None => write(&self.root, &self.stored),
        }
    }

    pub fn topic(&self) -> &Rc<Topic> {
        find(&self.root, &self.selected).unwrap_or(&self.root)
    }

    fn parent(&self) -> Option<&Rc<Topic>> {
        parent_of(&self.root, &self.selected)
    }

    pub fn at_root(&self) -> bool {
        self.selected == self.root.id
    }

    /// Nothing in it yet but the root.
    pub fn bare(&self) -> bool {
        self.root.children.is_empty()
    }

    fn show(&mut self, (root, selected): State) {
        self.root = root;
        self.selected = selected;
        self.draft = None;
        self.edits += 1;
    }

    fn apply(&mut self, root: Rc<Topic>, selected: String) {
        if Rc::ptr_eq(&root, &self.root) {
            return;
        }
        let before = (self.root.clone(), self.selected.clone());
        let after = (root, selected);
        self.show(after.clone());
        self.undo.push(Step { before, after });
    }

    pub fn back(&mut self) {
        if let Some(step) = self.undo.undo() {
            self.show(step.before);
        }
    }

    pub fn forth(&mut self) {
        if let Some(step) = self.undo.redo() {
            self.show(step.after);
        }
    }

    pub fn select(&mut self, id: &str) {
        if id == self.selected {
            return;
        }
        self.commit();
        if find(&self.root, id).is_some() {
            self.selected = id.into();
        }
    }

    /// Starts writing with the text that is there, or with another one.
    pub fn edit(&mut self, text: Option<String>) {
        if self.draft.is_none() {
            self.draft = Some(text.unwrap_or_else(|| self.topic().text.clone()));
        }
    }

    pub fn write(&mut self, text: String) {
        self.draft = Some(text);
        self.edits += 1;
    }

    /// Keeps what was written.
    pub fn commit(&mut self) {
        let Some(draft) = self.draft.take() else { return };
        let text = tidied(&draft);
        let id = self.topic().id.clone();
        let added = self.fresh.take().as_ref() == Some(&id);
        if added && text.is_empty() {
            if let Some(step) = self.undo.drop_last() {
                self.show(step.before);
            }
        } else if text != self.topic().text {
            let root = change(&self.root, &id, |from| from.text.clone_from(&text));
            if added {
                self.show((root.clone(), id.clone()));
                self.undo.extend(|step| step.after = (root, id));
            } else {
                self.apply(root, id);
            }
        }
    }

    /// Goes back to the text from before. Redo brings back what was written.
    pub fn cancel(&mut self) {
        let wrote = self.draft.as_ref().is_some_and(|draft| draft.trim() != self.topic().text);
        self.commit();
        if wrote {
            self.back();
        }
    }

    /// Adds a topic and waits for its text. The root has nothing next to it.
    pub fn add(&mut self, place: Where) {
        self.commit();
        let slot = match self.parent() {
            Some(parent) if place == Where::After => after(parent, self.topic()),
            _ => Slot::last_in(&self.topic().id),
        };
        let one = Topic::new("");
        let id = one.id.clone();
        self.apply(insert(&self.root, &slot, vec![one]), id.clone());
        self.fresh = Some(id);
        self.draft = Some(String::new());
    }

    pub fn remove(&mut self) {
        let (at, Some(parent)) = (self.topic(), self.parent()) else { return };
        let row = parent.on_side(at.side);
        let place = place_in(&row, at);
        let next = row.get(place + 1).or_else(|| row.get(place.checked_sub(1)?)).copied().unwrap_or(parent);
        let (root, next) = (remove(&self.root, &at.id), next.id.clone());
        self.apply(root, next);
    }

    /// Hides or shows what is inside. That is only a way of looking, so undo skips it.
    pub fn fold(&mut self, id: &str) {
        let Some(at) = find(&self.root, id).filter(|at| !at.children.is_empty() && at.id != self.root.id).cloned()
        else {
            return;
        };
        self.commit();
        let root = change(&self.root, id, |from| from.folded = !from.folded);
        let selected = if trail(&at, &self.selected).is_empty() { self.selected.clone() } else { id.to_owned() };
        self.show((root, selected));
    }

    /// Up and down among its neighbours, inwards next to its parent, outwards into the one above.
    pub fn shift(&mut self, way: Way) {
        let trail = trail(&self.root, &self.selected);
        let [root, rest @ ..] = &trail[..] else { return };
        let [.., parent, at] = &trail[..] else { return };
        let row = parent.on_side(at.side);
        let place = place_in(&row, at);
        let towards = match way {
            Way::Left => Some(Side::Left),
            Way::Right => Some(Side::Right),
            Way::Up | Way::Down => None,
        };
        let before = |one: Option<&&Rc<Topic>>| Slot {
            parent: parent.id.clone(),
            before: one.map(|one| one.id.clone()),
            side: at.side,
        };
        let slot = match way {
            Way::Up => place.checked_sub(1).map(|above| before(Some(&row[above]))),
            Way::Down => row.get(place + 1).map(|_| before(row.get(place + 2))),
            _ if towards == rest[0].side => place.checked_sub(1).map(|above| Slot::last_in(&row[above].id)),
            _ if parent.id == root.id => Some(Slot { side: towards, ..Slot::last_in(&root.id) }),
            _ => trail.len().checked_sub(3).map(|above| after(trail[above], parent)),
        };
        if let Some(slot) = slot {
            let id = at.id.clone();
            self.move_to(&id, &slot);
        }
    }

    pub fn move_to(&mut self, id: &str, slot: &Slot) {
        self.commit();
        self.apply(moved(&self.root, id, slot), id.to_owned());
    }

    /// Changes the selected topic, as one step.
    fn alter(&mut self, edit: impl FnMut(&mut Topic)) {
        self.apply(change(&self.root, &self.selected, edit), self.selected.clone());
    }

    pub fn colour(&mut self, mark: Option<u8>) {
        self.commit();
        if self.topic().color != mark {
            self.alter(|from| from.color = mark);
        }
    }

    /// Points the topic to a note. One without text takes the note's title.
    pub fn link(&mut self, note: Option<(&str, &str)>) {
        self.commit();
        self.alter(|from| {
            from.note = note.map(|(id, _)| id.to_owned());
            if let (Some((_, title)), "") = (note, &from.text[..]) {
                from.text = title.into();
            }
        });
    }

    /// Puts copies inside the selected topic. An empty map starts from them.
    pub fn paste(&mut self, topics: &[Rc<Topic>]) {
        self.commit();
        let mut copies: Vec<Topic> = topics.iter().map(|topic| topic.renewed()).collect();
        let Some(first) = copies.first() else { return };
        if self.bare() && self.root.text.is_empty() && copies.len() == 1 {
            let (first, root) = (copies.remove(0), &self.root);
            let mut more = root.more.clone();
            more.extend(first.more);
            let whole = Topic {
                id: root.id.clone(),
                color: first.color.or(root.color),
                note: first.note.or_else(|| root.note.clone()),
                folded: false,
                more,
                ..first
            };
            self.apply(with_sides(Rc::new(whole)), self.selected.clone());
        } else {
            let first = first.id.clone();
            self.apply(insert(&self.root, &Slot::last_in(&self.selected), copies), first);
        }
    }
}

fn place_in(row: &[&Rc<Topic>], topic: &Topic) -> usize {
    row.iter().position(|one| one.id == topic.id).unwrap_or_default()
}

/// The place behind a topic, on its side.
fn after(parent: &Topic, at: &Topic) -> Slot {
    let row = parent.on_side(at.side);
    let next = row.get(place_in(&row, at) + 1);
    Slot { parent: parent.id.clone(), before: next.map(|next| next.id.clone()), side: at.side }
}

#[cfg(test)]
mod tests {
    use super::super::outline::from_outline;
    use super::*;
    use serde_json::json;

    /// The map as an outline. A star marks the selected topic, a plus a folded one.
    fn look(map: &Editing) -> String {
        fn add(map: &Editing, one: &Topic, depth: usize, out: &mut Vec<String>) {
            let (fold, star) = (if one.folded { "+" } else { "" }, if one.id == map.selected { "*" } else { "" });
            out.push(format!("{}{}{fold}{star}", "  ".repeat(depth), one.text));
            one.children.iter().for_each(|child| add(map, child, depth + 1, out));
        }
        let mut out = Vec::new();
        add(map, &map.root, 0, &mut out);
        out.join("\n")
    }

    fn stored() -> Value {
        json!({ "type": "mindmap", "notes": [], "root": { "id": "r", "text": "Book", "children": [
            { "id": "a", "text": "People", "side": "right", "children": [
                { "id": "a1", "text": "Mai", "children": [] }, { "id": "a2", "text": "Jo", "children": [] }] },
            { "id": "b", "text": "Places", "side": "right", "children": [] },
            { "id": "c", "text": "Time", "side": "left", "children": [] }] } })
    }

    fn open() -> Editing {
        Editing::new(&stored())
    }

    fn outline(text: &str) -> Vec<Rc<Topic>> {
        from_outline(text).into_iter().map(Rc::new).collect()
    }

    #[test]
    fn a_topic_is_added_after_the_selected_one_and_one_undo_takes_it_back_with_its_text() {
        let mut map = open();
        map.select("a1");
        map.add(Where::After);
        assert_eq!(map.draft.as_deref(), Some(""));
        map.write("Hoa ".into());
        map.commit();
        assert_eq!(look(&map), "Book\n  People\n    Mai\n    Hoa*\n    Jo\n  Places\n  Time");
        map.back();
        assert_eq!(look(&map), "Book\n  People\n    Mai*\n    Jo\n  Places\n  Time");
        map.forth();
        assert_eq!(map.topic().text, "Hoa");
    }

    #[test]
    fn a_new_topic_that_stays_empty_is_taken_back() {
        let mut map = open();
        map.select("b");
        map.add(Where::Inside);
        map.commit();
        assert_eq!((&map.selected[..], map.undo.can_undo(), map.undo.can_redo()), ("b", false, false));
        assert!(map.topic().children.is_empty());
    }

    #[test]
    fn a_topic_keeps_the_side_of_the_one_it_is_added_to() {
        let mut map = open();
        map.select("c");
        map.add(Where::After);
        map.write("Weather".into());
        map.commit();
        assert_eq!(map.topic().side, Some(Side::Left));
        map.select("r");
        map.add(Where::After);
        assert_eq!(map.topic().side, Some(Side::Left));
    }

    #[test]
    fn the_text_is_stored_while_it_is_still_being_written() {
        let mut map = open();
        map.select("a1");
        map.edit(Some(String::new()));
        map.write("船长".into());
        assert_eq!(map.edits, 1);
        assert!(map.content().to_string().contains("船长"));
        assert_eq!(map.topic().text, "Mai");
    }

    #[test]
    fn redo_gives_back_an_abandoned_text() {
        let mut map = open();
        map.select("a1");
        map.edit(Some(String::new()));
        map.write("Something long".into());
        map.cancel();
        assert_eq!(map.topic().text, "Mai");
        map.forth();
        assert_eq!(map.topic().text, "Something long");
    }

    #[test]
    fn the_same_text_is_no_change() {
        let mut map = open();
        map.select("a1");
        map.edit(None);
        map.commit();
        map.edit(None);
        map.cancel();
        assert!(!map.undo.can_undo());
    }

    #[test]
    fn what_was_written_is_kept_when_another_topic_is_selected() {
        let mut map = open();
        map.select("a1");
        map.edit(Some(String::new()));
        map.write("Mai Trần".into());
        map.select("b");
        assert!(look(&map).contains("Mai Trần\n"));
        assert_eq!(map.selected, "b");
    }

    #[test]
    fn lines_lose_the_spaces_at_their_ends() {
        let mut map = open();
        map.edit(Some(String::new()));
        map.write(" one  \n  two\t\n\n".into());
        map.commit();
        assert_eq!(map.root.text, "one\n  two");
    }

    #[test]
    fn a_neighbour_is_selected_after_a_topic_was_removed() {
        let mut map = open();
        map.select("a1");
        map.remove();
        assert_eq!(map.selected, "a2");
        map.remove();
        assert_eq!(map.selected, "a");
        map.select("r");
        map.remove();
        assert_eq!(look(&map), "Book*\n  People\n  Places\n  Time");
    }

    #[test]
    fn folding_selects_what_stays_in_sight() {
        let mut map = open();
        map.select("a2");
        map.fold("a");
        assert!(look(&map).contains("People+*"));
        assert!(!map.undo.can_undo());
        map.fold("a");
        assert!(look(&map).contains("People*"));
        map.select("b");
        map.fold("b");
        assert!(!map.topic().folded);
    }

    #[test]
    fn a_topic_moves_with_alt_and_the_arrows() {
        let mut map = open();
        map.select("a2");
        map.shift(Way::Up);
        assert!(look(&map).contains("    Jo*\n    Mai"));
        map.shift(Way::Up);
        map.shift(Way::Down);
        assert!(look(&map).contains("    Mai\n    Jo*"));
        map.shift(Way::Right);
        assert!(look(&map).contains("    Mai\n      Jo*"));
        map.shift(Way::Left);
        map.shift(Way::Left);
        assert!(look(&map).contains("  People\n    Mai\n  Jo*\n  Places"));
        assert_eq!(map.topic().side, Some(Side::Right));
        map.shift(Way::Left);
        assert_eq!(map.topic().side, Some(Side::Left));
        (0..6).for_each(|_| map.back());
        assert_eq!(map.content(), stored());
    }

    #[test]
    fn a_note_is_linked_and_listed() {
        let mut map = open();
        map.select("b");
        map.link(Some(("n1", "Harbour")));
        map.select("c");
        map.add(Where::Inside);
        map.write("x".into());
        map.commit();
        map.link(Some(("n2", "")));
        assert_eq!(map.content()["notes"], json!(["n1", "n2"]));
        map.link(None);
        assert_eq!(map.content()["notes"], json!(["n1"]));
        assert_eq!(find(&map.root, "b").unwrap().text, "Places");
    }

    #[test]
    fn a_topic_without_text_takes_the_title_of_its_note() {
        let mut map = Editing::new(&json!({}));
        map.link(Some(("n1", "Harbour")));
        assert_eq!(map.root.text, "Harbour");
    }

    #[test]
    fn a_topic_is_coloured_once() {
        let mut map = open();
        map.select("b");
        map.colour(Some(2));
        map.colour(Some(2));
        map.back();
        assert_eq!((map.topic().color, map.undo.can_undo()), (None, false));
    }

    #[test]
    fn an_outline_is_pasted_inside_the_selected_topic() {
        let mut map = open();
        map.select("b");
        map.paste(&outline("Harbour\n\tPier\nIsland"));
        assert!(look(&map).contains("  Places\n    Harbour*\n      Pier\n    Island\n"));
    }

    #[test]
    fn an_empty_map_starts_from_a_single_branch() {
        let mut map = Editing::new(&json!({}));
        map.paste(&outline("Book\n\tPeople\n\tPlaces\n\tTime\n\tThings"));
        assert_eq!(look(&map), "Book*\n  People\n  Places\n  Time\n  Things");
        let sides: Vec<_> = map.root.children.iter().map(|topic| topic.side.unwrap()).collect();
        assert_eq!(sides, [Side::Right, Side::Right, Side::Left, Side::Left]);
    }

    fn from_elsewhere() -> Value {
        json!({ "type": "mindmap", "notes": [], "root": { "id": "r", "text": "Novel", "children": [
            { "id": "a", "text": "People", "side": "right", "children": [
                { "id": "a1", "text": "Mai Trần", "children": [] }] }] } })
    }

    #[test]
    fn content_from_another_device_keeps_the_selection_or_the_nearest_topic_above_it() {
        let mut map = open();
        map.select("a1");
        map.replace(&from_elsewhere());
        assert_eq!((&map.selected[..], map.edits), ("a1", 0));
        let mut second = open();
        second.select("a2");
        second.replace(&from_elsewhere());
        assert_eq!(second.selected, "a");
    }

    #[test]
    fn writing_goes_on_in_a_topic_that_is_still_there() {
        let mut map = open();
        map.select("a1");
        map.edit(None);
        map.replace(&from_elsewhere());
        assert_eq!(map.draft.as_deref(), Some("Mai Trần"));
        map.select("a");
        map.edit(None);
        map.select("a");
        map.replace(&json!({ "root": { "id": "r", "text": "Novel", "children": [] } }));
        assert_eq!((map.draft.as_deref(), &map.selected[..]), (None, "r"));
    }

    #[test]
    fn content_from_another_device_can_not_be_undone() {
        let mut map = open();
        map.select("b");
        map.remove();
        map.replace(&from_elsewhere());
        assert!(!map.undo.can_undo());
    }
}
