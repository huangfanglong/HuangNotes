//! A sketch that is open: its elements, what is selected, what is being done.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use huangnotes_base::face::OwnFace;
use serde_json::{Map, Value};

use crate::element::{Colour, Element, Name, TRANSPARENT};
use crate::export::Export;
use crate::flow::{Growing, Walk};
use crate::format;
use crate::frames::{Doing, Frames};
use crate::gesture::{Gesture, Keys};
use crate::history::{History, Picked};
use crate::line::LineEdit;
use crate::math::{Bounds, Point, pt};
use crate::paint::Eye;
use crate::pictures::{Picture, Pictures};
use crate::scene::Scene;
use crate::svg;
use crate::tool::{Style, Tool};
use crate::view::{Trying, Ui};
use crate::write::Writing;
use crate::{fonts, frames};

/// Around the drawing in the picture that is stored with it.
const PREVIEW_ROOM: f64 = 12.0;
/// What this version knows of a sketch besides its type.
const KNOWN: [&str; 7] = ["type", "elements", "background", "images", "fonts", "files", "preview"];

/// The size of the grid, and how many of its lines are between two that are stronger.
pub const GRID: f64 = 20.0;
pub const GRID_STEP: usize = 5;

/// One sketch that can be drawn in.
pub struct Sketch {
    pub(crate) scene: Scene,
    pub(crate) pictures: Pictures,
    /// Transparent if it lies on the page.
    pub(crate) background: Colour,
    pub(crate) readonly: bool,
    edits: u64,
    /// The picture that was stored, as long as nothing was changed.
    preview: Option<String>,
    /// What a later version of the app has added.
    rest: Map<String, Value>,
    pub(crate) history: History,

    pub(crate) eye: Eye,
    /// The size of the canvas, unless it wasn't seen yet.
    pub(crate) room: Option<(f64, f64)>,

    pub(crate) picked: HashSet<Name>,
    pub(crate) groups: HashSet<Name>,
    pub(crate) inner: Option<Name>,

    pub(crate) tool: Tool,
    /// The tool stays after something was drawn with it.
    pub(crate) stay: bool,
    pub(crate) before_eraser: Option<Tool>,
    pub(crate) style: Style,
    pub(crate) gesture: Option<Gesture>,
    /// The line whose points can be moved.
    pub(crate) line: Option<LineEdit>,
    /// A line that gets a point with every click.
    pub(crate) multi: Option<Name>,
    /// What that line holds on to at its start.
    pub(crate) multi_holder: Option<Name>,
    pub(crate) writing: Option<Writing>,
    /// How high shapes were before a text made them higher.
    pub(crate) heights: HashMap<Name, f64>,
    /// A picture of which a part is cut off.
    pub(crate) cropping: Option<Name>,
    /// Touched by the eraser.
    pub(crate) erased: HashSet<Name>,
    /// Shapes that an arrow would hold on to if it was let go now.
    pub(crate) suggested: Vec<Name>,
    /// The frame that what is dragged would belong to.
    pub(crate) target: Option<Name>,
    /// Lines that show with what something is aligned.
    pub(crate) guides: Vec<crate::snap::Guide>,
    pub(crate) grid: bool,
    pub(crate) grid_step: usize,
    pub(crate) snap: bool,
    pub(crate) frames: Frames,
    /// A picture that goes to where the pointer is pressed next.
    pub(crate) in_hand: Option<Name>,
    /// Words that were looked for, and which of them is shown.
    pub(crate) search: Option<crate::search::Search>,
    /// Shapes that are put beside the selected one by the keyboard.
    pub(crate) growing: Option<Growing>,
    pub(crate) walk: Walk,
    /// The sketch as it is, while another font is only tried out in it.
    pub(crate) trying: Trying,
    /// How it was saved as a picture last.
    pub(crate) export: Export,
    pub(crate) ui: Ui,
}

