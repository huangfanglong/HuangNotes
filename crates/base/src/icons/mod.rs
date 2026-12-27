//! Icons by their names in Phosphor. `scripts/icons.txt` lists those in use.

mod shapes;

use rune::{Color, El, Icon, icon};

/// The drawing of a name; an unknown one is an ordinary page.
pub fn shape(name: &str) -> &'static Icon {
    let find =
        |name: &str| shapes::SHAPES.binary_search_by(|icon| icon.name.cmp(name)).ok().map(|at| &shapes::SHAPES[at]);
    find(name).or_else(|| find("file-text")).expect("the page is among them")
}

pub fn glyph(name: &str, size: f32, color: Color) -> El {
    icon(shape(name), size).color(color)
}

/// Icons a writer can give a note.
pub const NOTE_ICONS: [&str; 80] = [
    "user",
    "users",
    "users-three",
    "baby",
    "crown",
    "mask-happy",
    "ghost",
    "skull",
    "heart",
    "heart-break",
    "map-pin",
    "map-trifold",
    "compass",
    "house",
    "house-line",
    "buildings",
    "castle-turret",
    "church",
    "warehouse",
    "tent",
    "mountains",
    "island",
    "tree",
    "tree-evergreen",
    "flower",
    "leaf",
    "paw-print",
    "horse",
    "bird",
    "fish",
    "sword",
    "shield",
    "knife",
    "key",
    "diamond",
    "scroll",
    "feather",
    "envelope",
    "lamp",
    "campfire",
    "flame",
    "drop",
    "snowflake",
    "sun",
    "moon",
    "moon-stars",
    "star",
    "sparkle",
    "lightning",
    "boat",
    "sailboat",
    "train",
    "car",
    "airplane-tilt",
    "rocket",
    "planet",
    "clock",
    "hourglass",
    "bell",
    "music-notes",
    "camera",
    "flask",
    "atom",
    "dna",
    "pill",
    "gavel",
    "scales",
    "coins",
    "briefcase",
    "graduation-cap",
    "wine",
    "fork-knife",
    "puzzle-piece",
    "archive",
    "bookmark-simple",
    "lightbulb",
    "flag",
    "tag",
    "folder",
    "note",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_can_be_found() {
        assert!(shapes::SHAPES.is_sorted_by_key(|icon| icon.name));
        for name in NOTE_ICONS {
            assert_eq!(shape(name).name, name);
        }
        assert_eq!(shape("no such icon").name, "file-text");
    }
}
