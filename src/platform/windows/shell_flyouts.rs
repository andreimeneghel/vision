//! Opens the taskbar's pop-up panels right above the dock: the hidden tray icons (the "^"
//! menu) and Quick Settings (Wi-Fi, sound, brightness...).
//!
//! Windows always opens those panels next to the taskbar. When the user clicks them in the
//! dock instead, we open them with their keyboard shortcuts and then move the panel's window
//! so it appears just above the mouse, where the user is looking. If Windows does not let a
//! panel move, it simply stays where Windows put it.

use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use slint::PhysicalPosition;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GetClassNameW, GetWindowRect, IsWindowVisible, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    SetWindowPos,
};
use windows::core::{BOOL, PCWSTR, w};

use super::{cursor, keyboard, running_apps, screen, taskbar};

/// Window class names of the hidden icons panel: Windows 11, then Windows 10.
const HIDDEN_ICONS_CLASSES: [PCWSTR; 2] = [
    w!("TopLevelWindowForOverflowXamlIsland"),
    w!("NotifyIconOverflowWindow"),
];
/// The program that shows Quick Settings on Windows 11, and its window classes.
const QUICK_SETTINGS_PROGRAM: &str = "shellhost.exe";
const QUICK_SETTINGS_CLASSES: [&str; 2] = ["Windows.UI.Core.CoreWindow", "ControlCenterWindow"];
/// A panel wider than this part of the screen is not the small pop-up we are looking for.
const MAX_PANEL_SCREEN_SHARE: f32 = 0.6;

/// How long to wait for a panel to appear.
const WAIT_FOR_PANEL: Duration = Duration::from_millis(1500);
/// Windows may place the panel again while it animates in, so we keep it in place this long.
const KEEP_IN_PLACE: Duration = Duration::from_millis(400);
/// How long Windows + B may take to move the focus to the taskbar.
const WAIT_FOR_TASKBAR_FOCUS: Duration = Duration::from_millis(800);
const CHECK_EVERY: Duration = Duration::from_millis(10);
/// Distance between the mouse and the bottom of the panel, in logical pixels: enough to clear the dock.
const SPACE_ABOVE_MOUSE: i32 = 44;

#[derive(Clone, Copy)]
enum Panel {
    HiddenIcons,
    QuickSettings,
}

/// Opens the hidden tray icons above the mouse cursor.
///
/// Windows + B moves the focus to the "^" button and Enter opens it. Enter is only pressed
/// once the taskbar really has the focus: on a slow computer the focus takes a moment, and an
/// early Enter would go to the app the user is working in.
pub fn open_hidden_icons_above_cursor() {
    let anchor = cursor::cursor_position();
    keyboard::focus_notification_area();
    // Waiting must not freeze the dock, so it happens on its own short-lived thread.
    thread::spawn(move || {
        let started = Instant::now();
        while !taskbar::has_keyboard_focus() {
            if started.elapsed() > WAIT_FOR_TASKBAR_FOCUS {
                eprintln!("The taskbar did not take the focus; the hidden icons were not opened.");
                return;
            }
            thread::sleep(CHECK_EVERY);
        }
        keyboard::press_enter();
        keep_panel_above(Panel::HiddenIcons, anchor);
    });
}

/// Opens Quick Settings (Wi-Fi, sound...) above the mouse cursor.
pub fn open_quick_settings_above_cursor() {
    let anchor = cursor::cursor_position();
    keyboard::open_quick_settings();
    thread::spawn(move || keep_panel_above(Panel::QuickSettings, anchor));
}

/// Waits for the panel to open and keeps it above `anchor` for a moment (Windows tries to put
/// it back in its usual place). Blocks: call it on a short-lived thread, never the UI thread.
fn keep_panel_above(panel: Panel, anchor: Option<PhysicalPosition>) {
    let Some(anchor) = anchor else {
        return;
    };
    let started = Instant::now();
    let mut first_seen: Option<Instant> = None;
    while started.elapsed() < WAIT_FOR_PANEL {
        if let Some(window) = find_panel(panel) {
            place_above(window, anchor);
            let first_seen = *first_seen.get_or_insert_with(Instant::now);
            if first_seen.elapsed() > KEEP_IN_PLACE {
                return;
            }
        }
        thread::sleep(CHECK_EVERY);
    }
}

