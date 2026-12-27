//! What floats above the text: tools for selected words, for tables and for pictures.

use huangnotes_base::theme::Theme;
use huangnotes_base::ui::ask::Question;
use huangnotes_base::ui::menu::{At, Entry, Item};
use huangnotes_base::ui::{On, floating, icon_button, with_keys};
use huangnotes_base::{Id, Window, tasks, with};
use rune::text::Affinity;
use rune::{Align, El, Side, Tx, el, row};
use serde_json::{Value, json};

use super::act::on;
use super::block::Rect;
use super::flow::Flow;
use super::text::Text;
use super::{margin, paste};
use crate::clip;
use crate::commands::*;
use crate::edit::Edit;
use crate::host::host;
use crate::model::{Kind, MarkKind, Node};
use crate::select::Selection;
use crate::table::{self, Header};
use crate::typing;

/// A bar with the place on the page that it belongs to.
pub(super) struct Bar {
    pub name: &'static str,
    pub at: Rect,
    pub side: Side,
    pub align: Align,
    pub gap: f32,
    pub content: El,
}

impl Bar {
    fn above(name: &'static str, at: Rect, content: El) -> Self {
        Self { name, at, side: Side::Top, align: Align::Center, gap: 8.0, content }
    }

    fn key(&self, part: &Text) -> String {
        format!("{}-{}-place", part.key(), self.name)
    }

    /// Something on the page that nobody sees, for the bar to go with when it is scrolled.
    pub fn anchor(&self, part: &Text) -> El {
        el().absolute(self.at.x, self.at.y).size(self.at.w, self.at.h).key(self.key(part))
    }

    pub fn placed(self, part: &Text, within: &str) -> El {
        let key = self.key(part);
        let bar = self.content.key(format!("{}-{}", part.key(), self.name));
        let bar = bar.anchored(key, self.side, self.align, self.gap);
        if within.is_empty() { bar } else { bar.anchored_in(within.to_owned()) }
    }
}

/// The marker’s colours, as people call them.
const MARKERS: [&str; 4] = ["Green", "Blue", "Rose", "Sand"];

fn run(id: Id<Text>, w: &mut Window, tx: &mut Tx, command: impl FnOnce(&mut Edit) -> bool) {
    on(id, w, |text, _| {
        text.run(id, tx, |e| command(e.begin()));
        tx.focus(text.key(), false);
    });
}

/// A button that leaves the caret where it is.
fn tool(t: &Theme, key: &str, icon: &str, label: &str, shortcut: Option<&str>, pressed: bool) -> El {
    let button = with_keys(icon_button(t, On::Page, icon, label, 18.0, pressed), shortcut);
    button.key(key.to_owned()).keyboard_focus_only().preserve_focus_on_press(true)
}

fn bar(t: &Theme, label: &str, tools: Vec<El>) -> El {
    let line = row().role("toolbar").label(label).padding(3.0).gap(1.0).items_center().preserve_focus_on_press(true);
    floating(t, line.children(tools))
}

/// The figure that is selected, or in whose caption the caret is.
pub(super) fn figure_of(part: &Text) -> Option<(usize, &Node)> {
    let doc = part.state.doc();
    match part.state.selection() {
        Selection::Node(pos) => doc.node_at(*pos).filter(|node| node.kind() == Kind::Figure).map(|node| (*pos, node)),
        Selection::Text { anchor, .. } => {
            let at = doc.resolve(*anchor);
            let depth = at.depth();
            if at.parent().kind() != Kind::Figure {
                return None;
            }
            let pos = at.before(depth);
            doc.node_at(pos).map(|node| (pos, node))
        }
        _ => None,
    }
}

pub(super) fn is_in_text(part: &Text) -> bool {
    part.state.selection().is_text() && !part.state.selection().is_empty(part.state.doc())
}

