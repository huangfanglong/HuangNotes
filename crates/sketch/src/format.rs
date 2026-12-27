//! Elements as JSON, read and completed as `restoreElements` of Excalidraw 0.18 (MIT)
//! does it. The older version of this app opens what is written here, so every element
//! has all the fields that it has there, and whatever isn't understood is kept.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use serde_json::{Map, Value, json};

use crate::bind::not_middle;
use crate::element::{
    Binding, Bound, Crop, Elbow, Element, FixedSegment, Font, Freedraw, Image, ImageStatus, Kind, Linear, Name, Points,
    Roundness, Text,
};
use crate::math::{Point, pt};
use crate::{chance, fonts};

type Fields = Map<String, Value>;

/// Whole numbers without a dot, as a browser writes them.
pub fn number(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 9e15 { json!(n as i64) } else { json!(n) }
}

fn numbers(list: impl IntoIterator<Item = f64>) -> Value {
    list.into_iter().map(number).collect()
}

fn point(value: &Value) -> Option<Point> {
    let pair = value.as_array()?;
    let side = |at: usize| pair.get(at)?.as_f64().filter(|n| n.is_finite());
    Some(pt(side(0)?, side(1)?))
}

fn points(value: Option<&Value>) -> Vec<Point> {
    value.and_then(Value::as_array).into_iter().flatten().filter_map(point).collect()
}

fn write_point(p: Point) -> Value {
    numbers([p.x, p.y])
}

/// Takes the fields that are known out of an object. The rest stays in it.
struct Reader(Fields);

impl Reader {
    fn take(&mut self, name: &str) -> Option<Value> {
        self.0.remove(name).filter(|value| !value.is_null())
    }
    fn number(&mut self, name: &str) -> Option<f64> {
        self.take(name)?.as_f64().filter(|n| n.is_finite())
    }
    fn whole(&mut self, name: &str) -> Option<i64> {
        self.number(name).map(|n| n as i64)
    }
    /// As in JavaScript nothing, zero and the empty text are the same for some fields.
    fn some_number(&mut self, name: &str) -> Option<f64> {
        self.number(name).filter(|n| *n != 0.0)
    }
    fn text(&mut self, name: &str) -> Option<Name> {
        self.take(name)?.as_str().map(Into::into)
    }
    fn some_text(&mut self, name: &str) -> Option<Name> {
        self.text(name).filter(|text| !text.is_empty())
    }
    fn word<T: for<'a> From<&'a str>>(&mut self, name: &str) -> Option<T> {
        self.some_text(name).map(|word| T::from(&word))
    }
    fn flag(&mut self, name: &str) -> Option<bool> {
        self.take(name)?.as_bool()
    }
    fn list(&mut self, name: &str) -> Option<Vec<Value>> {
        if let Some(Value::Array(list)) = self.take(name) { Some(list) } else { None }
    }
    fn object(&mut self, name: &str) -> Option<Self> {
        if let Some(Value::Object(fields)) = self.take(name) { Some(Self(fields)) } else { None }
    }

    /// What an arrow holds on to. One with corners needs a place on the element.
    fn binding(&mut self, name: &str, elbow: bool) -> Option<Binding> {
        let mut binding = self.object(name)?;
        let fixed = binding.take("fixedPoint").as_ref().and_then(point).map(not_middle);
        if elbow && fixed.is_none() {
            return None;
        }
        Some(Binding {
            to: binding.some_text("elementId")?,
            focus: binding.number("focus").unwrap_or(0.0),
            gap: binding.number("gap").unwrap_or(0.0),
            fixed,
            rest: binding.0,
        })
    }

    fn bound(&mut self) -> Vec<Bound> {
        // An old way to say it.
        let old = self.list("boundElementIds");
        let now = self.list("boundElements").unwrap_or_default();
        if let Some(ids) = old {
            return ids.iter().filter_map(Value::as_str).map(|id| Bound { id: id.into(), text: false }).collect();
        }
        now.iter()
            .filter_map(|one| Some(Bound { id: one.get("id")?.as_str()?.into(), text: one.get("type")? == "text" }))
            .collect()
    }

