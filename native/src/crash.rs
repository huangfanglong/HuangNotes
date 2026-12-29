//! Writes down what ended the app. Nobody sees what a program with a window prints, so nothing
//! would be left of an error that closes it.

use std::backtrace::Backtrace;
use std::fmt::Display;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::panic;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use huangnotes_base::time;

/// Beside the library, not in it: it is about this computer and stays there.
const FILE: &str = "crashes.txt";
/// Once it is longer it begins anew. An error in the background can come again and again.
const LONGEST: u64 = 500_000;
/// How much of what an error says is kept, in letters. Some quote the text they are about, and
/// that may be protected.
const SAID: usize = 300;

struct Report {
    file: PathBuf,
    /// Which program it was. That is found out at the start, because some errors leave little
    /// room for doing anything.
    program: String,
}

static REPORT: OnceLock<Report> = OnceLock::new();

/// From now on writes down every error that ends the program, or something it does in the
/// background.
pub fn watch(data: &Path) {
    let report = REPORT.get_or_init(|| Report { file: data.join(FILE), program: program() });
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        before(info);
        let thread = std::thread::current();
        let place = info.location().map(ToString::to_string).unwrap_or_default();
        report.add(
            &format!("Error in {}", thread.name().unwrap_or("a thread without a name")),
            info.payload_as_str().unwrap_or("It says nothing."),
            &format!("{place}\n{}", way()),
        );
    }));
    #[cfg(windows)]
    faults::watch();
}

/// Not even the window could be opened.
pub fn no_start(why: &impl Display) {
    if let Some(report) = REPORT.get() {
        report.add("HuangNotes couldn't start", &why.to_string(), "");
    }
}

/// The version, and when its file was made, which tells it from others of the same version.
fn program() -> String {
    let made = std::env::current_exe().and_then(|file| file.metadata()?.modified()).ok();
    let made = made.and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok());
    let made = made.map(|since| format!(" of {}", time::date_time(since.as_millis() as i64)));
    format!("HuangNotes {}{}", env!("CARGO_PKG_VERSION"), made.unwrap_or_default())
}

/// The functions that led to an error, the last one first. Where their names aren't known,
/// their places in the program tell which they are.
fn way() -> String {
    let way = format!("{:#}", Backtrace::force_capture());
    let own = way.lines().filter(|line| !line.contains("/rustc/")).map(|line| {
        let address = line.split_whitespace().find_map(|word| word.strip_prefix("0x"));
        match address.and_then(|digits| Some((digits, usize::from_str_radix(digits, 16).ok()?))) {
            Some((digits, address)) => line.replacen(&format!("0x{digits}"), &place(address), 1),
            None => line.to_owned(),
        }
    });
    own.collect::<Vec<_>>().join("\n")
}

/// In which file an address is, and how far from its beginning. Alone it says nothing later,
/// because a program is somewhere else in the memory every time.
#[cfg(windows)]
fn place(address: usize) -> String {
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::System::LibraryLoader::*;
    use windows::core::PCWSTR;

    let how = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    let (mut module, mut name) = (HMODULE::default(), [0; 260]);
    // SAFETY: asked like this, any address will do, and the name is written into a place whose
    // length is known.
    let length = unsafe {
        if GetModuleHandleExW(how, PCWSTR(std::ptr::without_provenance(address)), &mut module).is_err() {
            return format!("{address:#x}");
        }
        GetModuleFileNameW(Some(module), &mut name) as usize
    };
    let name = String::from_utf16_lossy(&name[..length]);
    let file = name.rsplit('\\').next().unwrap_or_default();
    format!("{file}+{:#x}", address - module.0.addr())
}

#[cfg(not(windows))]
fn place(address: usize) -> String {
    format!("{address:#x}")
}

impl Report {
    fn add(&self, what: &str, said: &str, more: &str) {
        let said: String = said.chars().take(SAID).collect();
        let (now, more) = (time::date_time(time::now()), more.trim_end());
        // If this fails too, there is nobody left to tell.
        let _ = self.write(&format!("{now}\n{}\n{what}: {said}\n{more}\n\n\n", self.program));
    }

