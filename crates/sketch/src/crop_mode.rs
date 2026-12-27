//! Cropping a picture that is in the sketch: which one it is, and dragging it behind its
//! frame.

use crate::element::{Element, Name};
use crate::gesture::Keys;
use crate::handle::Handle;
use crate::math::{Point, pt};
use crate::pictures::State;
use crate::scene::Scene;
use crate::state::Sketch;

/// Pictures aren't put into a sketch larger than this.
const LARGEST: f64 = 360.0;

impl Sketch {
    /// How many pixels a picture has.
    pub(crate) fn natural_size(&self, element: &Element) -> Option<(f64, f64)> {
        let image = element.image()?;
        if let Some(crop) = image.crop {
            return Some((crop.natural_width, crop.natural_height));
        }
        let State::Here(picture) = self.pictures.state(image.file.as_ref()) else { return None };
        let [w, h] = crate::pictures::size_of(&picture)?;
        Some((f64::from(w), f64::from(h)))
    }

    /// The width of a picture as a part of its height.
    pub(crate) fn picture_ratio(&self, element: &Element) -> Option<f64> {
        self.natural_size(element).map(|(w, h)| w / h).filter(|ratio| ratio.is_finite() && *ratio > 0.0)
    }

    /// A picture was put down. By a click only it gets a size that fits its own.
    pub(crate) fn finish_picture(&mut self, id: &Name, drawn: bool) {
        let Some(one) = self.scene.get(id).cloned() else { return };
        const CLICK: f64 = 100.0;
        if drawn && one.width >= CLICK / self.eye.zoom && one.height >= CLICK / self.eye.zoom {
            return;
        }
        let Some((width, height)) = self.natural_size(&one) else { return };
        // At most half as high as the canvas.
        let room = self.room.map_or(LARGEST, |(_, height)| height);
        let most = (room - 120.0).max(160.0).min((room * 0.5).floor() / self.eye.zoom);
        let height_now = height.min(most);
        let (w, h) = (height_now * (width / height), height_now);
        let at = one.middle() - pt(w / 2.0, h / 2.0);
        self.scene.change(id, |one| (one.x, one.y, one.width, one.height) = (at.x, at.y, w, h));
    }

    pub(crate) fn pull_crop(&mut self, origin: &Scene, handle: Handle, p: Point, keys: Keys) {
        let Some(before) = self.cropping.as_ref().and_then(|id| origin.get(id)).cloned() else { return };
        let Some(natural) = self.natural_size(&before) else { return };
        let ratio = keys.shift.then(|| before.width / before.height);
        self.scene.crop(&before, natural, handle, p, ratio);
        let size = self.scene.get(&before.id).map(|one| (one.width, one.height));
        self.scene.follow(&before.id, &std::collections::HashSet::new(), size);
    }

    /// Moves a cropped picture behind the part that shows.
    pub(crate) fn pull_picture(&mut self, origin: &Scene, id: &Name, by: Point) {
        let Some(before) = origin.get(id).cloned() else { return };
        let Some(image) = before.image() else { return };
        let Some(crop) = image.crop else { return };
        let by = by.turned(pt(0.0, 0.0), -before.angle);
        let (kx, ky) = (crop.width / before.width, crop.height / before.height);
        let place = |at: f64, by: f64, scale: f64, most: f64| (at - by * scale.signum()).clamp(0.0, most.max(0.0));
        let x = place(crop.x, by.x * kx, image.scale.0, crop.natural_width - crop.width);
        let y = place(crop.y, by.y * ky, image.scale.1, crop.natural_height - crop.height);
        self.scene.change(id, |one| {
            if let Some(crop) = one.image_mut().and_then(|image| image.crop.as_mut()) {
                (crop.x, crop.y) = (x, y);
            }
        });
    }

    pub(crate) fn finish_cropping(&mut self) {
        if self.cropping.take().is_some() {
            self.settle();
        }
    }

    pub(crate) fn begin_cropping(&mut self) {
        self.cropping = self.single().filter(|one| one.is_image() && !one.locked).map(|one| one.id.clone());
    }
}
