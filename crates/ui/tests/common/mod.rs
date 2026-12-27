//! The real window with a real library in a temporary folder. Everything runs on the
//! thread of the test, so that nothing depends on which of two answers comes first.
//!
//! What a computer has beside the library, such as accounts and fonts, is never asked:
//! those commands get an answer from the test, or none.
#![allow(dead_code)]

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use futures::channel::mpsc::{UnboundedSender, unbounded};
use huangnotes_app::{App, Host, Setup};
use huangnotes_base::api::{self, CallError, Core, Done};
use huangnotes_base::testing;
use huangnotes_base::types::{Event, FileInfo};
use huangnotes_base::{Window, tasks};
use huangnotes_core::Options;
use huangnotes_editor::page::Text;
use huangnotes_ui::editors::Editor;
use huangnotes_ui::state::workspace::{Open, Workspace, open};
use huangnotes_ui::{Start, root, start};
use rune::{Key, KeyEvent, Mods, PhysicalInput, PointerButton, Runtime};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::sync::broadcast;

type Answer = Box<dyn FnMut(&Value) -> Result<Value, CallError> + Send>;
/// What was asked, and who waits for the answer.
type Held = Vec<(Value, Done<Value>)>;

pub struct TestCore {
    tokio: tokio::runtime::Runtime,
    app: Arc<App>,
    heard: Mutex<broadcast::Receiver<huangnotes_app::Event>>,
    events: Mutex<UnboundedSender<Event>>,
    answers: Mutex<HashMap<String, Answer>>,
    held: Mutex<HashMap<String, Held>>,
    calls: Mutex<Vec<(String, Value)>>,
    drafts: Mutex<HashMap<String, Value>>,
}

/// These would look at the user's own accounts, or at what is installed.
const NEVER: [&str; 4] = ["sync.prepare", "sync.connect", "telegram.", "font.list"];

impl TestCore {
    pub fn open(dir: &Path, events: UnboundedSender<Event>) -> Self {
        let tokio = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let setup = Setup {
            library: Options { dir: dir.join("library"), device_file: dir.join("device.json") },
            secrets: dir.join("device"),
            // A server keeps its keys in a file, and leaves the credential store alone.
            host: Host::Server,
            hub: None,
        };
        let app = tokio.block_on(async { App::open(setup) }).unwrap();
        let mut app = Arc::try_unwrap(app).unwrap_or_else(|_| panic!("nobody else has it yet"));
        app.host = Host::Desktop;
        let app = Arc::new(app);
        let heard = Mutex::new(app.subscribe());
        Self {
            tokio,
            app,
            heard,
            events: Mutex::new(events),
            answers: Mutex::default(),
            held: Mutex::default(),
            calls: Mutex::default(),
            drafts: Mutex::default(),
        }
    }

    /// Asks the library itself, beside the window.
    pub fn run(&self, command: &str, args: Value) -> Result<Value, CallError> {
        let answer = self.tokio.block_on(async {
            let answer = self.app.call(command, args).await;
            // What follows from it is told by other tasks.
            for _ in 0..20 {
                tokio::task::yield_now().await;
            }
            answer
        });
        let mut heard = self.heard.lock().unwrap();
        while let Ok(event) = heard.try_recv() {
            self.tell(serde_json::from_value(serde_json::to_value(event).unwrap()).unwrap());
        }
        answer.map_err(|error| CallError::new(error.code, error.message))
    }

    /// As if the core had something to say.
    pub fn tell(&self, event: Event) {
        let _ = self.events.lock().unwrap().unbounded_send(event);
    }

    /// Answers a command from here on instead of the library.
    pub fn answer(&self, command: &str, answer: impl FnMut(&Value) -> Result<Value, CallError> + Send + 'static) {
        self.answers.lock().unwrap().insert(command.into(), Box::new(answer));
    }

    pub fn fail(&self, command: &str, message: &str) {
        let error = CallError::new("test", message);
        self.answer(command, move |_| Err(error.clone()));
    }

    /// Lets the library answer again.
    pub fn heal(&self, command: &str) {
        self.answers.lock().unwrap().remove(command);
    }

