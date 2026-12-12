//! The Windows GUI subsystem never creates a console. Keep inherited output (in particular
//! RecompLauncher's log), attach to an existing terminal, or log an Explorer launch to disk.
use std::fs::{self, File};
use std::os::windows::io::{AsRawHandle, IntoRawHandle, RawHandle};
use std::path::PathBuf;

const STDOUT: u32 = -11i32 as u32;
const STDERR: u32 = -12i32 as u32;
const PARENT: u32 = u32::MAX;

#[link(name = "kernel32")]
extern "system" {
    fn AttachConsole(pid: u32) -> i32;
    fn GetStdHandle(which: u32) -> RawHandle;
    fn SetStdHandle(which: u32, handle: RawHandle) -> i32;
    fn GetFileType(handle: RawHandle) -> u32;
}

/// Returns true when there is no terminal or launcher to report startup errors to.
pub(super) fn init_output() -> bool {
    // SAFETY: query process-owned handles before starting any threads. Files and pipes
    // (FILE_TYPE_DISK / FILE_TYPE_PIPE) belong to the caller, even without a console.
    let stdout = unsafe {
        if matches!(GetFileType(GetStdHandle(STDERR)), 1 | 3) {
            return false;
        }
        let out = GetStdHandle(STDOUT);
        let redirected = matches!(GetFileType(out), 1 | 3);
        if AttachConsole(PARENT) != 0 {
            if redirected {
                SetStdHandle(STDOUT, out);
            }
            return false;
        }
        redirected
    };
    let dir = std::env::var_os("LOCALAPPDATA").filter(|p| !p.is_empty())
        .map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("xf");
    if let Ok(file) = fs::create_dir_all(&dir).and_then(|_| File::create(dir.join("shiloh.log"))) {
        // SAFETY: SetStdHandle does not duplicate the handle. Leave it open for the
        // lifetime of the process, including panic output and process::exit.
        unsafe {
            if SetStdHandle(STDERR, file.as_raw_handle()) != 0 {
                if !stdout {
                    SetStdHandle(STDOUT, file.as_raw_handle());
                }
                let _ = file.into_raw_handle();
                eprintln!("Shiloh {}", env!("CARGO_PKG_VERSION"));
            }
        }
    }
    true
}
