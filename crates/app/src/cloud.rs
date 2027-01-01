//! How far a program such as OneDrive or Proton Drive has come with a folder it
//! keeps in sync. Windows knows that of every program whose files can be online
//! only. Asking doesn't fetch such a file.

use std::path::{Path, PathBuf};

/// Which of the files are uploaded. `None` if nobody keeps the folder in sync,
/// or Windows doesn't know.
#[cfg(windows)]
pub fn uploaded(folder: &Path, files: &[PathBuf]) -> Option<Vec<bool>> {
    is_kept_in_sync(folder).then(|| files.iter().map(|file| is_uploaded(file)).collect())
}

#[cfg(not(windows))]
pub fn uploaded(_: &Path, _: &[PathBuf]) -> Option<Vec<bool>> {
    None
}

#[cfg(windows)]
fn is_kept_in_sync(folder: &Path) -> bool {
    use windows::Win32::Storage::CloudFilters::{
        CF_SYNC_ROOT_BASIC_INFO, CF_SYNC_ROOT_INFO_BASIC, CfGetSyncRootInfoByPath,
    };
    use windows::core::HSTRING;

    let mut info = CF_SYNC_ROOT_BASIC_INFO::default();
    let size = size_of_val(&info) as u32;
    // SAFETY: the buffer has the size that is given and outlives the call.
    unsafe {
        CfGetSyncRootInfoByPath(&HSTRING::from(folder), CF_SYNC_ROOT_INFO_BASIC, (&raw mut info).cast(), size, None)
    }
    .is_ok()
}

#[cfg(windows)]
fn is_uploaded(file: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::{ERROR_NOT_A_CLOUD_FILE, HANDLE};
    use windows::Win32::Storage::CloudFilters::{
        CF_IN_SYNC_STATE_IN_SYNC, CF_PLACEHOLDER_BASIC_INFO, CF_PLACEHOLDER_INFO_BASIC,
        CF_PLACEHOLDER_MAX_FILE_IDENTITY_LENGTH, CfGetPlaceholderInfo,
    };

    const READ_ATTRIBUTES: u32 = 0x80;
    const SHARE_ALL: u32 = 7;
    const WORDS: usize =
        (size_of::<CF_PLACEHOLDER_BASIC_INFO>() + CF_PLACEHOLDER_MAX_FILE_IDENTITY_LENGTH as usize) / 8 + 1;

    // One that was deleted meanwhile doesn't have to go anywhere. The same goes
    // for one that can't be asked about: nobody should wait for it for ever.
    let Ok(file) = std::fs::OpenOptions::new().access_mode(READ_ATTRIBUTES).share_mode(SHARE_ALL).open(file) else {
        return true;
    };
    // Words, so that the structure at the beginning is aligned.
    let mut info = [0u64; WORDS];
    // SAFETY: the buffer has the size that is given, holds the longest answer
    // there is, and outlives the call. The handle is open as long as `file`.
    let answer = unsafe {
        CfGetPlaceholderInfo(
            HANDLE(file.as_raw_handle()),
            CF_PLACEHOLDER_INFO_BASIC,
            info.as_mut_ptr().cast(),
            size_of_val(&info) as u32,
            None,
        )
    };
    match answer {
        // SAFETY: Windows has filled in the structure.
        Ok(()) => {
            unsafe { &*info.as_ptr().cast::<CF_PLACEHOLDER_BASIC_INFO>() }.InSyncState == CF_IN_SYNC_STATE_IN_SYNC
        }
        // The program hasn't taken it up yet.
        Err(e) if e.code() == ERROR_NOT_A_CLOUD_FILE.to_hresult() => false,
        Err(_) => true,
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn an_ordinary_folder_is_uploaded_by_nobody() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a");
        std::fs::write(&file, "one").unwrap();
        assert_eq!(uploaded(dir.path(), std::slice::from_ref(&file)), None);
        // Nobody has taken it up. Windows on the machines of GitHub can't be asked about that.
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            assert!(!is_uploaded(&file));
        }
        // One that is gone needs nobody.
        assert!(is_uploaded(&dir.path().join("gone")));
    }
}
