//! System sounds.

use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::UI::WindowsAndMessaging::MB_ICONASTERISK;

/// Plays the Windows notification sound chosen by the user in the sound settings.
pub fn play_alert() {
    // SAFETY: no pointers; Windows plays the sound asynchronously.
    let _ = unsafe { MessageBeep(MB_ICONASTERISK) };
}