impl Sketch {
    pub fn new(content: &Value, readonly: bool) -> Self {
        fonts::learn(content.get("fonts"));
        let mut scene = Scene::new(frames::plain(format::read_all(content.get("elements"))));
        let background: Colour = background_of(content);
        scene.paper = background.clone();
        let history = History::new(&scene, &background);
        let mut sketch = Self {
            pictures: Pictures::read(content.get("images")),
            preview: content.get("preview").and_then(Value::as_str).map(str::to_owned),
            rest: rest_of(content),
            scene,
            background,
            readonly,
            edits: 0,
            history,
            eye: Eye::default(),
            room: None,
            picked: HashSet::new(),
            groups: HashSet::new(),
            inner: None,
            tool: if readonly { Tool::Hand } else { Tool::Select },
            stay: false,
            before_eraser: None,
            style: Style::default(),
            gesture: None,
            line: None,
            multi: None,
            multi_holder: None,
            writing: None,
            heights: HashMap::new(),
            cropping: None,
            erased: HashSet::new(),
            suggested: Vec::new(),
            target: None,
            guides: Vec::new(),
            grid: false,
            grid_step: GRID_STEP,
            snap: false,
            frames: Frames::default(),
            in_hand: None,
            search: None,
            growing: None,
            walk: Walk::default(),
            trying: None,
            export: Export::default(),
            ui: Ui::default(),
        };
        sketch.look_after_frames();
        // Looking after them may only remember where they are.
        let (scene, background) = (&sketch.scene, &sketch.background);
        sketch.history.know(scene, background);
        sketch
    }

    /// The note went into the trash, or came back from there.
    pub fn set_readonly(&mut self, readonly: bool) {
        if readonly == self.readonly {
            return;
        }
        self.leave();
        self.finish_line(false, Keys::default());
        self.finish_cropping();
        self.pick_nothing();
        self.ui.picking = None;
        self.readonly = readonly;
        self.tool = if readonly { Tool::Hand } else { Tool::Select };
    }

    /// Another device changed the sketch, or another page that shows it. That isn't
    /// something to be undone here.
    pub fn replace(&mut self, content: &Value) {
        self.close();
        self.growing = None;
        fonts::learn(content.get("fonts"));
        self.pictures.0.extend(Pictures::read(content.get("images")).0);
        let mut all = frames::plain(format::read_all(content.get("elements")));
        // What is just being drawn or written isn't stored anywhere yet.
        for id in self.busy_with() {
            if let Some(own) = self.scene.get(&id).filter(|own| !all.iter().any(|one| one.id == own.id)) {
                all.push(own.clone());
            }
        }
        self.scene = Scene::new(all);
        self.background = background_of(content);
        self.scene.paper = self.background.clone();
        self.preview = content.get("preview").and_then(Value::as_str).map(str::to_owned);
        self.rest = rest_of(content);
        self.frames.forget();
        let there = |id: &Name| self.scene.get(id).is_some();
        self.picked.retain(there);
        if self.line.as_ref().is_some_and(|line| !there(&line.id)) {
            self.line = None;
        }
        self.cropping = self.cropping.take().filter(there);
        self.multi = self.multi.take().filter(there);
        if let Some(gesture) = &mut self.gesture {
            gesture.start_from(&self.scene, &self.picked);
        }
        self.look_after_frames();
        self.history.know(&self.scene, &self.background);
    }

    fn busy_with(&self) -> Vec<Name> {
        let drawn = self.gesture.as_ref().and_then(Gesture::drawn).cloned();
        let written = self.writing.as_ref().map(|writing| writing.id.clone());
        [drawn, written, self.multi.clone(), self.in_hand.clone()].into_iter().flatten().collect()
    }

    /// The sketch as the note stores it.
    pub fn read(&self) -> Value {
        let scene = self.trying.as_ref().map_or(&self.scene, |(scene, _)| scene);
        let elements: Vec<Rc<Element>> = scene.live().filter(|one| !self.is_unfinished(one)).cloned().collect();
        let used =
            |id: &str| elements.iter().any(|one| one.image().is_some_and(|image| image.file.as_deref() == Some(id)));
        let faces = fonts::used(elements.iter().map(|one| &**one));
        let pictures = self.pictures.0.iter().filter(|(id, _)| used(id));
        let files = pictures.map(|(_, picture)| picture.hash.clone()).filter(|hash| !hash.is_empty());
        let mut files: Vec<String> = files.collect();
        files.sort();
        files.dedup();
        files.extend(faces.iter().flat_map(|face| face.files.iter().map(|file| file.file.clone())));
        let mut out = self.rest.clone();
        out.insert("type".into(), "sketch".into());
        out.insert("elements".into(), elements.iter().map(|one| format::write(one)).collect());
        out.insert("background".into(), self.background.to_string().into());
        out.insert("images".into(), self.pictures.write(used));
        out.insert("fonts".into(), faces.iter().map(OwnFace::write).collect());
        out.insert("files".into(), files.into());
        out.insert("preview".into(), self.preview.clone().unwrap_or_else(|| self.draw_preview(&elements)).into());
        Value::Object(out)
    }

