//! Lists the apps that have a window open (the ones the Windows taskbar would show),
//! and brings them to the front or minimizes them.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, QueryFullProcessImageNameW,
    TerminateProcess,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW, SW_MINIMIZE, SW_RESTORE,
    SetForegroundWindow, ShowWindow, WM_CLOSE, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, PWSTR};

/// A window that belongs on the taskbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppWindow(HWND);

impl AppWindow {
    pub fn title(self) -> String {
        window_title(self.0)
    }

    /// Brings this window to the front, restoring it if it is minimized.
    pub fn activate(self) {
        // SAFETY: these calls accept any window handle; a closed window makes them do nothing.
        unsafe {
            if IsIconic(self.0).as_bool() {
                let _ = ShowWindow(self.0, SW_RESTORE);
            }
            let _ = SetForegroundWindow(self.0);
        }
    }

    /// Asks the window to close, like clicking its X.
    pub fn close(self) {
        // SAFETY: posting WM_CLOSE to any window handle is allowed; a closed window ignores it.
        let _ = unsafe { PostMessageW(Some(self.0), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }

    pub(super) fn handle(self) -> HWND {
        self.0
    }
}

/// One open app: the program file and its windows, front-most first.
#[derive(Clone, Debug, PartialEq)]
pub struct RunningApp {
    pub program_path: PathBuf,
    /// The name the dock shows, for example "Code" for "C:\...\Code.exe".
    pub name: String,
    pub windows: Vec<AppWindow>,
}

/// Program of the window that hosts Windows Store apps (Settings, Calculator...). All those
/// apps share it, so they are named after their window and cannot be pinned by program.
const STORE_APP_HOST: &str = "applicationframehost.exe";

/// Whether the app can be pinned to the dock (Store apps cannot: see [`STORE_APP_HOST`]).
pub fn can_be_pinned(app: &RunningApp) -> bool {
    !is_store_app(&app.program_path)
}

fn is_store_app(program_path: &Path) -> bool {
    program_path
        .file_name()
        .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(STORE_APP_HOST))
}

/// "C:\...\Code.exe" -> "Code". Store apps are named after their window instead.
fn app_name(program_path: &Path, window_title: String) -> String {
    if is_store_app(program_path) {
        return window_title;
    }
    program_path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or(window_title)
}

/// Lists the open apps, in the order Windows keeps their windows (front-most first).
pub fn running_apps() -> Vec<RunningApp> {
    let mut windows: Vec<HWND> = Vec::new();

    // SAFETY: `collect_window` only uses `lparam` as the pointer to `windows` we pass here,
    // and EnumWindows returns before `windows` goes out of scope.
    let _ = unsafe { EnumWindows(Some(collect_window), LPARAM(&mut windows as *mut Vec<HWND> as isize)) };

    let mut apps: Vec<RunningApp> = Vec::new();
    for window in windows.into_iter().filter(|window| belongs_on_taskbar(*window)) {
        let Some((process_id, program_path)) = program_of_window(window) else {
            continue;
        };
        // Vision's own windows are not apps the user opened.
        if process_id == std::process::id() {
            continue;
        }
        match apps.iter_mut().find(|app| app.program_path == program_path) {
            Some(app) => app.windows.push(AppWindow(window)),
            None => apps.push(RunningApp {
                name: app_name(&program_path, window_title(window)),
                program_path,
                windows: vec![AppWindow(window)],
            }),
        }
    }
    apps
}

/// Clicking an app in the dock: brings its window to the front, or minimizes it if it already is.
pub fn activate_or_minimize(app: &RunningApp) {
    let Some(AppWindow(main_window)) = app.windows.first().copied() else {
        return;
    };
    // SAFETY: these calls accept any window handle; a closed window simply makes them do nothing.
    unsafe {
        let is_in_front = GetForegroundWindow() == main_window;
        if is_in_front && !IsIconic(main_window).as_bool() {
            let _ = ShowWindow(main_window, SW_MINIMIZE);
        } else {
            if IsIconic(main_window).as_bool() {
                let _ = ShowWindow(main_window, SW_RESTORE);
            }
            let _ = SetForegroundWindow(main_window);
        }
    }
}

/// Asks every window of the app to close, like clicking its X. The app may still ask to save first.
pub fn close(app: &RunningApp) {
    for window in &app.windows {
        window.close();
    }
}

/// Whether "End task" is offered for the app. Not for File Explorer (it is also the Windows
/// desktop and taskbar) nor for the host of Store apps (it holds every Store app's window).
pub fn can_end_task(app: &RunningApp) -> bool {
    let program = app
        .program_path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    !program.is_empty() && program != "explorer.exe" && program != STORE_APP_HOST
}

/// Ends the app at once, like "End task" on the taskbar: its processes stop without asking to
/// save anything. Only offered after [`can_end_task`].
pub fn end_task(app: &RunningApp) {
    let mut process_ids: Vec<u32> = app
        .windows
        .iter()
        .filter_map(|window| program_of_window(window.0).map(|(process_id, _)| process_id))
        .collect();
    process_ids.sort_unstable();
    process_ids.dedup();
    for process_id in process_ids {
        // SAFETY: the handle is only used to end the process and is closed right after.
        unsafe {
            if let Ok(process) = OpenProcess(PROCESS_TERMINATE, false, process_id) {
                let _ = TerminateProcess(process, 1);
                let _ = CloseHandle(process);
            }
        }
    }
}

/// Called by Windows once for every top-level window.
extern "system" fn collect_window(window: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: `lparam` is the pointer to the Vec passed by `running_apps`, which is still alive.
    let windows = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
    windows.push(window);
    // Keep going through the list.
    BOOL::from(true)
}

/// The same rules the taskbar uses: visible, has a title, not a tool window, not owned
/// by another window, and not "cloaked" (hidden apps and windows on other virtual desktops).
fn belongs_on_taskbar(window: HWND) -> bool {
    // SAFETY: all of these only read information about the window.
    unsafe {
        if !IsWindowVisible(window).as_bool() || GetWindowTextLengthW(window) == 0 {
            return false;
        }
        let extended_style = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
        let forced_on_taskbar = extended_style & WS_EX_APPWINDOW.0 != 0;
        let is_tool_window = extended_style & WS_EX_TOOLWINDOW.0 != 0;
        let has_owner = GetWindow(window, GW_OWNER).is_ok_and(|owner| !owner.is_invalid());
        if !forced_on_taskbar && (is_tool_window || has_owner) {
            return false;
        }

        let mut cloaked: u32 = 0;
        let cloaked_result = DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        );
        cloaked_result.is_err() || cloaked == 0
    }
}