    /// Its points, moved so that the first is at 0, 0, and by how much they were moved.
    fn line_points(&mut self, size: Point) -> (Points, Point) {
        let mut all = points(self.take("points").as_ref());
        if all.len() < 2 {
            all = vec![pt(0.0, 0.0), size];
        }
        let first = all[0];
        if first != pt(0.0, 0.0) {
            all.iter_mut().for_each(|p| *p = *p - first);
        }
        (all.into(), first)
    }

    fn linear(&mut self, arrow: bool, size: Point) -> (Linear, Point) {
        let (points, moved) = self.line_points(size);
        self.take("lastCommittedPoint");
        let elbowed = arrow && self.flag("elbowed") == Some(true);
        let (start, end) = (self.binding("startBinding", elbowed), self.binding("endBinding", elbowed));
        // Nothing means no head, but a head that isn't mentioned is the usual one.
        let unmentioned = arrow && !self.0.contains_key("endArrowhead");
        let (start_head, end_head) = (self.word("startArrowhead"), self.word("endArrowhead"));
        let elbow = elbowed.then(|| Elbow {
            fixed: self.list("fixedSegments").map(|all| all.iter().filter_map(fixed_segment).collect()),
            start_is_special: self.flag("startIsSpecial"),
            end_is_special: self.flag("endIsSpecial"),
        });
        let end_head = end_head.or(unmentioned.then(Default::default));
        (Linear { points, start, end, start_head, end_head, elbow }, moved)
    }

    fn written(&mut self, height: f64) -> Text {
        self.take("rawText");
        let old = self.text("font");
        let mut size = self.some_number("fontSize");
        let mut font = match self.take("fontFamily") {
            Some(Value::String(name)) if !name.is_empty() => Some(Font::Named(name.into())),
            Some(Value::Number(id)) => id.as_f64().map(|id| Font::Own(id as i64)),
            _ => None,
        };
        if let Some((pixels, name)) = old.as_ref().and_then(|font| font.split_once(' ')) {
            size = pixels.trim_end_matches("px").parse().ok().filter(|size: &f64| size.is_finite() && *size > 0.0);
            font = fonts::INCLUDED.iter().find(|font| font.name == name).map(|font| Font::Own(font.id));
        }
        let (size, font) = (size.unwrap_or(20.0), font.unwrap_or(Font::EXCALIFONT));
        let text = self.text("text").unwrap_or_default();
        let lines = text.split('\n').count() as f64;
        let line_height = self.some_number("lineHeight").unwrap_or_else(|| {
            if height == 0.0 { fonts::metrics_of(&font).line_height } else { height / lines / size }
        });
        Text {
            original: self.some_text("originalText").unwrap_or_else(|| text.clone()),
            text,
            size,
            font,
            align: self.word("textAlign").unwrap_or_default(),
            vertical: self.word("verticalAlign").unwrap_or_default(),
            container: self.some_text("containerId"),
            auto_resize: self.flag("autoResize").unwrap_or(true),
            line_height,
        }
    }

    fn picture(&mut self) -> Image {
        let scale = self.take("scale").as_ref().and_then(point).unwrap_or(pt(1.0, 1.0));
        Image {
            file: self.some_text("fileId"),
            status: self.word("status").unwrap_or(ImageStatus::Pending),
            scale: (scale.x, scale.y),
            crop: self.object("crop").and_then(|mut crop| {
                Some(Crop {
                    x: crop.number("x")?,
                    y: crop.number("y")?,
                    width: crop.some_number("width")?,
                    height: crop.some_number("height")?,
                    natural_width: crop.some_number("naturalWidth")?,
                    natural_height: crop.some_number("naturalHeight")?,
                })
            }),
        }
    }
}

fn fixed_segment(value: &Value) -> Option<FixedSegment> {
    Some(FixedSegment {
        index: value.get("index")?.as_u64()? as usize,
        start: point(value.get("start")?)?,
        end: point(value.get("end")?)?,
    })
}