/// Everything that belongs above the text now.
pub(super) fn bars(id: Id<Text>, part: &Text, flow: &Flow, t: &Theme) -> Vec<Bar> {
    if part.is_readonly() {
        return Vec::new();
    }
    let mut all = Vec::new();
    let figure = figure_of(part);
    if let Some((pos, node)) = figure
        && let Some(media) = flow.media_at(pos)
    {
        // Over the edge of a tall picture, so that the bar is always in sight.
        let top = (part.sight().y - part.place.y + 50.0).max(media.y).min(media.bottom());
        all.push(Bar::above("picture", Rect::new(media.x, top, media.w, 8.0), figure_bar(id, t, node)));
    }
    let (doc, selection) = (part.state.doc(), part.state.selection());
    if table::is_in_table(doc, selection)
        && let Some(pos) = table_around(part)
        && let Some((rect, _)) = flow.node_at(pos)
    {
        all.push(Bar::above("table", rect, table_bar(id, t)));
    }
    if is_in_text(part)
        && figure.is_none()
        && part.finding.is_none()
        && let Some(rect) = selected_rect(part, flow)
    {
        all.push(Bar::above("format", rect, format_bar(id, t, part)));
    }
    all
}

fn table_around(part: &Text) -> Option<usize> {
    let doc = part.state.doc();
    let at = doc.resolve(part.state.selection().from(doc));
    (1..=at.depth()).rev().find(|depth| at.node(*depth).kind() == Kind::Table).map(|depth| at.before(depth))
}

/// Around what is selected, or at the end that was moved last if that is larger than the window.
fn selected_rect(part: &Text, flow: &Flow) -> Option<Rect> {
    let doc = part.state.doc();
    let selection = part.state.selection();
    let start = flow.caret(selection.from(doc), Affinity::Downstream)?;
    let end = flow.caret(selection.to(doc), Affinity::Upstream)?;
    if end.bottom() - start.y > part.sight().h * 0.7 {
        return flow.caret(selection.head(doc), part.side);
    }
    let (left, right) =
        if (start.y - end.y).abs() < 4.0 { (start.x, end.x) } else { (start.x.min(end.x), start.x.max(end.x)) };
    Some(Rect::new(left, start.y, (right - left).max(0.0), end.bottom() - start.y))
}

fn has(part: &Text, kind: MarkKind) -> bool {
    is_marked(part.state.doc(), part.state.selection(), part.state.stored(), kind, &Value::Null)
}

fn is(part: &Text, kind: Option<Kind>, attrs: &Value) -> bool {
    is_in(part.state.doc(), part.state.selection(), kind, attrs)
}

fn format_bar(id: Id<Text>, t: &Theme, part: &Text) -> El {
    const TOOLS: [(&str, &str, &str, &str, MarkKind); 5] = [
        ("bold", "text-b", "Bold", "Mod+B", MarkKind::Bold),
        ("italic", "text-italic", "Italic", "Mod+I", MarkKind::Italic),
        ("underline", "text-underline", "Underline", "Mod+U", MarkKind::Underline),
        ("strike", "text-strikethrough", "Strike through", "Mod+Shift+S", MarkKind::Strike),
        ("marker", "highlighter", "Marker", "Mod+Shift+H", MarkKind::Highlight),
    ];
    let mut tools: Vec<El> = TOOLS
        .iter()
        .map(|(key, icon, label, shortcut, kind)| {
            let kind = *kind;
            tool(t, key, icon, label, Some(shortcut), has(part, kind)).on_press(move |w: &mut Window, tx: &mut Tx| {
                let attrs = if kind == MarkKind::Highlight { json!({ "color": "1" }) } else { Value::Null };
                run(id, w, tx, |e| toggle_mark(e, kind, &attrs));
            })
        })
        .collect();
    tools.push(el().px(4.0).child(el().size(1.0, 18.0).fill(t.line)));
    let link = tool(t, "link", "link-simple", "Link", None, has(part, MarkKind::Link));
    tools.push(link.on_press(move |w: &mut Window, _: &mut Tx| edit_link(id, w)));
    let comment = tool(t, "comment", "chat-teardrop-text", "Comment", Some("Mod+Alt+M"), false);
    tools.push(comment.on_press(move |w: &mut Window, tx: &mut Tx| margin::add_comment(id, w, tx)));
    let more = tool(t, "more-formatting", "dots-three", "More formatting", None, false);
    tools.push(more.on_press(move |w: &mut Window, tx: &mut Tx| {
        let Some(entries) = w.get(id).map(|part| formats(id, part)) else { return };
        w.open_menu(At::Below("more-formatting".into()), entries, tx);
    }));
    bar(t, "Formatting", tools)
}

