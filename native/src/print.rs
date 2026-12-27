//! Printing. Windows has a browser part built in that knows how to break a text into pages, shows
//! them before they are printed, and saves PDFs. It is started only for that, in a window of its
//! own. It gets the page from memory, keeps nothing on the disk, and goes when it is done.

/// What is printed.
pub struct Page {
    pub title: String,
    pub html: String,
    /// Where the browser part may put its own files while it runs.
    pub folder: std::path::PathBuf,
}

#[cfg(windows)]
pub use windows_only::{follow, show, stand_over};

/// Other systems leave it to the browser that somebody uses.
#[cfg(not(windows))]
pub async fn show(_: Page) -> Result<(), String> {
    Err("there is no part for it".into())
}

#[cfg(windows)]
mod windows_only {
    use std::cell::RefCell;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::time::Duration;

    use futures::channel::oneshot;
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::{
        CoTaskMemPWSTR, CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler,
        CreateCoreWebView2EnvironmentCompletedHandler, NavigationStartingEventHandler, NewWindowRequestedEventHandler,
        WebMessageReceivedEventHandler, WebResourceRequestedEventHandler, take_pwstr,
    };
    use windows::Win32::Foundation::{E_POINTER, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, GetStockObject, HBRUSH, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, WHITE_BRUSH,
    };
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
    use windows::Win32::UI::Shell::SHCreateMemStream;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{BOOL, Interface, PCWSTR, PWSTR, w};

    use super::Page;

    type Found<T> = webview2_com::Result<T>;

    /// Nobody has this address, and nothing is asked for on the way: every request ends here.
    const ADDRESS: &str = "https://print.huangnotes.invalid/";
    /// The size of the window, in points.
    const SIZE: (i32, i32) = (1040, 780);
    /// Tells when the dialog for printing has gone.
    const TELLS: &str = "addEventListener('afterprint', () => chrome.webview.postMessage('done'))";
    /// Comes when printing is done, and then every half second.
    const DONE: usize = 1;
    const EVERY: u32 = 500;
    /// So many times more. What was sent to the printer is still being made then, and the window
    /// is only hidden.
    const LATER: u32 = 120;

    static APP: AtomicIsize = AtomicIsize::new(0);
    static DARK: AtomicBool = AtomicBool::new(false);

    /// The window of the app, which this one opens over. It doesn't belong to it: Windows would
    /// make the two wait for each other's keys and clicks.
    pub fn stand_over(window: HWND) {
        APP.store(window.0 as isize, Ordering::Relaxed);
    }

    /// The colours of the app.
    pub fn follow(dark: bool) {
        DARK.store(dark, Ordering::Relaxed);
    }

    /// What the window has, on its own thread.
    #[derive(Default)]
    struct Printing {
        controller: Option<ICoreWebView2Controller>,
        left: u32,
    }

    thread_local! {
        static PRINTING: RefCell<Printing> = RefCell::default();
    }

    /// Opens the window and says whether that worked. Printing goes on by itself.
    pub async fn show(page: Page) -> Result<(), String> {
        let (tell, told) = oneshot::channel();
        let work = move || {
            let mut tell = Some(tell);
            let folder = page.folder.clone();
            let done = unsafe {
                run(page, &mut || {
                    if let Some(tell) = tell.take() {
                        let _ = tell.send(Ok(()));
                    }
                })
            };
            if let (Err(error), Some(tell)) = (done, tell) {
                let _ = tell.send(Err(error.to_string()));
            }
            clean(&folder);
        };
        std::thread::Builder::new().name("print".into()).spawn(work).map_err(|e| e.to_string())?;
        told.await.unwrap_or_else(|_| Err("it ended at once".into()))
    }

    /// The browser part takes a moment to let go of its files.
    fn clean(folder: &Path) {
        for _ in 0..40 {
            if !folder.exists() || std::fs::remove_dir_all(folder).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    unsafe fn run(page: Page, shown: &mut dyn FnMut()) -> Found<()> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let window = open(&page.title)?;
            let ready = fill(window, page);
            if ready.is_err() {
                let _ = DestroyWindow(window);
            } else {
                // Windows for trying things out leave the keyboard to whoever is using it.
                let quietly = std::env::var_os("RUNE_OPEN_INACTIVE").is_some();
                let _ = ShowWindow(window, if quietly { SW_SHOWNOACTIVATE } else { SW_SHOW });
                shown();
            }
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            CoUninitialize();
            ready
        }
    }

