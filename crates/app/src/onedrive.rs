//! Finds the folder that OneDrive keeps in sync on this computer, and tells
//! whether it does so at the moment. HuangNotes never signs in to OneDrive
//! itself; it only puts encrypted files there.

use std::path::PathBuf;

use serde::Serialize;

/// The folder HuangNotes makes in OneDrive.
pub const FOLDER: &str = "HuangNotes";

/// What to say while nobody takes the files from there.
pub const NOT_RUNNING: &str =
    "OneDrive isn't running on this computer. Start it, and your notes go on to your other devices.";

/// Some people don't let OneDrive start with Windows. Its files then stay on
/// this computer, and nothing about the folder shows it.
#[cfg(windows)]
pub fn is_running() -> bool {
    // If Windows doesn't tell, nobody should be worried.
    program_is_running("OneDrive.exe").unwrap_or(true)
}

/// Only Windows is known to come with it switched off.
#[cfg(not(windows))]
pub fn is_running() -> bool {
    true
}

/// Whether the user who is signed in here has this program open.
#[cfg(windows)]
fn program_is_running(name: &str) -> windows::core::Result<bool> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;

    let session = |process: u32| {
        let mut id = 0;
        // SAFETY: `id` outlives the call.
        unsafe { ProcessIdToSessionId(process, &mut id) }.map(|()| id)
    };
    let mine = session(std::process::id())?;
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    // SAFETY: the entry carries its size and outlives the calls, and the list is
    // closed after the last of them.
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
        let mut next = Process32FirstW(list, &mut entry);
        let mut found = false;
        while next.is_ok() && !found {
            let end = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            found = String::from_utf16_lossy(&entry.szExeFile[..end]).eq_ignore_ascii_case(name)
                && session(entry.th32ProcessID).is_ok_and(|id| id == mine);
            next = Process32NextW(list, &mut entry);
        }
        CloseHandle(list)?;
        Ok(found)
    }
}

/// A OneDrive account that is set up on this computer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OneDrive {
    /// The account's address, or its folder if that isn't known.
    pub name: String,
    pub path: PathBuf,
}

/// All accounts, the personal one first.
pub fn find() -> Vec<OneDrive> {
    // For tests, and for a folder that isn't found.
    let mut found = match std::env::var_os("HUANGNOTES_ONEDRIVE") {
        Some(path) => vec![OneDrive { name: path.to_string_lossy().into(), path: path.into() }],
        None => accounts(),
    };
    found.retain(|one| one.path.is_dir());
    found
}

#[cfg(windows)]
fn accounts() -> Vec<OneDrive> {
    let found = in_registry(&registry);
    if !found.is_empty() {
        return found;
    }
    // Set for every program once OneDrive has been signed in to.
    let path = std::env::var_os("OneDriveConsumer").or_else(|| std::env::var_os("OneDrive"));
    path.map(|path| OneDrive { name: path.to_string_lossy().into(), path: path.into() }).into_iter().collect()
}

/// What OneDrive notes about the accounts it is signed in to.
#[cfg(windows)]
fn in_registry(read: &dyn Fn(&str, &str) -> Option<String>) -> Vec<OneDrive> {
    let names = std::iter::once("Personal".to_owned()).chain((1..=9).map(|n| format!("Business{n}")));
    names
        .filter_map(|account| {
            let key = format!(r"Software\Microsoft\OneDrive\Accounts\{account}");
            let path = read(&key, "UserFolder").filter(|path| !path.is_empty())?;
            let name = read(&key, "UserEmail").filter(|name| !name.is_empty()).unwrap_or_else(|| path.clone());
            Some(OneDrive { name, path: path.into() })
        })
        .collect()
}

/// A text of the user's own part of the registry.
#[cfg(windows)]
fn registry(key: &str, value: &str) -> Option<String> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
    use windows::core::HSTRING;

    let mut text = [0u16; 1024];
    let mut bytes = size_of_val(&text) as u32;
    // SAFETY: the buffer is as large as `bytes` says and outlives the call.
    let done = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(value),
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    done.ok().ok()?;
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    Some(String::from_utf16_lossy(&text[..end]))
}

#[cfg(not(windows))]
fn accounts() -> Vec<OneDrive> {
    let Some(home) = std::env::home_dir() else { return Vec::new() };
    // On a Mac each account has a folder of its own: OneDrive-Personal, OneDrive-Contoso.
    let mut found: Vec<PathBuf> = std::fs::read_dir(home.join("Library/CloudStorage"))
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("OneDrive")))
        .collect();
    found.sort_by_key(|path| (!path.to_string_lossy().ends_with("-Personal"), path.clone()));
    if found.is_empty() {
        found.push(home.join("OneDrive"));
    }
    found.into_iter().map(|path| OneDrive { name: path.to_string_lossy().into(), path }).collect()
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn reads_what_onedrive_notes_about_its_accounts() {
        let one = |name: &str, path: &str| OneDrive { name: name.into(), path: path.into() };
        let read = |key: &str, value: &str| {
            Some(match (key.rsplit('\\').next()?, value) {
                ("Personal", "UserFolder") => r"C:\Users\mai\OneDrive".into(),
                ("Personal", "UserEmail") => "mai@example.com".into(),
                ("Business1", "UserFolder") => r"C:\Users\mai\OneDrive - Contoso".into(),
                // Signed out again.
                ("Business2", "UserFolder") => String::new(),
                _ => return None,
            })
        };
        assert_eq!(
            in_registry(&read),
            [
                one("mai@example.com", r"C:\Users\mai\OneDrive"),
                one(r"C:\Users\mai\OneDrive - Contoso", r"C:\Users\mai\OneDrive - Contoso"),
            ]
        );
        assert!(in_registry(&|_, _| None).is_empty());
    }

    #[test]
    fn knows_which_programs_run() {
        let this = std::env::current_exe().unwrap();
        assert!(program_is_running(&this.file_name().unwrap().to_string_lossy().to_uppercase()).unwrap());
        assert!(!program_is_running("No such program.exe").unwrap());
    }

    #[test]
    fn a_missing_text_is_no_error() {
        assert_eq!(registry(r"Software\Microsoft\Windows\CurrentVersion", "HuangNotes has no such value"), None);
    }
}
