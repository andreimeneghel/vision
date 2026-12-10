//! Opens Windows menus by pressing their keyboard shortcuts for the user.
//!
//! Windows has no public function to open the Start menu or the hidden tray icons, but it
//! has shortcuts for both. Pressing them is what the user would do, so it always works.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_A, VK_B,
    VK_LWIN, VK_N, VK_RETURN,
};

/// Opens the Start menu (the Windows key).
pub fn open_start_menu() {
    press_keys(&[VK_LWIN]);
}

/// Opens Quick Settings: Wi-Fi, volume, brightness... (Windows + A).
pub fn open_quick_settings() {
    press_keys(&[VK_LWIN, VK_A]);
}

/// Opens the notification center with the calendar (Windows + N).
pub fn open_calendar() {
    press_keys(&[VK_LWIN, VK_N]);
}

/// Opens the hidden tray icons: Windows + B moves the focus to the "^" button of the
/// notification area, and Enter opens it.
pub fn open_hidden_tray_icons() {
    press_keys(&[VK_LWIN, VK_B]);
    press_keys(&[VK_RETURN]);
}

/// Presses the keys in order, then releases them in reverse order, like a person would.
fn press_keys(keys: &[VIRTUAL_KEY]) {
    let presses = keys.iter().map(|key| key_event(*key, KEYBD_EVENT_FLAGS(0)));
    let releases = keys.iter().rev().map(|key| key_event(*key, KEYEVENTF_KEYUP));
    let events: Vec<INPUT> = presses.chain(releases).collect();

    // SAFETY: `events` is a valid slice of keyboard INPUT structures and we pass their exact size.
    unsafe { SendInput(&events, size_of::<INPUT>() as i32) };
}

fn key_event(key: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}
