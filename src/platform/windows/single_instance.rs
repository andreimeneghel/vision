//! Makes sure only one copy of Vision runs at a time, and lets the installer ask the running
//! copy to close (so it can be replaced).

use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, OpenEventW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE, SetEvent,
    WaitForSingleObject,
};
use windows::core::{PCWSTR, w};

const RUNNING_NAME: PCWSTR = w!("Local\\VisionDockAndIsland");
const QUIT_REQUEST_NAME: PCWSTR = w!("Local\\VisionQuitRequest");

/// Proof that this is the only running copy. Released when dropped, or when Vision exits.
pub struct SingleInstance(HANDLE);

impl Drop for SingleInstance {
    fn drop(&mut self) {
        // SAFETY: `self.0` is the mutex handle created in `claim_named`, closed only here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Returns `None` when another copy of Vision is already running for this user.
pub fn claim() -> Option<SingleInstance> {
    claim_named(RUNNING_NAME)
}

fn claim_named(name: PCWSTR) -> Option<SingleInstance> {
    // SAFETY: `name` is a null-terminated wide string literal; no security attributes are passed.
    let handle = unsafe { CreateMutexW(None, false, name) }.ok()?;
    // SAFETY: reads the error of the call just above, as documented for CreateMutexW.
    let already_running = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if already_running {
        // The handle points to the other copy's mutex. Keeping it open would keep that mutex
        // alive after the other copy exits, so a new copy waiting for it (after an update)
        // would wait forever.
        // SAFETY: `handle` was just returned by CreateMutexW and is not used after this.
        let _ = unsafe { CloseHandle(handle) };
        return None;
    }
    Some(SingleInstance(handle))
}

/// Whether a copy of Vision is running for this user.
pub fn is_running() -> bool {
    // SAFETY: the name is a valid wide string literal.
    let Ok(handle) = (unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, RUNNING_NAME) }) else {
        return false;
    };
    // Closed at once: an open handle would keep the mutex alive after Vision exits, and
    // whoever is waiting for Vision to close (the installer) would wait forever.
    // SAFETY: `handle` was just opened and is not used after this.
    let _ = unsafe { CloseHandle(handle) };
    true
}

/// A signal the running Vision watches: when it is set, Vision closes like "Quit Vision".
pub struct QuitRequests(HANDLE);

impl QuitRequests {
    pub fn listen() -> Option<Self> {
        // SAFETY: the name is a valid wide string literal. A manual-reset event that starts unset.
        let handle = unsafe { CreateEventW(None, true, false, QUIT_REQUEST_NAME) }.ok()?;
        Some(Self(handle))
    }

    pub fn received(&self) -> bool {
        // SAFETY: `self.0` is the event created in `listen`; a zero timeout only checks it.
        let result = unsafe { WaitForSingleObject(self.0, 0) };
        result == WAIT_OBJECT_0
    }
}

/// Asks the running Vision to close. Returns false when it cannot be asked (no Vision is
/// running, or it is an old version that does not listen).
pub fn ask_running_copy_to_quit() -> bool {
    // SAFETY: the name is a valid wide string literal; the handle is only used to set the event.
    let Ok(event) = (unsafe { OpenEventW(EVENT_MODIFY_STATE, false, QUIT_REQUEST_NAME) }) else {
        return false;
    };
    // SAFETY: `event` was just opened with permission to set it.
    let was_set = unsafe { SetEvent(event) }.is_ok();
    // SAFETY: `event` was opened above and is not used after this.
    let _ = unsafe { CloseHandle(event) };
    was_set
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_that_waited_can_run_once_the_other_closes() {
        let name = w!("Local\\VisionSingleInstanceTest");
        let running = claim_named(name).expect("nothing else uses the test name");
        // The new version tries while the old one is still closing...
        assert!(claim_named(name).is_none());
        assert!(claim_named(name).is_none());
        // ...and gets its turn as soon as the old one is gone.
        drop(running);
        assert!(claim_named(name).is_some());
    }
}
