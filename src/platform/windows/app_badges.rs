//! The badges apps put on their taskbar buttons (Slack's or Discord's red dot with the number
//! of unread messages), so the dock can show them on its own icons.
//!
//! Apps set a badge with `ITaskbarList3::SetOverlayIcon`. Windows delivers it as a message to
//! the window named in the "TaskbandHWND" property of the taskbar. Vision puts its own window
//! there, writes the badge down, and hands every message on to the taskbar unchanged, so
//! Windows keeps working as before. When Vision closes it puts the taskbar's window back.
//!
//! An app looks the window up once, when it first sets a badge, and keeps using it while it
//! exists; once it is gone, the app looks it up again at its next badge. So apps that set
//! badges before Vision started keep sending them to the taskbar until they are restarted.
//! That is also why Vision, when it closes only to start again (an update), leaves its own
//! window in the property: apps then find the next copy's window rather than the taskbar's.
//! (The open source ManagedShell, used by RetroBar, receives these messages the same way.)

use std::collections::HashMap;
use std::sync::Mutex;
use std::thread;

use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Shell::{SHLockShared, SHUnlockShared};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, EnumChildWindows, FindWindowW, GetClassNameW, GetMessageW,
    GetWindowThreadProcessId, HWND_MESSAGE, IsWindow, MSG, PostMessageW, RegisterClassW, RegisterWindowMessageW,
    SMTO_ABORTIFHUNG, SendMessageTimeoutW, SetPropW, WINDOW_EX_STYLE, WM_USER, WNDCLASSW, WS_OVERLAPPED,
};
use windows::core::{BOOL, HSTRING, PCWSTR, w};

use super::running_apps::RunningApp;

/// The messages `ITaskbarList3::SetOverlayIcon` sends: the icon (none removes the badge), then
/// its description, like "19 unread messages".
const SET_OVERLAY_ICON: u32 = WM_USER + 79;
const SET_OVERLAY_DESCRIPTION: u32 = WM_USER + 85;
/// How long a message handed on to the taskbar may take before it is given up.
const FORWARD_TIMEOUT_MS: u32 = 1000;

/// A badge on an app's button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    /// A badge whose description has no number: shown as a plain red dot.
    Dot,
    Count(u32),
}

/// The badges of the open windows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppBadges {
    by_window: HashMap<isize, Badge>,
}

impl AppBadges {
    /// The badge of an open app: the biggest of its windows' badges.
    pub fn badge_of(&self, app: &RunningApp) -> Option<Badge> {
        app.windows
            .iter()
            .filter_map(|window| self.by_window.get(&window.id()).copied())
            .max_by_key(|badge| match badge {
                Badge::Dot => 0,
                Badge::Count(count) => *count,
            })
    }
}

/// What the receiving window knows: the badges, and the taskbar window messages are handed to.
struct Receiver {
    badges: AppBadges,
    taskbar_window: isize,
    on_change: Box<dyn Fn(AppBadges) + Send>,
}

static RECEIVER: Mutex<Option<Receiver>> = Mutex::new(None);

/// Starts receiving badges on a background thread; `on_change` is called from that thread.
pub fn start_watching(on_change: impl Fn(AppBadges) + Send + 'static) {
    let Some(taskbar_window) = taskbar_list_window() else {
        return;
    };
    *RECEIVER.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Receiver {
        badges: AppBadges::default(),
        taskbar_window: taskbar_window.0 as isize,
        on_change: Box::new(on_change),
    });

    thread::spawn(move || {
        // SAFETY: the class name and window procedure live for the whole program; the window is
        // message-only (never shown) and is only used by this thread's message loop below.
        unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(receive),
                lpszClassName: w!("VisionAppBadges"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let Ok(window) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("VisionAppBadges"),
                PCWSTR::null(),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            ) else {
                return;
            };
            let Some(taskbar) = main_taskbar() else {
                return;
            };
            if SetPropW(taskbar, w!("TaskbandHWND"), Some(HANDLE(window.0))).is_err() {
                return;
            }
            ask_apps_to_send_their_badges_again();

            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                DispatchMessageW(&message);
            }
        }
    });
}

/// Gives the taskbar its messages back. Call when Vision closes, or after it was stopped.
pub fn stop_receiving() {
    if let (Some(taskbar), Some(taskbar_window)) = (main_taskbar(), taskbar_list_window()) {
        // SAFETY: both are window handles just found; setting a property is always allowed.
        let _ = unsafe { SetPropW(taskbar, w!("TaskbandHWND"), Some(HANDLE(taskbar_window.0))) };
    }
}

