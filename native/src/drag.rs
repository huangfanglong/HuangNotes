//! Text that is dragged between this window and other programs. Rune hands on the plain words
//! of what is let go over the window; here are the rest of them, and the way out.

use std::cell::{Cell, RefCell};
use std::mem::ManuallyDrop;
use std::rc::Rc;
use std::sync::OnceLock;

use huangnotes_base::outside::{self, Outside, Words};
use windows::Win32::Foundation::{
    DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, HWND, LPARAM, POINT, POINTL, S_OK, WPARAM,
};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{
    CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, DoDragDrop, IDropSource, IDropSource_Impl,
    IDropTarget, IDropTarget_Impl, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::SHCreateDataObject;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HRESULT, Interface, Ref, Result, implement, w};

/// Waits until Rune listens to what is let go over the window, which is a moment after it
/// is there. After so many turns it won't.
const LISTEN: usize = 0x4855;
const TURNS: u32 = 100;
/// More than this isn't read.
const LONGEST: usize = 32 << 20;

thread_local! {
    /// Of the thread that owns the window.
    static WINDOW: Cell<HWND> = Cell::default();
    static WAITED: Cell<u32> = const { Cell::new(0) };
    static WORDS: RefCell<Option<Words>> = const { RefCell::new(None) };
}

/// The message with which a drag goes on outside. It has to begin between two others.
fn carry_message() -> u32 {
    static NUMBER: OnceLock<u32> = OnceLock::new();
    *NUMBER.get_or_init(|| unsafe { RegisterWindowMessageW(w!("HuangNotesCarry")) })
}

pub fn attach(window: HWND) {
    WINDOW.set(window);
    unsafe { SetTimer(Some(window), LISTEN, 200, None) };
}

/// For the pages of the window.
pub fn outside() -> Outside {
    let carry = |words| {
        WORDS.set(Some(words));
        let _ = unsafe { PostMessageW(Some(WINDOW.get()), carry_message(), WPARAM(0), LPARAM(0)) };
    };
    Outside { is_there, carry: Rc::new(carry) }
}

fn is_there() -> bool {
    let mut at = POINT::default();
    unsafe { GetCursorPos(&mut at).is_ok() && GetAncestor(WindowFromPoint(at), GA_ROOT) != WINDOW.get() }
}

/// Whether a message of the window was for here.
pub fn events(window: HWND, message: u32, w: WPARAM) -> bool {
    if message == WM_TIMER && w.0 == LISTEN {
        WAITED.set(WAITED.get() + 1);
        if listen(window) || WAITED.get() >= TURNS {
            let _ = unsafe { KillTimer(Some(window), LISTEN) };
        }
        return true;
    }
    if message != carry_message() {
        return false;
    }
    if let Some(words) = WORDS.take() {
        if let Err(error) = carry(&words) {
            tracing::warn!("text can't be dragged out of the window: {error}");
        }
        // The button was let go where the window wasn't told.
        let _ = unsafe { PostMessageW(Some(window), WM_LBUTTONUP, WPARAM(0), LPARAM(0xFFFF_FFFF)) };
    }
    true
}

/// Puts an ear before the one of Rune, if that is there. Windows keeps it with the window.
fn listen(window: HWND) -> bool {
    let found = unsafe { GetPropW(window, w!("OleDropTargetInterface")) }.0;
    let Some(rune) = (unsafe { IDropTarget::from_raw_borrowed(&found) }).cloned() else { return false };
    let own: IDropTarget = Ear { rune: rune.clone() }.into();
    let done = unsafe { RevokeDragDrop(window).and_then(|()| RegisterDragDrop(window, &own)) };
    if let Err(error) = done {
        tracing::warn!("text that is dragged in loses its formatting: {error}");
        let _ = unsafe { RegisterDragDrop(window, &rune) };
    }
    true
}

/// Hears what Rune hears, and takes down what Rune leaves out.
#[implement(IDropTarget)]
struct Ear {
    rune: IDropTarget,
}

