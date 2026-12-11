//! Hides the Windows taskbar while the dock is open, and brings it back.
//!
//! Two things are needed: hiding the taskbar windows (one per screen) and switching the
//! taskbar to "auto-hide", so Windows stops reserving its space at the bottom of the screen.
//! The original auto-hide setting is remembered and restored by [`show_taskbar`].
//!
//! An auto-hidden taskbar slides back up when the mouse touches the bottom of the screen, so
//! [`keep_hidden`] is called many times per second to hide it again right away.

use std::sync::Mutex;

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::Shell::{
    ABM_GETSTATE, ABM_SETSTATE, ABS_ALWAYSONTOP, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetForegroundWindow, IsWindowVisible, SW_HIDE, SW_SHOW, ShowWindow,
};
use windows::core::w;

/// The taskbar's auto-hide setting before we changed it; `None` while the taskbar is not hidden by us.
static ORIGINAL_TASKBAR_STATE: Mutex<Option<u32>> = Mutex::new(None);

pub fn hide_taskbar() {
    let Some(main_taskbar) = main_taskbar() else {
        return;
    };
    let mut original_state = ORIGINAL_TASKBAR_STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if original_state.is_none() {
        *original_state = Some(taskbar_state(main_taskbar));
    }

    set_taskbar_state(main_taskbar, ABS_AUTOHIDE);
    for taskbar in all_taskbars() {
        // SAFETY: hiding a window is always allowed; `taskbar` is a window handle from FindWindowExW.
        let _ = unsafe { ShowWindow(taskbar, SW_HIDE) };
    }
}

/// Brings the taskbar back exactly as it was. Safe to call even if it was never hidden.
pub fn show_taskbar() {
    let mut original_state = ORIGINAL_TASKBAR_STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(state_to_restore) = original_state.take() else {
        return;
    };
    for taskbar in all_taskbars() {
        // SAFETY: showing a window is always allowed; `taskbar` is a window handle from FindWindowExW.
        let _ = unsafe { ShowWindow(taskbar, SW_SHOW) };
    }
    if let Some(main_taskbar) = main_taskbar() {
        set_taskbar_state(main_taskbar, state_to_restore);
    }
}

/// Hides the taskbar again if Windows showed it (the mouse touched the bottom of the screen).
/// Does nothing unless [`hide_taskbar`] hid it, and leaves it alone while the user is using it
/// (for example while the dock opens the hidden tray icons, which needs the taskbar for a moment).
/// Whether the taskbar is the window receiving the keyboard (for example after Windows + B).
pub fn has_keyboard_focus() -> bool {
    // SAFETY: no parameters; returns the window the user is working in.
    let foreground_window = unsafe { GetForegroundWindow() };
    all_taskbars().contains(&foreground_window)
}

/// Shows the taskbar after a Vision that hid it was stopped without closing normally (by the
/// installer or the uninstaller). Its original state was only known to that Vision, so the
/// Windows default is used: always shown.
pub fn show_after_vision_was_stopped() {
    for taskbar in all_taskbars() {
        // SAFETY: showing a window is always allowed; `taskbar` is a window handle from FindWindowExW.
        let _ = unsafe { ShowWindow(taskbar, SW_SHOW) };
    }
    if let Some(main_taskbar) = main_taskbar() {
        set_taskbar_state(main_taskbar, ABS_ALWAYSONTOP);
    }
}

pub fn keep_hidden() {
    let we_hid_it = ORIGINAL_TASKBAR_STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .is_some();
    if !we_hid_it {
        return;
    }
    let taskbars = all_taskbars();
    // SAFETY: no parameters; returns the window the user is working in.
    let foreground_window = unsafe { GetForegroundWindow() };
    // SAFETY: the class name is a valid wide string literal.
    let hidden_icons_panel = unsafe { FindWindowExW(None, None, w!("TopLevelWindowForOverflowXamlIsland"), None) };
    let hidden_icons_are_open = hidden_icons_panel.is_ok_and(|panel| panel == foreground_window);
    if taskbars.contains(&foreground_window) || hidden_icons_are_open {
        return;
    }
    for taskbar in taskbars {
        // SAFETY: `taskbar` is a window handle from FindWindowExW; hiding a window is always allowed.
        unsafe {
            if IsWindowVisible(taskbar).as_bool() {
                let _ = ShowWindow(taskbar, SW_HIDE);
            }
        }
    }
}

/// The taskbar on the main screen.
fn main_taskbar() -> Option<HWND> {
    // SAFETY: the class name is a valid, null-terminated wide string literal.
    unsafe { FindWindowExW(None, None, w!("Shell_TrayWnd"), None) }.ok()
}

/// The taskbars on every screen: the main one, then one per extra screen.
fn all_taskbars() -> Vec<HWND> {
    let mut taskbars: Vec<HWND> = main_taskbar().into_iter().collect();
    let mut previous: Option<HWND> = None;
    loop {
        // SAFETY: `previous` is None or a window returned by the previous call, as FindWindowExW expects.
        let Ok(next) = (unsafe { FindWindowExW(None, previous, w!("Shell_SecondaryTrayWnd"), None) }) else {
            break;
        };
        taskbars.push(next);
        previous = Some(next);
    }
    taskbars
}

fn taskbar_state(main_taskbar: HWND) -> u32 {
    let mut data = app_bar_data(main_taskbar, 0);
    // SAFETY: `data` is a valid APPBARDATA with its size set, as the function requires.
    unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data) as u32 }
}

fn set_taskbar_state(main_taskbar: HWND, state: u32) {
    let mut data = app_bar_data(main_taskbar, state);
    // SAFETY: `data` is a valid APPBARDATA with its size set, as the function requires.
    unsafe { SHAppBarMessage(ABM_SETSTATE, &mut data) };
}

fn app_bar_data(main_taskbar: HWND, state: u32) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: main_taskbar,
        lParam: LPARAM(state as isize),
        ..Default::default()
    }
}
