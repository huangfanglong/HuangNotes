//! Files of Excalidraw, and pictures that have the drawing in them that they show, as
//! `data/image.ts` and `data/encode.ts` of Excalidraw 0.18 (MIT) make them.

use serde_json::{Value, json};

use crate::base64;

const MIME: &str = "application/vnd.excalidraw+json";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
/// Nothing that was drawn by hand is larger than this.
const LARGEST: usize = 256 << 20;

/// Every byte as the letter with its number.
fn letters(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| char::from(*byte)).collect()
}

fn bytes(letters: &str) -> Option<Vec<u8>> {
    letters.chars().map(|c| u8::try_from(u32::from(c)).ok()).collect()
}

fn is_scene(value: &Value) -> bool {
    let named = value.get("type").is_some_and(|name| name == "excalidraw");
    named && value.get("elements").is_none_or(Value::is_array)
}

fn encode(scene: &Value) -> String {
    let packed = rune_deflate::compress_zlib(scene.to_string().as_bytes(), 6);
    json!({ "version": "1", "encoding": "bstring", "compressed": true, "encoded": letters(&packed) }).to_string()
}

fn decode(text: &str) -> Option<Value> {
    let value: Value = serde_json::from_str(text).ok()?;
    let Some(encoded) = value.get("encoded") else { return Some(value).filter(is_scene) };
    let mut plain = bytes(encoded.as_str()?)?;
    if value.get("compressed").is_some_and(|packed| packed == true) {
        plain = rune_deflate::decompress_zlib_limit(&plain, LARGEST).ok()?;
    }
    serde_json::from_slice(&plain).ok().filter(is_scene)
}

/// A part of a PNG file: its name, what is in it, and where it begins.
type Chunk<'a> = (&'a [u8], &'a [u8], usize);

fn chunks(png: &[u8]) -> Option<Vec<Chunk<'_>>> {
    let mut at = PNG.len();
    let mut out = Vec::new();
    png.starts_with(PNG).then_some(())?;
    while at < png.len() {
        let length = u32::from_be_bytes(png.get(at..at + 4)?.try_into().ok()?) as usize;
        let (name, data) = (png.get(at + 4..at + 8)?, png.get(at + 8..(at + 8).checked_add(length)?)?);
        out.push((name, data, at));
        at += length + 12;
    }
    Some(out)
}

fn from_png(png: &[u8]) -> Option<Value> {
    let all = chunks(png)?;
    let (_, data, _) = all.iter().find(|(name, ..)| *name == b"tEXt")?;
    let end = data.iter().position(|byte| *byte == 0)?;
    if &data[..end] != MIME.as_bytes() {
        return None;
    }
    decode(&letters(&data[end + 1..]))
}

fn from_svg(svg: &str) -> Option<Value> {
    svg.contains(&format!("payload-type:{MIME}")).then_some(())?;
    let (_, rest) = svg.split_once("<!-- payload-start -->")?;
    let (payload, _) = rest.split_once("<!-- payload-end -->")?;
    let plain = base64::decode(payload.trim())?;
    let second = svg.split_once("<!-- payload-version:").is_some_and(|(_, rest)| !rest.starts_with("1 "));
    if second { decode(&letters(&plain)) } else { decode(std::str::from_utf8(&plain).ok()?) }
}

/// The drawing that a file is, or has in it.
pub fn scene_of(file: &[u8]) -> Option<Value> {
    if file.starts_with(PNG) {
        return from_png(file);
    }
    let text = std::str::from_utf8(file).ok()?;
    from_svg(text).or_else(|| serde_json::from_str(text).ok().filter(is_scene))
}

pub fn into_svg(svg: &str, scene: &Value) -> String {
    let payload = base64::encode(&bytes(&encode(scene)).unwrap_or_default());
    let payload = format!(
        "<metadata><!-- payload-type:{MIME} --><!-- payload-version:2 --><!-- payload-start -->{payload}<!-- payload-end --></metadata>"
    );
    svg.replacen("<metadata></metadata>", &payload, 1)
}

pub fn into_png(png: &[u8], scene: &Value) -> Option<Vec<u8>> {
    let (_, _, end) = *chunks(png)?.last()?;
    let mut data = [b"tEXt", MIME.as_bytes(), b"\0"].concat();
    data.extend(bytes(&encode(scene))?);
    let mut out = png[..end].to_vec();
    out.extend(u32::try_from(data.len() - 4).ok()?.to_be_bytes());
    out.extend(&data);
    out.extend(rune_deflate::crc32(&data).to_be_bytes());
    out.extend(&png[end..]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_comes_back_out_of_its_picture() {
        let scene = json!({ "type": "excalidraw", "elements": [{ "id": "a", "text": "Quay – 码头" }] });
        let png = rune::encode_png_rgba8(1, 1, &[1, 2, 3, 255]).unwrap();
        assert_eq!(scene_of(&png), None);
        let with = into_png(&png, &scene).unwrap();
        assert_eq!(scene_of(&with), Some(scene.clone()));
        let svg = into_svg("<svg><!-- svg-source:excalidraw --><metadata></metadata></svg>", &scene);
        assert_eq!(scene_of(svg.as_bytes()), Some(scene.clone()));
        assert_eq!(scene_of(scene.to_string().as_bytes()), Some(scene));
        for other in ["<svg></svg>", "{}", "[1]", "", "{\"type\":\"excalidrawlib\"}"] {
            assert_eq!(scene_of(other.as_bytes()), None);
        }
    }
}
