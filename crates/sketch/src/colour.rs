//! Colours as CSS writes them, and what they become in the dark.

use rune::Color;

/// Red, green, blue and opacity from 0 to 1, as they are in CSS.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba(pub [f32; 4]);

/// In the order of their names, to be found by halving.
#[rustfmt::skip]
static NAMES: [(&str, u32); 148] = [
    ("aliceblue", 0xf0f8ff), ("antiquewhite", 0xfaebd7), ("aqua", 0x00ffff), ("aquamarine", 0x7fffd4),
    ("azure", 0xf0ffff), ("beige", 0xf5f5dc), ("bisque", 0xffe4c4), ("black", 0x000000),
    ("blanchedalmond", 0xffebcd), ("blue", 0x0000ff), ("blueviolet", 0x8a2be2), ("brown", 0xa52a2a),
    ("burlywood", 0xdeb887), ("cadetblue", 0x5f9ea0), ("chartreuse", 0x7fff00), ("chocolate", 0xd2691e),
    ("coral", 0xff7f50), ("cornflowerblue", 0x6495ed), ("cornsilk", 0xfff8dc), ("crimson", 0xdc143c),
    ("cyan", 0x00ffff), ("darkblue", 0x00008b), ("darkcyan", 0x008b8b), ("darkgoldenrod", 0xb8860b),
    ("darkgray", 0xa9a9a9), ("darkgreen", 0x006400), ("darkgrey", 0xa9a9a9), ("darkkhaki", 0xbdb76b),
    ("darkmagenta", 0x8b008b), ("darkolivegreen", 0x556b2f), ("darkorange", 0xff8c00), ("darkorchid", 0x9932cc),
    ("darkred", 0x8b0000), ("darksalmon", 0xe9967a), ("darkseagreen", 0x8fbc8f), ("darkslateblue", 0x483d8b),
    ("darkslategray", 0x2f4f4f), ("darkslategrey", 0x2f4f4f), ("darkturquoise", 0x00ced1), ("darkviolet", 0x9400d3),
    ("deeppink", 0xff1493), ("deepskyblue", 0x00bfff), ("dimgray", 0x696969), ("dimgrey", 0x696969),
    ("dodgerblue", 0x1e90ff), ("firebrick", 0xb22222), ("floralwhite", 0xfffaf0), ("forestgreen", 0x228b22),
    ("fuchsia", 0xff00ff), ("gainsboro", 0xdcdcdc), ("ghostwhite", 0xf8f8ff), ("gold", 0xffd700),
    ("goldenrod", 0xdaa520), ("gray", 0x808080), ("green", 0x008000), ("greenyellow", 0xadff2f), ("grey", 0x808080),
    ("honeydew", 0xf0fff0), ("hotpink", 0xff69b4), ("indianred", 0xcd5c5c), ("indigo", 0x4b0082),
    ("ivory", 0xfffff0), ("khaki", 0xf0e68c), ("lavender", 0xe6e6fa), ("lavenderblush", 0xfff0f5),
    ("lawngreen", 0x7cfc00), ("lemonchiffon", 0xfffacd), ("lightblue", 0xadd8e6), ("lightcoral", 0xf08080),
    ("lightcyan", 0xe0ffff), ("lightgoldenrodyellow", 0xfafad2), ("lightgray", 0xd3d3d3), ("lightgreen", 0x90ee90),
    ("lightgrey", 0xd3d3d3), ("lightpink", 0xffb6c1), ("lightsalmon", 0xffa07a), ("lightseagreen", 0x20b2aa),
    ("lightskyblue", 0x87cefa), ("lightslategray", 0x778899), ("lightslategrey", 0x778899),
    ("lightsteelblue", 0xb0c4de), ("lightyellow", 0xffffe0), ("lime", 0x00ff00), ("limegreen", 0x32cd32),
    ("linen", 0xfaf0e6), ("magenta", 0xff00ff), ("maroon", 0x800000), ("mediumaquamarine", 0x66cdaa),
    ("mediumblue", 0x0000cd), ("mediumorchid", 0xba55d3), ("mediumpurple", 0x9370db), ("mediumseagreen", 0x3cb371),
    ("mediumslateblue", 0x7b68ee), ("mediumspringgreen", 0x00fa9a), ("mediumturquoise", 0x48d1cc),
    ("mediumvioletred", 0xc71585), ("midnightblue", 0x191970), ("mintcream", 0xf5fffa), ("mistyrose", 0xffe4e1),
    ("moccasin", 0xffe4b5), ("navajowhite", 0xffdead), ("navy", 0x000080), ("oldlace", 0xfdf5e6),
    ("olive", 0x808000), ("olivedrab", 0x6b8e23), ("orange", 0xffa500), ("orangered", 0xff4500),
    ("orchid", 0xda70d6), ("palegoldenrod", 0xeee8aa), ("palegreen", 0x98fb98), ("paleturquoise", 0xafeeee),
    ("palevioletred", 0xdb7093), ("papayawhip", 0xffefd5), ("peachpuff", 0xffdab9), ("peru", 0xcd853f),
    ("pink", 0xffc0cb), ("plum", 0xdda0dd), ("powderblue", 0xb0e0e6), ("purple", 0x800080),
    ("rebeccapurple", 0x663399), ("red", 0xff0000), ("rosybrown", 0xbc8f8f), ("royalblue", 0x4169e1),
    ("saddlebrown", 0x8b4513), ("salmon", 0xfa8072), ("sandybrown", 0xf4a460), ("seagreen", 0x2e8b57),
    ("seashell", 0xfff5ee), ("sienna", 0xa0522d), ("silver", 0xc0c0c0), ("skyblue", 0x87ceeb),
    ("slateblue", 0x6a5acd), ("slategray", 0x708090), ("slategrey", 0x708090), ("snow", 0xfffafa),
    ("springgreen", 0x00ff7f), ("steelblue", 0x4682b4), ("tan", 0xd2b48c), ("teal", 0x008080), ("thistle", 0xd8bfd8),
    ("tomato", 0xff6347), ("turquoise", 0x40e0d0), ("violet", 0xee82ee), ("wheat", 0xf5deb3), ("white", 0xffffff),
    ("whitesmoke", 0xf5f5f5), ("yellow", 0xffff00), ("yellowgreen", 0x9acd32),
];