fn window_title(window: HWND) -> String {
    let mut buffer = vec![0u16; 256];
    // SAFETY: `buffer` is writable; Windows writes at most `buffer.len()` characters into it.
    let length = unsafe { GetWindowTextW(window, &mut buffer) };
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}

/// The id and program file of the process that owns `window`.
pub(super) fn program_of_window(window: HWND) -> Option<(u32, PathBuf)> {
    let mut process_id: u32 = 0;
    // SAFETY: `process_id` is a valid place for Windows to write the id.
    unsafe { GetWindowThreadProcessId(window, Some(&mut process_id)) };
    if process_id == 0 {
        return None;
    }

    // SAFETY: we only ask for the right to read the program name, and close the handle below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id) }.ok()?;
    let mut buffer = vec![0u16; 1024];
    let mut length = buffer.len() as u32;
    // SAFETY: `buffer` is writable and `length` holds its size in characters.
    let result =
        unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut length) };
    // SAFETY: `process` was opened above and is not used after this.
    let _ = unsafe { CloseHandle(process) };

    result.ok()?;
    Some((
        process_id,
        PathBuf::from(String::from_utf16_lossy(&buffer[..length as usize])),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_apps_are_named_after_their_program() {
        assert_eq!(
            app_name(Path::new("C:\\Apps\\Code.exe"), "main.rs - vision".into()),
            "Code"
        );
    }

    #[test]
    fn store_apps_are_named_after_their_window() {
        let host = Path::new("C:\\Windows\\System32\\ApplicationFrameHost.exe");
        assert_eq!(app_name(host, "Calculator".into()), "Calculator");
        assert!(is_store_app(host));
    }
}