    /// Something that was only just begun, such as a text without a letter.
    pub(crate) fn is_unfinished(&self, element: &Element) -> bool {
        element.text().is_some_and(|text| text.text.is_empty()) || self.in_hand.as_ref() == Some(&element.id)
    }

    /// The picture by which the older version shows a sketch in other notes.
    fn draw_preview(&self, elements: &[Rc<Element>]) -> String {
        let shown: Vec<Rc<Element>> = elements.iter().filter(|one| !one.is_image()).cloned().collect();
        let mut scene = Scene::new(shown);
        // It draws hollow arrowheads in white if it isn't told otherwise.
        scene.paper = "#ffffff".into();
        svg::draw(&scene, scene.all(), &svg::Look { padding: PREVIEW_ROOM, ..svg::Look::default() })
    }

    /// Differs after every change that has to be stored.
    pub fn edits(&self) -> u64 {
        self.edits
    }

    /// Something that is stored has changed, but isn't a step to go back.
    pub(crate) fn touched(&mut self) {
        self.edits += 1;
        self.preview = None;
    }

    /// A text that is being written is stored as far as it is.
    pub(crate) fn typed(&mut self) {
        let empty = |writing: &Writing| self.scene.get(&writing.id).is_none_or(|one| self.is_unfinished(one));
        if self.writing.as_ref().is_some_and(|writing| writing.existed || !empty(writing)) {
            self.touched();
        }
    }

    pub(crate) fn picked_now(&self) -> Picked {
        Picked { ids: self.picked.clone(), groups: self.groups.clone(), inner: self.inner.clone() }
    }

    /// Frames follow what is in them.
    pub(crate) fn look_after_frames(&mut self) {
        if self.readonly {
            return;
        }
        let gesture = self.gesture.as_ref();
        let doing = Doing {
            drawn: gesture.and_then(Gesture::drawn).or(self.multi.as_ref()),
            resizing: gesture.is_some_and(Gesture::is_resizing),
            dragging: gesture.is_some_and(Gesture::is_dragging),
            zoom: self.eye.zoom,
        };
        self.frames.follow(&mut self.scene, &mut self.picked, &doing);
    }

    /// Something was finished. It becomes a step to go back, and has to be stored.
    pub(crate) fn settle(&mut self) {
        self.look_after_frames();
        self.scene.tidy();
        if self.writing.is_some() {
            // It is one step together with the words, once they are finished.
            return self.typed();
        }
        let picked = self.picked_now();
        if self.history.record(&self.scene, &self.background, &picked) {
            self.touched();
        }
    }

    /// The same, as a part of what was done right before.
    pub(crate) fn settle_with_last(&mut self) {
        self.look_after_frames();
        let picked = self.picked_now();
        if self.history.record(&self.scene, &self.background, &picked) {
            self.history.join();
            self.touched();
        }
    }

    /// While something is being dragged there is nothing to go back to.
    pub(crate) fn can_go(&self) -> bool {
        self.gesture.is_none() && self.multi.is_none() && self.writing.is_none() && !self.readonly
    }

    pub(crate) fn go(&mut self, back: bool) {
        self.finish_growing();
        if !self.can_go() {
            return;
        }
        let Some(picked) = self.history.go(&mut self.scene, &mut self.background, back) else { return };
        self.scene.paper = self.background.clone();
        let there = |id: &Name| self.scene.get(id).is_some();
        self.picked = picked.ids.into_iter().filter(there).collect();
        self.groups = picked.groups;
        self.inner = picked.inner;
        self.cropping = None;
        self.line = None;
        self.edit_single_line();
        self.frames.forget();
        self.look_after_frames();
        self.history.know(&self.scene, &self.background);
        self.touched();
    }

    pub(crate) fn set_background(&mut self, colour: &str) {
        self.background = colour.into();
        self.scene.paper = self.background.clone();
        self.settle();
    }

