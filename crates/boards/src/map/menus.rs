//! Menus of a relation map.

use huangnotes_base::ui::menu::{At, Entry};
use huangnotes_base::{Id, Window};
use rune::Tx;

use super::RelationMap;
use super::editing::Ends;
use super::pointer::About;
use crate::board::part::{fit, item};
use crate::board::picker::Anchor;
use crate::board::space::Point;
use crate::host::Where;

type On = Id<RelationMap>;

fn relation_menu(map: &RelationMap, id: On, about: About) -> Vec<Entry> {
    let Some(edge) = about.relation.filter(|_| !map.readonly) else { return Vec::new() };
    let turned = edge.clone();
    let words = item(id, "Change the words", move |map: &mut RelationMap, _, tx| {
        map.ask_words(Ends::of(&edge), Some(edge.clone()), tx);
    });
    let turn = item(id, "Turn around", move |map: &mut RelationMap, _, _| map.turn(turned.clone()));
    let remove = item(id, "Remove the relation", |map: &mut RelationMap, w, tx| map.remove(w, tx));
    vec![
        words.icon("pencil-simple").shortcut(Some("Enter")).into(),
        turn.icon("arrows-clockwise").into(),
        Entry::Line,
        remove.icon("trash").shortcut(Some("Delete")).danger().into(),
    ]
}

fn card_menu(map: &RelationMap, id: On, card: String, at: Point) -> Vec<Entry> {
    let there = map.there(&card);
    let open = |label: &str, place: Where| {
        let card = card.clone();
        item(id, label, move |map: &mut RelationMap, _, _| map.open(&card, place)).off(!there)
    };
    let mut out: Vec<Entry> = vec![
        open("Open beside", Where::Beside).icon("square-split-horizontal").shortcut(Some("Enter")).into(),
        open("Open", Where::Here).icon("arrow-right").into(),
    ];
    if map.readonly {
        return out;
    }
    let relate = item(id, "Relate to", move |map: &mut RelationMap, _, tx| map.ask_card(card.clone(), at, tx));
    out.push(relate.icon("graph").off(!there || map.map.plan.places.len() < 2).into());
    out.push(Entry::Line);
    let label = match map.map.picked.len() {
        count @ 2.. => format!("Take {count} off the map"),
        _ => "Take off the map".into(),
    };
    let remove = item(id, &label, |map: &mut RelationMap, w, tx| map.remove(w, tx));
    out.push(remove.icon("x").shortcut(Some("Delete")).into());
    out
}

fn text_menu(map: &RelationMap, id: On, text: String) -> Vec<Entry> {
    if map.readonly {
        return Vec::new();
    }
    let edit = item(id, "Edit", move |map: &mut RelationMap, _, tx| map.write(|map| map.edit_text(&text), tx));
    let remove = item(id, "Remove", |map: &mut RelationMap, w, tx| map.remove(w, tx));
    vec![edit.icon("pencil-simple").shortcut(Some("Enter")).into(), remove.icon("x").shortcut(Some("Delete")).into()]
}

/// `at` is in the app's window, and `to` is the same place on the map.
fn ground_menu(map: &RelationMap, id: On, at: Point, to: Point) -> Vec<Entry> {
    let all = item(id, "Show everything", |map: &mut RelationMap, _, tx| fit(map, tx.clock()));
    let all = all.icon("frame-corners").shortcut(Some("Mod+0")).into();
    if map.readonly {
        return vec![all];
    }
    let notes = item(id, "Add notes here", move |map: &mut RelationMap, _, tx| {
        map.ask_notes(Anchor::Below(at, None), Some(to), tx);
    });
    let text = item(id, "Add a text here", move |map: &mut RelationMap, _, tx| {
        map.write(|map| map.add_text(to), tx);
    });
    vec![notes.icon("plus").into(), text.icon("text-aa").into(), Entry::Line, all]
}

pub fn open(map: &RelationMap, id: On, about: About, at: Point, to: Point, w: &mut Window, tx: &mut Tx) {
    let entries = match about.item.clone() {
        _ if about.relation.is_some() => relation_menu(map, id, about),
        Some(item) if map.map.plan.has(&item) => card_menu(map, id, item, at),
        Some(item) => text_menu(map, id, item),
        None => ground_menu(map, id, at, to),
    };
    if !entries.is_empty() {
        w.open_menu(At::Point(at.x as f32, at.y as f32), entries, tx);
    }
}
