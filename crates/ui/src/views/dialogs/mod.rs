//! Dialogs that ask for more than a line. One is open at a time.

mod export;
mod icon;
mod import;
mod new_book;
mod pick;
mod unlock;

use huangnotes_base::Window;
use rune::{Cx, El, Tx};

use crate::views::shell::show_tree;
use crate::views::sidebar::Search;
use crate::views::switcher;

enum Open {
    Book(new_book::NewBook),
    Import(import::Import),
    Export(export::Export),
    Unlock(unlock::Unlock),
    Icon(icon::Icons),
    Pick(pick::Pick),
}

#[derive(Default)]
pub struct Dialogs(Option<Open>);

/// Reaches the dialog of one kind, if that is the one which is open.
macro_rules! part {
    ($name:ident, $kind:ident, $part:ty) => {
        fn $name(w: &mut Window) -> Option<&mut $part> {
            match &mut w.the_mut::<Dialogs>().0 {
                Some(Open::$kind(part)) => Some(part),
                _ => None,
            }
        }
    };
}
part!(book_part, Book, new_book::NewBook);
part!(import_part, Import, import::Import);
part!(export_part, Export, export::Export);
part!(unlock_part, Unlock, unlock::Unlock);
part!(pick_part, Pick, pick::Pick);

fn show(w: &mut Window, dialog: Open) {
    w.the_mut::<Dialogs>().0 = Some(dialog);
}

fn close(w: &mut Window, _: &mut Tx) {
    w.the_mut::<Dialogs>().0 = None;
}

/// Whether something lies over the window that takes all keys.
pub fn busy(w: &Window) -> bool {
    w.the::<Dialogs>().0.is_some() || w.question.is_some() || w.menu.is_some() || switcher::is_open(w)
}

pub fn new_book(w: &mut Window, parent: &str, after: Option<&str>) {
    let dialog = new_book::NewBook::new(w, parent, after);
    show(w, Open::Book(dialog));
}

pub fn import(w: &mut Window, parent: &str) {
    show(w, Open::Import(import::Import::new(parent)));
}

pub fn export(w: &mut Window, id: &str) {
    let dialog = export::Export::new(w, id);
    show(w, Open::Export(dialog));
}

/// Goes to the field above the tree.
pub fn search(w: &mut Window) {
    show_tree(w);
    w.the_mut::<Search>().wanted = true;
}

/// Asks for the password of the protected notes, or for a new one if there is none yet.
/// `then` runs once they are open.
pub fn unlock(w: &mut Window, then: impl Fn(&mut Window, &mut Tx) + 'static) {
    let dialog = unlock::Unlock::new(w, then);
    show(w, Open::Unlock(dialog));
}

/// Asks for an icon. Nothing stands for the one that goes with the kind of the note.
pub fn icon(w: &mut Window, now: Option<String>, done: impl Fn(&mut Window, Option<String>, &mut Tx) + 'static) {
    show(w, Open::Icon(icon::Icons::new(now, done)));
}

/// Asks for a note. Those in `without`, and all inside them, aren't offered.
pub fn pick(
    w: &mut Window,
    title: &str,
    action: &str,
    without: Vec<String>,
    done: impl Fn(&mut Window, String, &mut Tx) + 'static,
) {
    show(w, Open::Pick(pick::Pick::new(title, action, without, done)));
}

pub fn follow(w: &mut Window, tx: &mut Tx) -> bool {
    pick::follow(w, tx)
}

pub fn view(w: &Window, _: &mut Cx<Window>) -> Option<El> {
    Some(match w.the::<Dialogs>().0.as_ref()? {
        Open::Book(dialog) => dialog.view(w),
        Open::Import(dialog) => dialog.view(w),
        Open::Export(dialog) => dialog.view(w),
        Open::Unlock(dialog) => dialog.view(w),
        Open::Icon(dialog) => dialog.view(w),
        Open::Pick(dialog) => dialog.view(w),
    })
}