    /// Keeps the answers of a command back until `release`.
    pub fn hold(&self, command: &str) {
        self.held.lock().unwrap().insert(command.into(), Vec::new());
    }

    /// Answers what was kept back, in the order in which it was asked.
    pub fn release(&self, command: &str) {
        let held = self.held.lock().unwrap().remove(command).unwrap_or_default();
        held.into_iter().for_each(|(args, done)| self.call(command, args, done));
    }

    /// What this command was called with so far.
    pub fn calls(&self, command: &str) -> Vec<Value> {
        let calls = self.calls.lock().unwrap();
        calls.iter().filter(|(name, _)| name == command).map(|(_, args)| args.clone()).collect()
    }

    pub fn forget_calls(&self) {
        self.calls.lock().unwrap().clear();
    }

    pub fn draft(&self, note: &str) -> Option<Value> {
        self.drafts.lock().unwrap().get(note).cloned()
    }

    pub fn put_draft(&self, note: &str, draft: Value) {
        self.drafts.lock().unwrap().insert(note.into(), draft);
    }

    /// Makes a note with these properties, and answers with its id.
    pub fn note(&self, parent: &str, kind: &str, title: &str, meta: Value) -> String {
        let note = json!({ "parent": parent, "kind": kind, "title": title, "place": "last", "meta": meta });
        self.run("note.create", json!({ "note": note })).unwrap().as_str().unwrap().to_owned()
    }

    pub fn save(&self, id: &str, content: Value) {
        let base = self.run("note.get", json!({ "id": id })).unwrap()["hash"].clone();
        let args = json!({ "id": id, "content": content, "base": base, "day": huangnotes_base::time::today() });
        self.run("note.save", args).unwrap();
    }

    /// A text with these paragraphs.
    pub fn text(&self, parent: &str, title: &str, paragraphs: &[&str]) -> String {
        let id = self.note(parent, "text", title, json!({}));
        self.save(&id, doc(paragraphs));
        id
    }

    pub fn store_now(&self, name: &str, bytes: Vec<u8>) -> FileInfo {
        let id = self.app.begin_upload(name).unwrap();
        self.app.write_upload(id, &bytes).unwrap();
        let info = self.app.finish_upload(id).unwrap();
        serde_json::from_value(serde_json::to_value(info).unwrap()).unwrap()
    }

    pub fn get(&self, id: &str) -> Value {
        self.run("note.get", json!({ "id": id })).unwrap()
    }

    /// The titles of the notes inside one, in their order.
    pub fn inside(&self, parent: &str) -> Vec<String> {
        let rows = self.run("tree.children", json!({ "parent": parent })).unwrap();
        rows.as_array().unwrap().iter().map(|row| row["title"].as_str().unwrap().to_owned()).collect()
    }
}

/// A document of plain paragraphs, as the editor writes it.
pub fn doc(paragraphs: &[&str]) -> Value {
    let attrs = json!({ "textAlign": null });
    let paragraph = |text: &&str| match *text {
        "" => json!({ "type": "paragraph", "attrs": attrs }),
        text => json!({ "type": "paragraph", "attrs": attrs, "content": [{ "type": "text", "text": text }] }),
    };
    json!({ "type": "doc", "content": paragraphs.iter().map(paragraph).collect::<Vec<_>>() })
}

/// The words of a stored note.
pub fn plain(note: &Value) -> String {
    huangnotes_doc::text::plain(&note["content"])
}

impl Core for TestCore {
    fn call(&self, command: &str, args: Value, done: Done<Value>) {
        if let Some(held) = self.held.lock().unwrap().get_mut(command) {
            held.push((args, done));
            return;
        }
        self.calls.lock().unwrap().push((command.into(), args.clone()));
        if let Some(answer) = self.answers.lock().unwrap().get_mut(command) {
            return done.send(answer(&args));
        }
        let note = args["id"].as_str().unwrap_or_default().to_owned();
        done.send(match command {
            // What the program around the window does itself.
            "draft.get" => Ok(self.draft(&note).unwrap_or_default()),
            "draft.set" => {
                self.put_draft(&note, args["draft"].clone());
                Ok(Value::Null)
            }
            "draft.remove" => {
                self.drafts.lock().unwrap().remove(&note);
                Ok(Value::Null)
            }
            "app.close" => Ok(Value::Null),
            _ if NEVER.iter().any(|name| command.starts_with(name)) => {
                Err(CallError::new("test", format!("{command} has no answer in this test.")))
            }
            _ => self.run(command, args),
        });
    }

