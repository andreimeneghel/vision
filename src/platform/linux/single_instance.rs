//! Making sure only one Vision runs.
//!
//! The running Vision holds a lock on a file in the user's runtime folder; the lock goes away
//! by itself when Vision stops, even if it crashes. A second file asks it to close (only
//! Windows' installer sends that request today, but Vision listens on every system).

use std::fs::File;
use std::os::fd::AsRawFd;
use std::path::PathBuf;

/// Held while this copy is the one running.
pub struct SingleInstance(#[allow(dead_code)] File);

/// Becomes the running copy, or returns `None` when another copy already is.
pub fn claim() -> Option<SingleInstance> {
    let file = File::create(runtime_file("vision.lock")?).ok()?;
    lock(&file).then_some(SingleInstance(file))
}

/// A request to close, like "Quit Vision".
pub struct QuitRequests(PathBuf);

impl QuitRequests {
    pub fn listen() -> Option<Self> {
        let path = runtime_file("vision.quit")?;
        // An old request, from before this copy started, does not count.
        let _ = std::fs::remove_file(&path);
        Some(Self(path))
    }

    pub fn received(&self) -> bool {
        self.0.exists() && std::fs::remove_file(&self.0).is_ok()
    }
}

/// Takes the lock without waiting. The lock ends when the file is closed.
fn lock(file: &File) -> bool {
    // SAFETY: `flock` only works on the open file descriptor of `file`, which lives during the call.
    unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 }
}

/// A file in the user's runtime folder (`$XDG_RUNTIME_DIR`, emptied at every sign-in).
fn runtime_file(name: &str) -> Option<PathBuf> {
    let folder = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    Some(folder.join(name))
}