fn hex(digits: &str) -> Option<Rgba> {
    if !digits.is_ascii() {
        return None;
    }
    let value = |part: &str| u8::from_str_radix(part, 16).ok();
    let pair = |at: usize| value(digits.get(at..at + 2)?);
    let single = |at: usize| Some(value(digits.get(at..=at)?)? * 17);
    let [r, g, b, a] = match digits.len() {
        3 => [single(0)?, single(1)?, single(2)?, 255],
        4 => [single(0)?, single(1)?, single(2)?, single(3)?],
        6 => [pair(0)?, pair(2)?, pair(4)?, 255],
        8 => [pair(0)?, pair(2)?, pair(4)?, pair(6)?],
        _ => return None,
    };
    Some(Rgba([r, g, b, a].map(|part| f32::from(part) / 255.0)))
}

/// `rgb(..)` and `hsl(..)` with commas or spaces.
fn function(text: &str) -> Option<Rgba> {
    let (name, rest) = text.split_once('(')?;
    let parts: Vec<&str> =
        rest.strip_suffix(')')?.split([',', ' ', '/']).map(str::trim).filter(|part| !part.is_empty()).collect();
    let number = |part: &str, whole: f32| match part.strip_suffix('%') {
        Some(percent) => percent.parse::<f32>().ok().map(|n| n / 100.0),
        None => part.trim_end_matches("deg").parse::<f32>().ok().map(|n| n / whole),
    };
    let alpha = parts.get(3).map_or(Some(1.0), |part| number(part, 1.0))?;
    let [a, b, c] = parts.get(..3)?.try_into().ok()?;
    let rgb = match name.trim() {
        "rgb" | "rgba" => [number(a, 255.0)?, number(b, 255.0)?, number(c, 255.0)?],
        "hsl" | "hsla" => {
            let (h, s, l) = (number(a, 360.0)?.rem_euclid(1.0) * 12.0, number(b, 100.0)?, number(c, 100.0)?);
            let far = s * l.min(1.0 - l);
            [0.0, 8.0, 4.0].map(|n| {
                let k = (n + h) % 12.0;
                l - far * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
            })
        }
        _ => return None,
    };
    let all = [rgb[0], rgb[1], rgb[2], alpha];
    all.iter().all(|part| part.is_finite()).then(|| Rgba(all.map(|part| part.clamp(0.0, 1.0))))
}

/// Nothing for what isn't a colour.
pub fn parse(text: &str) -> Option<Rgba> {
    let text = text.trim().to_ascii_lowercase();
    if text == "transparent" {
        return Some(Rgba([0.0; 4]));
    }
    if let Some(digits) = text.strip_prefix('#') {
        return hex(digits);
    }
    if let Ok(at) = NAMES.binary_search_by(|(name, _)| (*name).cmp(&text)) {
        let part = |shift: u32| (NAMES[at].1 >> shift & 0xff) as f32 / 255.0;
        return Some(Rgba([part(16), part(8), part(0), 1.0]));
    }
    function(&text)
}