    fn file(&self, hash: &str, width: Option<u32>, done: Done<Vec<u8>>) {
        let response = self.tokio.block_on(self.app.media(hash, width, None));
        let found = response.status().is_success();
        done.send(if found { Ok(response.into_body()) } else { Err(CallError::new("missing", "No such file.")) });
    }

    fn store(&self, name: &str, bytes: Vec<u8>, done: Done<FileInfo>) {
        done.send(Ok(self.store_now(name, bytes)));
    }
}

/// The window on somebody's desk.
pub struct Desk {
    pub rt: Runtime<Window>,
    pub core: Arc<TestCore>,
    pub dir: TempDir,
}

pub const SIZE: (f32, f32) = (1320.0, 860.0);

/// Takes the place of a library that is closed.
struct Nobody;

impl Core for Nobody {
    fn call(&self, _: &str, _: Value, done: Done<Value>) {
        done.send(Err(CallError::new("closed", "The library is closed.")));
    }
    fn file(&self, _: &str, _: Option<u32>, done: Done<Vec<u8>>) {
        done.send(Err(CallError::new("closed", "The library is closed.")));
    }
    fn store(&self, _: &str, _: Vec<u8>, done: Done<FileInfo>) {
        done.send(Err(CallError::new("closed", "The library is closed.")));
    }
}

impl Drop for Desk {
    /// Windows removes no folder with an open file in it, so whoever knows the library has to
    /// forget it before the folder goes.
    fn drop(&mut self) {
        api::connect(Arc::new(Nobody));
    }
}

impl Desk {
    /// With what `fill` puts into the library before the window opens.
    pub fn new(fill: impl FnOnce(&TestCore)) -> Self {
        Self::sized(SIZE, fill)
    }

    pub fn sized(size: (f32, f32), fill: impl FnOnce(&TestCore)) -> Self {
        let dir = tempfile::tempdir().unwrap();
        // What happens before the window is there interests nobody.
        let (unheard, _) = unbounded();
        let core = Arc::new(TestCore::open(dir.path(), unheard));
        fill(&core);
        let rt = window(core.clone(), size);
        Self { rt, core, dir }
    }

    /// Closes the window and opens another one on the same library.
    pub fn again(self) -> Self {
        self.again_sized(SIZE)
    }

    pub fn again_sized(mut self, size: (f32, f32)) -> Self {
        // Settings are stored a moment after they were changed.
        self.wait(1.0);
        self.rt = window(self.core.clone(), size);
        self
    }

    pub fn state(&self) -> &Window {
        &self.rt.state
    }

    /// Everything that can be read on screen.
    pub fn words(&self) -> String {
        // Dialogs and menus fade out, and are gone for whoever looks.
        let there = self.rt.elements().into_iter().filter(|element| !element.exiting);
        there.filter_map(|element| element.text).collect::<Vec<_>>().join("\n")
    }

    pub fn shows(&self, text: &str) -> bool {
        self.words().contains(text)
    }

    pub fn has(&self, key: &str) -> bool {
        self.rt.elements().into_iter().any(|element| !element.exiting && element.key.as_deref() == Some(key))
    }

    pub fn click(&mut self, key: &str) {
        assert!(self.has(key), "nothing is called {key}; there is\n{}", self.words());
        self.rt.click(key);
        self.settle();
    }

    pub fn press(&mut self, keys: &str) {
        self.rt.key(testing::key(keys));
        self.settle();
    }

    pub fn write(&mut self, text: &str) {
        for letter in text.chars() {
            self.rt.key(KeyEvent { key: Key::Text(letter.into()), mods: Mods::default() });
            self.rt.frame(1.0 / 60.0);
        }
        self.settle();
    }

    pub fn wait(&mut self, seconds: f64) {
        let frames = (seconds * 20.0).ceil() as usize;
        for _ in 0..frames {
            self.rt.frame(seconds / frames as f64);
        }
        self.settle();
    }

