//! Things that come into a sketch from elsewhere: elements, words, and pictures. Their
//! files go into the library, like those of all notes.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use huangnotes_base::types::FileInfo;
use huangnotes_base::{CallError, Id, api, attempt, with};
use serde_json::json;

use crate::actions::copies;
use crate::drag::on_grid;
use crate::element::{Element, Image, Kind, Name, Text, TextAlign};
use crate::math::{Point, pt};
use crate::pictures::{self, Picture, State};
use crate::scene::Scene;
use crate::state::Sketch;
use crate::tool::Tool;
use crate::view::find_fonts;
use crate::{chance, fonts, text};

/// The ends of the names of pictures.
pub const PICTURES: [&str; 10] = ["png", "jpg", "jpeg", "gif", "webp", "avif", "svg", "bmp", "ico", "jfif"];
/// What pictures are called in the library.
const NAME: &str = "Picture in a sketch";
/// Between several that come at once.
const APART: f64 = 25.0;

pub fn is_picture(path: &Path) -> bool {
    let end = path.extension().and_then(|end| end.to_str()).unwrap_or_default().to_ascii_lowercase();
    PICTURES.contains(&end.as_str())
}

fn unreadable() -> CallError {
    CallError::new("picture", "That picture can't be shown here.")
}

/// Does something with a sketch that may be gone by now.
async fn on<T: Default + 'static>(id: Id<Sketch>, work: impl FnOnce(&mut Sketch) -> T + 'static) -> T {
    with(move |w, _| w.get_mut(id).map(work).unwrap_or_default()).await
}

/// Where a picture goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// Around this place of the sketch.
    At(Point),
    /// To where the pointer is pressed next.
    Hand,
}

/// Puts in a picture that isn't in the library yet.
pub fn add_bytes(id: Id<Sketch>, mime: &str, bytes: Vec<u8>, place: Point) {
    let mime = mime.to_owned();
    attempt(async move {
        let Some((image, _)) = pictures::look_at(bytes.clone()).await else { return Err(unreadable()) };
        let file: Name = chance::id();
        pictures::show_new(&file, image);
        let new = file.clone();
        let element = on(id, move |sketch| {
            sketch.add_picture(new.clone(), Picture { hash: String::new(), mime });
            Some(sketch.put_picture(new, place))
        })
        .await;
        match api::store(NAME, bytes).await {
            Ok(info) => {
                pictures::stored(&file, &info.hash);
                on(id, move |sketch| sketch.stored(file, info)).await;
                Ok(())
            }
            Err(error) => {
                on(id, move |sketch| {
                    if let Some(element) = element {
                        sketch.scene.change(&element, |one| one.deleted = true);
                        sketch.settle_with_last();
                    }
                })
                .await;
                Err(error)
            }
        }
    });
}

/// Copies pictures from the disk into the library and puts them in below each other.
pub fn add_files(id: Id<Sketch>, paths: Vec<PathBuf>, place: Place) {
    attempt(async move {
        let mut place = place;
        for path in paths {
            let files: Vec<FileInfo> = api::call("file.add", json!({ "paths": [path] })).await?;
            let Some(info) = files.into_iter().find(|file| file.mime.starts_with("image/")) else {
                return Err(unreadable());
            };
            pictures::ready(&info.hash).await;
            if !matches!(pictures::get(&info.hash), State::Here(_)) {
                return Err(unreadable());
            }
            match place {
                Place::At(at) => place = Place::At(put_stored(id, info, at).await),
                Place::Hand => {
                    let file = chance::id();
                    on(id, move |sketch| {
                        sketch.add_picture(file.clone(), Picture { hash: info.hash, mime: info.mime });
                        sketch.take_in_hand(file);
                    })
                    .await;
                    break;
                }
            }
        }
        Ok(())
    });
}

/// Puts in a picture that is in the library, and says where there is room below it.
pub async fn put_stored(id: Id<Sketch>, info: FileInfo, at: Point) -> Point {
    pictures::ready(&info.hash).await;
    on(id, move |sketch| {
        let file = chance::id();
        sketch.add_picture(file.clone(), Picture { hash: info.hash, mime: info.mime });
        let id = sketch.put_picture(file, at);
        let below = sketch.scene.get(&id).map_or(at, |one| pt(at.x, one.y + one.height * 1.5 + APART));
        Some(below)
    })
    .await
    .unwrap_or(at)
}

impl Sketch {
    fn new_picture(&mut self, file: Name, at: Point) -> Name {
        let image = Image { file: Some(file), scale: (1.0, 1.0), ..Image::default() };
        let at = on_grid(at, self.grid_size());
        let mut one = self.style.draw(Kind::Image(image), at);
        one.frame = self.scene.frame_at(at);
        self.scene.add(one)
    }

    /// Puts in a picture with its middle at a place, and selects it.
    fn put_picture(&mut self, file: Name, at: Point) -> Name {
        let id = self.new_picture(file, at);
        self.finish_picture(&id, false);
        self.tool = Tool::Select;
        self.pick([id.clone()]);
        self.settle();
        id
    }

