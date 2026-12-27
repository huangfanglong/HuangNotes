//! Where the window was, for the next start.

use std::path::PathBuf;

use huangnotes_base::Window;
use huangnotes_base::tasks::{Timer, ms};
use rune::{Tx, WindowPlacement};
use serde::{Deserialize, Serialize};

use crate::scrap::whole;

/// In the pixels of the screen, as the window is when it isn't maximised.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Saved {
    position: (i32, i32),
    size: (u32, u32),
    scale: f64,
    maximized: bool,
}

pub struct Placement {
    file: PathBuf,
    saved: Option<Saved>,
    later: Timer,
}

impl Placement {
    pub fn read(file: PathBuf) -> Self {
        let saved = std::fs::read_to_string(&file).ok().and_then(|text| serde_json::from_str(&text).ok());
        // Something that no window can be was written by nobody.
        let sane = |saved: &Saved| saved.size.0 > 0 && saved.size.1 > 0 && (0.5..=8.0).contains(&saved.scale);
        Self { file, saved: saved.filter(sane), later: Timer::default() }
    }

    pub fn saved(&self) -> Option<WindowPlacement> {
        self.saved.map(|Saved { position, size, scale, maximized }| WindowPlacement {
            position,
            content_position: position,
            content_size: size,
            scale,
            maximized,
            restore: maximized.then_some((position, size)),
            ..WindowPlacement::default()
        })
    }

    /// In points. A window that fills the screen says itself how large it is.
    pub fn size(&self) -> Option<(f32, f32)> {
        let Saved { size, scale, .. } = self.saved?;
        Some(((f64::from(size.0) / scale) as f32, (f64::from(size.1) / scale) as f32))
    }

    /// What there is to store of a place. In full screen the window isn't anywhere.
    fn note(&mut self, now: &WindowPlacement) -> bool {
        if now.full_screen || now.minimized {
            return false;
        }
        let (position, size) = match now.restore {
            Some(restore) if now.maximized => restore,
            _ => (now.position, now.content_size),
        };
        let saved = Some(Saved { position, size, scale: now.scale, maximized: now.maximized });
        std::mem::replace(&mut self.saved, saved) != saved
    }
}

/// Stores a new place once the window has come to rest.
pub fn on_placement(w: &mut Window, now: WindowPlacement, _: &mut Tx) -> bool {
    let placement = w.the_mut::<Placement>();
    if placement.note(&now)
        && let Some(text) = placement.saved.and_then(|saved| serde_json::to_string(&saved).ok())
    {
        let file = placement.file.clone();
        placement.later.set(ms(400), async move {
            if let Err(e) = whole(&file, &text) {
                tracing::warn!("the place of the window couldn't be stored: {e}");
            }
        });
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(position: (i32, i32), size: (u32, u32)) -> WindowPlacement {
        WindowPlacement { position, content_size: size, scale: 1.5, ..WindowPlacement::default() }
    }

    #[test]
    fn a_maximised_window_keeps_the_place_it_goes_back_to() {
        let dir = tempfile::tempdir().unwrap();
        let mut placement = Placement::read(dir.path().join("window.json"));
        assert!(placement.saved().is_none());
        assert!(placement.note(&at((100, 80), (1500, 900))) && !placement.note(&at((100, 80), (1500, 900))));
        let large =
            WindowPlacement { maximized: true, restore: Some(((100, 80), (1500, 900))), ..at((0, 0), (2560, 1400)) };
        assert!(placement.note(&large));
        let saved = placement.saved().unwrap();
        assert_eq!(
            (saved.maximized, saved.restore, placement.size()),
            (true, Some(((100, 80), (1500, 900))), Some((1000.0, 600.0)))
        );
        // Neither full screen nor the taskbar is a place.
        assert!(!placement.note(&WindowPlacement { full_screen: true, ..at((0, 0), (2560, 1440)) }));
        assert!(!placement.note(&WindowPlacement { minimized: true, ..at((-32000, -32000), (1, 1)) }));
    }

    #[test]
    fn a_file_without_sense_is_no_place() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("window.json");
        for text in ["", "{}", r#"{"position":[0,0],"size":[0,0],"scale":1,"maximized":false}"#] {
            std::fs::write(&file, text).unwrap();
            assert!(Placement::read(file.clone()).saved().is_none(), "{text}");
        }
    }
}