/// A link that can be followed without harm.
pub fn safe_link(link: &str) -> Name {
    let hidden = |c: char| c.is_control() || matches!(c, '\u{2000}'..='\u{200D}' | '\u{FEFF}');
    let clean: String = link.replace('"', "&quot;").chars().filter(|c| !hidden(*c)).collect();
    let start = clean.trim_start_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    if ["javascript:", "data:", "vbscript:"].iter().any(|bad| start.starts_with(bad)) {
        return "about:blank".into();
    }
    clean.trim().into()
}

/// One element, or nothing if there is none to show and none to keep.
pub fn read(value: &Value) -> Option<Element> {
    let Value::Object(fields) = value else { return None };
    let kind = fields.get("type")?.as_str()?.to_owned();
    if kind == "selection" {
        return None;
    }
    let mut from = Reader(fields.clone());
    let new = Element::new(Kind::Rectangle, pt(0.0, 0.0));
    let (mut x, mut y) = (from.number("x").unwrap_or(0.0), from.number("y").unwrap_or(0.0));
    let (mut width, mut height) = (from.number("width").unwrap_or(0.0), from.number("height").unwrap_or(0.0));
    let kind = match &kind[..] {
        "rectangle" => Kind::Rectangle,
        "diamond" => Kind::Diamond,
        "ellipse" => Kind::Ellipse,
        "embeddable" => Kind::Embeddable,
        "iframe" => Kind::Iframe,
        "frame" => Kind::Frame(from.text("name")),
        "magicframe" => Kind::MagicFrame(from.text("name")),
        "line" | "draw" | "arrow" => {
            let arrow = kind == "arrow";
            let (linear, moved) = from.linear(arrow, pt(width, height));
            (x, y) = (x + moved.x, y + moved.y);
            (width, height) = linear.points.size();
            if arrow { Kind::Arrow(linear) } else { Kind::Line(linear) }
        }
        "freedraw" => {
            from.take("lastCommittedPoint");
            Kind::Freedraw(Freedraw {
                points: points(from.take("points").as_ref()).into(),
                pressures: from.list("pressures").unwrap_or_default().iter().filter_map(Value::as_f64).collect(),
                simulate: from.flag("simulatePressure").unwrap_or(false),
            })
        }
        "text" => Kind::Text(from.written(height)),
        "image" => Kind::Image(from.picture()),
        _ => Kind::Unknown,
    };
    if width < 0.0 {
        (x, width) = (x + width, -width);
    }
    if height < 0.0 {
        (y, height) = (y + height, -height);
    }
    let round = from.take("strokeSharpness").is_some_and(|sharpness| sharpness == "round");
    let mut element = Element {
        id: from.some_text("id").unwrap_or(new.id),
        x,
        y,
        width,
        height,
        angle: from.number("angle").unwrap_or(0.0),
        stroke: from.some_text("strokeColor").unwrap_or(new.stroke),
        background: from.some_text("backgroundColor").unwrap_or(new.background),
        fill: from.word("fillStyle").unwrap_or_default(),
        stroke_width: from.some_number("strokeWidth").unwrap_or(new.stroke_width),
        stroke_style: from.word("strokeStyle").unwrap_or_default(),
        roughness: from.number("roughness").unwrap_or(new.roughness),
        opacity: from.number("opacity").unwrap_or(new.opacity),
        roundness: from.object("roundness").and_then(|mut roundness| {
            Some(Roundness { kind: roundness.whole("type")?, value: roundness.number("value") })
        }),
        seed: from.whole("seed").unwrap_or(1),
        version: from.whole("version").filter(|version| *version > 0).unwrap_or(1),
        nonce: from.whole("versionNonce").unwrap_or(0),
        index: from.some_text("index"),
        deleted: from.flag("isDeleted").unwrap_or(false),
        groups: from.list("groupIds").unwrap_or_default().iter().filter_map(Value::as_str).map(Into::into).collect(),
        frame: from.some_text("frameId"),
        bound: from.bound(),
        updated: from.whole("updated").unwrap_or(new.updated),
        link: from.some_text("link").map(|link| safe_link(&link)),
        locked: from.flag("locked").unwrap_or(false),
        custom: from.object("customData").map(|custom| custom.0),
        rest: Fields::new(),
        kind,
    };
    from.take("type");
    element.rest = from.0;
    if element.kind == Kind::Unknown {
        element.rest = fields.clone();
    }
    if round && element.roundness.is_none() {
        element.roundness = element.usual_roundness().map(|usual| {
            Roundness::new(if usual.kind == Roundness::ADAPTIVE { Roundness::LEGACY } else { usual.kind })
        });
    }
    if element.text().is_some_and(|text| text.text.is_empty()) && !element.deleted {
        element.deleted = true;
        touch(&mut element);
    }
    Some(element)
}

