//! What Windows draws around the window, and its layouts over the button for the full
//! size. Everything else of the frame is drawn by the interface.

#[cfg(windows)]
pub use windows_only::Edge;

#[cfg(not(windows))]
#[derive(Clone, Default)]
pub struct Edge {
    pub maximize: huangnotes_ui::views::shell::Spot,
}

#[cfg(not(windows))]
impl Edge {
    pub fn attach(&self, _: &rune::WindowHandle, _: rune::AppHandle<huangnotes_base::Window>, _: Option<bool>) {}
    pub fn paint(&self, _: bool) {}
}

#[cfg(windows)]
mod windows_only {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use huangnotes_base::Window;
    use huangnotes_ui::views::shell::{Frame, Pointer, Spot};
    use rune::raw_window_handle::RawWindowHandle;
    use rune::{AppHandle, WindowHandle};
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DwmSetWindowAttribute};
    use windows::Win32::Graphics::Gdi::ScreenToClient;
    use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent};
    use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::*;

    /// The edge of the window. It gets its colours once there is a window.
    #[derive(Clone, Default)]
    pub struct Edge {
        hwnd: Rc<Cell<Option<HWND>>>,
        /// Where the interface has its button for the full size.
        pub maximize: Spot,
    }

    impl Edge {
        pub fn attach(&self, native: &WindowHandle, window: AppHandle<Window>, dark: Option<bool>) {
            let found = native.with_raw_handle(|handle| match handle.as_raw() {
                RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut _)),
                _ => None,
            });
            let Ok(Some(hwnd)) = found else { return };
            self.hwnd.set(Some(hwnd));
            crate::print::stand_over(hwnd);
            crate::drag::attach(hwnd);
            self.paint(dark.unwrap_or(false));
            offer_layouts(hwnd, window, self.maximize.clone());
            crate::icon::attach(hwnd);
        }

        /// The line around the window, and the one row of pixels that is left of the title
        /// bar. That has the colour of the strip below it.
        pub fn paint(&self, dark: bool) {
            crate::print::follow(dark);
            let Some(hwnd) = self.hwnd.get() else { return };
            let rgb = |r, g, b| COLORREF(u32::from_le_bytes([r, g, b, 0]));
            let (line, strip) = match dark {
                true => (rgb(56, 60, 59), rgb(19, 22, 21)),
                false => (rgb(178, 184, 181), rgb(225, 228, 227)),
            };
            for (what, color) in [(DWMWA_BORDER_COLOR, line), (DWMWA_CAPTION_COLOR, strip)] {
                // Windows 10 knows neither and answers with an error.
                let _ = unsafe {
                    DwmSetWindowAttribute(hwnd, what, (&raw const color).cast(), size_of::<COLORREF>() as u32)
                };
            }
        }
    }

    /// Windows shows its layouts over the button for the full size, if it knows where that
    /// is. It is told so here, and because the pointer's events then go to the frame, the
    /// interface is told what the pointer does.
    struct Button {
        window: AppHandle<Window>,
        /// Where it is, in points.
        place: Spot,
        pointer: Pointer,
    }

    thread_local! {
        /// Of the thread that owns the window.
        static BUTTON: RefCell<Option<Button>> = const { RefCell::new(None) };
    }

    fn offer_layouts(hwnd: HWND, window: AppHandle<Window>, place: Spot) {
        BUTTON.set(Some(Button { window, place, pointer: Pointer::Out }));
        // It ends with the window.
        let _ = unsafe { SetWindowSubclass(hwnd, Some(events), 1, 0) };
    }

    /// Notes what the pointer does, and returns what it did before.
    fn tell(pointer: Pointer) -> Pointer {
        BUTTON.with_borrow_mut(|button| {
            let Some(button) = button else { return Pointer::Out };
            let before = std::mem::replace(&mut button.pointer, pointer);
            if before != pointer {
                button.window.update(move |w, _| w.the_mut::<Frame>().pointer = pointer);
            }
            before
        })
    }

    /// Whether a point of the screen is on the button.
    fn is_on_button(hwnd: HWND, at: LPARAM) -> bool {
        let place = BUTTON.with_borrow(|button| button.as_ref()?.place.get());
        let Some([x, y, width, height]) = place else { return false };
        // Both halves have a sign: a second screen may be to the left.
        let mut point = POINT { x: i32::from(at.0 as i16), y: i32::from((at.0 >> 16) as i16) };
        let scale = unsafe {
            let _ = ScreenToClient(hwnd, &mut point);
            windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd) as f32 / 96.0
        };
        let (px, py) = (point.x as f32 / scale, point.y as f32 / scale);
        (x..x + width).contains(&px) && (y..y + height).contains(&py)
    }

    unsafe extern "system" fn events(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
        if crate::drag::events(hwnd, message, w) {
            return LRESULT(0);
        }
        let on_button = w.0 == HTMAXBUTTON as usize;
        match message {
            WM_GETICON => {
                if let Some(icon) = crate::icon::asked(hwnd, w, l) {
                    return icon;
                }
            }
            WM_NCHITTEST => {
                let hit = unsafe { DefSubclassProc(hwnd, message, w, l) };
                // The upper edge, where the window gets its size, is above the button.
                let inside = matches!(hit.0 as u32, HTCLIENT | HTCAPTION);
                return if inside && is_on_button(hwnd, l) { LRESULT(HTMAXBUTTON as isize) } else { hit };
            }
            WM_NCMOUSEMOVE if on_button => {
                let mut leave = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE | TME_NONCLIENT,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                if BUTTON.with_borrow(|button| button.as_ref().is_some_and(|b| b.pointer == Pointer::Out)) {
                    let _ = unsafe { TrackMouseEvent(&mut leave) };
                    tell(Pointer::Over);
                }
            }
            WM_NCMOUSEMOVE | WM_NCMOUSELEAVE | WM_MOUSEMOVE => {
                tell(Pointer::Out);
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if on_button => {
                tell(Pointer::Down);
                return LRESULT(0);
            }
            WM_NCLBUTTONUP if on_button => {
                if tell(Pointer::Over) == Pointer::Down {
                    let to = if unsafe { IsZoomed(hwnd) }.as_bool() { SC_RESTORE } else { SC_MAXIMIZE };
                    let _ = unsafe { PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(to as usize), LPARAM(0)) };
                }
                return LRESULT(0);
            }
            _ => {}
        }
        unsafe { DefSubclassProc(hwnd, message, w, l) }
    }
}
