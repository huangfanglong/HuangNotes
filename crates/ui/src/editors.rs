//! The editors of notes. Nothing else in this crate knows which of them edits what.

use huangnotes_base::look::Look;
use huangnotes_base::spelling::Spelling;
use huangnotes_base::types::{Changes, Kind};
use huangnotes_base::{Id, Window};
use huangnotes_boards::connections as graph;
use huangnotes_boards::map::{self, RelationMap};
use huangnotes_boards::mindmap::{self, Mindmap};
use huangnotes_editor::page::{self, Dragged, Text, plain_setting};
pub use huangnotes_editor::page::{Around, Comment, Counted, Heading, Tone, Toned};
use huangnotes_editor::typing::{Print, Quotes as Printed};
use huangnotes_sheet::{self as sheet, Sheet};
use huangnotes_sketch::{self as sketch, Sketch};
use rune::{Cx, El, PayloadHover, Tx, el};
use serde_json::Value;

use crate::state::settings::{Quotes, Settings, settings};
use crate::state::workspace::{Open, View, Where, open, workspace_mut};
use crate::views::tree::{Carried, carried};

/// The editor of one note on one page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Editor {
    Text(Id<Text>),
    Sheet(Id<Sheet>),
    Mindmap(Id<Mindmap>),
    Map(Id<RelationMap>),
    Sketch(Id<Sketch>),
}

/// How the page wants its text to be.
#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    pub look: Look,
    /// A break is a pause between scenes, not a line.
    pub in_book: bool,
    pub scene_break: String,
    pub language: Option<String>,
    pub readonly: bool,
    /// Keeps the line being written at the same height.
    pub typewriter: bool,
    /// Only the paragraph being written is as dark as usual.
    pub dim: bool,
    pub print: Print,
    /// The notes inside it are listed below it.
    pub followed: bool,
}

/// Runs something with the part of an editor, whatever it is.
macro_rules! part {
    ($editor:expr, $id:ident => $work:expr) => {
        match $editor {
            Editor::Text($id) => $work,
            Editor::Sheet($id) => $work,
            Editor::Mindmap($id) => $work,
            Editor::Map($id) => $work,
            Editor::Sketch($id) => $work,
        }
    };
}

impl Editor {
    /// Nothing for a kind that a newer version of the app has made.
    pub fn open(w: &mut Window, kind: Kind, note: &str, title: &str, content: &Value, readonly: bool) -> Option<Self> {
        Some(match kind {
            Kind::Root | Kind::Book => return None,
            Kind::Text => {
                let mut setting = plain_setting(settings(w).look(false));
                setting.readonly = readonly;
                Self::Text(w.add(Text::new(note, content, setting)))
            }
            Kind::Sheet => Self::Sheet(w.add(Sheet::new(content, readonly))),
            Kind::Mindmap => Self::Mindmap(w.add(Mindmap::new(content, title, readonly))),
            Kind::Map => Self::Map(w.add(RelationMap::new(content, title, readonly))),
            Kind::Sketch => Self::Sketch(w.add(Sketch::new(content, readonly))),
        })
    }

    pub fn close(self, w: &mut Window) {
        part!(self, id => drop(w.remove(id)));
    }

    /// Another device changed the note, or another page that shows it.
    pub fn replace(self, w: &mut Window, content: &Value) {
        part!(self, id => if let Some(part) = w.get_mut(id) { part.replace(content) });
    }

    pub fn read(self, w: &Window) -> Option<Value> {
        part!(self, id => w.get(id).map(|part| part.read()))
    }

    /// Keeps what was only begun, such as half a formula, before the editor goes away.
    pub fn finish(self, w: &mut Window) {
        if let Self::Sheet(id) = self
            && let Some(sheet) = w.get_mut(id)
        {
            sheet.finish();
        }
    }

    /// Rises with every change that has to be saved.
    pub fn edits(self, w: &Window) -> u64 {
        part!(self, id => w.get(id).map_or(0, |part| part.edits()))
    }
}

impl Editor {
    /// Puts the caret into it, at its beginning.
    pub fn enter(self, w: &mut Window, tx: &mut Tx) {
        match self {
            Self::Text(id) => {
                if let Some(text) = w.get_mut(id) {
                    text.enter(tx);
                }
            }
            Self::Sheet(id) => sheet::enter(id, tx),
            Self::Mindmap(id) => mindmap::focus(id, tx),
            Self::Map(id) => map::focus(id, tx),
            Self::Sketch(id) => sketch::enter(id, tx),
        }
    }

    /// A text is as wide as its page and keeps its margins itself. All others fill what
    /// they are given. `within` is the key of what scrolls the page.
    pub fn view(self, w: &Window, cx: &mut Cx<Window>, page: f32, within: &str) -> El {
        match self {
            Self::Text(id) => taking_notes(id, page::view(id, w, cx, page, within)),
            Self::Sheet(id) => sheet::view(id, w, cx),
            Self::Mindmap(id) => mindmap::view(id, w, cx),
            Self::Map(id) => map::view(id, w, cx),
            Self::Sketch(id) => sketch::view(id, w, cx),
        }
    }

