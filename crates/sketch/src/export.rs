//! A sketch as a picture in a file: as SVG, the way Excalidraw 0.18 (MIT) writes it, or
//! as PNG.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use huangnotes_base::face::Face;
use huangnotes_base::{CallError, api, fonts as base_fonts};
use rune::{El, el};
use serde_json::Value;

use crate::base64;
use crate::colour::{self, Rgba};
use crate::element::{Colour, Element, Font, Name, TRANSPARENT};
use crate::fonts;
use crate::format;
use crate::math::Bounds;
use crate::paint::{Eye, Painter};
use crate::pictures::{self, Pictures};
use crate::raster;
use crate::scene::Scene;
use crate::state::Sketch;
use crate::svg::{self, Look};

/// Around the drawing.
const ROOM: f64 = 10.0;

/// What a picture of a sketch is to be like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Export {
    /// Pixels for each of the sketch.
    pub scale: f64,
    /// With the colour of the canvas behind it.
    pub background: bool,
    pub dark: bool,
}

impl Default for Export {
    fn default() -> Self {
        Self { scale: 1.0, background: true, dark: false }
    }
}

/// What a sketch looks like, as SVG with its fonts and pictures in it.
pub async fn to_svg(content: &Value, how: &Export) -> String {
    Part::of(content).svg(how).await
}

/// What a sketch looks like, as a PNG file.
pub async fn to_png(content: &Value, how: &Export) -> api::Result<Vec<u8>> {
    Part::of(content).png(how).await
}

/// Elements that are drawn apart from the rest of the sketch.
pub(crate) struct Part {
    pub scene: Scene,
    pub pictures: Pictures,
    pub background: Colour,
    /// Only what lies in here, as when nothing but a frame was selected.
    pub only: Option<Bounds>,
}

impl Sketch {
    /// What is selected, or everything.
    pub(crate) fn part(&self, only_picked: bool) -> Part {
        let live: Vec<Rc<Element>> = self.scene.live().filter(|one| !self.is_unfinished(one)).cloned().collect();
        let picked = self.chosen();
        let mut only = None;
        let elements = match &picked[..] {
            [] => live,
            _ if !only_picked => live,
            [frame] if frame.is_frame() => {
                let around = frame.frame_box();
                only = Some(around);
                let inside = |one: &Rc<Element>| {
                    let own = one.frame.as_ref().is_none_or(|own| *own == frame.id);
                    own && one.id != frame.id && self.scene.bounds(one).meets(&around)
                };
                live.into_iter().filter(inside).collect()
            }
            _ => self.chosen_company(),
        };
        let mut scene = Scene::new(elements);
        scene.paper = self.background.clone();
        Part { scene, pictures: self.pictures.clone(), background: self.background.clone(), only }
    }
}

impl Part {
    /// Elements without a sketch around them.
    pub fn new(elements: Vec<Rc<Element>>) -> Self {
        Self { scene: Scene::new(elements), pictures: Pictures::default(), background: TRANSPARENT.into(), only: None }
    }

    fn of(content: &Value) -> Self {
        fonts::learn(content.get("fonts"));
        let background: Colour = content.get("background").and_then(Value::as_str).unwrap_or(TRANSPARENT).into();
        let mut scene = Scene::new(format::read_all(content.get("elements")));
        scene.paper = background.clone();
        Self { scene, pictures: Pictures::read(content.get("images")), background, only: None }
    }

    pub fn is_empty(&self) -> bool {
        self.scene.live().next().is_none()
    }

    pub fn ground(&self, how: &Export) -> Option<Colour> {
        (how.background && &*self.background != TRANSPARENT).then(|| self.background.clone())
    }

    /// How large the picture is before it is scaled.
    pub fn area(&self) -> Bounds {
        self.only.unwrap_or_else(|| svg::area(&self.scene, self.scene.all()).grown(ROOM))
    }

    fn files(&self) -> HashMap<Name, String> {
        let names = self.scene.live().filter_map(|one| one.image()?.file.clone());
        names.filter_map(|name| Some((name.clone(), self.pictures.0.get(&name)?.hash.clone()))).collect()
    }

    pub async fn svg(&self, how: &Export) -> String {
        let mut pictures = HashMap::new();
        for (name, hash) in self.files() {
            if let Ok(bytes) = api::file(&hash, None).await {
                let mime = self.pictures.0.get(&name).map_or("image/png", |picture| &picture.mime);
                pictures.insert(name, base64::address(mime, &bytes));
            }
        }
        let look = Look {
            padding: ROOM,
            scale: how.scale,
            background: self.ground(how),
            dark: how.dark,
            fonts: self.font_rules().await,
            pictures,
            only: self.only,
        };
        svg::draw(&self.scene, self.scene.all(), &look)
    }