/// Marks an element as changed.
pub fn touch(element: &mut Element) {
    element.version += 1;
    element.nonce = chance::integer();
    element.updated = huangnotes_base::time::now();
}

fn write_binding(binding: Option<&Binding>) -> Value {
    let Some(binding) = binding else { return Value::Null };
    let mut out = binding.rest.clone();
    out.insert("elementId".into(), json!(*binding.to));
    out.insert("focus".into(), number(binding.focus));
    out.insert("gap".into(), number(binding.gap));
    if let Some(fixed) = binding.fixed {
        out.insert("fixedPoint".into(), write_point(fixed));
    }
    Value::Object(out)
}

fn write_kind(element: &Element, out: &mut Fields) {
    let mut put = |name: &str, value: Value| drop(out.insert(name.into(), value));
    let name = match &element.kind {
        Kind::Rectangle => "rectangle",
        Kind::Diamond => "diamond",
        Kind::Ellipse => "ellipse",
        Kind::Embeddable => "embeddable",
        Kind::Iframe => "iframe",
        Kind::Frame(name) | Kind::MagicFrame(name) => {
            put("name", json!(name.as_deref()));
            if matches!(element.kind, Kind::Frame(_)) { "frame" } else { "magicframe" }
        }
        Kind::Line(linear) | Kind::Arrow(linear) => {
            put("points", linear.points.iter().copied().map(write_point).collect());
            put("lastCommittedPoint", Value::Null);
            put("startBinding", write_binding(linear.start.as_ref()));
            put("endBinding", write_binding(linear.end.as_ref()));
            put("startArrowhead", json!(linear.start_head.as_ref().map(|head| head.word())));
            put("endArrowhead", json!(linear.end_head.as_ref().map(|head| head.word())));
            if let Kind::Arrow(_) = element.kind {
                put("elbowed", json!(linear.elbow.is_some()));
            }
            if let Some(elbow) = &linear.elbow {
                let segment = |one: &FixedSegment| json!({ "index": one.index, "start": write_point(one.start), "end": write_point(one.end) });
                put(
                    "fixedSegments",
                    elbow.fixed.as_ref().map(|all| all.iter().map(segment).collect()).unwrap_or_default(),
                );
                put("startIsSpecial", json!(elbow.start_is_special));
                put("endIsSpecial", json!(elbow.end_is_special));
            }
            if element.is_arrow() { "arrow" } else { "line" }
        }
        Kind::Freedraw(stroke) => {
            put("points", stroke.points.iter().copied().map(write_point).collect());
            put("pressures", numbers(stroke.pressures.iter().copied()));
            put("simulatePressure", json!(stroke.simulate));
            put("lastCommittedPoint", Value::Null);
            "freedraw"
        }
        Kind::Text(text) => {
            put("text", json!(*text.text));
            put("originalText", json!(*text.original));
            put("fontSize", number(text.size));
            put("fontFamily", write_font(&text.font));
            put("textAlign", json!(text.align.word()));
            put("verticalAlign", json!(text.vertical.word()));
            put("containerId", json!(text.container.as_deref()));
            put("autoResize", json!(text.auto_resize));
            put("lineHeight", number(text.line_height));
            "text"
        }
        Kind::Image(image) => {
            put("fileId", json!(image.file.as_deref()));
            put("status", json!(image.status.word()));
            put("scale", numbers([image.scale.0, image.scale.1]));
            put(
                "crop",
                image.crop.map_or(Value::Null, |crop| {
                    json!({
                        "x": number(crop.x), "y": number(crop.y),
                        "width": number(crop.width), "height": number(crop.height),
                        "naturalWidth": number(crop.natural_width), "naturalHeight": number(crop.natural_height),
                    })
                }),
            );
            "image"
        }
        Kind::Unknown => return,
    };
    put("type", json!(name));
}