/// The receiving window's procedure: writes badges down and hands every taskbar message on.
unsafe extern "system" fn receive(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message < WM_USER {
        // SAFETY: the default procedure accepts any message of a window of this thread.
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    }
    let mut guard = RECEIVER.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(receiver) = guard.as_mut() else {
        return LRESULT(0);
    };

    let app_window = wparam.0 as isize;
    let changed = match message {
        SET_OVERLAY_ICON if lparam.0 == 0 => receiver.badges.by_window.remove(&app_window).is_some(),
        // A new badge shows as a dot until its description tells the number.
        SET_OVERLAY_ICON => receiver.badges.by_window.insert(app_window, Badge::Dot) != Some(Badge::Dot),
        SET_OVERLAY_DESCRIPTION if receiver.badges.by_window.contains_key(&app_window) => {
            let badge = description(HWND(app_window as _), lparam)
                .as_deref()
                .and_then(first_number)
                .map_or(Badge::Dot, Badge::Count);
            receiver.badges.by_window.insert(app_window, badge) != Some(badge)
        }
        _ => false,
    };
    if changed {
        // Windows that closed take their badge with them.
        // SAFETY: IsWindow accepts any handle.
        receiver
            .badges
            .by_window
            .retain(|window, _| unsafe { IsWindow(Some(HWND(*window as _))) }.as_bool());
        (receiver.on_change)(receiver.badges.clone());
    }

    // Hand the message on, so the taskbar (and Windows features that use it) see it too.
    let taskbar_window = HWND(receiver.taskbar_window as _);
    drop(guard);
    let mut result = 0usize;
    // SAFETY: the parameters are passed on exactly as received; the app that sent them is still
    // waiting for this answer, so what they point to is still valid.
    unsafe {
        SendMessageTimeoutW(
            taskbar_window,
            message,
            wparam,
            lparam,
            SMTO_ABORTIFHUNG,
            FORWARD_TIMEOUT_MS,
            Some(&mut result),
        );
    }
    LRESULT(result as isize)
}

/// The badge's description, which the app shared with Windows for the length of the message.
fn description(app_window: HWND, shared: LPARAM) -> Option<String> {
    if shared.0 == 0 {
        return None;
    }
    let mut process_id = 0;
    // SAFETY: `process_id` is writable; any window handle is accepted.
    unsafe { GetWindowThreadProcessId(app_window, Some(&mut process_id)) };
    // SAFETY: `shared` is the handle the app's process shared for this message; the view is
    // read as a zero-terminated text, then unlocked.
    unsafe {
        let text = SHLockShared(HANDLE(shared.0 as _), process_id);
        if text.is_null() {
            return None;
        }
        let description = PCWSTR(text.cast()).to_string().ok();
        let _ = SHUnlockShared(text);
        description
    }
}

/// "19 unread messages" -> 19. `None` when there is no number.
fn first_number(text: &str) -> Option<u32> {
    let digits: String = text
        .chars()
        .skip_while(|character| !character.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// Sends every open window the message Windows sends when the taskbar restarts, so apps set
/// their badges again and Vision sees the ones set before it started.
fn ask_apps_to_send_their_badges_again() {
    // SAFETY: registering a message name is always allowed.
    let message = unsafe { RegisterWindowMessageW(&HSTRING::from("TaskbarButtonCreated")) };
    for app in super::running_apps::running_apps() {
        for window in &app.windows {
            // SAFETY: posting to a window that closed meanwhile does nothing.
            let _ = unsafe { PostMessageW(Some(HWND(window.id() as _)), message, WPARAM(0), LPARAM(0)) };
        }
    }
}

fn main_taskbar() -> Option<HWND> {
    // SAFETY: the class name is a valid string; no window name is given.
    unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }.ok()
}

/// The taskbar's own window for these messages: its child of class "MSTaskSwWClass". Looked up
/// rather than read from the property, which a Vision that crashed may have left behind.
fn taskbar_list_window() -> Option<HWND> {
    let taskbar = main_taskbar()?;
    let mut found = HWND::default();
    // SAFETY: the callback only runs during this call and writes to `found` through `lparam`.
    unsafe {
        let _ = EnumChildWindows(Some(taskbar), Some(find_task_switcher), LPARAM(&raw mut found as isize));
    }
    (!found.is_invalid()).then_some(found)
}

unsafe extern "system" fn find_task_switcher(window: HWND, found: LPARAM) -> BOOL {
    let mut name = [0u16; 64];
    // SAFETY: `name` is writable and its length is passed.
    let length = unsafe { GetClassNameW(window, &mut name) } as usize;
    if String::from_utf16_lossy(&name[..length]) == "MSTaskSwWClass" {
        // SAFETY: `found` points to the HWND given by `taskbar_list_window`, alive during the call.
        unsafe { *(found.0 as *mut HWND) = window };
        return false.into();
    }
    true.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_number_of_a_badge_description() {
        assert_eq!(first_number("19 unread messages"), Some(19));
        assert_eq!(first_number("Mensagens não lidas: 3"), Some(3));
        assert_eq!(first_number("Unread messages"), None);
    }
}
