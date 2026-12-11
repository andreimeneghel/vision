//! The user's Windows session.

/// Locks the computer, like Windows + L.
pub fn lock_computer() {
    // SAFETY: no parameters; Windows shows the lock screen or does nothing.
    if let Err(error) = unsafe { windows::Win32::System::Shutdown::LockWorkStation() } {
        eprintln!("Could not lock the computer: {error}");
    }
}