    /// The canvas has this size. The first time the whole drawing comes into view.
    pub(crate) fn set_room(&mut self, width: f64, height: f64) {
        if self.room.replace((width, height)).is_none() {
            self.eye = self.eye_on_all(1.0).unwrap_or_default();
        }
    }

    fn eye_on_all(&self, most: f64) -> Option<Eye> {
        let (width, height) = self.room?;
        let around = self.scene.common_bounds(self.scene.live())?;
        Some(eye_on(around, width, height, most))
    }

    /// Another zoom, and what is at a place on the canvas stays there.
    pub(crate) fn zoom_at(&mut self, zoom: f64, p: Point) {
        let zoom = zoom.clamp(LEAST_ZOOM, MOST_ZOOM);
        let before = self.eye.to_sketch(p);
        self.eye.zoom = zoom;
        self.eye.scroll = pt(p.x / zoom - before.x, p.y / zoom - before.y);
    }

    pub(crate) fn scroll_by(&mut self, dx: f64, dy: f64) {
        self.eye.scroll += pt(dx, dy) * (1.0 / self.eye.zoom);
    }

    /// Everything, or what is selected, as large as it fits.
    pub(crate) fn zoom_to_fit(&mut self, only_picked: bool, most: f64) {
        let Some((width, height)) = self.room else { return };
        let picked = self.scene.live().filter(|one| !only_picked || self.picked.contains(&one.id));
        if let Some(around) = self.scene.common_bounds(picked) {
            self.eye = eye_on(around, width, height, most);
        }
    }

    /// Whether nothing of the drawing can be seen where the view is.
    pub(crate) fn is_out_of_sight(&self) -> bool {
        let Some((width, height)) = self.room else { return false };
        let sight = self.eye.sight(width, height);
        let mut all = self.scene.live().peekable();
        all.peek().is_some() && !all.any(|one| self.scene.bounds(one).meets(&sight))
    }

    pub(crate) fn sight(&self) -> Bounds {
        let (width, height) = self.room.unwrap_or_default();
        self.eye.sight(width, height)
    }

    pub(crate) fn grid_size(&self) -> Option<f64> {
        self.grid.then_some(GRID)
    }

    pub(crate) fn add_picture(&mut self, id: Name, picture: Picture) {
        self.pictures.0.insert(id, picture);
    }

    /// All names of groups that are still used, and what they hold.
    pub(crate) fn group_sizes(&self) -> HashMap<Name, usize> {
        let mut sizes = HashMap::new();
        for group in self.scene.live().flat_map(|one| &one.groups) {
            *sizes.entry(group.clone()).or_default() += 1;
        }
        sizes
    }
}

/// How far the view can be from its normal size.
pub const LEAST_ZOOM: f64 = 0.1;
pub const MOST_ZOOM: f64 = 30.0;

/// With a little room around it, and at a zoom of whole tens.
fn eye_on(around: Bounds, width: f64, height: f64, most: f64) -> Eye {
    let part = 0.1;
    let fit = (width / around.width().max(1.0)).min(height / around.height().max(1.0));
    let zoom = ((fit.min(most) * (1.0 - part) * 10.0).floor() / 10.0).clamp(LEAST_ZOOM, MOST_ZOOM);
    let zoom = if fit * (1.0 - part) >= most { most } else { zoom };
    let middle = around.center();
    Eye { scroll: pt(width / zoom / 2.0 - middle.x, height / zoom / 2.0 - middle.y), zoom }
}

fn background_of(content: &Value) -> Colour {
    content.get("background").and_then(Value::as_str).unwrap_or(TRANSPARENT).into()
}

fn rest_of(content: &Value) -> Map<String, Value> {
    let all = content.as_object().cloned().unwrap_or_default();
    all.into_iter().filter(|(name, _)| !KNOWN.contains(&name.as_str())).collect()
}

/// The frames among some elements, for the panel.
pub(crate) fn frames_of(elements: &[Rc<Element>]) -> Vec<&Rc<Element>> {
    elements.iter().filter(|one| one.is_frame() && !one.deleted).collect()
}

/// The line of the first frame that is selected, or of the next one.
pub(crate) fn frame_line(sketch: &Sketch, chosen: &[Rc<Element>]) -> frames::Line {
    let first = frames_of(chosen).first().map(|frame| frames::line_of(frame));
    first.or_else(|| sketch.frames.next.clone()).unwrap_or_default()
}