pub fn write_font(font: &Font) -> Value {
    match font {
        Font::Own(id) => json!(id),
        Font::Named(name) => json!(**name),
    }
}

pub fn write(element: &Element) -> Value {
    let mut out = element.rest.clone();
    if element.kind == Kind::Unknown {
        // Its place among the others is all that can have changed.
        out.insert("index".into(), json!(element.index.as_deref()));
        out.insert("version".into(), json!(element.version));
        out.insert("versionNonce".into(), json!(element.nonce));
        return Value::Object(out);
    }
    write_kind(element, &mut out);
    let mut put = |name: &str, value: Value| drop(out.insert(name.into(), value));
    put("id", json!(*element.id));
    put("x", number(element.x));
    put("y", number(element.y));
    put("width", number(element.width));
    put("height", number(element.height));
    put("angle", number(element.angle));
    put("strokeColor", json!(*element.stroke));
    put("backgroundColor", json!(*element.background));
    put("fillStyle", json!(element.fill.word()));
    put("strokeWidth", number(element.stroke_width));
    put("strokeStyle", json!(element.stroke_style.word()));
    put("roughness", number(element.roughness));
    put("opacity", number(element.opacity));
    put("groupIds", element.groups.iter().map(|group| json!(**group)).collect());
    put("frameId", json!(element.frame.as_deref()));
    put("index", json!(element.index.as_deref()));
    put(
        "roundness",
        element.roundness.map_or(Value::Null, |roundness| match roundness.value {
            Some(value) => json!({ "type": roundness.kind, "value": number(value) }),
            None => json!({ "type": roundness.kind }),
        }),
    );
    put("seed", json!(element.seed));
    put("version", json!(element.version));
    put("versionNonce", json!(element.nonce));
    put("isDeleted", json!(element.deleted));
    let bound = |one: &Bound| json!({ "id": *one.id, "type": if one.text { "text" } else { "arrow" } });
    put("boundElements", element.bound.iter().map(bound).collect());
    put("updated", json!(element.updated));
    put("link", json!(element.link.as_deref()));
    put("locked", json!(element.locked));
    if let Some(custom) = &element.custom {
        put("customData", Value::Object(custom.clone()));
    }
    Value::Object(out)
}

/// All elements of a sketch, with what doesn't fit together put right.
pub fn read_all(content: Option<&Value>) -> Vec<Rc<Element>> {
    let mut seen = HashSet::new();
    let mut all = Vec::new();
    for mut element in content.and_then(Value::as_array).into_iter().flatten().filter_map(read) {
        if element.is_nothing() {
            continue;
        }
        if !seen.insert(element.id.clone()) {
            element.id = chance::id();
            seen.insert(element.id.clone());
        }
        all.push(element);
    }
    mend(&mut all);
    all.into_iter().map(Rc::new).collect()
}