fn find_panel(panel: Panel) -> Option<HWND> {
    match panel {
        Panel::HiddenIcons => HIDDEN_ICONS_CLASSES.iter().find_map(|class_name| {
            // SAFETY: the class name is a valid wide string literal.
            let window = unsafe { FindWindowW(*class_name, PCWSTR::null()) }.ok()?;
            is_visible(window).then_some(window)
        }),
        Panel::QuickSettings => visible_windows().into_iter().find(|window| is_quick_settings(*window)),
    }
}

fn is_quick_settings(window: HWND) -> bool {
    let program_matches = running_apps::program_of_window(window)
        .is_some_and(|(_, program)| file_name_lowercase(&program).as_deref() == Some(QUICK_SETTINGS_PROGRAM));
    let class_matches = QUICK_SETTINGS_CLASSES.contains(&class_name(window).as_str());
    program_matches && class_matches && is_small_panel(window)
}

/// Shell programs also own full-screen invisible windows; only a pop-up-sized one is the panel.
fn is_small_panel(window: HWND) -> bool {
    let (Some(rectangle), Some(work_area)) = (window_rectangle(window), screen::main_screen_work_area()) else {
        return false;
    };
    let width = rectangle.right - rectangle.left;
    width > 0 && (width as f32) < work_area.width() as f32 * MAX_PANEL_SCREEN_SHARE
}

/// Moves `panel` so its bottom-center sits just above `anchor`, staying inside the screen.
fn place_above(panel: HWND, anchor: PhysicalPosition) {
    let Some(rectangle) = window_rectangle(panel) else {
        return;
    };
    let width = rectangle.right - rectangle.left;
    let height = rectangle.bottom - rectangle.top;
    // SAFETY: `panel` is a window handle; Windows returns 96 for unknown windows.
    let dpi = unsafe { GetDpiForWindow(panel) }.max(96) as i32;
    let space_above_mouse = SPACE_ABOVE_MOUSE * dpi / 96;

    let mut x = anchor.x - width / 2;
    let y = anchor.y - space_above_mouse - height;
    // The screen the dock is on, which is not always the main one.
    if let Some(work_area) = screen::active_screen_work_area() {
        x = x.clamp(work_area.left, (work_area.right - width).max(work_area.left));
    }
    if x == rectangle.left && y == rectangle.top {
        return;
    }
    // SAFETY: `panel` is a window handle; only its position changes (no size, order or focus change).
    let _ = unsafe { SetWindowPos(panel, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
}

fn is_visible(window: HWND) -> bool {
    // SAFETY: any window handle is accepted; a closed window is reported as not visible.
    unsafe { IsWindowVisible(window) }.as_bool()
}

fn window_rectangle(window: HWND) -> Option<RECT> {
    let mut rectangle = RECT::default();
    // SAFETY: `rectangle` is a valid, writable RECT that lives until the call returns.
    unsafe { GetWindowRect(window, &mut rectangle) }.ok()?;
    Some(rectangle)
}

fn class_name(window: HWND) -> String {
    let mut buffer = [0u16; 256];
    // SAFETY: `buffer` is writable and Windows writes at most its length.
    let length = unsafe { GetClassNameW(window, &mut buffer) };
    String::from_utf16_lossy(&buffer[..usize::try_from(length).unwrap_or(0)])
}

fn file_name_lowercase(path: &Path) -> Option<String> {
    path.file_name().map(|name| name.to_string_lossy().to_lowercase())
}

/// Every visible top-level window, front-most first.
fn visible_windows() -> Vec<HWND> {
    let mut windows: Vec<HWND> = Vec::new();
    // SAFETY: `collect_window` only uses `lparam` as the pointer to `windows` we pass here,
    // and EnumWindows returns before `windows` goes out of scope.
    let _ = unsafe { EnumWindows(Some(collect_window), LPARAM(&mut windows as *mut Vec<HWND> as isize)) };
    windows.retain(|window| is_visible(*window));
    windows
}

/// Called by Windows once for every top-level window.
extern "system" fn collect_window(window: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: `lparam` is the pointer to the Vec passed by `visible_windows`, which is still alive.
    let windows = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
    windows.push(window);
    BOOL::from(true)
}
