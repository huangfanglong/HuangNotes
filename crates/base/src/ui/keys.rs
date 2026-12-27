//! Shortcuts, written `Mod+K`; on a Mac Mod is the command key.

use rune::{Key, KeyEvent};

pub const MAC: bool = cfg!(target_os = "macos");

/// As they are shown.
pub fn write(shortcut: &str) -> String {
    let name = |key: &str| match (key, MAC) {
        ("Mod", true) => "⌘".into(),
        ("Alt", true) => "⌥".into(),
        ("Shift", true) => "⇧".into(),
        ("Enter", true) => "↩".into(),
        ("Mod", false) => "Ctrl".into(),
        ("ArrowLeft", _) => "←".into(),
        ("ArrowRight", _) => "→".into(),
        ("ArrowUp", _) => "↑".into(),
        ("ArrowDown", _) => "↓".into(),
        _ => key.to_owned(),
    };
    shortcut.split('+').map(name).collect::<Vec<String>>().join(if MAC { "" } else { "+" })
}

/// The name of a key as shortcuts have it.
pub fn name(key: &Key) -> Option<String> {
    Some(match key {
        Key::Text(text) if text == " " => "Space".into(),
        Key::Text(text) => text.to_uppercase(),
        Key::Command(' ') => "Space".into(),
        Key::Command(c) => c.to_uppercase().to_string(),
        Key::Enter => "Enter".into(),
        Key::Backspace => "Backspace".into(),
        Key::Delete => "Delete".into(),
        Key::Left => "ArrowLeft".into(),
        Key::Right => "ArrowRight".into(),
        Key::Up => "ArrowUp".into(),
        Key::Down => "ArrowDown".into(),
        Key::Home => "Home".into(),
        Key::End => "End".into(),
        Key::PageUp => "PageUp".into(),
        Key::PageDown => "PageDown".into(),
        Key::Escape => "Escape".into(),
        Key::Tab => "Tab".into(),
        Key::Function(n) => format!("F{n}"),
        _ => return None,
    })
}

pub fn matches(event: &KeyEvent, shortcut: &str) -> bool {
    let mut held: Vec<&str> = shortcut.split('+').collect();
    let Some(key) = held.pop() else { return false };
    let has = |name| held.contains(&name);
    let mods = event.mods;
    // Off a Mac, Control is both the main key and itself.
    let main = mods.cmd || (!MAC && mods.ctrl);
    has("Mod") == main
        && has("Shift") == mods.shift
        && has("Alt") == mods.alt
        && name(&event.key).is_some_and(|name| name.eq_ignore_ascii_case(key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Mods;

    #[test]
    fn shortcuts_are_told_apart() {
        let press = |key, cmd, shift, alt| KeyEvent { key, mods: Mods { cmd, shift, alt, ..Mods::default() } };
        assert!(matches(&press(Key::Command('k'), true, false, false), "Mod+K"));
        assert!(!matches(&press(Key::Command('k'), true, true, false), "Mod+K"));
        assert!(matches(&press(Key::Command('b'), true, false, true), "Mod+Alt+B"));
        assert!(matches(&press(Key::Left, false, false, true), "Alt+ArrowLeft"));
        assert!(matches(&press(Key::Command(','), true, false, false), "Mod+,"));
        assert!(matches(&press(Key::Function(11), false, false, false), "F11"));
        assert_eq!(
            (write("Mod+Shift+K"), write("Alt+ArrowUp")),
            if MAC { ("⌘⇧K".into(), "⌥↑".into()) } else { ("Ctrl+Shift+K".to_owned(), "Alt+↑".to_owned()) }
        );
    }
}
