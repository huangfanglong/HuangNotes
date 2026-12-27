//! A mind map as a picture of its own, in one colour.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
use std::rc::Rc;

use huangnotes_base::fonts::{NORMAL, T1, ui};
use huangnotes_base::icons::{self, glyph};
use huangnotes_base::theme::Theme;
use rune::{Align, El, Shape, canvas, col, el, text};
use serde_json::Value;

use super::layout::{Branch, Layout, Placed, arrange, branch, inner, outer};
use super::looks::{SIGN, Setting, Text, Typesetter, look};
use super::model::{Side, Topic, read};
use crate::board::part::lies;
use crate::board::ruler::{PLAIN, Type};
use crate::board::space::{Point, Rect};

const MARGIN: f64 = 6.0;

fn escaped(text: &str) -> String {
    let allowed =
        |c: &char| matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..);
    let mut out = String::with_capacity(text.len());
    for c in text.chars().filter(allowed) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

fn tenths(n: f64) -> f64 {
    (n * 10.0).round() / 10.0
}

/// A map laid out with nothing around it.
pub struct Picture {
    pub layout: Layout,
    pub set: Typesetter,
}

impl Picture {
    pub fn new(content: &Value, kind: Type) -> Self {
        let set = Typesetter::new(kind);
        let measure = |topic: &Topic, depth: usize| {
            set.set(Text { text: &topic.text, linked: topic.note.is_some(), open: false }, depth).size
        };
        Self { layout: arrange(&read(content), &measure), set }
    }

    pub fn setting(&self, one: &Placed) -> Rc<Setting> {
        self.set.set(Text { text: &one.topic.text, linked: one.topic.note.is_some(), open: false }, one.depth)
    }

    /// The lines from topic to topic.
    pub fn branches(&self) -> impl Iterator<Item = Branch> {
        self.layout.topics.iter().filter_map(|one| {
            let (parent, side) = (self.layout.get(one.parent.as_ref()?)?, one.side?);
            Some(branch(outer(parent.rect, side), inner(one.rect, side), parent.depth))
        })
    }

    /// All of it, with room for the counts of folded topics, which stand outside of them.
    fn frame(&self) -> Rect {
        let beside = if self.layout.topics.iter().any(|one| one.hidden > 0) { 34.0 } else { 0.0 };
        let Rect { x, y, width, height } = self.layout.bounds.grown(MARGIN);
        Rect::new(x - beside, y, width + 2.0 * beside, height)
    }

    fn title(&self) -> &str {
        let text = &self.layout.root().topic.text;
        if text.is_empty() { "Mind map" } else { text }
    }
}

/// How dark the ground of a topic is.
fn shade(one: &Placed) -> Option<f64> {
    match (one.topic.color, one.depth) {
        (Some(_), _) => Some(0.13),
        (None, 0) => Some(0.0),
        (None, 1) => Some(0.06),
        _ => None,
    }
}