    /// Lets the window take in what was done beside it.
    pub fn settle(&mut self) {
        settle(&mut self.rt);
    }

    /// Presses the control with this role and name.
    pub fn choose(&mut self, role: &str, name: &str) {
        let found = self.rt.find_by_role(role, name).is_ok();
        assert!(found, "no {role} is called {name}; there is\n{}", self.words());
        self.rt.click_by_role(role, name);
        self.settle();
    }

    /// Opens the menu at a control and chooses one entry after another.
    pub fn menu(&mut self, key: &str, entries: &[&str]) {
        self.click(key);
        entries.iter().for_each(|entry| self.pick(entry));
    }

    /// Chooses an entry of the menu that is open.
    pub fn pick(&mut self, entry: &str) {
        let menu = self.state().menu.as_ref().unwrap_or_else(|| panic!("no menu is open for {entry}"));
        let labels: Vec<String> = menu.labels().into_iter().map(str::to_owned).collect();
        let role = ["menuitem", "menuitemcheckbox"].into_iter().find(|role| self.rt.find_by_role(role, entry).is_ok());
        let role = role.unwrap_or_else(|| panic!("no entry is called {entry}, but {labels:?}"));
        self.rt.click_by_role(role, entry);
        self.settle();
    }

    /// Presses something while keys are held, written like `Mod+Shift`.
    pub fn click_with(&mut self, held: &str, key: &str) {
        self.hold(held);
        self.click(key);
        self.hold("");
    }

    /// Holds these keys from here on.
    pub fn hold(&mut self, held: &str) {
        let has = |name| held.split('+').any(|key| key == name);
        let mods = Mods { cmd: has("Mod"), ctrl: has("Mod"), shift: has("Shift"), alt: has("Alt"), ..Mods::default() };
        self.rt.physical_key_input_with_modifier(PhysicalInput::Modifiers(mods), None, None, None);
        self.rt.frame(0.0);
    }

    pub fn middle_click(&mut self, key: &str) {
        let (x, y) = self.middle(key);
        self.rt.button_down(x, y, PointerButton::Middle);
        self.rt.button_up(x, y, PointerButton::Middle);
        self.settle();
    }

    /// Opens the menu of an element with the other button of the mouse.
    pub fn right_click(&mut self, key: &str) {
        let (x, y) = self.middle(key);
        self.rt.secondary_down(x, y);
        self.rt.secondary_up(x, y);
        self.settle();
    }

    pub fn double_click(&mut self, key: &str) {
        self.rt.click(key);
        self.rt.click(key);
        self.settle();
    }

    /// Opens a note from the top of the tree.
    pub fn open(&mut self, id: &str) {
        self.click(&format!("line-root/{id}"));
    }

    /// Opens a note wherever it is.
    pub fn go(&mut self, id: &str) {
        let id = id.to_owned();
        self.rt.update(move |w, _| open(w, &id, Open::default()));
        self.settle();
    }

    /// All open pages of a text, in the order of the tabs.
    pub fn texts(&self, note: &str) -> Vec<&Text> {
        let tabs = self.state().the::<Workspace>().tabs();
        let editors = tabs.iter().flat_map(|tab| &tab.panes).filter_map(|pane| pane.page.as_ref()?.editor());
        let texts = editors.filter_map(|editor| match editor {
            Editor::Text(id) => self.state().get(id),
            _ => None,
        });
        texts.filter(|text| text.note() == note).collect()
    }

    /// The key of the page of a text.
    pub fn page_of(&self, note: &str) -> String {
        self.texts(note).first().unwrap_or_else(|| panic!("the text of {note} is open")).key()
    }

    /// The words in the page of a text, saved or not.
    pub fn text(&self, note: &str) -> String {
        self.texts(note).first().map(|text| plain(&json!({ "content": text.read() }))).unwrap_or_default()
    }

    /// Puts the caret at the end of a text.
    pub fn enter_text(&mut self, note: &str) {
        let key = self.page_of(note);
        self.click(&key);
        self.press("Mod+End");
    }

