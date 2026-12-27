//! What a note is connected with: links both ways, relations, and where it is mentioned.

use huangnotes_base::fonts::{NORMAL, T2, T3, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::types::{Connections, Found, Relation};
use huangnotes_base::ui::ask::Question;
use huangnotes_base::ui::menu::{At, Item};
use huangnotes_base::ui::{On, Plain, R2, icon_button, icon_text_button, quiet};
use huangnotes_base::{Id, Window, api, attempt};
use rune::tok::TextStyle;
use rune::{El, Span, Tx, col, row, text};
use serde_json::json;

use crate::icons::found_icon;
use crate::rowmenu;
use crate::state::library::library;
use crate::state::read::{Fault, Reading, read};
use crate::state::session::Session;
use crate::state::workspace::{Open, View, Where, open, workspace_mut};
use crate::views::dialogs;
use crate::views::parts::{group_heading, pieces, pressable};

pub struct Links {
    session: Id<Session>,
    found: Reading<Connections>,
}

impl Links {
    pub fn new(session: Id<Session>) -> Self {
        Self { session, found: Reading::default() }
    }
}

/// A chapter's title is an ordinary word too often to look for in the text.
fn mentions(session: &Session) -> bool {
    !session.chapter() || !session.meta.list("aliases").is_empty()
}

pub fn follow(w: &mut Window, id: Id<Links>) {
    let Some(session) = w.get(id).and_then(|links| w.get(links.session)) else { return };
    let (note, mentions, revision) = (session.id.clone(), mentions(session), library(w).revision);
    let args = json!({ "id": note, "mentions": mentions });
    read(
        w,
        move |w| Some(&mut w.get_mut(id)?.found),
        (note, mentions, revision),
        Fault::Tell,
        "note.connections",
        || args,
    );
}

fn relate(w: &mut Window, from: String) {
    dialogs::pick(w, "Relate this note to", "Choose", vec![from.clone()], move |_, to, _| {
        let from = from.clone();
        attempt(async move {
            let labels: Vec<String> = api::call("relation.labels", json!({})).await.unwrap_or_default();
            let text = if labels.is_empty() {
                "For example: sister of, in love with, set in.".into()
            } else {
                format!("Used so far: {}", labels[..labels.len().min(8)].join(", "))
            };
            let question = Question::new("How are they related?", "Add relation").text(text);
            let Some(label) = question.line("").await else { return Ok(()) };
            api::tell("relation.add", json!({ "from": from, "to": to, "label": label })).await
        });
    });
}

fn menu(relation: &Relation) -> impl Fn(&mut Window, &mut Tx) + 'static {
    let (id, label) = (relation.id.clone(), relation.label.clone());
    move |w, tx| {
        let (rename, now, remove) = (id.clone(), label.clone(), id.clone());
        let rename = Item::new("Rename").icon("pencil-simple").run(move |_, _| {
            let (id, now) = (rename.clone(), now.clone());
            attempt(async move {
                let Some(label) = Question::new("How are they related?", "Save").line(&now).await else {
                    return Ok(());
                };
                api::tell("relation.rename", json!({ "id": id, "label": label })).await
            });
        });
        let remove = Item::new("Remove").icon("trash").danger().run(move |_, _| {
            let args = json!({ "id": remove });
            attempt(async move { api::tell("relation.remove", args).await });
        });
        w.open_menu(At::BelowRight(format!("relation-more-{id}")), vec![rename.into(), remove.into()], tx);
    }
}

/// Reads as a sentence from either end: travels with Tuấn; Tuấn owes money to.
fn relation(w: &Window, one: &Relation) -> El {
    let t = &w.theme;
    let title = rowmenu::name(&one.note.title, one.note.title.is_empty());
    let id = one.note.id.clone();
    let other = pressable(title)
        .key(format!("relation-{}", one.id))
        .on_press(move |w: &mut Window, tx: &mut Tx| open(w, &id, Open::at(Where::of(tx.mods()))))
        .child(text(title.to_owned()).font(ui(T3, 540.0)).color(t.ink).a11y_hidden());
    let how = |words: &str| text(words.to_owned()).font(ui(T3, NORMAL)).color(t.ink_2);
    let sentence = row().grow(1.0).shrink().flex_wrap().gap(4.0).items_center();
    let sentence = if one.outgoing {
        sentence.child(how(if one.label.is_empty() { "related to" } else { &one.label })).child(other)
    } else {
        sentence.child(other).child(how(if one.label.is_empty() { "is related to this" } else { &one.label }))
    };
    let more = icon_button(t, On::Page, "dots-three", "More", 16.0, false);
    let more = more.key(format!("relation-more-{}", one.id)).on_press(menu(one));
    row().w_full().min_h(32.0).gap(6.0).items_center().child(sentence).child(more)
}

