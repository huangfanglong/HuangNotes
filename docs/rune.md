# The interface in Rune

The interface of the desktop app is written in Rust with
[Rune](https://github.com/anomalyco/rune), a native framework without a browser. Below it is
the same core that the server has (`crates/core`, `app`, `doc`, `bridges`, `remote`).

Rune has no releases yet. `Cargo.toml` names one exact state of it. Its documentation is in
its repository: `crates/rune/README.md`, `REACT.md` for people who come from a web interface,
and `examples`.

## Crates

| Crate | What it has |
|---|---|
| `crates/base` | Colours, type, icons, small controls, menus, dialogs, tasks, the way to the core |
| `crates/editor` | Texts: the document, editing it, its page |
| `crates/sheet` | Spreadsheets |
| `crates/boards` | Mind maps, connections, relation maps, and the board they lie on |
| `crates/sketch` | Sketches, in the format of Excalidraw |
| `crates/ui` | The window: tree, tabs, notes, panels, books, settings, dialogs |
| `native` | The program: window, files, clipper, printing, dragging to other programs, single instance |

`base` knows nothing of notes. `editor`, `sheet`, `boards` and `sketch` know `base` and
`crates/doc`, not each other and not `ui`. Only `native` knows the core.

`ui` is something else: the page that a server shows in a browser.

## The library of the version before

The app before this one was made with Tauri. Commit `42f71d0` is the last state of `main` that
has it. Both have the same identifier (`APP_ID` in `native/src/main.rs`), so this one opens the
library that is there, with the settings of the interface, the tabs and the sync places, and
finds its keys in the same entry of the credential store. Nothing has to be connected again.

What travels between devices is the same as well, so computers that still have the old version
go on syncing. Until the last one has changed, notes, settings and sync have to stay in a form
that it can read.

The two don't notice each other, and two programs on one library would not see each other's
changes. So the old one has to be closed before this one is started on the same computer.

## The window and its parts

The state of a Rune window is one value, here always `base::Window`. A part of it with a
state of its own, such as an open sheet, is put in with `w.add(part)`, which gives an
`Id<Part>`. Views and handlers copy the id and ask the window for the part:

```rust
pub fn view(id: Id<Sheet>, w: &Window, cx: &mut Cx<Window>) -> El {
    let (Some(sheet), t) = (w.get(id), &w.theme) else { return el() };
    ui::button(t, Plain, "Bold").key("bold").on_press(move |w: &mut Window| {
        if let Some(sheet) = w.get_mut(id) { sheet.bold() }
    })
}
```

- `w.lend(id, |part, w| ..)` for work that needs the part and the window at once.
- `w.the::<T>()` and `w.the_mut::<T>()` for what there is only one of, such as settings.
- A text field is a `rune::TextEdit` in a part. Bind it with
  `.on_edit_opt(move |w: &mut Window| Some(&mut w.get_mut(id)?.field))`.
- After a handler has run, Rune calls the view again. Nothing has to be told.

Every editor of a note has the same shape, so that `ui` can hold any of them:

```rust
impl Sheet {
    pub fn new(content: &Value, readonly: bool) -> Self;
    /// Another device changed it. Keeps the place and the selection where that is possible.
    pub fn replace(&mut self, content: &Value);
    /// What is to be stored. Called when it is time to save, not for every change.
    pub fn read(&self) -> Value;
    /// Rises with every change that has to be saved.
    pub fn edits(&self) -> u64;
}
pub fn view(id: Id<Sheet>, w: &Window, cx: &mut Cx<Window>) -> El;
```

Contents are the JSON that the core stores. Older versions of the app and other devices read
it as well, so its format doesn't change, and whatever a part doesn't understand it keeps.

## Work that takes a while

`tasks::spawn(async move { .. })` runs on the thread of the window. `api::call("note.get", json!({ "id": id })).await`
asks the core, `with(|w, tx| ..).await` reaches the window, `tasks::sleep(ms(500)).await` waits
by the clock of the window, and a `tasks::Timer` starts over when it is set again.
`attempt(async { ..; Ok(()) })` shows a message if it fails.

Nothing in a handler or a view may block. A view may not change anything.

## Looks

- Colours come from `w.theme`, never from a literal. `DESIGN.md` says what each is for.
- Type: `fonts::ui(T3, NORMAL)` for the interface, `T1` to `T7` for its sizes, `FIRM` for
  controls, `heading(T5)` for headings, `numeral` where digits stand below each other.
- Icons: `icons::glyph("trash", 18.0, t.ink_2)`. New names go into `crates/base/scripts/icons.txt`.
- Controls: `base::ui`. A menu opens with `w.open_menu(At::Below(key), entries, tx)`, a
  question is `Question::new(title, action).confirm().await`, a message `w.toast(text)`.
- Everything that can be pressed has a key, a role and a name (`.key() .role() .label()`),
  can be reached with Tab, and works with Enter and Space (`.focusable(true).press_on_return()`).
- Words are plain and in sentence case. No taglines, no exclamation marks.

What differs from a page in a browser, and has cost time already:

- Nothing shrinks unless it is told to (`.shrink()`, `.truncate()`), and a scrolling column
  needs `.min_h(0.0)` and a parent with a height.
- `Color { r, g, b, a }` holds linear light. Take `oklch()` or `hex()`.
- Fields eat the keys. Shortcuts that work while typing need `.on_key_preview()`.
- Keys have to be unique among neighbours. Use the id of what a line shows, not its number.
- `measure(text, &[], style, Some(width))` gives the size of a text in a view and in a handler.
- A font that has never been used shows one frame late. `fonts::load(family)` reads it before.
- A field above a long list is pressed together, even with `.h(40.0)`. Give it `.min_h(40.0)`.
- Rune draws no scroll bars. `ui::bars` has them: `scrolled`, `fitted`, `within`, `beside`.
- What is above everything else goes into `.portal(ABOVE, el)`, whatever part it belongs to.
- Something that is gone fades out and is still among the elements for a moment.
- `.on_hover()` also fires when something appears under a pointer that rests. Lists that are
  used with the keyboard mark their lines with `ui::pointed`, which wants the pointer to move.
- An answer of the core can come after the next letter was typed. Whatever Enter does has to
  wait for the answer that belongs to the words (`Reading::is_current`).
- Work that calls out of a part, such as opening another note, must not run inside `w.lend`:
  the part isn't in the window then.
- Turned pictures and texts can't be painted without a graphics card. `sketch/src/raster.rs`
  has a way around it.

## What differs from the version with Tauri

On 2026-12-26 every function of the old window was gone through in the new one, under
Windows 11. Apart from details of how things look, what isn't listed here is the same.

Missing:

- An installer. `rune bundle` can make one. The program is a single file that runs without
  one: what it needs of Visual C++ is built into it (`native/build.rs`).
- A page for the browser. The server still shows the one from `ui`.

Different:

- Printing has a small window of its own (`native/src/print.rs`). WebView2, the browser part
  of Windows, breaks the text into pages there, shows them and saves PDFs. It is started only
  for that, gets the page from memory and leaves nothing on the disk. Without WebView2 the page
  is written into `print` in the data folder and opened in the browser. Then it stays there in
  plain text until the app is closed, also if the note is protected.
- The lines of justified text are chosen for a whole paragraph at once, so that they are more
  even (`crates/editor/src/page/divide.rs`). Words are divided by the patterns of `hypher`, in
  the language of the book, or in English if it has none.
- Shapes of a sketch can be kept for all other sketches, and files with shapes for Excalidraw
  be added. Each shape is a setting of the library, `shape:` and a name, so every device has
  them. The old version hides what Excalidraw offers for this.
- What is dragged out of a text is always copied, never moved.
- What isn't saved of a note that was deleted for good stays on its page and can be kept as a
  new note. The page of the server only asks before it is closed.
- Long lines of code wrap, and wide tables are fitted to the page instead of being scrolled.
- Misspelled words are marked in the whole text at once, but not in a language that the
  system has no dictionary for (`crates/base/src/spelling.rs`). `whatlang` tells the language
  of a paragraph, or of parts of a long one. A few words don't tell it and can even seem to be in
  a wrong one, so they are judged together with what stands around them, and at last by the
  language of the book. Words with letters that no such language has are never marked. Names
  often have them.
- Days and times are written the way Windows is set up.
- A sketch opens with all of it in view, not at its real size. It keeps pictures in full size,
  where the old one made them smaller than 1440 pixels. Saved as PNG it has at most 8,000
  pixels on a side.
- The place of the window (`window.json`) and texts that couldn't be stored (`drafts`, encrypted
  for protected notes) are in the data folder. The version with Tauri has both elsewhere, and
  there they stay.