    /// The bar for finding, for the upper right corner of the page.
    pub fn find_bar(self, w: &Window) -> Option<El> {
        let Self::Text(id) = self else { return None };
        page::find_bar(id, w)
    }

    /// Tells a text how it is set now.
    pub fn set(self, w: &mut Window, setting: Setting) {
        let Self::Text(id) = self else { return };
        let Some(text) = w.get_mut(id) else { return };
        let Setting { look, in_book, scene_break, language, readonly, typewriter, dim, print, followed } = setting;
        text.set(page::Setting {
            in_book,
            scene_break,
            language,
            readonly,
            typewriter,
            dim,
            print,
            followed,
            ..plain_setting(look)
        });
    }

    /// Whether it can only be looked at, as in the trash. Texts are told with everything else.
    pub fn set_readonly(self, w: &mut Window, readonly: bool) {
        match self {
            Self::Text(_) => {}
            Self::Sheet(id) => drop(w.get_mut(id).map(|part| part.set_readonly(readonly))),
            Self::Mindmap(id) => drop(w.get_mut(id).map(|part| part.set_readonly(readonly))),
            Self::Map(id) => drop(w.get_mut(id).map(|part| part.set_readonly(readonly))),
            Self::Sketch(id) => drop(w.get_mut(id).map(|part| part.set_readonly(readonly))),
        }
    }

    /// Where it marks misspelled words. Texts are told with everything else.
    pub fn set_spelling(self, w: &mut Window, spelling: Spelling) {
        match self {
            Self::Text(_) | Self::Sketch(_) => {}
            Self::Sheet(id) => drop(w.get_mut(id).map(|part| part.set_spelling(spelling))),
            Self::Mindmap(id) => drop(w.get_mut(id).map(|part| part.set_spelling(spelling))),
            Self::Map(id) => drop(w.get_mut(id).map(|part| part.set_spelling(spelling))),
        }
    }

    /// Maps say the title of their note.
    pub fn set_title(self, w: &mut Window, title: &str) {
        match self {
            Self::Mindmap(id) => drop(w.get_mut(id).map(|part| part.set_title(title))),
            Self::Map(id) => drop(w.get_mut(id).map(|part| part.set_title(title))),
            _ => {}
        }
    }

    /// Something in the library is different now, which may be shown in it.
    pub fn changed(self, w: &mut Window, changes: &Changes) {
        match self {
            Self::Mindmap(id) => mindmap::changed(id, w, changes),
            Self::Map(id) => map::changed(id, w, changes),
            _ => {}
        }
    }

    /// Nobody looks at it any more, so nothing in it goes on playing.
    pub fn rest(self, w: &Window) {
        if let Self::Text(id) = self
            && let Some(text) = w.get(id)
        {
            text.pause();
        }
    }

    /// Nothing for what isn't a text.
    pub fn count(self, w: &Window) -> Option<Counted> {
        let Self::Text(id) = self else { return None };
        w.get(id).map(Text::counted)
    }

    pub fn headings(self, w: &Window) -> Vec<Heading> {
        let Self::Text(id) = self else { return Vec::new() };
        w.get(id).map(Text::headings).unwrap_or_default()
    }

    pub fn comments(self, w: &Window) -> Vec<Comment> {
        let Self::Text(id) = self else { return Vec::new() };
        w.get(id).map(Text::comments).unwrap_or_default()
    }

    pub fn go_to_heading(self, w: &mut Window, block: usize, tx: &mut Tx) {
        if let Self::Text(id) = self
            && let Some(text) = w.get_mut(id)
        {
            text.go_to_block(block, tx);
        }
    }

    pub fn go_to_comment(self, w: &mut Window, comment: &Comment, tx: &mut Tx) {
        if let Self::Text(id) = self
            && let Some(text) = w.get_mut(id)
        {
            text.go_to_comment(&comment.id, tx);
        }
    }

    /// Goes to words that a search has found, with the bar for finding open.
    pub fn find(self, w: &mut Window, words: &str, tx: &mut Tx) {
        if let Self::Text(id) = self
            && let Some(text) = w.get_mut(id)
        {
            text.find(Some(words), tx);
        }
    }
}

/// A text that is only read: a chapter of a book, or an earlier version of a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Still(Id<Text>);

/// How such a text is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct StillSetting {
    pub look: Look,
    /// What is printed between scenes. Without it a break is a line.
    pub scene_break: Option<String>,
    pub language: Option<String>,
    /// The number of its first footnote.
    pub first_note: usize,
    /// How many steps smaller its headings are, because others stand above them.
    pub deeper: u32,
}

impl StillSetting {
    fn page(self) -> page::Setting {
        page::Setting {
            in_book: self.scene_break.is_some(),
            scene_break: self.scene_break.unwrap_or_default(),
            language: self.language,
            readonly: true,
            part: Some(page::Part { first_note: self.first_note, deeper: self.deeper }),
            ..plain_setting(self.look)
        }
    }
}

