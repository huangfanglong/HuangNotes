//! What the keys do, as people know it from Excel.

use rune::{Key, KeyEvent};

use crate::address::Axis;
use crate::selection::{Direction, Whole};
use crate::sheet::{Sheet, Way};

fn arrow(key: &Key) -> Option<Direction> {
    Some(match key {
        Key::Up => Direction::Up,
        Key::Down => Direction::Down,
        Key::Left => Direction::Left,
        Key::Right => Direction::Right,
        _ => return None,
    })
}

/// The letter or sign that goes with Ctrl.
fn letter(key: &Key) -> Option<char> {
    match key {
        Key::Command(letter) => Some(letter.to_ascii_lowercase()),
        Key::Text(text) => {
            let mut letters = text.chars();
            letters.next().filter(|_| letters.next().is_none()).map(|letter| letter.to_ascii_lowercase())
        }
        _ => None,
    }
}

/// Handles a key and says whether it did. What it leaves goes to the text field, and on to
/// the app.
pub fn press(sheet: &mut Sheet, event: &KeyEvent) -> bool {
    if sheet.entry.is_open() { while_typing(sheet, event) } else { on_grid(sheet, event) }
}

/// Whether Ctrl is held, or on a Mac the command key.
pub fn is_main(event: &KeyEvent) -> bool {
    event.mods.cmd || event.mods.ctrl
}

fn while_typing(sheet: &mut Sheet, event: &KeyEvent) -> bool {
    let (shift, alt, main) = (event.mods.shift, event.mods.alt, is_main(event));
    match &event.key {
        Key::Escape => {
            sheet.cancel();
            return true;
        }
        Key::Enter => {
            if alt {
                sheet.insert("\n");
            } else if main {
                sheet.commit(true);
            } else {
                sheet.commit(false);
                sheet.advance(Axis::Row, shift);
            }
            return true;
        }
        Key::Tab => {
            if main || alt {
                return false;
            }
            sheet.commit(false);
            sheet.advance(Axis::Col, shift);
            return true;
        }
        Key::Function(2) => {
            sheet.entry.quick = !sheet.entry.quick;
            return true;
        }
        Key::Function(4) => {
            sheet.toggle_fixed();
            return true;
        }
        key if main && !alt && !shift && letter(key) == Some('b') => {
            sheet.toggle_bold();
            return true;
        }
        _ => {}
    }
    if !sheet.entry.quick || alt {
        return false;
    }
    let arrow = arrow(&event.key);
    if let Some(direction) = arrow
        && sheet.points()
    {
        sheet.point_with(direction, shift, main);
        return true;
    }
    // Vietnamese input methods select with Shift+Left what they are about to replace.
    let leaves = arrow.is_some() || matches!(event.key, Key::Home | Key::End | Key::PageUp | Key::PageDown);
    if shift || !leaves {
        return false;
    }
    sheet.commit(false);
    on_grid(sheet, event)
}

fn on_grid(sheet: &mut Sheet, event: &KeyEvent) -> bool {
    let (shift, alt, main) = (event.mods.shift, event.mods.alt, is_main(event));
    if let Some(direction) = arrow(&event.key) {
        // Alt with an arrow goes back to the note before.
        if !alt {
            sheet.go(direction, Way { extend: shift, jump: main, count: 1 });
        }
        return !alt;
    }
    if main {
        return !alt && with_control(sheet, &event.key, shift);
    }
    match &event.key {
        Key::Enter if !alt => sheet.advance(Axis::Row, shift),
        // Escape lets go of Tab, so that the keyboard can leave the sheet.
        Key::Tab if !alt && !sheet.released => sheet.advance(Axis::Col, shift),
        Key::Escape => {
            sheet.released = sheet.cut.take().is_none();
            return !sheet.released;
        }
        key @ (Key::Home | Key::End) => sheet.go_to_end(*key == Key::End, false, shift),
        key @ (Key::PageUp | Key::PageDown) => {
            let direction = match (key, alt) {
                (Key::PageUp, false) => Direction::Up,
                (Key::PageUp, true) => Direction::Left,
                (_, false) => Direction::Down,
                (_, true) => Direction::Right,
            };
            sheet.page(direction, shift);
        }
        Key::Text(text) if text == " " && shift => {
            let is_column = sheet.selection.whole == Some(Whole::Columns);
            sheet.select_whole(if is_column { Whole::All } else { Whole::Rows });
        }
        Key::Function(2) if !sheet.is_readonly() => {
            sheet.begin(None, false);
        }
        Key::Delete | Key::Backspace if !sheet.is_readonly() => sheet.clear(),
        _ => return false,
    }
    true
}

fn with_control(sheet: &mut Sheet, key: &Key, shift: bool) -> bool {
    let is_readonly = sheet.is_readonly();
    match (key, letter(key)) {
        (Key::Home | Key::End, _) => sheet.go_to_end(*key == Key::End, true, shift),
        (_, Some('a')) => sheet.select_all(),
        (_, Some(' ')) => {
            let is_row = sheet.selection.whole == Some(Whole::Rows);
            sheet.select_whole(if is_row { Whole::All } else { Whole::Columns });
        }
        _ if is_readonly => return false,
        (_, Some('z')) if shift => sheet.redo(),
        (_, Some('z')) => sheet.undo(),
        (_, Some('y')) => sheet.redo(),
        (_, Some('b')) if !shift => sheet.toggle_bold(),
        // Ctrl+Shift+R replaces in the whole book.
        (_, Some('d')) if !shift => sheet.fill_from(Axis::Row),
        (_, Some('r')) if !shift => sheet.fill_from(Axis::Col),
        (_, Some(';')) => sheet.type_today(),
        _ => return false,
    }
    true
}
