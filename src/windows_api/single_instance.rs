//! Makes sure only one copy of Vision runs at a time, and lets the installer ask the running
//! copy to close (so it can be replaced).

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, OpenEventW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE, SetEvent,
    WaitForSingleObject,
};
use windows::core::{PCWSTR, w};

const RUNNING_NAME: PCWSTR = w!("Local\\VisionDockAndIsland");
const QUIT_REQUEST_NAME: PCWSTR = w!("Local\\VisionQuitRequest");

/// Proof that this is the only running copy. Windows releases it when Vision exits.
pub struct SingleInstance(#[allow(dead_code)] HANDLE);

/// Returns `None` when another copy of Vision is already running for this user.
pub fn claim() -> Option<SingleInstance> {
    // SAFETY: the name is a valid wide string literal; no security attributes are passed.
    let handle = unsafe { CreateMutexW(None, false, RUNNING_NAME) }.ok()?;
    // SAFETY: reads the error of the call just above, as documented for CreateMutexW.
    let already_running = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    (!already_running).then_some(SingleInstance(handle))
}

/// Whether a copy of Vision is running for this user.
pub fn is_running() -> bool {
    // SAFETY: the name is a valid wide string literal. Windows closes the handle when this
    // process exits; it is only used to see that the mutex exists.
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, RUNNING_NAME) }.is_ok()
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
    unsafe { SetEvent(event) }.is_ok()
}