    fn write(&self, entry: &str) -> std::io::Result<()> {
        if let Some(folder) = self.file.parent() {
            fs::create_dir_all(folder)?;
        }
        let anew = fs::metadata(&self.file).is_ok_and(|file| file.len() > LONGEST);
        let mut open = OpenOptions::new();
        if anew {
            open.write(true).truncate(true)
        } else {
            open.append(true)
        };
        open.create(true).open(&self.file)?.write_all(entry.as_bytes())
    }
}

/// What Windows ends a program for: it reads where nothing is, or calls itself without end.
#[cfg(windows)]
mod faults {
    use windows::Win32::System::Diagnostics::Debug::{EXCEPTION_POINTERS, SetUnhandledExceptionFilter};

    pub fn watch() {
        unsafe { SetUnhandledExceptionFilter(Some(on_fault)) };
    }

    /// There may be hardly any room left for this, so it only says where it was.
    unsafe extern "system" fn on_fault(fault: *const EXCEPTION_POINTERS) -> i32 {
        const AS_ALWAYS: i32 = 0;
        // SAFETY: Windows describes what happened, and that stays until this returns.
        let found = unsafe { *(*fault).ExceptionRecord };
        if let Some(report) = super::REPORT.get() {
            let place = super::place(found.ExceptionAddress.addr());
            report.add("Windows ended it", &format!("{:#x}", found.ExceptionCode.0), &place);
        }
        // Windows goes on and makes a note of its own.
        AS_ALWAYS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Calls itself until there is no room left.
    fn endless(depth: u64) -> u64 {
        let room = std::hint::black_box([depth; 64]);
        if depth == u64::MAX { 0 } else { endless(depth + 1) + room[depth as usize % 64] }
    }

    #[test]
    fn whatever_ends_the_program_is_written_down() {
        // It is this test that ends, in a program of its own.
        if let (Ok(how), Ok(data)) = (std::env::var("HUANGNOTES_ENDS"), std::env::var("HUANGNOTES_DATA")) {
            #[cfg(windows)]
            unsafe {
                // Windows shouldn't show anything because of it.
                use windows::Win32::System::Diagnostics::Debug::{SEM_NOGPFAULTERRORBOX, SetErrorMode};
                SetErrorMode(SEM_NOGPFAULTERRORBOX);
            }
            watch(Path::new(&data));
            match how.as_str() {
                "error" => panic!("{}", "ắ".repeat(1000)),
                "nowhere" => unsafe { std::ptr::null_mut::<u8>().wrapping_add(16).write_volatile(1) },
                _ => println!("{}", endless(1)),
            }
        }
        let ends = |how: &str| {
            let dir = tempfile::tempdir().unwrap();
            let name = "crash::tests::whatever_ends_the_program_is_written_down";
            let mut again = std::process::Command::new(std::env::current_exe().unwrap());
            again.args(["--exact", name]).env("HUANGNOTES_ENDS", how).env("HUANGNOTES_DATA", dir.path().join("new"));
            assert!(!again.output().unwrap().status.success(), "{how}");
            fs::read_to_string(dir.path().join("new").join(FILE)).unwrap()
        };
        let error = ends("error");
        assert!(error.contains("Error in crash::tests::") && error.contains("crash.rs:"), "{error}");
        // Only the beginning of what it says, and that whole letter for letter.
        assert_eq!(error.matches('ắ').count(), SAID);
        if cfg!(windows) {
            for (how, said) in [("nowhere", "0xc0000005"), ("endless", "0xc00000fd")] {
                let found = ends(how);
                assert!(found.contains(&format!("Windows ended it: {said}\n")) && found.contains(".exe+0x"), "{found}");
            }
        }
    }

    #[test]
    fn the_file_begins_anew_when_it_is_long() {
        let dir = tempfile::tempdir().unwrap();
        let report = Report { file: dir.path().join(FILE), program: "HuangNotes".into() };
        let kept = || fs::read_to_string(&report.file).unwrap();
        report.add("Error", "one", "");
        report.add("Error", "two", "");
        assert!(kept().contains("Error: one\n") && kept().contains("Error: two\n"));
        fs::write(&report.file, "x".repeat(LONGEST as usize + 1)).unwrap();
        report.add("Error", "three", "");
        assert!(kept().contains("Error: three\n") && !kept().contains("xx"));
    }
}
