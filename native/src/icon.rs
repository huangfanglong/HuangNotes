//! The icon of the window, in the size in which Windows shows it.
//!
//! Rune gives the window one large picture, and what the taskbar makes of that is a tangle:
//! the character needs its strokes on whole pixels. So whoever asks for the icon gets the
//! picture that was drawn for that size.

use std::cell::RefCell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

thread_local! {
    /// Those that were asked for, and their sizes. They are few and stay until the app ends.
    static PICTURES: RefCell<Vec<(i32, HICON)>> = const { RefCell::new(Vec::new()) };
}

/// The one in `icon.ico` whose size is nearest, in this size.
fn picture(size: i32) -> Option<HICON> {
    PICTURES.with_borrow_mut(|pictures| {
        if let Some((_, icon)) = pictures.iter().find(|(of, _)| *of == size) {
            return Some(*icon);
        }
        let name = PCWSTR(std::ptr::without_provenance(1));
        let icon = unsafe {
            let program = GetModuleHandleW(None).ok()?;
            LoadImageW(Some(program.into()), name, IMAGE_ICON, size, size, LR_DEFAULTCOLOR).ok()?
        };
        pictures.push((size, HICON(icon.0)));
        Some(HICON(icon.0))
    })
}

/// In pixels: the taskbar shows it 24 points large, a title 16.
fn size(which: u32, dpi: u32) -> i32 {
    let points = if which == ICON_BIG { 24 } else { 16 };
    (points * dpi / 96) as i32
}

/// The answer to `WM_GETICON`. The taskbar of each screen says for which scale it asks.
pub fn asked(hwnd: HWND, which: WPARAM, dpi: LPARAM) -> Option<LRESULT> {
    let dpi = u32::try_from(dpi.0).ok().filter(|dpi| *dpi > 0).unwrap_or_else(|| unsafe { GetDpiForWindow(hwnd) });
    picture(size(which.0 as u32, dpi)).map(|icon| LRESULT(icon.0 as isize))
}

/// Lets the taskbar ask again. It may have done so before there was an answer.
pub fn attach(hwnd: HWND) {
    for which in [ICON_SMALL, ICON_BIG] {
        let which = WPARAM(which as usize);
        if let Some(icon) = asked(hwnd, which, LPARAM(0)) {
            unsafe { SendMessageW(hwnd, WM_SETICON, Some(which), Some(LPARAM(icon.0))) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usual_scales_have_pictures_of_their_own() {
        let file = include_bytes!("../icon.ico");
        let drawn: Vec<i32> = file[6..].chunks(16).take(file[4].into()).map(|entry| entry[0].into()).collect();
        for dpi in [96, 120, 144, 192] {
            for which in [ICON_SMALL, ICON_BIG] {
                assert!(drawn.contains(&size(which, dpi)), "{} of {drawn:?}", size(which, dpi));
            }
        }
    }
}