/// `hue-rotate(180deg)`. Twice it is nothing.
fn opposite([r, g, b]: [f32; 3]) -> [f32; 3] {
    [-0.574 * r + 1.43 * g + 0.144 * b, 0.426 * r + 0.43 * g + 0.144 * b, 0.426 * r + 1.43 * g - 0.856 * b]
}

impl Rgba {
    /// What Excalidraw makes of all colours in the dark: `invert(93%) hue-rotate(180deg)`.
    /// Light and dark change places and the hue stays.
    pub fn dark(self) -> Self {
        let Self([r, g, b, a]) = self;
        let [r, g, b] = opposite([r, g, b].map(|part| 0.93 - 0.86 * part)).map(|part| part.clamp(0.0, 1.0));
        Self([r, g, b, a])
    }

    /// The colour that shows like this in the dark, or the nearest one.
    pub fn before_dark(self) -> Self {
        let Self([r, g, b, a]) = self;
        let [r, g, b] = opposite([r, g, b]).map(|part| ((0.93 - part) / 0.86).clamp(0.0, 1.0));
        Self([r, g, b, a])
    }

    /// As a number, without how much can be seen through it.
    pub fn hex(self) -> String {
        let [r, g, b, _] = self.0.map(|part| (part * 255.0).round() as u8);
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    pub fn alpha(&self) -> f32 {
        self.0[3]
    }

    pub fn solid(self) -> Self {
        let Self([r, g, b, _]) = self;
        Self([r, g, b, 1.0])
    }

    pub fn color(self) -> Color {
        let [r, g, b, a] = self.0;
        let light = |part: f32| if part <= 0.04045 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) };
        Color { r: light(r), g: light(g), b: light(b), a }
    }
}

/// How a colour of a sketch shows. One that nobody understands shows as black, as in a browser.
pub fn shown(text: &str, dark: bool) -> Rgba {
    let colour = parse(text).unwrap_or(Rgba([0.0, 0.0, 0.0, 1.0]));
    if dark { colour.dark() } else { colour }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(text: &str) -> Option<[u8; 4]> {
        parse(text).map(|colour| colour.0.map(|part| (part * 255.0).round() as u8))
    }

    #[test]
    fn colours_are_read_as_css_writes_them() {
        assert!(NAMES.is_sorted_by_key(|(name, _)| *name));
        assert_eq!(bytes("#1971c2"), Some([0x19, 0x71, 0xc2, 255]));
        assert_eq!(bytes("#bbb"), Some([0xbb, 0xbb, 0xbb, 255]));
        assert_eq!(bytes("#1971c280"), Some([0x19, 0x71, 0xc2, 0x80]));
        assert_eq!(bytes("RebeccaPurple"), Some([102, 51, 153, 255]));
        assert_eq!(bytes("rgb(1, 2, 3)"), Some([1, 2, 3, 255]));
        assert_eq!(bytes("rgba(0 0 200 / 4%)"), Some([0, 0, 200, 10]));
        assert_eq!(bytes("hsl(120, 100%, 25%)"), Some([0, 128, 0, 255]));
        assert_eq!(bytes("transparent"), Some([0; 4]));
        for wrong in ["", "#12", "#ggg", "nice", "rgb(1,2)", "url(#x)", "#ééé"] {
            assert_eq!(bytes(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_colour_is_found_by_how_it_shows_in_the_dark() {
        for name in ["#1971c2", "#e03131", "#2f9e44", "#ffec99", "#868e96", "#343a40"] {
            let shown = parse(name).unwrap().dark();
            let off = |a: Rgba, b: Rgba| a.0.iter().zip(b.0).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(off(shown.before_dark().dark(), shown) < 0.02, "{name}");
        }
        assert_eq!(parse("#1971c2").unwrap().hex(), "#1971c2");
    }

    #[test]
    fn light_and_dark_change_places() {
        let dark = |text: &str| parse(text).unwrap().dark().0.map(|part| (part * 255.0).round() as u8);
        // As a browser shows them.
        assert_eq!(dark("#ffffff"), [18, 18, 18, 255]);
        assert_eq!(dark("#000000"), [237, 237, 237, 255]);
        let [r, g, b, _] = dark("#1971c2");
        assert!(b > r && b > g, "it stays blue: {r} {g} {b}");
    }
}