fn note(w: &Window, group: &str, note: &Found) -> El {
    let t = &w.theme;
    let title = rowmenu::name(&note.title, note.title.is_empty());
    let word = note.excerpt.iter().find(|piece| piece.hit).map(|piece| piece.text.clone());
    let head = row().w_full().gap(6.0).items_center().child(glyph(&found_icon(note), 15.0, t.ink));
    let head = head.child(text(title.to_owned()).font(ui(T3, 540.0)).color(t.ink).truncate().a11y_hidden());
    let style = TextStyle { line_height: T2 * 1.5, ..ui(T2, NORMAL) };
    let below = if !note.excerpt.is_empty() {
        let hit = |span: Span| Span { bg: Some(t.marks[0]), ..span };
        Some(pieces(&note.excerpt, style, t.ink_2, hit).max_lines(3))
    } else if !note.path.is_empty() {
        let way = note.path.iter().map(|crumb| &crumb.title[..]).collect::<Vec<_>>().join(" / ");
        Some(text(way).font(style).color(t.ink_2).wrap().max_lines(3))
    } else {
        None
    };
    let id = note.id.clone();
    pressable(title)
        .key(format!("{group}-{}", note.id))
        .mx(-8.0)
        .px(8.0)
        .py(6.0)
        .radius(R2)
        .hover_fill(t.well)
        .child(col().w_full().gap(2.0).child(head).children(below))
        .on_press(move |w: &mut Window, tx: &mut Tx| {
            open(w, &id, Open::at(Where::of(tx.mods())).jump(word.clone()));
        })
}

pub fn view(w: &Window, id: Id<Links>) -> El {
    let t = &w.theme;
    let found = w.get(id).and_then(|links| Some((links, w.get(links.session)?)));
    let Some((links, session)) = found else { return col() };
    let (from, note_id) = (session.id.clone(), session.id.clone());
    let add = icon_text_button(t, Plain, Some("link-simple"), "Add a relation").key("relate");
    let add = add.on_press(move |w: &mut Window| relate(w, from.clone()));
    let map = icon_text_button(t, Plain, Some("graph"), "Map").key("map");
    let map = map.on_press(move |w: &mut Window| {
        workspace_mut(w).show(View::Graph(note_id.clone()), Where::Here, None);
    });
    let mut all = col().w_full().child(row().gap(8.0).child(add).child(map));
    let Some(found) = &links.found.value else { return all };
    let group = |title: &str, lines: Vec<El>| {
        (!lines.is_empty()).then(|| col().w_full().pt(18.0).gap(4.0).child(group_heading(t, title)).children(lines))
    };
    let notes =
        |title: &str, key: &str, notes: &[Found]| group(title, notes.iter().map(|one| note(w, key, one)).collect());
    let nothing = found.links_to.is_empty()
        && found.linked_from.is_empty()
        && found.relations.is_empty()
        && found.mentions.is_empty();
    if nothing {
        let end = if session.chapter() {
            "."
        } else {
            ", or give this note other names in Details to find where it is mentioned."
        };
        let words = format!("Nothing links here yet. Type @ in a text to link a note{end}");
        all = all.child(quiet(t, &words).font(ui(T3, NORMAL)).pt(14.0));
    }
    all.children(group("Relations", found.relations.iter().map(|one| relation(w, one)).collect()))
        .children(notes("Linked from", "linked-from", &found.linked_from))
        .children(notes("Mentioned in", "mentioned-in", &found.mentions))
        .children(notes("Links to", "links-to", &found.links_to))
}