- What ends the app, or breaks off in the background, is written into `crashes.txt` beside the
  program (`native/src/crash.rs`): the error, and the functions that led to it. Where the `.pdb`
  file of the build isn't there too, they have no names, only their places in the program. If the
  folder can't be written to, the file goes to the data folder, as on other systems than Windows.

Not tried in the real program: the dialogs of Windows for files, the clipboard together with
other programs (which includes code from VS Code), a real printer and saving a PDF, reading
aloud, links into the browser, pens and touch, real accounts, other systems than Windows.
Dragging text was tried with the drag and drop of Windows between two programs, but not by
hand.

## How fast it is

Both as release builds on 2026-12-26, in turns on the same PC, the same window (1320 × 800
points on a 60 Hz screen at 200 %) and the same library: 100,329 made-up notes, sync off. The
values are the middle of up to three rounds, while other programs were running. Scripts drove
both programs, and a small program beside them watched the screen: a time ends when the right
picture is there. Hyphens, the present reading view and the window for printing came later and
aren't in these numbers. "GPU off" is what the version with Tauri does where Windows has the
variable `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--disable-gpu`.

| | Tauri, GPU off | Tauri | Rune |
|---|---|---|---|
| Start until the chapter shows | 565 ms | 600 ms | 260 ms |
| Start until the window shows | 305 ms | 315 ms | 75 ms |
| Processor time for a start | 1.7 s | 2.0 s | 0.6 s |
| A chapter from the tree | 84 ms | 65 ms | 59 ms |
| A novel of 215,000 words to read | 135 ms | 105 ms | 70 ms |
| Unfolding a folder with 10,000 notes | 125 ms | 175 ms | 115 ms |
| From the last letter of a search to all results | 200 ms | 195 ms | 175 ms |
| A letter in a text of 3,000 to 30,000 words | 10 ms | 7 ms | 9 ms |
| A letter in a text of 100,000 words | 16 ms | 12 ms | 9 ms |
| Processor while scrolling a chapter | 124 % | 30 % | 35 % |
| Processor while scrolling the novel | 201 % | 86 % | 28 % |
| Processor while scrolling 10,000 notes in the tree | 178 % | 150 % | 31 % |
| Memory after the start | 148 MB | 288 MB | 120 MB |
| Memory after 25 chapters | 267 MB | 449 MB | 154 MB |
| Memory with a text of 100,000 words | 242 MB | 527 MB | 186 MB |
| Opening a sketch with 1,200 parts | 365 ms | 315 ms | 235 ms |
| Moving it at its real size | smooth, 103 % | smooth, 57 % | smooth, 30 % |
| Moving it with all its parts in view | 65 pictures a second | 66 | 33 |
| Memory with this sketch | 310 MB | 470 MB | 190 MB |
| Opening a sheet with 16,000 cells | 160 ms | 145 ms | 110 ms |
| Opening a mind map with 430 topics | 115 ms | 155 ms | 105 ms |
| Moving this mind map | 47 pictures a second | 49 | 160 |
| Size of the program | 38 MB | 38 MB | 91 MB |