    unsafe fn open(title: &str) -> windows::core::Result<HWND> {
        unsafe {
            let program = HINSTANCE(GetModuleHandleW(None)?.0);
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(events),
                hInstance: program,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                hIcon: LoadIconW(Some(program), PCWSTR(std::ptr::without_provenance(1))).unwrap_or_default(),
                hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
                lpszClassName: w!("HuangNotesPrint"),
                ..Default::default()
            };
            // The second time it is there already.
            RegisterClassExW(&class);
            let place = over(HWND(APP.load(Ordering::Relaxed) as *mut _));
            let title: Vec<u16> = format!("Print {title}").encode_utf16().chain([0]).collect();
            let window = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class.lpszClassName,
                PCWSTR(title.as_ptr()),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                place.left,
                place.top,
                place.right - place.left,
                place.bottom - place.top,
                None,
                None,
                Some(program),
                None,
            )?;
            let dark = BOOL::from(DARK.load(Ordering::Relaxed));
            // The older ones of Windows 10 can't, and the title bar stays light.
            let _ = DwmSetWindowAttribute(
                window,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&raw const dark).cast(),
                size_of::<BOOL>() as u32,
            );
            Ok(window)
        }
    }

    /// The middle of the app's window, as far as its screen has room.
    unsafe fn over(app: HWND) -> RECT {
        let mut own = RECT::default();
        let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let scale = unsafe {
            let _ = GetWindowRect(app, &mut own);
            let _ = GetMonitorInfoW(MonitorFromWindow(app, MONITOR_DEFAULTTONEAREST), &mut screen);
            GetDpiForWindow(app).max(96) as f32 / 96.0
        };
        let room = screen.rcWork;
        let place = |from: i32, to: i32, first: i32, last: i32, size: i32| {
            let size = ((size as f32 * scale) as i32).min(last - first);
            let start = (i32::midpoint(from, to) - size / 2).clamp(first, last - size);
            (start, start + size)
        };
        let (left, right) = place(own.left, own.right, room.left, room.right, SIZE.0);
        let (top, bottom) = place(own.top, own.bottom, room.top, room.bottom, SIZE.1);
        RECT { left, top, right, bottom }
    }

    /// Starts the browser part in the window and gives it the page.
    unsafe fn fill(window: HWND, page: Page) -> Found<()> {
        unsafe {
            let environment = environment(&page.folder)?;
            let controller = controller(&environment, window)?;
            let view = controller.CoreWebView2()?;
            let settings = view.Settings()?;
            settings.SetAreDevToolsEnabled(false)?;
            settings.SetAreDefaultContextMenusEnabled(false)?;
            settings.SetIsStatusBarEnabled(false)?;
            settings.cast::<ICoreWebView2Settings3>()?.SetAreBrowserAcceleratorKeysEnabled(false)?;
            // Otherwise the address of every page is looked up at Microsoft.
            settings.cast::<ICoreWebView2Settings8>()?.SetIsReputationCheckingRequired(false)?;
            let colours = match DARK.load(Ordering::Relaxed) {
                true => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
                false => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
            };
            view.cast::<ICoreWebView2_13>()?.Profile()?.SetPreferredColorScheme(colours)?;
            let text = |words: &str| CoTaskMemPWSTR::from(words);
            let mut token = 0;

            // Our page is the only thing there is.
            let html = page.html.into_bytes();
            let answer = move |_: Option<ICoreWebView2>, asked: Option<ICoreWebView2WebResourceRequestedEventArgs>| {
                let Some(asked) = asked else { return Ok(()) };
                let mut address = PWSTR::null();
                asked.Request()?.Uri(&mut address)?;
                let ours = take_pwstr(address) == ADDRESS;
                let stream = if ours { SHCreateMemStream(Some(&html)) } else { None };
                let (code, reason) = if ours { (200, text("OK")) } else { (404, text("Not Found")) };
                let kind = text("Content-Type: text/html; charset=utf-8\nCache-Control: no-store");
                let answer = environment.CreateWebResourceResponse(
                    stream.as_ref(),
                    code,
                    *reason.as_ref().as_pcwstr(),
                    *kind.as_ref().as_pcwstr(),
                )?;
                asked.SetResponse(&answer)
            };
            view.AddWebResourceRequestedFilter(*text("*").as_ref().as_pcwstr(), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
            view.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(answer)), &mut token)?;
            let stay = |_: Option<ICoreWebView2>, going: Option<ICoreWebView2NavigationStartingEventArgs>| {
                let Some(going) = going else { return Ok(()) };
                let mut address = PWSTR::null();
                going.Uri(&mut address)?;
                going.SetCancel(take_pwstr(address) != ADDRESS)
            };
            view.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(stay)), &mut token)?;
            let alone = |_: Option<ICoreWebView2>, asked: Option<ICoreWebView2NewWindowRequestedEventArgs>| {
                asked.map_or(Ok(()), |asked| asked.SetHandled(true))
            };
            view.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(alone)), &mut token)?;
            let place = window.0 as isize;
            let done = move |_: Option<ICoreWebView2>, _: Option<ICoreWebView2WebMessageReceivedEventArgs>| {
                SetTimer(Some(HWND(place as *mut _)), DONE, EVERY, None);
                Ok(())
            };
            view.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(done)), &mut token)?;
            view.AddScriptToExecuteOnDocumentCreated(*text(TELLS).as_ref().as_pcwstr(), None)?;

            let mut room = RECT::default();
            GetClientRect(window, &mut room)?;
            controller.SetBounds(room)?;
            controller.SetIsVisible(true)?;
            PRINTING.with_borrow_mut(|printing| printing.controller = Some(controller));
            view.Navigate(*text(ADDRESS).as_ref().as_pcwstr())?;
            Ok(())
        }
    }

    unsafe fn environment(folder: &Path) -> Found<ICoreWebView2Environment> {
        let options = CoreWebView2EnvironmentOptions::default();
        unsafe {
            options.set_additional_browser_arguments(
                "--disable-features=msSmartScreenProtection,msWebOOUI,msPdfOOUI".into(),
            )
        };
        let options: ICoreWebView2EnvironmentOptions = options.into();
        let folder = CoTaskMemPWSTR::from(folder.to_string_lossy().as_ref());
        let (tell, told) = std::sync::mpsc::channel();
        CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                let folder = *folder.as_ref().as_pcwstr();
                CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), folder, &options, &handler)
                    .map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(move |code, found| {
                code?;
                let _ = tell.send(found.ok_or_else(|| windows::core::Error::from(E_POINTER)));
                Ok(())
            }),
        )?;
        Ok(told.recv().map_err(|_| webview2_com::Error::SendError)??)
    }

    /// The part in the window. It is private, so nothing it was given is written to the disk.
    unsafe fn controller(environment: &ICoreWebView2Environment, window: HWND) -> Found<ICoreWebView2Controller> {
        let environment = environment.cast::<ICoreWebView2Environment10>()?;
        let options = unsafe { environment.CreateCoreWebView2ControllerOptions()? };
        unsafe { options.SetIsInPrivateModeEnabled(true)? };
        let (tell, told) = std::sync::mpsc::channel();
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                environment
                    .CreateCoreWebView2ControllerWithOptions(window, &options, &handler)
                    .map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(move |code, found| {
                code?;
                let _ = tell.send(found.ok_or_else(|| windows::core::Error::from(E_POINTER)));
                Ok(())
            }),
        )?;
        Ok(told.recv().map_err(|_| webview2_com::Error::SendError)??)
    }

    unsafe extern "system" fn events(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        let controller = PRINTING.with_borrow(|printing| printing.controller.clone());
        unsafe {
            match message {
                WM_SIZE => {
                    let mut room = RECT::default();
                    if let (Some(controller), Ok(())) = (controller, GetClientRect(window, &mut room)) {
                        let _ = controller.SetBounds(room);
                    }
                    return LRESULT(0);
                }
                WM_MOVE => drop(controller.map(|controller| controller.NotifyParentWindowPositionChanged())),
                WM_SETFOCUS => {
                    let _ =
                        controller.map(|controller| controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC));
                }
                WM_DPICHANGED => {
                    let RECT { left, top, right, bottom } = *(l.0 as *const RECT);
                    let _ = SetWindowPos(
                        window,
                        None,
                        left,
                        top,
                        right - left,
                        bottom - top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    return LRESULT(0);
                }
                // While somebody chooses where a PDF goes, the window is held.
                WM_TIMER if w.0 == DONE && IsWindowEnabled(window).as_bool() => {
                    let _ = ShowWindow(window, SW_HIDE);
                    let left = PRINTING.with_borrow_mut(|printing| {
                        printing.left += 1;
                        LATER.saturating_sub(printing.left)
                    });
                    if left == 0 {
                        let _ = DestroyWindow(window);
                    }
                    return LRESULT(0);
                }
                WM_DESTROY => {
                    let _ = KillTimer(Some(window), DONE);
                    if let Some(controller) = PRINTING.with_borrow_mut(|printing| std::mem::take(printing).controller) {
                        let _ = controller.Close();
                    }
                    PostQuitMessage(0);
                    return LRESULT(0);
                }
                _ => {}
            }
            DefWindowProcW(window, message, w, l)
        }
    }
}