fn does(id: Id<Text>, command: impl Fn(&mut Edit) -> bool + 'static) -> impl Fn(&mut Window, &mut Tx) + 'static {
    move |w, tx| run(id, w, tx, &command)
}

fn formats(id: Id<Text>, part: &Text) -> Vec<Entry> {
    let mut all: Vec<Entry> = Vec::new();
    for (i, label) in ["Large heading", "Medium heading", "Small heading"].into_iter().enumerate() {
        let attrs = json!({ "level": i + 1 });
        let icon = ["text-h-one", "text-h-two", "text-h-three"][i];
        let on = is(part, Some(Kind::Heading), &attrs);
        all.push(
            Item::new(label)
                .icon(icon)
                .checked(on)
                .run(does(id, move |e| toggle_kind(e, Kind::Heading, &attrs)))
                .into(),
        );
    }
    let quote = Item::new("Quotation").icon("quotes").checked(is(part, Some(Kind::Blockquote), &Value::Null));
    all.push(quote.run(does(id, |e| toggle_wrap(e, Kind::Blockquote))).into());
    all.push(Entry::Line);
    let align = |value: &'static str, label: &str| -> Entry {
        let on = is(part, None, &json!({ "textAlign": value }));
        let item = Item::new(label).icon(&format!("text-align-{value}")).checked(on);
        item.run(does(id, move |e| if on { unset_align(e) } else { set_align(e, value) })).into()
    };
    let aligned =
        vec![align("left", "Left"), align("center", "Centre"), align("right", "Right"), align("justify", "Justified")];
    all.push(Item::new("Alignment").icon("text-align-left").items(aligned).into());
    let colours = MARKERS.iter().enumerate().map(|(i, label)| -> Entry {
        let attrs = json!({ "color": (i + 1).to_string() });
        let on = is_marked(part.state.doc(), part.state.selection(), part.state.stored(), MarkKind::Highlight, &attrs);
        Item::new(*label).checked(on).run(does(id, move |e| set_mark(e, MarkKind::Highlight, &attrs))).into()
    });
    all.push(Item::new("Marker colour").icon("highlighter").items(colours.collect()).into());
    all.push(Entry::Line);
    for (label, icon, kind) in [
        ("Superscript", "text-superscript", MarkKind::Superscript),
        ("Subscript", "text-subscript", MarkKind::Subscript),
        ("Code", "code", MarkKind::Code),
    ] {
        let item = Item::new(label).icon(icon).checked(has(part, kind));
        all.push(item.run(does(id, move |e| toggle_mark(e, kind, &Value::Null))).into());
    }
    let reading = Item::new("Reading above the text").icon("translate").checked(has(part, MarkKind::Ruby));
    all.push(reading.run(move |w, _| edit_reading(id, w)).into());
    all.push(Entry::Line);
    let clear = |e: &mut Edit| {
        let marks = unset_all_marks(e);
        clear_nodes(e) || marks
    };
    all.push(Item::new("Clear formatting").icon("x").run(does(id, clear)).into());
    all
}

fn value_of(part: &Text, kind: MarkKind, name: &str) -> Option<String> {
    let mark = mark_at(part.state.doc(), part.state.selection(), part.state.stored(), kind)?;
    Some(mark.attrs.text(name).to_owned())
}