    /// The middle of a letter, by its place in the document.
    pub fn letter(&self, note: &str, pos: usize) -> (f32, f32) {
        let [x, y, w, h] = self.texts(note)[0].where_is(pos).expect("a place in the text");
        (x + w / 2.0 + 1.0, y + h / 2.0)
    }

    pub fn click_at(&mut self, (x, y): (f32, f32)) {
        self.rt.pointer_move(x, y);
        self.rt.pointer_down(x, y);
        self.rt.frame(1.0 / 60.0);
        self.rt.pointer_up(x, y);
        self.settle();
    }

    pub fn double_click_at(&mut self, at: (f32, f32)) {
        self.click_at(at);
        self.click_at(at);
    }

    /// What the key of the element with the keyboard focus is.
    pub fn focused(&self) -> Option<String> {
        self.rt.elements().into_iter().find(|element| element.focused).and_then(|element| element.key)
    }

    /// What stands in a field.
    pub fn value(&self, key: &str) -> String {
        let found = self.rt.elements().into_iter().find(|element| element.key.as_deref() == Some(key));
        found.unwrap_or_else(|| panic!("nothing is called {key}")).text.unwrap_or_default()
    }

    /// The lines of the tree as they are on screen.
    pub fn tree(&self) -> Vec<String> {
        let lines = self.rt.elements().into_iter().filter(|element| element.role == "treeitem");
        lines.filter_map(|line| line.label).collect()
    }

    /// The names of the tabs, with a star at the one in front.
    pub fn tabs(&self) -> Vec<String> {
        let front = self.state().the::<Workspace>().tab().number;
        let tabs = self.rt.elements().into_iter().filter(|element| element.role == "tab");
        let tabs = tabs.filter(|tab| tab.key.as_ref().is_some_and(|key| key.starts_with("tab-")));
        tabs.map(|tab| {
            let star = if tab.key.as_deref() == Some(&format!("tab-{front}")) { "*" } else { "" };
            format!("{}{star}", tab.label.unwrap_or_default())
        })
        .collect()
    }

    /// The key of an element inside the page that is used now, such as `title-3`.
    pub fn here(&self, name: &str) -> String {
        format!("{name}-{}", self.state().the::<Workspace>().pane().number)
    }

    /// The middle of an element, in the window.
    pub fn middle(&self, key: &str) -> (f32, f32) {
        self.rt.find(key).unwrap_or_else(|| panic!("nothing is called {key}"))
    }

    /// The same for one of several with that key, from left to right.
    pub fn middle_of(&self, key: &str, at: usize) -> (f32, f32) {
        let all =
            self.rt.elements().into_iter().filter(|element| !element.exiting && element.key.as_deref() == Some(key));
        let mut all: Vec<[f32; 4]> = all.map(|element| element.rect).collect();
        all.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let [x, y, w, h] = all[at];
        (x + w / 2.0, y + h / 2.0)
    }

    /// Takes hold of one place and lets go at another.
    pub fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.rt.pointer_move(from.0, from.1);
        self.rt.pointer_down(from.0, from.1);
        self.rt.frame(1.0 / 60.0);
        for step in 1..=8 {
            let part = step as f32 / 8.0;
            self.rt.pointer_move(from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part);
            self.rt.frame(1.0 / 60.0);
        }
        self.rt.pointer_up(to.0, to.1);
        self.settle();
    }
}

/// Lets everything come to rest, except for answers that are kept back. All others come
/// at once, so this takes a few frames and no time.
fn settle(rt: &mut Runtime<Window>) {
    for time in std::iter::repeat_n(0.0, 30).chain([1.0 / 60.0; 3]) {
        rt.frame(time);
    }
}

fn window(core: Arc<TestCore>, size: (f32, f32)) -> Runtime<Window> {
    let (events, receive) = unbounded();
    *core.events.lock().unwrap() = events;
    core.forget_calls();
    api::connect(core);
    let begin = |w: &mut Window| {
        start(w, Start { size, buttons: true, maximize: Default::default(), dark: None, themed: None, events: receive })
    };
    let mut rt = testing::open(root, size, begin);
    settle(&mut rt);
    assert!(!tasks::busy());
    rt
}