    /// The next press puts it down.
    fn take_in_hand(&mut self, file: Name) {
        let id = self.new_picture(file, self.sight().center());
        self.scene.change(&id, |one| one.frame = None);
        self.in_hand = Some(id);
        self.tool = Tool::Image;
    }

    /// The library has a picture that is shown already.
    fn stored(&mut self, file: Name, info: FileInfo) {
        self.add_picture(file, Picture { hash: info.hash, mime: info.mime });
        self.touched();
    }

    /// Where the pointer is, or the middle of what can be seen.
    pub(crate) fn pointed(&self) -> Point {
        match self
            .ui
            .at
            .filter(|at| self.room.is_some_and(|(w, h)| at.x >= 0.0 && at.y >= 0.0 && at.x <= w && at.y <= h))
        {
            Some(at) => self.eye.to_sketch(at),
            None => self.sight().center(),
        }
    }

    /// Puts in elements from the clipboard or a file, with their middle at a place.
    pub(crate) fn put_elements(
        &mut self,
        elements: Vec<Rc<Element>>,
        pictures: HashMap<Name, Picture>,
        at: Point,
        keep_seeds: bool,
    ) {
        find_fonts(fonts::used(elements.iter().map(|one| &**one)));
        let from = Scene::new(elements);
        let all: Vec<Rc<Element>> = from.live().cloned().collect();
        let Some(around) = from.common_bounds(&all) else { return };
        for (name, picture) in pictures {
            self.pictures.0.entry(name).or_insert(picture);
        }
        let half = pt(around.width() / 2.0, around.height() / 2.0);
        let by = on_grid(at - half, self.grid_size()) - around.start();
        let new: Vec<Rc<Element>> = copies(&all, None, false)
            .into_iter()
            .zip(&all)
            .map(|(mut one, before)| {
                (one.x, one.y) = (one.x + by.x, one.y + by.y);
                if keep_seeds {
                    one.seed = before.seed;
                }
                Rc::new(one)
            })
            .collect();
        let ids: Vec<Name> = new.iter().map(|one| one.id.clone()).collect();
        self.scene.insert(None, new);
        for id in &ids {
            if self.scene.get(id).is_some_and(|one| one.container().is_some()) {
                self.scene.redraw_text(id);
            }
        }
        if let Some(frame) = self.scene.frame_at(at).filter(|frame| !ids.contains(frame)) {
            let own = self.scene.get(&frame).cloned();
            let free = |id: &&Name| self.scene.get(id).is_some_and(|one| one.frame.is_none() && !one.is_frame());
            let ids: Vec<Name> = ids.iter().filter(free).cloned().collect();
            if let Some(own) = own {
                let ids = self.scene.eligible(&ids, &own);
                self.scene.put_in_frame(&ids, &frame, &HashSet::new());
            }
        }
        let own_frame = |one: &Element| one.frame.as_ref().is_some_and(|frame| ids.contains(frame));
        let whole =
            ids.iter().filter_map(|id| self.scene.get(id)).filter(|one| one.container().is_none() && !own_frame(one));
        let whole: Vec<Name> = whole.map(|one| one.id.clone()).collect();
        self.tool = Tool::Select;
        self.inner = None;
        self.pick(whole);
        self.settle();
    }

    /// Puts in words: a text for each line, or one for all of them. Returns how many.
    pub(crate) fn add_words(&mut self, words: &str, at: Point, as_one: bool) -> usize {
        const GAP: f64 = 10.0;
        let style = self.style.clone();
        let line_height = fonts::metrics_of(&style.font).line_height;
        // Long lines are broken, but don't get narrower than this.
        let most = (self.sight().width() * 0.5).clamp(200.0, 800.0);
        let words = words.replace("\r\n", "\n").replace('\r', "\n");
        let lines: Vec<&str> = if as_one { vec![&words] } else { words.split('\n').collect() };
        let mut y = at.y;
        let mut new = Vec::new();
        for (n, line) in lines.iter().enumerate() {
            let line = text::clean(line).trim().to_owned();
            if line.is_empty() {
                // One empty line stays, more of them don't.
                if n > 0 && !lines[n - 1].trim().is_empty() {
                    y += style.font_size * line_height + GAP;
                }
                continue;
            }
            let (width, height) = text::size(&line, &style.font, style.font_size, line_height);
            let narrow = width > most;
            let broken = if narrow { text::wrapped(&line, &style.font, style.font_size, most) } else { line.clone() };
            let (width, height) =
                if narrow { text::size(&broken, &style.font, style.font_size, line_height) } else { (width, height) };
            let own = Text {
                text: broken.as_str().into(),
                align: TextAlign::Left,
                auto_resize: !narrow,
                ..style.words(&line)
            };
            let mut one = style.draw(Kind::Text(own), pt(at.x - width / 2.0, y - height / 2.0));
            (one.width, one.height, one.roundness) = (width, height, None);
            one.frame = self.scene.frame_at(pt(at.x, y));
            y += height + GAP;
            new.push(self.scene.add(one));
        }
        let count = new.len();
        if count > 0 {
            self.tool = Tool::Select;
            self.inner = None;
            self.pick(new);
            self.settle();
        }
        count
    }
}
