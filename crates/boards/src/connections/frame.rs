//! What stands around a graph: what is shown, what its lines mean, and the selected note.

use huangnotes_base::fonts::{NORMAL, T2, T3, T4, heading, numeral, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::theme::Theme;
use huangnotes_base::types::EdgeKind;
use huangnotes_base::ui::bars::fitted;
use huangnotes_base::ui::{On, Plain, R2, R3, button, icon_button, line, quiet};
use huangnotes_base::words::plural;
use huangnotes_base::{Id, Window};
use rune::{Align, El, Path, Shape, Tx, canvas, col, el, row, text};

use super::paint::{line_ink, stroke};
use super::{Choice, Connections, LIMIT, choose, load};
use crate::board::bars::{aside, bar, divider};
use crate::board::links::Connection;
use crate::board::names::{kind_name, list_icon, name};
use crate::board::part::act;
use crate::host::{Host, Where};

/// Something in the bar that is chosen or not.
fn option(t: &Theme, key: String, role: &'static str, label: &str, on: bool) -> El {
    let base = row().key(key).role(role).label(label.to_owned()).checked(on).focusable(true).press_on_return();
    let base = aside(base).h(30.0).min_w(28.0).gap(7.0).center().radius(R2).hover_group();
    let base = base.focus_ring(2.0, -1.0, t.accent);
    if role == "radio" && on { base.fill(t.tint) } else { base.hover_fill(t.well) }
}

/// How many steps away, and whether the tree counts.
pub fn what_is_shown(t: &Theme, choice: &Choice) -> El {
    let number = |steps: u32| {
        let on = choice.steps == steps;
        let style = numeral(T2, if on { 600.0 } else { NORMAL });
        let words = text(steps.to_string()).font(style).color(if on { t.accent } else { t.ink_2 });
        let words = if on { words } else { words.group_color(t.ink) };
        let base = option(t, format!("steps-{steps}"), "radio", &steps.to_string(), on);
        base.child(words.a11y_hidden()).on_press(move |w: &mut Window| {
            if !on {
                choose(w, |choice| choice.steps = steps);
            }
        })
    };
    let words = text("Steps").font(ui(T2, NORMAL)).color(t.ink_3).pl(9.0).pr(6.0).a11y_hidden();
    let steps = row().role("radiogroup").label("Steps away from the note").items_center();
    let steps = steps.focus_group().focus_follows().focus_group_active(format!("steps-{}", choice.steps));
    let steps = steps.child(words).children((1..=4).map(number));

    let on = choice.tree;
    let mark = el().size(14.0, 14.0).center().radius(3.0);
    let mark = match on {
        true => mark.fill(t.accent).child(glyph("check", 11.0, t.page)),
        false => mark.border(1.0, t.ink_3),
    };
    let words = text("Tree").font(ui(T2, NORMAL)).color(t.ink_2).group_color(t.ink).a11y_hidden();
    let tree = option(t, "tree".into(), "checkbox", "Tree", on).pl(8.0).pr(10.0).child(mark).child(words);
    let tree = tree.help("Also shows which notes hold which");
    let tree = tree.on_press(|w: &mut Window| choose(w, |choice| choice.tree = !choice.tree));
    bar(t, "What is shown", [steps, divider(t), tree])
}

/// What the kinds of lines mean, drawn the way the graph draws them.
pub fn legend(t: &Theme, tree: bool, more: bool, narrow: bool) -> El {
    let kind = |kind: EdgeKind, words: &str| {
        let (sample, line) = (stroke(kind), Path::new().move_to([1.0, 4.0]).line_to([25.0, 4.0]));
        let ink = line_ink(t, kind).alpha(sample.opacity);
        let sample = canvas(sample.draw(Shape::new(), &line, ink)).size(26.0, 8.0).a11y_hidden();
        row().role("listitem").items_center().gap(7.0).child(sample).child(quiet(t, words))
    };
    let mut kinds = vec![kind(EdgeKind::Relation, "Relation"), kind(EdgeKind::Link, "Link in a text")];
    if tree {
        kinds.push(kind(EdgeKind::Inside, "Place in the tree"));
    }
    if more {
        kinds.push(quiet(t, &format!("Not all notes are shown, only the nearest {LIMIT}.")).role("listitem"));
    }
    let base = if narrow { col().gap(2.0) } else { row().flex_wrap().items_center().gaps(2.0, 16.0) };
    base.role("list").shrink().inert().children(kinds)
}

fn connection(t: &Theme, id: Id<Connections>, one: &Connection) -> El {
    let icon = match one.kind {
        EdgeKind::Relation => "graph",
        EdgeKind::Link => "link-simple",
        EdgeKind::Inside => "tree-structure",
    };
    let (before, after) = one.wording();
    let words = |words: &str| text(words.to_owned()).font(ui(T3, NORMAL)).color(t.ink_2).truncate().max_w_frac(0.6);
    let name = text(name(&one.other).to_owned()).font(ui(T3, 540.0)).color(t.ink).truncate();
    let base = row().key(format!("connection-{}-{}", one.key, one.outgoing)).role("button").label(one.sentence());
    let base = base.focusable(true).press_on_return().w_full().min_h(28.0).px(9.0).py(2.0).gap(6.0);
    let base = base.items_center().radius(R2).hover_fill(t.well).child(glyph(icon, 14.0, t.ink_3));
    let base = base.children(before.map(words).map(El::a11y_hidden)).child(name.a11y_hidden().shrink());
    let other = one.other.id.clone();
    base.children(after.map(words).map(El::a11y_hidden)).on_press(move |w: &mut Window, tx: &mut Tx| {
        act(id, w, tx, |part, _, _| part.select(Some(other.clone())));
    })
}

/// The selected note with all it is connected to.
pub fn panel(t: &Theme, part: &Connections, id: Id<Connections>, steps: u32) -> Option<El> {
    let note = part.picked()?;
    let connections = part.known.as_ref()?.of(&note.id);
    let icon = if note.locked { "lock-simple" } else { list_icon(note.kind, note.icon.as_deref(), false) };
    let title = text(name(note).to_owned()).font(heading(T4)).color(t.ink).wrap_anywhere().grow(1.0).shrink();
    let close = icon_button(t, On::Page, "x", "Close", 18.0, false).key("panel-close");
    let close = close.on_press(move |w: &mut Window, tx: &mut Tx| act(id, w, tx, |part, _, _| part.select(None)));
    let head = row().w_full().items_center().gap(8.0).pl(14.0).pr(6.0).pt(7.0);
    let head = head.child(glyph(icon, 18.0, t.ink_2)).child(title.role("heading").level(2)).child(close);

    let words = if note.words > 0 { plural(note.words, "word") } else { String::new() };
    let about = [kind_name(note.kind).to_owned(), words].into_iter().filter(|part| !part.is_empty());
    let about = about.collect::<Vec<_>>().join(", ");
    let small = |words: String| text(words).font(numeral(T2, NORMAL)).color(t.ink_3).wrap();
    let mut base = col().key("panel").role("region").label(name(note).to_owned()).w_full();
    base = base.radius(R3).border(1.0, t.line).fill(t.page).clip_soft(0.0);
    base = base.child(head).child(small(about).px(14.0).pb(10.0));
    if !connections.is_empty() {
        let list = col().role("list").w_full().padding(5.0);
        let list = list.children(connections.iter().map(|one| connection(t, id, one)));
        base = base.child(line(t));
        base = base.child(fitted(t, "panel-list", list));
    }
    if note.depth > 0 && note.depth == steps {
        let top = if connections.is_empty() { 0.0 } else { 6.0 };
        let words = "Centre here to see what else it is connected to.".to_owned();
        base = base.child(small(words).px(14.0).pt(top).pb(10.0));
    }
    let act_on = |key: &str, label: &str, run: fn(&mut Window, &str, &mut Tx)| {
        let note = note.id.clone();
        let one = button(t, Plain, label).key(key.to_owned()).px(10.0).grow(1.0);
        one.on_press(move |w: &mut Window, tx: &mut Tx| run(w, &note, tx))
    };
    let mut foot = row().w_full().flex_wrap().gap(6.0).px(10.0).pt(9.0).pb(10.0);
    foot = foot.child(act_on("panel-open", "Open", |w, note, tx| Host::open(w, note, Where::Here, tx)));
    foot = foot.child(act_on("panel-beside", "Open beside", |w, note, tx| Host::open(w, note, Where::Beside, tx)));
    if note.depth > 0 {
        foot = foot.child(act_on("panel-centre", "Centre here", Host::centre));
    }
    Some(base.child(line(t)).child(foot))
}

/// What there is to say when there is no graph. It is below the note itself, which is in
/// the middle.
pub fn message(t: &Theme, part: &Connections, id: Id<Connections>, tree: bool) -> Option<El> {
    let alone = part.known.as_ref().is_some_and(|known| known.graph.nodes.len() < 2);
    let words = |words: &str| text(words.to_owned()).font(ui(T3, NORMAL)).color(t.ink_2).wrap().align(Align::Center);
    let lines = col().items_center().gap(10.0).w_full().max_w(380.0);
    let lines = if !part.failure.is_empty() {
        let again = button(t, Plain, "Try again").key("again").on_press(move |w: &mut Window| load(id, w, true));
        lines.role("alert").child(words(&part.failure)).child(again)
    } else if alone {
        let title = text("Nothing is connected to this note yet").font(heading(T4));
        let title = title.color(t.ink).wrap().align(Align::Center).role("heading").level(2);
        let help = "Type @ in a text to link a note, or drag from one note to another on a map to relate them.";
        let show = button(t, Plain, "Show its place in the tree").key("show-tree");
        let show = show.on_press(|w: &mut Window| choose(w, |choice| choice.tree = true));
        lines.child(title).child(words(help)).children((!tree).then_some(show))
    } else {
        return None;
    };
    let top = part.base.port.size().height as f32 / 2.0 + 56.0;
    Some(row().key("message").pin(Some(24.0), Some(top), Some(24.0), None).justify_center().child(lines))
}