/// Texts, arrows and frames name each other. One of two may be gone or know nothing of the other.
fn mend(all: &mut [Element]) {
    let places: HashMap<Name, usize> = all.iter().enumerate().map(|(at, one)| (one.id.clone(), at)).collect();
    for at in 0..all.len() {
        if all[at].frame.as_ref().is_some_and(|frame| !places.contains_key(frame)) {
            all[at].frame = None;
        }
        if let Some(container) = all[at].container().cloned() {
            let Some(&holder) = places.get(&container) else {
                if let Some(text) = all[at].text_mut() {
                    text.container = None;
                }
                continue;
            };
            if !all[at].deleted && !all[holder].bound.iter().any(|bound| bound.id == all[at].id) {
                let id = all[at].id.clone();
                all[holder].bound.push(Bound { id, text: true });
            }
        } else if !all[at].bound.is_empty() {
            let mut seen = HashSet::new();
            let bound = std::mem::take(&mut all[at].bound);
            let kept: Vec<Bound> = bound
                .into_iter()
                .filter(|bound| {
                    let there = places.get(&bound.id).is_some_and(|place| !all[*place].deleted);
                    there && seen.insert(bound.id.clone())
                })
                .collect();
            for bound in &kept {
                let id = all[at].id.clone();
                if let Some(text) = all[places[&bound.id]].text_mut() {
                    text.container.get_or_insert(id);
                }
            }
            all[at].bound = kept;
        }
        let arrow = all[at].is_arrow();
        if let Some(linear) = all[at].linear_mut() {
            let lost = |binding: &Option<Binding>| {
                binding.as_ref().is_some_and(|binding| !arrow || !places.contains_key(&binding.to))
            };
            if lost(&linear.start) {
                linear.start = None;
            }
            if lost(&linear.end) {
                linear.end = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rectangle() -> Value {
        json!({
            "id": "box", "type": "rectangle", "x": 10, "y": 20.5, "width": 100, "height": 60, "angle": 0,
            "strokeColor": "#1e1e1e", "backgroundColor": "#a5d8ff", "fillStyle": "hachure", "strokeWidth": 2,
            "strokeStyle": "solid", "roughness": 1, "opacity": 100, "groupIds": ["g1"], "frameId": null, "index": "a0",
            "roundness": { "type": 3 }, "seed": 1968410350, "version": 141, "versionNonce": 361174001,
            "isDeleted": false, "boundElements": [{ "type": "text", "id": "label" }], "updated": 1766600000000i64,
            "link": null, "locked": false,
        })
    }

    #[test]
    fn what_is_read_is_written_the_same() {
        let common = |more: Value| {
            let mut out = rectangle();
            more.as_object().unwrap().iter().for_each(|(name, value)| out[name] = value.clone());
            out
        };
        for given in [
            rectangle(),
            common(json!({ "type": "diamond", "roundness": { "type": 2 }, "customData": { "mine": [1, 2] } })),
            common(json!({ "type": "ellipse", "roundness": null, "link": "https://example.com/a?b=c" })),
            common(json!({
                "type": "arrow", "width": 80, "height": 40.25, "points": [[0, 0], [30, 40.25], [80, 10]],
                "lastCommittedPoint": null, "startArrowhead": null, "endArrowhead": "triangle_outline", "elbowed": false,
                "startBinding": { "elementId": "a", "focus": 0.25, "gap": 5 }, "endBinding": null,
            })),
            common(json!({
                "type": "arrow", "width": 80, "height": 40, "points": [[0, 0], [80, 0], [80, 40]],
                "lastCommittedPoint": null, "startArrowhead": null, "endArrowhead": "arrow", "elbowed": true,
                "startBinding": { "elementId": "a", "focus": 0, "gap": 5, "fixedPoint": [1.05, 0.5001] }, "endBinding": null,
                "fixedSegments": [{ "index": 1, "start": [0, 0], "end": [80, 0] }],
                "startIsSpecial": false, "endIsSpecial": null,
            })),
            common(json!({
                "type": "line", "width": 5, "height": 5, "points": [[0, 0], [5, 5]], "lastCommittedPoint": null,
                "startArrowhead": null, "endArrowhead": null, "startBinding": null, "endBinding": null,
            })),
            common(json!({
                "type": "freedraw", "points": [[0, 0], [1.5, 2]], "pressures": [0.5, 0.25],
                "simulatePressure": false, "lastCommittedPoint": null,
            })),
            common(json!({
                "type": "text", "text": "Quay\nwall", "originalText": "Quay wall", "fontSize": 20, "fontFamily": "Georgia",
                "textAlign": "center", "verticalAlign": "middle", "containerId": "box", "autoResize": true, "lineHeight": 1.25,
            })),
            common(json!({
                "type": "image", "fileId": "photo", "status": "saved", "scale": [-1, 1],
                "crop": { "x": 1, "y": 2, "width": 30, "height": 40, "naturalWidth": 100, "naturalHeight": 200.5 },
            })),
            common(json!({ "type": "frame", "name": "Plan", "customData": { "fit": true } })),
        ] {
            assert_eq!(write(&read(&given).unwrap()), given);
        }
    }

    #[test]
    fn what_is_not_known_is_kept() {
        let mut given = rectangle();
        given["later"] = json!({ "deep": [true] });
        given["fillStyle"] = json!("dots");
        assert_eq!(write(&read(&given).unwrap()), given);

        let given = json!({ "type": "hologram", "id": "h", "x": "left", "beams": 3, "index": "a1", "version": 4, "versionNonce": 5 });
        let all = read_all(Some(&json!([given])));
        assert_eq!((write(&all[0]), &all[0].kind), (given, &Kind::Unknown));
    }

    #[test]
    fn what_is_missing_gets_its_default() {
        let one = read(&json!({ "type": "arrow", "id": "a", "x": 5, "y": 6, "width": 30, "height": -40 })).unwrap();
        let linear = one.linear().unwrap();
        assert_eq!(
            (&linear.points[..], linear.end_head.clone()),
            (&[pt(0.0, 0.0), pt(30.0, -40.0)][..], Some(Default::default()))
        );
        assert_eq!((one.width, one.height, one.opacity, one.version, one.seed), (30.0, 40.0, 100.0, 1, 1));

        let one = read(&json!({ "type": "text", "text": "a\nb", "height": 50, "fontSize": 20, "width": 10 })).unwrap();
        assert_eq!((one.text().unwrap().line_height, &one.text().unwrap().font), (1.25, &Font::EXCALIFONT));
    }

    #[test]
    fn old_sketches_are_brought_up_to_date() {
        let old = json!({
            "type": "draw", "id": "d", "x": 10, "y": 10, "points": [[5, 5], [15, 25]], "strokeSharpness": "round",
            "boundElementIds": ["x"],
        });
        let one = read(&old).unwrap();
        assert_eq!((one.x, one.y, one.width, one.height), (15.0, 15.0, 10.0, 20.0));
        assert_eq!(one.roundness, Some(Roundness::new(Roundness::PROPORTIONAL)));
        assert_eq!(write(&one)["type"], "line");
        assert!(write(&one).get("strokeSharpness").is_none() && one.bound.len() == 1);
        let text =
            read(&json!({ "type": "text", "text": "Hi", "font": "28px Virgil", "width": 9, "height": 35 })).unwrap();
        assert_eq!((text.text().unwrap().size, &text.text().unwrap().font), (28.0, &Font::VIRGIL));
    }

    #[test]
    fn nonsense_does_no_harm() {
        let all = json!([
            null, 7, {}, { "type": 3 }, { "type": "selection", "width": 5 }, { "type": "rectangle" }, { "type": "line", "points": "?" },
            { "type": "freedraw", "points": [[1]], "width": 1e300 }, { "type": "text", "text": 5, "width": 3 },
            { "type": "image", "width": 1, "crop": {}, "scale": [null] }, { "type": "arrow", "width": 9, "startBinding": 4, "groupIds": {} },
        ]);
        let all = read_all(Some(&all));
        assert_eq!(all.len(), 4);
        assert!(all.iter().any(|one| one.deleted && one.is_text()));
        assert!(read_all(None).is_empty() && read_all(Some(&json!("x"))).is_empty());
    }

    #[test]
    fn texts_arrows_and_frames_find_each_other() {
        let all = read_all(Some(&json!([
            { "type": "rectangle", "id": "box", "width": 9, "boundElements": [{ "id": "gone", "type": "arrow" }] },
            { "type": "text", "id": "t", "text": "In it", "width": 9, "containerId": "box", "frameId": "nowhere" },
            { "type": "text", "id": "u", "text": "Alone", "width": 9, "containerId": "nothing" },
            { "type": "arrow", "id": "a", "width": 9, "startBinding": { "elementId": "gone" }, "endBinding": { "elementId": "box" } },
            { "type": "rectangle", "id": "box", "width": 5 },
        ])));
        assert_eq!(all[0].label().map(|id| &**id), Some("t"));
        assert_eq!((all[1].frame.clone(), all[2].container()), (None, None));
        let arrow = all[3].linear().unwrap();
        assert!(arrow.start.is_none() && arrow.end.is_some());
        assert_ne!(all[4].id, all[0].id);
    }

    #[test]
    fn links_do_no_harm() {
        assert_eq!(&*safe_link(" https://example.com/\u{7} "), "https://example.com/");
        assert_eq!(&*safe_link("java\nscript:alert(1)"), "about:blank");
        assert_eq!(&*safe_link("note:abc"), "note:abc");
    }
}
