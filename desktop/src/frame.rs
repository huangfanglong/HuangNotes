//! The window's frame. Windows and Linux put no title bar on it: the interface
//! draws the strip at the top, and this does what a page can't do for it.

use huangnotes_app::App;
use serde::Deserialize;
use tauri::window::Color;
use tauri::{Theme, WebviewWindow};

/// Where something is on the page, in the pixels of the page.
#[derive(Clone, Copy, Deserialize)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

/// Shows the window as it should look before the interface is drawn: with the
/// theme of the settings, and in the colour of the page instead of a white flash.
pub fn show(window: &WebviewWindow, app: &App) -> tauri::Result<()> {
    let settings = app.lib.local("interface").ok().flatten().unwrap_or_default();
    set_theme(window.clone(), settings["theme"].as_str().unwrap_or_default().to_owned())?;
    window.show()
}

#[tauri::command]
pub fn set_theme(window: WebviewWindow, theme: String) -> tauri::Result<()> {
    window.set_theme(match theme.as_str() {
        "light" => Some(Theme::Light),
        "dark" => Some(Theme::Dark),
        _ => None,
    })?;
    paint(&window)
}

/// The ground that shows until the page is drawn, and what Windows still draws
/// around the window, which would have the accent colour of the system.
fn paint(window: &WebviewWindow) -> tauri::Result<()> {
    let dark = window.theme()? == Theme::Dark;
    window.set_background_color(Some(if dark { Color(26, 29, 28, 255) } else { Color(242, 244, 243, 255) }))?;
    #[cfg(windows)]
    windows_only::edge(window, dark)?;
    Ok(())
}

/// After the theme of the system has changed, or the window has come to a screen
/// with another scale.
pub fn refresh(window: &WebviewWindow) -> tauri::Result<()> {
    #[cfg(windows)]
    windows_only::cover_again(window);
    paint(window)
}

/// Tells Windows where the page has its button for the full size.
#[tauri::command]
pub fn place_maximize(window: WebviewWindow, area: Option<Area>) -> tauri::Result<()> {
    #[cfg(windows)]
    {
        let on = window.clone();
        window.run_on_main_thread(move || windows_only::cover(&on, area))?;
    }
    #[cfg(not(windows))]
    let _ = (window, area);
    Ok(())
}

#[cfg(windows)]
mod windows_only {
    use std::cell::RefCell;

    use tauri::{Emitter, WebviewWindow};
    use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DwmSetWindowAttribute};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{PCWSTR, w};

    use super::Area;

    /// The line around the window, and the one row of pixels that is left of the
    /// title bar. That has the colour of the strip below it.
    pub fn edge(window: &WebviewWindow, dark: bool) -> tauri::Result<()> {
        let rgb = |r, g, b| COLORREF(u32::from_le_bytes([r, g, b, 0]));
        let (line, strip) = match dark {
            true => (rgb(56, 60, 59), rgb(19, 22, 21)),
            false => (rgb(178, 184, 181), rgb(225, 228, 227)),
        };
        let hwnd = window.hwnd()?;
        for (what, color) in [(DWMWA_BORDER_COLOR, line), (DWMWA_CAPTION_COLOR, strip)] {
            // Windows 10 knows neither and answers with an error.
            let _ =
                unsafe { DwmSetWindowAttribute(hwnd, what, (&raw const color).cast(), size_of::<COLORREF>() as u32) };
        }
        Ok(())
    }

    /// Windows offers its layouts over the button for the full size, if it knows
    /// where that is. The one on the page is only a picture to it. So an empty
    /// window lies on top that says what it is, and because the pointer's events
    /// end there, it tells the page about them.
    struct Cover {
        hwnd: HWND,
        window: WebviewWindow,
        /// Where the button is, while it is on the page.
        area: Option<Area>,
        pointer: &'static str,
    }

    thread_local! {
        /// Of the thread that owns the window.
        static COVER: RefCell<Option<Cover>> = const { RefCell::new(None) };
    }

    pub fn cover_again(window: &WebviewWindow) {
        if let Some(area) = COVER.with_borrow(|cover| cover.as_ref()?.area) {
            cover(window, Some(area));
        }
    }

    pub fn cover(window: &WebviewWindow, area: Option<Area>) {
        let there = COVER.with_borrow_mut(|cover| {
            let cover = cover.as_mut()?;
            cover.area = area;
            Some(cover.hwnd)
        });
        // It moves away from under the pointer, which not every event tells.
        tell("out");
        let Some(area) = area else {
            if let Some(hwnd) = there {
                let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
            }
            return;
        };
        let Some(hwnd) = there.or_else(|| create(window, area)) else { return };
        let scale = window.scale_factor().unwrap_or(1.0);
        let pixels = |n: f64| (n * scale).round() as i32;
        let (x, y) = (pixels(area.x), pixels(area.y));
        let (width, height) = (pixels(area.x + area.width) - x, pixels(area.y + area.height) - y);
        let _ = unsafe { SetWindowPos(hwnd, Some(HWND_TOP), x, y, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW) };
    }

    fn create(window: &WebviewWindow, area: Area) -> Option<HWND> {
        const NAME: PCWSTR = w!("HuangNotesMaximize");
        let parent = window.hwnd().ok()?;
        let hwnd = unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None).ok()?.0);
            // No brush: it never paints anything.
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(events),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW).ok()?,
                lpszClassName: NAME,
                ..Default::default()
            });
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                NAME,
                None,
                WS_CHILD | WS_CLIPSIBLINGS,
                0,
                0,
                0,
                0,
                Some(parent),
                None,
                Some(instance),
                None,
            )
            .ok()?
        };
        COVER.set(Some(Cover { hwnd, window: window.clone(), area: Some(area), pointer: "out" }));
        Some(hwnd)
    }

    /// Notes what the pointer does, and returns what it did before.
    fn tell(pointer: &'static str) -> &'static str {
        COVER.with_borrow_mut(|cover| {
            let Some(cover) = cover else { return "out" };
            let before = std::mem::replace(&mut cover.pointer, pointer);
            if before != pointer {
                let _ = cover.window.emit("maximize-button", pointer);
            }
            before
        })
    }

    unsafe extern "system" fn events(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match message {
            WM_NCHITTEST => return LRESULT(HTMAXBUTTON as isize),
            WM_NCMOUSEMOVE => {
                if COVER.with_borrow(|cover| cover.as_ref().is_some_and(|c| c.pointer == "out")) {
                    let mut leave = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE | TME_NONCLIENT,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = unsafe { TrackMouseEvent(&mut leave) };
                    tell("over");
                }
            }
            WM_NCMOUSELEAVE => {
                tell("out");
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => {
                tell("down");
                return LRESULT(0);
            }
            WM_NCLBUTTONUP => {
                if tell("over") == "down" {
                    let _ = unsafe {
                        let parent = GetParent(hwnd).unwrap_or_default();
                        let to = if IsZoomed(parent).as_bool() { SC_RESTORE } else { SC_MAXIMIZE };
                        PostMessageW(Some(parent), WM_SYSCOMMAND, WPARAM(to as usize), LPARAM(0))
                    };
                }
                return LRESULT(0);
            }
            _ => {}
        }
        unsafe { DefWindowProcW(hwnd, message, w, l) }
    }
}