impl Still {
    pub fn open(w: &mut Window, note: &str, content: &Value, setting: StillSetting) -> Self {
        Self(w.add(Text::new(note, content, setting.page())))
    }

    pub fn close(self, w: &mut Window) {
        self.rest(w);
        w.remove(self.0);
    }

    pub fn set(self, w: &mut Window, setting: StillSetting) {
        let setting = setting.page();
        if let Some(text) = w.get_mut(self.0).filter(|text| *text.setting() != setting) {
            text.set(setting);
        }
    }

    /// Nobody looks at it any more, so nothing in it goes on playing.
    pub fn rest(self, w: &Window) {
        Editor::Text(self.0).rest(w);
    }

    /// Colours what is different in another version.
    pub fn tint(self, w: &mut Window, toned: &[Toned]) {
        if let Some(text) = w.get_mut(self.0) {
            text.tint(toned);
        }
    }

    /// The first block of it that can be seen now.
    pub fn first_in_sight(self, w: &Window) -> usize {
        w.get(self.0).map_or(0, Text::first_in_sight)
    }

    /// Marks the block that is being read aloud.
    pub fn say(self, w: &mut Window, block: Option<usize>) {
        if let Some(text) = w.get_mut(self.0) {
            text.say(block);
        }
    }

    pub fn show_said(self, w: &Window, tx: &mut Tx) {
        if let Some(text) = w.get(self.0) {
            text.show_said(tx);
        }
    }

    pub fn view(self, w: &Window, around: &Around, page: f32, within: &str) -> El {
        page::show(self.0, w, around, page, within)
    }
}

/// Notes of the tree can be let go on a text.
fn taking_notes(id: Id<Text>, page: El) -> El {
    page.accepts_payload(|_: &Window, payload| payload.is::<Carried>())
        .on_payload_hover(move |w: &mut Window, hover: &PayloadHover, _: &mut Tx| {
            if let Some(text) = w.get_mut(id) {
                text.hold_over(hover.point().map(|at| (at.window_x, at.window_y)));
            }
        })
        .on_payload_drop_as(move |w: &mut Window, what: &Carried, at, tx: &mut Tx| {
            let row = &what.row;
            let note = Dragged { id: row.id.clone(), title: row.title.clone(), kind: row.kind };
            w.lend(id, |text, _| {
                text.hold_over(Some((at.window_x, at.window_y)));
                text.drop_notes(id, &[note], tx);
            });
        })
}

/// How typed quotes and dashes are printed.
pub fn print(settings: &Settings) -> Print {
    let quotes = match settings.quotes {
        Quotes::Curly => Printed::Curly,
        Quotes::German => Printed::German,
        Quotes::French => Printed::French,
        Quotes::Cjk => Printed::Cjk,
        Quotes::Straight => Printed::Straight,
    };
    Print { quotes, dashes: settings.dashes }
}

/// A sheet as text, for other programs.
pub fn sheet_as_csv(content: &Value) -> String {
    sheet::to_csv(content)
}

/// A mind map as a picture, for other programs.
pub fn mindmap_as_svg(content: &Value) -> String {
    mindmap::to_svg(content)
}

/// What a sheet, mind map or sketch looks like, without its tools.
pub fn preview(w: &Window, kind: Kind, content: &Value, _title: &str) -> El {
    match kind {
        Kind::Sheet => sheet::preview(content, w),
        Kind::Mindmap => mindmap::preview(content, w),
        Kind::Sketch => sketch::preview(content, w),
        _ => el(),
    }
}

/// The notes around one, drawn as a graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Connections(Id<graph::Connections>);

impl Connections {
    pub fn open(w: &mut Window, note: &str) -> Self {
        Self(w.add(graph::Connections::new(note)))
    }

    pub fn close(self, w: &mut Window) {
        w.remove(self.0);
    }

    /// Another note goes to the middle, and the others move along.
    pub fn centre(self, w: &mut Window, note: &str) {
        graph::centre(self.0, w, note);
    }

    pub fn changed(self, w: &mut Window, changes: &Changes) {
        graph::changed(self.0, w, changes);
    }

    pub fn view(self, w: &Window, cx: &mut Cx<Window>) -> El {
        graph::view(self.0, w, cx).key("connections")
    }
}

/// What the boards can ask the app to do.
pub fn boards() -> huangnotes_boards::Host {
    let show = |w: &mut Window, note: &str, place: huangnotes_boards::Where, _: &mut Tx| {
        let place = match place {
            huangnotes_boards::Where::Here => Where::Here,
            huangnotes_boards::Where::Beside => Where::Beside,
            huangnotes_boards::Where::Tab => Where::Tab,
        };
        open(w, note, Open::at(place));
    };
    let centre = |w: &mut Window, note: &str, _: &mut Tx| workspace_mut(w).visit(View::Graph(note.into()));
    huangnotes_boards::Host::new(show, centre).dragged(carried)
}
