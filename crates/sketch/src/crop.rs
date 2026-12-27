//! Showing only a part of a picture, as `cropElement.ts` of Excalidraw 0.18 (MIT) does it.

use crate::element::{Crop, Element, Image};
use crate::handle::Handle;
use crate::math::{Bounds, NEAR, Point, pt};
use crate::resize::turned_start;
use crate::scene::Scene;

/// Less than this isn't left of a picture.
const LEAST: f64 = 10.0;

/// The size that the whole picture has.
pub fn whole_size(element: &Element) -> (f64, f64) {
    match element.image().and_then(|image| image.crop) {
        Some(crop) => {
            (element.width / (crop.width / crop.natural_width), element.height / (crop.height / crop.natural_height))
        }
        None => (element.width, element.height),
    }
}

/// Where the part that shows is in the whole picture as it is seen, so mirrored if it is.
fn seen_start(image: &Image, crop: &Crop) -> Point {
    let x = if image.scale.0 < 0.0 { crop.natural_width - crop.x - crop.width } else { crop.x };
    let y = if image.scale.1 < 0.0 { crop.natural_height - crop.y - crop.height } else { crop.y };
    pt(x, y)
}

/// The picture as if nothing had been cut off, in its place.
pub fn whole(element: &Element) -> Element {
    let mut out = element.clone();
    let Some(crop) = element.image().and_then(|image| image.crop) else { return out };
    let (width, height) = whole_size(element);
    let start = element.image().map_or(pt(0.0, 0.0), |image| seen_start(image, &crop));
    let from = element.at() - pt(start.x * width / crop.natural_width, start.y * height / crop.natural_height);
    let at = turned_start(from, (width, height), element.middle(), element.angle);
    (out.x, out.y, out.width, out.height) = (at.x, at.y, width, height);
    if let Some(image) = out.image_mut() {
        image.crop = None;
    }
    out
}

impl Scene {
    /// Drags a handle of a picture that is being cropped. `before` is what it was then, and
    /// `natural` how many pixels it has.
    pub fn crop(&mut self, before: &Element, natural: (f64, f64), handle: Handle, p: Point, ratio: Option<f64>) {
        let Some(image) = before.image() else { return };
        let (whole_w, whole_h) = whole_size(before);
        let (kx, ky) = (natural.0 / whole_w, natural.1 / whole_h);
        let old = image.crop.unwrap_or(Crop {
            x: 0.0,
            y: 0.0,
            width: natural.0,
            height: natural.1,
            natural_width: natural.0,
            natural_height: natural.1,
        });
        let start = pt(old.x / kx, old.y / ky);
        let p = p.turned(before.middle(), -before.angle);
        let around = before.frame_box();
        let mirrored = (image.scale.0 < 0.0, image.scale.1 < 0.0);
        let (w, h) = (before.width, before.height);
        let limit = |side: f64, most: f64| side.max(LEAST).min(most);
        // What is left of the picture to each side.
        let to_left = if mirrored.0 { whole_w - start.x } else { w + start.x };
        let to_right = if mirrored.0 { w + start.x } else { whole_w - start.x };
        let to_top = if mirrored.1 { whole_h - start.y } else { h + start.y };
        let to_bottom = if mirrored.1 { h + start.y } else { whole_h - start.y };
        let mut width = w;
        let mut height = h;
        let mut by = p - around.start();
        if handle.is_up() {
            height = limit(h - by.y, to_top);
        } else if handle.is_down() {
            by.y = p.y - around.y2;
            height = limit(h + by.y, to_bottom);
        }
        if handle.is_right() {
            by.x = p.x - around.x2;
            width = limit(w + by.x, to_right);
        } else if handle.is_left() {
            width = limit(w - by.x, to_left);
        }
        if let Some(ratio) = ratio {
            let most_w = if handle.is_left() { to_left } else { to_right };
            let most_h = if handle.is_up() { to_top } else { to_bottom };
            let by_width = match handle {
                Handle::E | Handle::W => true,
                Handle::N | Handle::S => false,
                Handle::Ne => by.x > -by.y,
                Handle::Nw => by.x < by.y,
                Handle::Se => by.x > by.y,
                _ => -by.x > by.y,
            };
            // A side takes from both ends of the other one.
            let most_w =
                if handle.is_corner() { most_w } else { 2.0 * (start.x + w / 2.0).min(whole_w - start.x - w / 2.0) };
            let most_h =
                if handle.is_corner() { most_h } else { 2.0 * (start.y + h / 2.0).min(whole_h - start.y - h / 2.0) };
            if by_width {
                height = limit(width / ratio, most_h);
                width = height * ratio;
            } else {
                width = limit(height * ratio, most_w);
                height = width / ratio;
            }
        }
        let mut crop = Crop { width: width * kx, height: height * ky, ..old };
        if (handle.is_up() && !mirrored.1) || (handle.is_down() && mirrored.1) {
            crop.y += old.height - crop.height;
        }
        if (handle.is_right() && mirrored.0) || (handle.is_left() && !mirrored.0) {
            crop.x += old.width - crop.width;
        }
        if ratio.is_some() {
            match handle {
                Handle::N | Handle::S => crop.x += (old.width - crop.width) / 2.0,
                Handle::E | Handle::W => crop.y += (old.height - crop.height) / 2.0,
                _ => {}
            }
        }
        let Bounds { x1, y1, x2, y2 } = around;
        let mut from = match handle {
            Handle::N | Handle::W | Handle::Nw => pt(x2 - width, y2 - height),
            Handle::Ne => pt(x1, y2 - height),
            Handle::Sw => pt(x2 - width, y1),
            _ => pt(x1, y1),
        };
        if ratio.is_some() {
            match handle {
                Handle::N | Handle::S => from.x = around.center().x - width / 2.0,
                Handle::E | Handle::W => from.y = around.center().y - height / 2.0,
                _ => {}
            }
        }
        let at = turned_start(from, (width, height), around.center(), before.angle);
        let is_whole =
            (crop.width - crop.natural_width).abs() < NEAR && (crop.height - crop.natural_height).abs() < NEAR;
        self.change(&before.id, |one| {
            (one.x, one.y, one.width, one.height) = (at.x, at.y, width, height);
            if let Some(image) = one.image_mut() {
                image.crop = (!is_whole).then_some(crop);
            }
        });
    }
}