/// The map as an SVG that brings no styles along and names only fonts that are on the
/// device, because other programs can't use those of the app.
pub fn to_svg(content: &Value) -> String {
    let picture = Picture::new(content, Type::Plain);
    let topic = |one: &Placed| {
        let (rect, topic, look, set) = (one.rect, &one.topic, look(one.depth), picture.setting(one));
        let mut out = String::new();
        if let Some(fill) = shade(one) {
            let edge = if one.depth == 0 { r#" stroke="currentColor" stroke-width="1.5""# } else { "" };
            out += &format!(
                r#"<rect x="{}" y="{}" width="{}" height="{}" rx="4" fill="currentColor" fill-opacity="{fill}"{edge}/>"#,
                rect.x, rect.y, rect.width, rect.height
            );
        }
        // Letters stand about a third of their size below the middle of a line.
        let size = f64::from(look.size);
        let baseline = rect.y + look.y + set.line / 2.0 + size * 0.35;
        let line = |(at, text): (usize, &String)| {
            let y = tenths(baseline + at as f64 * set.line);
            format!(r#"<tspan x="{}" y="{y}">{}</tspan>"#, rect.x + look.x, escaped(text))
        };
        let quiet = if topic.text.is_empty() { r#" opacity="0.5""# } else { "" };
        let lines: String = set.lines.iter().enumerate().map(line).collect();
        out += &format!(r#"<text font-size="{size}" font-weight="{}"{quiet}>{lines}</text>"#, look.weight);
        if topic.note.is_some() {
            let (x, y) = (rect.right() - look.x - SIGN + 7.0, rect.middle().y - 7.0);
            let sign = icons::shape("link-simple").body;
            out += &format!(r#"<g transform="translate({x} {y}) scale(0.055)" opacity="0.7">{sign}</g>"#);
        }
        if one.hidden > 0 {
            let left = one.side == Some(Side::Left);
            let at = outer(rect, one.side.unwrap_or(Side::Right));
            let (x, end) = if left { (at.x - 6.0, r#" text-anchor="end""#) } else { (at.x + 6.0, "") };
            out += &format!(
                r#"<text x="{x}" y="{}" font-size="12" opacity="0.65"{end}>+{}</text>"#,
                at.y + 4.0,
                one.hidden
            );
        }
        out
    };
    let branches: String = picture.branches().map(|branch| format!(r#"<path d="{}"/>"#, branch.svg())).collect();
    let topics: String = picture.layout.topics.iter().map(topic).collect();
    let (Rect { x, y, width, height }, title) = (picture.frame(), escaped(picture.title()));
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{x} {y} {width} {height}" width="{width}" height="{height}""#
    ) + &format!(
        r#" role="img" fill="currentColor" font-family="{PLAIN}"><title>{title}</title><g opacity="0.45">{branches}</g>"#
    ) + &topics
        + "</svg>"
}

/// The highest that a picture gets in a note, and what stays free around it.
const HIGHEST: f64 = 420.0;
const AROUND: f64 = 12.0;

/// Pictures that were laid out before, by the hash of their contents. Notes are drawn
/// with every letter that is typed into them.
fn known(hash: u64, content: &Value) -> Rc<Picture> {
    thread_local! {
        static KNOWN: RefCell<HashMap<u64, Rc<Picture>>> = RefCell::default();
    }
    KNOWN.with_borrow_mut(|known| {
        if known.len() > 40 && !known.contains_key(&hash) {
            known.clear();
        }
        known.entry(hash).or_insert_with(|| Rc::new(Picture::new(content, Type::App))).clone()
    })
}

/// The map as other notes show it: as wide as there is room, but no larger than it is.
pub fn preview(content: &Value, t: &Theme) -> El {
    let hash = BuildHasherDefault::<DefaultHasher>::default().hash_one(content);
    let (picture, key) = (known(hash, content), format!("mindmap-picture-{hash:x}"));
    let frame = picture.frame();
    let room = rune::memo::layout_size(&key).map_or(frame.width, |[width, _]| f64::from(width) - 2.0 * AROUND);
    let k = (room / frame.width).min((HIGHEST - 2.0 * AROUND) / frame.height).clamp(0.01, 1.0);
    let version = (hash, k.to_bits(), t.dark, t.accent_name);
    let drawn = rune::memo(format!("{key}-map"), version, || drawing(&picture, t, k));
    let base = col().key(key).role("img").label(picture.title().to_owned()).w_full().items_center();
    base.padding(AROUND as f32).child(el().size((frame.width * k) as f32, (frame.height * k) as f32).child(drawn))
}

fn drawing(picture: &Picture, t: &Theme, k: f64) -> El {
    let frame = picture.frame();
    let from = Point::new(-frame.x, -frame.y);
    let lines = picture.branches().fold(Shape::new(), |shape, one| one.shifted(from).fill(shape, t.ink));
    let lines = canvas(lines).size(frame.width as f32, frame.height as f32).absolute(0.0, 0.0).opacity(0.45);
    let topic = |one: &Placed| {
        let (look, set, rect) = (look(one.depth), picture.setting(one), one.rect.shifted(from));
        let words = text(set.lines.join("\n")).font(picture.set.style(one.depth)).color(t.ink).nowrap();
        let words = words.opacity(if one.topic.text.is_empty() { 0.5 } else { 1.0 });
        let mut base = lies(el().radius(4.0), rect).child(words.absolute(look.x as f32, look.y as f32));
        base = base.children(one.topic.note.is_some().then(|| {
            let at = Point::new(rect.width - look.x - SIGN + 7.0, rect.height / 2.0 - 7.0);
            glyph("link-simple", 14.0, t.ink).opacity(0.7).absolute(at.x as f32, at.y as f32)
        }));
        if let Some(shade) = shade(one) {
            base = base.fill(t.ink.alpha(shade as f32));
        }
        if one.depth == 0 {
            base = base.border(1.5, t.ink);
        }
        if one.hidden > 0 {
            let count = text(format!("+{}", one.hidden)).font(ui(T1, NORMAL)).color(t.ink).opacity(0.65).w(30.0);
            let (width, top) = (rect.width as f32, Some(rect.height as f32 / 2.0 - 9.0));
            base = base.child(match one.side {
                Some(Side::Left) => count.align(Align::End).pin(None, top, Some(width + 6.0), None),
                _ => count.pin(Some(width + 6.0), top, None, None),
            });
        }
        base
    };
    let base = el().size(frame.width as f32, frame.height as f32).absolute(0.0, 0.0).origin(0.0, 0.0).scale(k as f32);
    base.instant_changes().a11y_hidden().inert().child(lines).children(picture.layout.topics.iter().map(topic))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn svg(root: Value) -> String {
        to_svg(&json!({ "type": "mindmap", "root": root }))
    }

    /// Whether every tag is closed in the right order and nothing else looks like one.
    fn well_formed(svg: &str) -> bool {
        let mut open = Vec::new();
        for part in svg.split('<').skip(1) {
            let Some((tag, text)) = part.split_once('>') else { return false };
            if text.contains('>') || tag.matches('"').count() % 2 == 1 {
                return false;
            }
            let name = |tag: &str| tag.split([' ', '/']).next().unwrap_or_default().to_owned();
            if let Some(end) = tag.strip_prefix('/') {
                if open.pop() != Some(end.to_owned()) {
                    return false;
                }
            } else if !tag.ends_with('/') {
                open.push(name(tag));
            }
        }
        open.is_empty()
    }

    #[test]
    fn an_empty_map_is_drawn() {
        let svg = to_svg(&json!({}));
        assert!(svg.starts_with(r#"<svg xmlns="http://www.w3.org/2000/svg""#));
        assert!(well_formed(&svg), "{svg}");
    }

    #[test]
    fn every_topic_shows_with_a_branch_to_each() {
        let inside = json!({ "id": "b", "text": "船长", "children": [] });
        let mai =
            json!({ "id": "a", "text": "Mai Trần", "side": "left", "color": 2, "note": "n", "children": [inside] });
        let svg = svg(json!({ "id": "r", "text": "Novel", "children": [mai] }));
        assert!(["Novel", "Mai Trần", "船长"].iter().all(|text| svg.contains(&format!(">{text}<"))));
        assert_eq!(svg.matches(r#"<path d="M-"#).count(), 2);
        assert!(well_formed(&svg), "{svg}");
    }

    #[test]
    fn nothing_is_needed_from_the_app() {
        let svg = svg(
            json!({ "id": "r", "text": "Novel", "children": [{ "id": "a", "text": "a", "color": 1, "children": [] }] }),
        );
        assert!(!["var(", "class=", "style=", "#"].iter().any(|sign| svg.contains(sign)));
    }

    #[test]
    fn long_topics_break_into_lines() {
        let text = "She had promised herself never to go back to the harbour after dark";
        assert!(svg(json!({ "id": "r", "text": text, "children": [] })).matches("<tspan ").count() > 1);
    }

    #[test]
    fn it_says_how_many_topics_are_folded_away() {
        let hidden = json!({ "id": "b", "text": "hidden", "children": [] });
        let folded = json!({ "id": "a", "text": "A", "folded": true, "children": [hidden] });
        let svg = svg(json!({ "id": "r", "text": "R", "children": [folded] }));
        assert!(svg.contains(">+1<") && !svg.contains("hidden"));
    }

    #[test]
    fn what_a_topic_says_is_escaped() {
        let svg =
            svg(json!({ "id": "r", "text": "</text><script>alert(\"1\")</script>&\u{0}\u{FFFF}", "children": [] }));
        assert!(!svg.contains("<script") && svg.contains("&amp;"));
        assert!(!svg.contains(['\u{0}', '\u{FFFF}']));
        assert!(well_formed(&svg), "{svg}");
    }
}