pub(super) fn edit_link(id: Id<Text>, w: &mut Window) {
    let now = w.get(id).and_then(|part| value_of(part, MarkKind::Link, "href"));
    tasks::spawn(async move {
        let title = if now.is_some() { "Change the link" } else { "Add a link" };
        let question = Question::new(title, "Set link").label("Address. To link a note, type @ in the text instead.");
        let address = question.line(now.as_deref().unwrap_or("https://")).await;
        with(move |w, tx| {
            let Some(address) = address else { return back(id, w, tx) };
            let mut address = address.trim().to_owned();
            // Written as people say it: a.example/page
            if !typing::is_link(&address) && address.contains('.') && !address.contains([':', '@', ' ']) {
                address.insert_str(0, "https://");
            }
            let command: Box<dyn FnOnce(&mut Edit) -> bool> = if address.is_empty() || address == "https://" {
                Box::new(|e| {
                    extend_mark(e, MarkKind::Link);
                    unset_link(e)
                })
            } else {
                Box::new(move |e| {
                    extend_mark(e, MarkKind::Link);
                    set_link(e, &address)
                })
            };
            run(id, w, tx, command);
        })
        .await;
    });
}

/// Gives the text the keyboard back.
pub(super) fn back(id: Id<Text>, w: &mut Window, tx: &mut Tx) {
    if let Some(part) = w.get(id) {
        tx.focus(part.key(), false);
    }
}

fn edit_reading(id: Id<Text>, w: &mut Window) {
    let now = w.get(id).and_then(|part| value_of(part, MarkKind::Ruby, "rt")).unwrap_or_default();
    tasks::spawn(async move {
        let question = Question::new("Reading above the text", "Set reading")
            .label("Furigana or pinyin. Leave it empty to remove it.");
        let reading = question.line(&now).await;
        with(move |w, tx| {
            let Some(reading) = reading else { return back(id, w, tx) };
            let reading = reading.trim().to_owned();
            run(id, w, tx, move |e| {
                if reading.is_empty() {
                    unset_mark(e, MarkKind::Ruby, true)
                } else {
                    set_mark(e, MarkKind::Ruby, &json!({ "rt": reading }))
                }
            });
        })
        .await;
    });
}

fn table_bar(id: Id<Text>, t: &Theme) -> El {
    let rows = tool(t, "add-row", "rows", "Add a row below", None, false);
    let columns = tool(t, "add-column", "columns", "Add a column after", None, false);
    let more = tool(t, "more-table", "dots-three", "More for this table", None, false);
    let tools = vec![
        rows.on_press(move |w: &mut Window, tx: &mut Tx| run(id, w, tx, |e| table::add_row(e, true))),
        columns.on_press(move |w: &mut Window, tx: &mut Tx| run(id, w, tx, |e| table::add_column(e, true))),
        more.on_press(move |w: &mut Window, tx: &mut Tx| {
            let Some(part) = w.get(id) else { return };
            let heading = is(part, Some(Kind::TableHeader), &Value::Null);
            let entries = vec![
                Item::new("Heading row")
                    .checked(heading)
                    .run(does(id, |e| table::toggle_header(e, Header::Row)))
                    .into(),
                Item::new("Merge or split cells")
                    .run(does(id, |e| table::merge_cells(e) || table::split_cell(e)))
                    .into(),
                Entry::Line,
                Item::new("Delete row").run(does(id, table::delete_row)).into(),
                Item::new("Delete column").run(does(id, table::delete_column)).into(),
                Item::new("Delete table").icon("trash").danger().run(does(id, table::delete_table)).into(),
            ];
            w.open_menu(At::Below("more-table".into()), entries, tx);
        }),
    ];
    bar(t, "Table", tools)
}