    /// Rules that bring along the files with the letters of the texts.
    async fn font_rules(&self) -> String {
        let mut letters: Vec<(Font, HashSet<char>)> = Vec::new();
        for own in self.scene.live().filter_map(|one| one.text()) {
            match letters.iter_mut().find(|(font, _)| *font == own.font) {
                Some((_, all)) => all.extend(own.text.chars()),
                None => letters.push((own.font.clone(), own.text.chars().collect())),
            }
        }
        let mut out = Vec::new();
        for (font, letters) in letters {
            let used = |ranges: &mut dyn Iterator<Item = (u32, u32)>| {
                let ranges: Vec<_> = ranges.collect();
                ranges.is_empty()
                    || letters.iter().any(|c| ranges.iter().any(|(a, b)| (*a..=*b).contains(&u32::from(*c))))
            };
            match &font {
                Font::Own(id) => {
                    for (name, bytes, ranges) in fonts::files_of(*id) {
                        if used(&mut ranges.iter().copied()) {
                            out.push(rule(name, "400", "normal", bytes, ranges));
                        }
                    }
                }
                Font::Named(name) => match fonts::face(&font) {
                    Face::Included(face) => {
                        let css = fonts::css(&font);
                        let first = css.split(',').next().unwrap_or(name).trim_matches(['"', '\'']).to_owned();
                        let own = face.family.split(',').next().unwrap_or_default();
                        for style in base_fonts::files(own).filter(|style| !style.italic) {
                            let ranges: Vec<(u32, u32)> =
                                style.letters.iter().map(|range| (*range.start(), *range.end())).collect();
                            if used(&mut ranges.iter().copied()) {
                                let weight = format!("{} {}", style.weight.0, style.weight.1);
                                out.push(rule(&first, &weight, "normal", style.bytes, &ranges));
                            }
                        }
                    }
                    Face::Own(face) => {
                        for file in face.files.iter().filter(|file| !file.italic) {
                            if let Ok(bytes) = api::file(&file.file, None).await {
                                out.push(rule(&face.name, "100 900", "normal", &bytes, &[]));
                            }
                        }
                    }
                },
            }
        }
        out.join("\n")
    }

    /// Draws it without a window.
    pub async fn png(&self, how: &Export) -> api::Result<Vec<u8>> {
        for hash in self.files().into_values() {
            pictures::ready(&hash).await;
        }
        raster::paint(self, how)
            .map_err(|reason| CallError::new("picture", format!("The picture couldn't be made ({reason}).")))
    }

    pub fn copy(&self) -> Self {
        Self {
            scene: self.scene.copy(),
            pictures: self.pictures.clone(),
            background: self.background.clone(),
            only: self.only,
        }
    }

    /// Draws it into a room, for looking at it before it is saved.
    pub fn small(&self, how: &Export, width: f64, height: f64) -> El {
        let area = self.area();
        let eye = Eye::around(area, width, height, 1.0);
        let start = eye.to_screen(area.start());
        let (w, h) = (area.width() * eye.zoom, area.height() * eye.zoom);
        let eye = Eye { scroll: eye.scroll - start * (1.0 / eye.zoom), ..eye };
        self.drawn(how, eye, w, h)
    }

    fn drawn(&self, how: &Export, eye: Eye, width: f64, height: f64) -> El {
        let nothing = HashSet::new();
        let mut painter = Painter::new(&self.scene, &self.pictures, eye, how.dark, &nothing);
        painter.name = "picture".into();
        let base = el().size(width as f32, height as f32).clip_soft(0.0);
        let ground: Option<Rgba> = self.ground(how).map(|ground| colour::shown(&ground, how.dark));
        let base = match ground {
            Some(ground) => base.fill(ground.color()),
            None => base,
        };
        base.children(painter.all(eye.sight(width, height)))
    }
}

fn rule(name: &str, weight: &str, style: &str, bytes: &[u8], ranges: &[(u32, u32)]) -> String {
    let kind = match bytes.get(..4) {
        Some(b"wOF2") => "font/woff2",
        Some(b"wOFF") => "font/woff",
        Some(b"OTTO") => "font/otf",
        _ => "font/ttf",
    };
    let list: Vec<String> =
        ranges.iter().map(|(a, b)| if a == b { format!("U+{a:X}") } else { format!("U+{a:X}-{b:X}") }).collect();
    let list = if list.is_empty() { String::new() } else { format!(" unicode-range: {};", list.join(", ")) };
    format!(
        "@font-face {{ font-family: \"{name}\"; src: url({}); font-weight: {weight}; font-style: {style};{list} }}",
        base64::address(kind, bytes)
    )
}