impl IDropTarget_Impl for Ear_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        unsafe { self.rune.DragEnter(data.as_ref(), keys, *at, effect) }
    }

    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe { self.rune.DragOver(keys, *at, effect) }
    }

    fn DragLeave(&self) -> Result<()> {
        unsafe { self.rune.DragLeave() }
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        outside::note(data.as_ref().and_then(html_of));
        unsafe { self.rune.Drop(data.as_ref(), keys, *at, effect) }
    }
}

/// The hand that holds what is dragged out.
#[implement(IDropSource)]
struct Hand;

impl IDropSource_Impl for Hand_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        match (escape.as_bool(), keys.contains(MK_LBUTTON)) {
            (true, _) => DRAGDROP_S_CANCEL,
            (_, false) => DRAGDROP_S_DROP,
            _ => S_OK,
        }
    }

    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// Returns when it was let go. Until then Windows sees to all messages. Other programs only
/// get a copy: what they do with it can't take anything out of a text.
fn carry(words: &Words) -> Result<()> {
    let data = data_of(words)?;
    let hand: IDropSource = Hand.into();
    let mut effect = DROPEFFECT_NONE;
    unsafe {
        // Windows looks at the button when the mouse moves. It may have been let go already.
        PostMessageW(None, WM_MOUSEMOVE, WPARAM(0), LPARAM(0))?;
        DoDragDrop(&data, &hand, DROPEFFECT_COPY, &mut effect).ok()
    }
}

fn html_format() -> u16 {
    static NUMBER: OnceLock<u16> = OnceLock::new();
    *NUMBER.get_or_init(|| unsafe { RegisterClipboardFormatW(w!("HTML Format")) } as u16)
}

fn form(format: u16) -> FORMATETC {
    FORMATETC {
        cfFormat: format,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

fn data_of(words: &Words) -> Result<IDataObject> {
    let data: IDataObject = unsafe { SHCreateDataObject(None, None, None::<&IDataObject>)? };
    let lines = words.text.replace('\n', "\r\n");
    let text: Vec<u8> = lines.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    let html = framed(&words.html) + "\0";
    for (format, bytes) in [(CF_UNICODETEXT.0, &text[..]), (html_format(), html.as_bytes())] {
        unsafe {
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), GlobalLock(memory).cast(), bytes.len());
            let _ = GlobalUnlock(memory);
            let medium = STGMEDIUM {
                tymed: TYMED_HGLOBAL.0 as u32,
                u: STGMEDIUM_0 { hGlobal: memory },
                pUnkForRelease: ManuallyDrop::new(None),
            };
            // The memory is the object's from now on.
            data.SetData(&form(format), &medium, true)?;
        }
    }
    Ok(data)
}

fn html_of(data: &IDataObject) -> Option<String> {
    unsafe {
        let mut medium = data.GetData(&form(html_format())).ok()?;
        let memory = medium.u.hGlobal;
        let room = GlobalLock(memory).cast::<u8>().cast_const();
        let bytes = (!room.is_null()).then(|| std::slice::from_raw_parts(room, GlobalSize(memory).min(LONGEST)));
        let html = bytes.and_then(fragment);
        let _ = GlobalUnlock(memory);
        ReleaseStgMedium(&mut medium);
        html
    }
}

/// HTML the way Windows wants it, with the places at which it begins and ends.
fn framed(html: &str) -> String {
    const BEFORE: &str = "<html><body>\r\n<!--StartFragment-->";
    const AFTER: &str = "<!--EndFragment-->\r\n</body></html>";
    let head = |start: usize, end: usize, from: usize, to: usize| {
        format!(
            "Version:0.9\r\nStartHTML:{start:010}\r\nEndHTML:{end:010}\r\nStartFragment:{from:010}\r\nEndFragment:{to:010}\r\n"
        )
    };
    let start = head(0, 0, 0, 0).len();
    let from = start + BEFORE.len();
    let to = from + html.len();
    [&head(start, to + AFTER.len(), from, to), BEFORE, html, AFTER].concat()
}

