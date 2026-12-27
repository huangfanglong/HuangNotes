//! Light or dark, as chosen in the settings or by the system, and the accent.

use std::cell::Cell;

use huangnotes_base::Window;
use huangnotes_base::theme::{Accent, Theme};
use rune::{ColorScheme, Cx, Tx};

use crate::start::Themed;
use crate::state::settings::{Scheme, change, settings};

/// What the system says. Only a view is told, so it is noted there for the next frame.
#[derive(Default)]
pub struct System {
    dark: Cell<bool>,
    asked: Cell<Option<Scheme>>,
    /// What the settings say, before they have been read in full.
    first: Option<bool>,
    themed: Option<Themed>,
}

impl System {
    pub fn new(first: Option<bool>, themed: Option<Themed>) -> Self {
        Self { dark: Cell::new(first.unwrap_or_default()), first, themed, ..Self::default() }
    }
}

/// The colours before the library is open.
pub fn before(w: &Window, cx: &Cx<Window>) -> Theme {
    Theme::new(w.the::<System>().first.unwrap_or(cx.system_dark()), Accent::default())
}

/// Notes the colours of the system. While others are chosen it isn't asked, because the
/// window then says what was chosen.
pub fn see(w: &Window, cx: &Cx<Window>) {
    let system = w.the::<System>();
    if settings(w).theme == Scheme::System
        && system.asked.get() == Some(Scheme::System)
        && system.dark.replace(cx.system_dark()) != cx.system_dark()
    {
        cx.wake_at_unix(cx.unix_ms());
    }
}

/// Gives the window the colours that follow from the settings.
pub fn follow(w: &mut Window, tx: &mut Tx) -> bool {
    let (scheme, accent) = (settings(w).theme, settings(w).accent);
    let system = w.the::<System>();
    if system.asked.replace(Some(scheme)) != Some(scheme) {
        // What the system draws of the window follows as well.
        tx.set_color_scheme(match scheme {
            Scheme::System => ColorScheme::System,
            Scheme::Light => ColorScheme::Light,
            Scheme::Dark => ColorScheme::Dark,
        });
    }
    let dark = match scheme {
        Scheme::System => system.dark.get(),
        Scheme::Light => false,
        Scheme::Dark => true,
    };
    if (w.theme.dark, w.theme.accent_name) == (dark, accent) {
        return false;
    }
    if let Some(themed) = system.themed.as_ref().filter(|_| w.theme.dark != dark) {
        themed(dark);
    }
    w.theme = Theme::new(dark, accent);
    true
}

pub fn toggle(w: &mut Window) {
    let next = if w.theme.dark { Scheme::Light } else { Scheme::Dark };
    change(w, |all| all.theme = next);
}
