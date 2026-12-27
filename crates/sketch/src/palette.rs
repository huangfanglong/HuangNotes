//! The colours that Excalidraw 0.18 (MIT) offers, which are from Open Color.

/// Five shades of a colour, from the faintest on.
pub struct Shades {
    pub name: &'static str,
    pub all: [&'static str; 5],
}

const fn shades(name: &'static str, all: [&'static str; 5]) -> Shades {
    Shades { name, all }
}

pub const SHADES: [Shades; 12] = [
    shades("Grey", ["#f8f9fa", "#e9ecef", "#ced4da", "#868e96", "#343a40"]),
    shades("Bronze", ["#f8f1ee", "#eaddd7", "#d2bab0", "#a18072", "#846358"]),
    shades("Cyan", ["#e3fafc", "#99e9f2", "#3bc9db", "#15aabf", "#0c8599"]),
    shades("Blue", ["#e7f5ff", "#a5d8ff", "#4dabf7", "#228be6", "#1971c2"]),
    shades("Violet", ["#f3f0ff", "#d0bfff", "#9775fa", "#7950f2", "#6741d9"]),
    shades("Purple", ["#f8f0fc", "#eebefa", "#da77f2", "#be4bdb", "#9c36b5"]),
    shades("Pink", ["#fff0f6", "#fcc2d7", "#f783ac", "#e64980", "#c2255c"]),
    shades("Green", ["#ebfbee", "#b2f2bb", "#69db7c", "#40c057", "#2f9e44"]),
    shades("Teal", ["#e6fcf5", "#96f2d7", "#38d9a9", "#12b886", "#099268"]),
    shades("Yellow", ["#fff9db", "#ffec99", "#ffd43b", "#fab005", "#f08c00"]),
    shades("Orange", ["#fff4e6", "#ffd8a8", "#ffa94d", "#fd7e14", "#e8590c"]),
    shades("Red", ["#fff5f5", "#ffc9c9", "#ff8787", "#fa5252", "#e03131"]),
];

/// In the panel itself, for lines, for what is between them, and for the canvas.
pub const STROKES: [(&str, &str); 5] =
    [("Black", "#1e1e1e"), ("Red", "#e03131"), ("Green", "#2f9e44"), ("Blue", "#1971c2"), ("Yellow", "#f08c00")];
pub const BACKGROUNDS: [(&str, &str); 5] =
    [("None", "transparent"), ("Red", "#ffc9c9"), ("Green", "#b2f2bb"), ("Blue", "#a5d8ff"), ("Yellow", "#ffec99")];
pub const CANVAS: [(&str, &str); 6] = [
    ("The page", "transparent"),
    ("White", "#ffffff"),
    ("Grey", "#f8f9fa"),
    ("Blue", "#f5faff"),
    ("Yellow", "#fffce8"),
    ("Bronze", "#fdf8f6"),
];

/// The colour with this name, and which shade of it.
pub fn find(colour: &str) -> Option<(&'static Shades, usize)> {
    SHADES.iter().find_map(|one| Some((one, one.all.iter().position(|shade| shade.eq_ignore_ascii_case(colour))?)))
}
