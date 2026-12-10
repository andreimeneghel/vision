//! Makes sure only one copy of Vision runs at a time.

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::w;

/// Proof that this is the only running copy. Windows releases it when Vision exits.
pub struct SingleInstance(#[allow(dead_code)] HANDLE);

/// Returns `None` when another copy of Vision is already running for this user.
pub fn claim() -> Option<SingleInstance> {
    // SAFETY: the name is a valid wide string literal; no security attributes are passed.
    let handle = unsafe { CreateMutexW(None, false, w!("Local\\VisionDockAndIsland")) }.ok()?;
    // SAFETY: reads the error of the call just above, as documented for CreateMutexW.
    let already_running = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    (!already_running).then_some(SingleInstance(handle))
}
