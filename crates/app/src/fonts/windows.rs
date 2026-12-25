//! Fonts as DirectWrite knows them.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use huangnotes_core::FontSource;
use windows::Win32::Graphics::DirectWrite::*;
use windows::core::{BOOL, Error, HSTRING, Interface, Result, w};

use super::{Installed, Style, loose, sans, scale};

pub fn list() -> Vec<Installed> {
    let Ok(fonts) = collection() else { return Vec::new() };
    let count = unsafe { fonts.GetFontFamilyCount() };
    // One that can't be read is no reason to hide the others.
    (0..count).filter_map(|i| describe(&unsafe { fonts.GetFontFamily(i) }.ok()?).ok()?).collect()
}

pub fn styles(name: &str) -> Vec<Style> {
    find(name).unwrap_or_default()
}

fn collection() -> Result<IDWriteFontCollection> {
    unsafe {
        let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let mut found = None;
        // Also those installed while the app was running.
        factory.GetSystemFontCollection(&mut found, true)?;
        found.ok_or_else(Error::empty)
    }
}

/// `None` for fonts of signs.
fn describe(family: &IDWriteFontFamily) -> Result<Option<Installed>> {
    unsafe {
        let font = family.GetFirstMatchingFont(
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
        )?;
        let has = |letter: char| font.HasCharacter(letter as u32).is_ok_and(BOOL::as_bool);
        if font.IsSymbolFont().as_bool() || !has('a') {
            return Ok(None);
        }
        let mut size = DWRITE_FONT_METRICS::default();
        font.GetMetrics(&mut size);
        let (name, native) = names(family)?;
        let scale = scale(f64::from(size.xHeight) / f64::from(size.designUnitsPerEm.max(1)));
        let class = font.cast::<IDWriteFont1>()?.GetPanose().values;
        let sans = sans(class[0], class[1]);
        Ok(Some(Installed { name, native, scale, sans, loose: loose(has) }))
    }
}

/// The English name, which every page understands, and the one in its script.
fn names(family: &IDWriteFontFamily) -> Result<(String, Option<String>)> {
    unsafe {
        let names = family.GetFamilyNames()?;
        let read = |at: u32| -> Result<String> {
            let mut text = vec![0; names.GetStringLength(at)? as usize + 1];
            names.GetString(at, &mut text)?;
            Ok(String::from_utf16_lossy(&text[..text.len() - 1]))
        };
        let (mut at, mut found) = (0, BOOL(0));
        names.FindLocaleName(w!("en-us"), &mut at, &mut found)?;
        let name = read(if found.as_bool() { at } else { 0 })?;
        let native = (0..names.GetCount()).filter_map(|i| read(i).ok()).find(|n| !n.is_ascii() && *n != name);
        Ok((name, native))
    }
}

fn find(name: &str) -> Result<Vec<Style>> {
    unsafe {
        let fonts = collection()?;
        let (mut at, mut found) = (0, BOOL(0));
        fonts.FindFamilyName(&HSTRING::from(name), &mut at, &mut found)?;
        if !found.as_bool() {
            return Ok(Vec::new());
        }
        let family = fonts.GetFontFamily(at)?;
        let mut out = Vec::new();
        for i in 0..family.GetFontCount() {
            let font = family.GetFont(i)?;
            // Windows makes up a bold or an italic for fonts that have none.
            if font.GetSimulations() != DWRITE_FONT_SIMULATIONS_NONE {
                continue;
            }
            let face = font.CreateFontFace()?;
            let source = FontSource {
                path: path(&face)?,
                index: face.GetIndex(),
                weight: font.GetWeight().0 as u16,
                italic: font.GetStyle() != DWRITE_FONT_STYLE_NORMAL,
            };
            out.push(Style { source, width: font.GetStretch().0 });
        }
        Ok(out)
    }
}

fn path(face: &IDWriteFontFace) -> Result<PathBuf> {
    unsafe {
        let mut count = 1;
        let mut file = None;
        face.GetFiles(&mut count, Some(&mut file))?;
        let file: IDWriteFontFile = file.ok_or_else(Error::empty)?;
        let (mut key, mut size) = (std::ptr::null_mut(), 0);
        file.GetReferenceKey(&mut key, &mut size)?;
        let loader: IDWriteLocalFontFileLoader = file.GetLoader()?.cast()?;
        let mut path = vec![0; loader.GetFilePathLengthFromKey(key, size)? as usize + 1];
        loader.GetFilePathFromKey(key, size, &mut path)?;
        Ok(OsString::from_wide(&path[..path.len() - 1]).into())
    }
}