fn figure_bar(id: Id<Text>, t: &Theme, node: &Node) -> El {
    let attrs = node.attrs();
    let mut tools = vec![
        tool(t, "picture-size", "frame-corners", "Size and position", None, false)
            .on_press(move |w: &mut Window, tx: &mut Tx| sizes(id, w, tx)),
        tool(t, "picture-words", "article", "Describe the picture", None, !attrs.text("alt").is_empty())
            .on_press(move |w: &mut Window, _: &mut Tx| describe(id, w)),
    ];
    if attrs.text("media") == "video" {
        for (key, icon, label, name) in [
            ("picture-loop", "repeat", "Play in a loop", "loop"),
            ("picture-start", "play", "Start by itself, without sound", "autoplay"),
        ] {
            let on = attrs.flag(name);
            let button = tool(t, key, icon, label, None, on);
            tools
                .push(button.on_press(move |w: &mut Window, tx: &mut Tx| {
                    set(id, w, tx, move |attrs| attrs[name] = json!(!on))
                }));
        }
    }
    let other = tool(t, "picture-other", "arrows-clockwise", "Use another file", None, false);
    tools.push(other.on_press(move |w: &mut Window, _: &mut Tx| exchange(id, w)));
    let out = tool(t, "picture-out", "trash", "Take it out", None, false);
    tools.push(out.on_press(move |w: &mut Window, tx: &mut Tx| {
        let Some((pos, size)) = w.get(id).and_then(figure_of).map(|(pos, node)| (pos, node.size())) else { return };
        run(id, w, tx, move |e| {
            e.delete(pos, pos + size);
            true
        });
    }));
    bar(t, "Picture", tools)
}

/// Changes properties of the figure.
fn set(id: Id<Text>, w: &mut Window, tx: &mut Tx, change: impl FnOnce(&mut Value)) {
    let Some((pos, mut attrs)) = w.get(id).and_then(figure_of).map(|(pos, node)| (pos, node.attrs().value())) else {
        return;
    };
    change(&mut attrs);
    run(id, w, tx, move |e| {
        let chosen = e.selection();
        e.set_attrs(pos, &attrs);
        if matches!(chosen, Selection::Node(_)) {
            e.select(chosen);
        }
        true
    });
}

fn sizes(id: Id<Text>, w: &mut Window, tx: &mut Tx) {
    let Some(attrs) = w.get(id).and_then(figure_of).map(|(_, node)| node.attrs().clone()) else { return };
    let place = move |label: &str, size: &'static str, float: &'static str, on: bool| -> Entry {
        let change = move |attrs: &mut Value| (attrs["size"], attrs["float"]) = (json!(size), json!(float));
        Item::new(label).checked(on).run(move |w, tx| set(id, w, tx, change)).into()
    };
    let (size, float) = (attrs.text("size"), attrs.text("float"));
    let sized = |name: &str| size == name && float == "none";
    let entries = vec![
        place("Small", "small", "none", sized("small")),
        place("As wide as the text", "column", "none", sized("column")),
        place("Wider than the text", "wide", "none", sized("wide")),
        place("Across the page", "full", "none", sized("full")),
        Entry::Line,
        place("Left, text beside it", "column", "left", float == "left"),
        place("Right, text beside it", "column", "right", float == "right"),
    ];
    w.open_menu(At::Below("picture-size".into()), entries, tx);
}

fn describe(id: Id<Text>, w: &mut Window) {
    let Some(now) = w.get(id).and_then(figure_of).map(|(_, node)| node.attrs().text("alt").to_owned()) else { return };
    tasks::spawn(async move {
        let question = Question::new("Describe the picture", "Save description");
        let question = question.text("Read aloud to readers who can’t see it, and kept in the e-book.");
        let words = question.line(&now).await;
        with(move |w, tx| match words {
            Some(words) => set(id, w, tx, move |attrs| attrs["alt"] = json!(words.trim())),
            None => back(id, w, tx),
        })
        .await;
    });
}

fn exchange(id: Id<Text>, w: &mut Window) {
    let choose = host(w).choose;
    tasks::spawn(async move {
        let files = choose(false).await;
        let Some(figure) = files.first().and_then(clip::figure) else {
            if !files.is_empty() {
                paste::put(id, files, None).await;
            }
            return;
        };
        with(move |w, tx| {
            set(id, w, tx, move |attrs| {
                let new = figure.attrs();
                if new.text("media") != attrs["media"].as_str().unwrap_or_default() {
                    attrs["alt"] = json!("");
                }
                for name in ["file", "media", "width", "height"] {
                    attrs[name] = new.get(name).clone();
                }
            });
        })
        .await;
    });
}