/// The part of framed HTML that was dragged.
fn fragment(all: &[u8]) -> Option<String> {
    let place = |name: &[u8]| {
        let at = all.windows(name.len()).position(|part| part == name)? + name.len();
        let digits = all[at..].iter().copied().take_while(u8::is_ascii_digit);
        digits.map(char::from).collect::<String>().parse::<usize>().ok()
    };
    let part = all.get(place(b"StartFragment:")?..place(b"EndFragment:")?)?;
    Some(String::from_utf8_lossy(part).into_owned())
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};

    use super::*;

    /// Stands for Rune, which only reads plain words.
    #[implement(IDropTarget)]
    struct Plain {
        heard: Rc<RefCell<Vec<&'static str>>>,
    }

    impl IDropTarget_Impl for Plain_Impl {
        fn DragEnter(
            &self,
            _: Ref<IDataObject>,
            _: MODIFIERKEYS_FLAGS,
            _: &POINTL,
            effect: *mut DROPEFFECT,
        ) -> Result<()> {
            self.heard.borrow_mut().push("enter");
            unsafe { *effect = DROPEFFECT_COPY };
            Ok(())
        }

        fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, _: *mut DROPEFFECT) -> Result<()> {
            self.heard.borrow_mut().push("over");
            Ok(())
        }

        fn DragLeave(&self) -> Result<()> {
            self.heard.borrow_mut().push("leave");
            Ok(())
        }

        fn Drop(&self, _: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, _: *mut DROPEFFECT) -> Result<()> {
            self.heard.borrow_mut().push("drop");
            Ok(())
        }
    }

    #[test]
    fn a_piece_of_html_is_found_in_its_frame() {
        let html = "<p>Zoë — <b>東京</b></p>";
        assert_eq!(fragment(framed(html).as_bytes()).as_deref(), Some(html));
        // Bytes behind the end, as memory often has them.
        assert_eq!(fragment(&[framed(html).as_bytes(), &[0, 0xFF]].concat()).as_deref(), Some(html));
        let wrong = "Version:0.9\r\nStartFragment:90\r\nEndFragment:20\r\n<p>x</p>";
        for bytes in ["", "<p>x</p>", "StartFragment:5\r\nEndFragment:-1\r\n", wrong] {
            assert_eq!(fragment(bytes.as_bytes()), None, "{bytes}");
        }
    }

    #[test]
    fn formatted_text_goes_both_ways() {
        unsafe {
            OleInitialize(None).unwrap();
            // It is never shown.
            let window = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("test"),
                WINDOW_STYLE::default(),
                0,
                0,
                10,
                10,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            assert!(!listen(window), "nobody listens yet");
            let heard = Rc::new(RefCell::new(Vec::new()));
            let rune: IDropTarget = Plain { heard: heard.clone() }.into();
            RegisterDragDrop(window, &rune).unwrap();
            assert!(listen(window));

            let words = Words { text: "old\nboat".into(), html: "<p><b>old</b><br>boat</p>".into() };
            let data = data_of(&words).unwrap();
            let found = GetPropW(window, w!("OleDropTargetInterface")).0;
            let target = IDropTarget::from_raw_borrowed(&found).unwrap().clone();
            let (at, mut effect) = (POINTL { x: 1, y: 1 }, DROPEFFECT_NONE);
            target.DragEnter(&data, MK_LBUTTON, at, &mut effect).unwrap();
            assert_eq!(effect, DROPEFFECT_COPY);
            target.DragOver(MK_LBUTTON, at, &mut effect).unwrap();
            assert_eq!(outside::dropped(), None);
            target.Drop(&data, MK_LBUTTON, at, &mut effect).unwrap();
            assert_eq!(*heard.borrow(), ["enter", "over", "drop"]);
            assert_eq!(outside::dropped().as_deref(), Some(&words.html[..]));
            assert_eq!(outside::dropped(), None);

            let mut medium = data.GetData(&form(CF_UNICODETEXT.0)).unwrap();
            let text = GlobalLock(medium.u.hGlobal).cast::<u16>();
            assert_eq!(windows::core::PCWSTR(text).to_string().unwrap(), "old\r\nboat");
            let _ = GlobalUnlock(medium.u.hGlobal);
            ReleaseStgMedium(&mut medium);

            drop((target, data, rune));
            RevokeDragDrop(window).unwrap();
            assert_eq!(Rc::strong_count(&heard), 1, "nothing is left of it");
            DestroyWindow(window).unwrap();
            OleUninitialize();
        }
    }
}
