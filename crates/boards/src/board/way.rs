//! Where the arrow keys point, and how keys are told apart.

use huangnotes_base::ui::keys;
use rune::{Key, KeyEvent, Mods};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}

impl Way {
    pub fn of(key: &Key) -> Option<Self> {
        Some(match key {
            Key::Left => Self::Left,
            Key::Right => Self::Right,
            Key::Up => Self::Up,
            Key::Down => Self::Down,
            _ => return None,
        })
    }
}

/// Control, or Command on a Mac.
pub fn main_key(mods: Mods) -> bool {
    mods.cmd || (!keys::MAC && mods.ctrl)
}

/// Whether the key types this letter or sign, whatever is held besides.
pub fn is(event: &KeyEvent, name: &str) -> bool {
    keys::name(&event.key).is_some_and(|key| key == name)
}