100 % is one core. Memory is what a program and its helpers have reserved, whether Windows
keeps it in the RAM or not. Texts scrolled smoothly in all three, the long folder lost a few
pictures in all of them. The search and the notes come from the same core, so what differs
there is only the window.

Rune sends every short line of a drawing to the graphics card again when the drawing moves,
and a hatched shape has a hundred and more of them. By the times of single frames a sketch
stays smooth up to about 500 parts in view. Keeping it as a finished picture (`.cache()`)
wasn't tried: Rune holds no more than 16 MB of those, less than a large window has.

## Tests

`base::testing` opens a window that nobody sees. It takes real presses, keys and time:

```rust
let mut rt = open(page, (800.0, 600.0), |w| { let id = w.add(Sheet::new(&content, false)); w.set(Shown(id)); });
click(&mut rt, "bold");
press(&mut rt, "Mod+Z");
write(&mut rt, "12");
wait(&mut rt, 0.5);
```

`rt.find(key)` says where something is, `rt.pointer_down / pointer_move / pointer_up` drag,
`words(&rt)` is all text on screen. A test does what a person would do and looks at what they
would see or at what is stored; it doesn't call the function that a button calls.

The program itself can be driven without touching the mouse or the keyboard. A debug build,
or a release build with `--features rune/tooling`, listens on the pipe that is named in
`RUNE_INSPECT_SOCKET` (`\\.\pipe\name`) for JSON-RPC, a line each: `tree`, `input`
(`{"type": "tap", "x": 40, "y": 60}`, `key`, `type`, `drag`, `wheel`, `paste`, `file-dialog`),
`snap` for a picture, and `quit` with `{"confirm": true}`. To keep it away from your own
library, build it with `HUANGNOTES_ID=com.huangfanglong.huangnotes.test` in the environment,
and set `HUANGNOTES_DATA` to a folder of its own and `HUANGNOTES_ONEDRIVE` to another one
when it is started.

For a picture, an example with scenes: `crates/base/examples/gallery.rs`, then
`cargo run -p huangnotes-base --example gallery -- --scene dark --settle --scale 1 --snap picture.png`.
