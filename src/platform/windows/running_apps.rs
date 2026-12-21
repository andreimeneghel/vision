//! Lists the apps that have a window open (the ones the Windows taskbar would show),
//! and brings them to the front or minimizes them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Once;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Storage::EnhancedStorage::{
    PKEY_AppUserModel_ID, PKEY_AppUserModel_RelaunchCommand, PKEY_AppUserModel_RelaunchDisplayNameResource,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::Storage::Packaging::Appx::{APPLICATION_USER_MODEL_ID_MAX_LENGTH, GetApplicationUserModelId};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::FSCTL_GET_REPARSE_POINT;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, QueryFullProcessImageNameW,
    TerminateProcess,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{
    FOLDERID_AppsFolder, IShellItem, KF_FLAG_DEFAULT, SHCreateItemInKnownFolder, SIGDN_NORMALDISPLAY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_SYSTEM_FOREGROUND, EnumWindows, GA_ROOTOWNER, GW_OWNER, GWL_EXSTYLE, GetAncestor, GetForegroundWindow,
    GetWindow, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    IsWindowVisible, PostMessageW, SW_MINIMIZE, SW_RESTORE, SetForegroundWindow, ShowWindow, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WM_CLOSE, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, HSTRING, PWSTR};

use super::icons;

/// A window that belongs on the taskbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppWindow(HWND);

impl AppWindow {
    /// The window's handle as a number, to recognize it later.
    pub fn id(self) -> isize {
        self.0.0 as isize
    }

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
    /// The app's id when it is a packaged app (from the Store, like Windows Terminal), for
    /// example "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App". Its program file is in a folder
    /// named after its version, so the id is what stays the same.
    pub app_id: Option<String>,
}

impl RunningApp {
    /// Whether this is the app a dock item pinned.
    pub fn is(&self, pinned: &PinnedProgram) -> bool {
        match pinned {
            // A web app runs the browser's program but is not the browser.
            PinnedProgram::File(path) => {
                !self.is_web_app() && self.program_path.to_string_lossy().to_lowercase() == *path
            }
            PinnedProgram::PackagedApp(app_id) => self.app_id.as_ref().is_some_and(|own| own.to_lowercase() == *app_id),
        }
    }

    /// Whether this is a website installed as an app from Chrome, Edge or Brave: their app ids
    /// look like "Chrome._crx_<id>" or "MSEdge._crx_<id>".
    fn is_web_app(&self) -> bool {
        self.app_id.as_ref().is_some_and(|app_id| app_id.contains("._crx_"))
    }

    /// What the dock pins for this app: the packaged app through Windows' Apps folder (its
    /// program file moves with each update), else the program file.
    pub fn pin_target(&self) -> String {
        match &self.app_id {
            Some(app_id) => format!("{APPS_FOLDER}{app_id}"),
            None => self.program_path.to_string_lossy().into_owned(),
        }
    }
}

/// What a pinned dock item starts, to know when it is open. Compared without case: Windows
/// file names and app ids ignore it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PinnedProgram {
    File(String),
    PackagedApp(String),
}

/// Where Windows lists every app; "shell:AppsFolder\<app id>" opens one.
const APPS_FOLDER: &str = "shell:AppsFolder\\";

/// What the dock item `target` starts. A packaged app can be pinned through the Apps folder
/// or through its command (like "wt.exe" for Windows Terminal, a link to the app).
pub fn pinned_program(target: &str) -> Option<PinnedProgram> {
    let file = icons::file_path_for(target)?;
    if file.len() > APPS_FOLDER.len() && file[..APPS_FOLDER.len()].eq_ignore_ascii_case(APPS_FOLDER) {
        return Some(PinnedProgram::PackagedApp(file[APPS_FOLDER.len()..].to_lowercase()));
    }
    if let Some(app_id) = app_id_of_command(Path::new(&file)) {
        return Some(PinnedProgram::PackagedApp(app_id.to_lowercase()));
    }
    Some(PinnedProgram::File(file.to_lowercase()))
}

/// Marks the files Windows creates for a packaged app's command ("app execution aliases",
/// in "%LOCALAPPDATA%\Microsoft\WindowsApps").
const APP_COMMAND_TAG: u32 = 0x8000_001B;

/// The app id a packaged app's command file starts (see [`app_id_in_command_data`]).
fn app_id_of_command(file: &Path) -> Option<String> {
    // Such files sit in a "WindowsApps" folder; skip the work for every other program.
    let folder = file.parent()?.file_name()?.to_string_lossy().to_lowercase();
    if folder != "windowsapps" {
        return None;
    }
    let mut buffer = vec![0u8; 16 * 1024];
    let mut length = 0u32;
    // SAFETY: the file is opened only to read its link data (not its content) and closed
    // right after; `buffer` is writable and its size is passed along.
    unsafe {
        let handle = CreateFileW(
            &HSTRING::from(file.as_os_str()),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
        .ok()?;
        let result = DeviceIoControl(
            handle,
            FSCTL_GET_REPARSE_POINT,
            None,
            0,
            Some(buffer.as_mut_ptr().cast()),
            buffer.len() as u32,
            Some(&mut length),
            None,
        );
        let _ = CloseHandle(handle);
        result.ok()?;
    }
    buffer.truncate(length as usize);
    app_id_in_command_data(&buffer)
}

/// Reads a command file's link data: the tag, two sizes and a format version (12 bytes), then
/// text pieces (UTF-16) each ending with a zero: the package, the app id, the program...
fn app_id_in_command_data(data: &[u8]) -> Option<String> {
    let tag = u32::from_le_bytes(data.get(..4)?.try_into().ok()?);
    if tag != APP_COMMAND_TAG {
        return None;
    }
    let text: Vec<u16> = data
        .get(12..)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    let app_id = text.split(|character| *character == 0).nth(1)?;
    Some(String::from_utf16_lossy(app_id)).filter(|app_id| !app_id.is_empty())
}

/// Starts COM on this thread (the shell calls below need it), once.
fn start_com() {
    thread_local! {
        static STARTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    if !STARTED.replace(true) {
        // SAFETY: no reserved pointer is passed. If COM is already started on this thread (in
        // any mode) the call fails harmlessly and COM stays usable.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    }
}

/// The app id an app gave its window, if it gave one.
fn app_id_of_window(window: HWND) -> Option<String> {
    window_property(window, &PKEY_AppUserModel_ID)
}

/// A text property an app gave its window (app id, relaunch command...), if it gave one.
fn window_property(window: HWND, key: &PROPERTYKEY) -> Option<String> {
    // SAFETY: any window handle is accepted; the text Windows allocates is copied, then freed.
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(window).ok()?;
        let value = store.GetValue(key).ok()?;
        let text = PropVariantToStringAlloc(&value).ok()?;
        let property = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast()));
        property.filter(|property| !property.is_empty())
    }
}

/// The program and name a window asks the taskbar to use for it. Steam's windows come from
/// "steamwebhelper.exe" (no icon) with an app id Windows does not list, and name "steam.exe"
/// and "Steam" this way.
fn relaunch_of_window(window: HWND) -> Option<(PathBuf, Option<String>)> {
    let program = program_in_command(&window_property(window, &PKEY_AppUserModel_RelaunchCommand)?)?;
    // A name starting with "@" points into a program's resources: not readable text.
    let name =
        window_property(window, &PKEY_AppUserModel_RelaunchDisplayNameResource).filter(|name| !name.starts_with('@'));
    Some((program, name))
}

/// The program a command line starts: `"C:\a b\x.exe" --flag` or `C:\a b\x.exe --flag`
/// (Steam leaves the spaces unquoted), only when that file exists.
fn program_in_command(command: &str) -> Option<PathBuf> {
    let command = command.trim();
    let program = match command.strip_prefix('"') {
        Some(rest) => &rest[..rest.find('"')?],
        None => {
            let end = command.to_lowercase().find(".exe")? + ".exe".len();
            &command[..end]
        }
    };
    let program = PathBuf::from(program);
    program.is_file().then_some(program)
}

/// The name Windows' Apps folder shows for an app, like "Nexus" or "Terminal". Remembered,
/// since the open apps are listed every second.
fn name_in_apps_folder(app_id: &str) -> Option<String> {
    thread_local! {
        static NAMES: RefCell<HashMap<String, Option<String>>> = RefCell::default();
    }
    NAMES.with_borrow_mut(|names| {
        names
            .entry(app_id.to_owned())
            .or_insert_with(|| {
                // SAFETY: the item name is an owned HSTRING; the text Windows allocates is
                // copied, then freed.
                unsafe {
                    let item: IShellItem =
                        SHCreateItemInKnownFolder(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, &HSTRING::from(app_id))
                            .ok()?;
                    let text = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
                    let name = text.to_string().ok();
                    CoTaskMemFree(Some(text.0.cast()));
                    name.filter(|name| !name.is_empty())
                }
            })
            .clone()
    })
}

/// The app id of a packaged process, like "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App".
fn app_id_of_process(process_id: u32) -> Option<String> {
    // SAFETY: we only ask for the right to read the process's identity, and close the handle below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id) }.ok()?;
    let mut buffer = vec![0u16; APPLICATION_USER_MODEL_ID_MAX_LENGTH as usize];
    let mut length = buffer.len() as u32;
    // SAFETY: `buffer` is writable and `length` holds its size in characters. A process that
    // is not packaged returns an error.
    let result = unsafe { GetApplicationUserModelId(process, &mut length, Some(PWSTR(buffer.as_mut_ptr()))) };
    // SAFETY: `process` was opened above and is not used after this.
    let _ = unsafe { CloseHandle(process) };
    if result != ERROR_SUCCESS {
        return None;
    }
    // `length` includes the final zero.
    Some(String::from_utf16_lossy(&buffer[..(length as usize).saturating_sub(1)])).filter(|app_id| !app_id.is_empty())
}

/// Program of the window that hosts Windows Store apps (Settings, Calculator...). All those
/// apps share it, so they are named after their window and cannot be pinned by program.
const STORE_APP_HOST: &str = "applicationframehost.exe";

/// Whether the app can be pinned to the dock: Store apps only with their app id (see
/// [`STORE_APP_HOST`]).
pub fn can_be_pinned(app: &RunningApp) -> bool {
    !is_store_app(&app.program_path) || app.app_id.is_some()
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

    start_com();
    let mut apps: Vec<RunningApp> = Vec::new();
    for window in windows.into_iter().filter(|window| belongs_on_taskbar(*window)) {
        let Some((process_id, program_path)) = program_of_window(window) else {
            continue;
        };
        // Vision's own windows are not apps the user opened.
        if process_id == std::process::id() {
            continue;
        }
        // Windows tells apart apps that share a program (Store apps, web apps installed from
        // Chrome or Edge, like Nexus) by the app id of their windows; a packaged program has
        // its own. The window host of Store apps is not one of them (see STORE_APP_HOST).
        let mut app_id = app_id_of_window(window).or_else(|| {
            (!is_store_app(&program_path))
                .then(|| app_id_of_process(process_id))
                .flatten()
        });
        let mut program_path = program_path;
        let mut relaunch_name = None;
        // An app id Windows does not list gives no icon nor name: use the program the window
        // names for relaunching it instead, as the taskbar does.
        if app_id
            .as_deref()
            .is_some_and(|app_id| name_in_apps_folder(app_id).is_none())
            && let Some((program, name)) = relaunch_of_window(window)
        {
            program_path = program;
            app_id = None;
            relaunch_name = name;
        }
        match apps
            .iter_mut()
            .find(|app| app.program_path == program_path && app.app_id == app_id)
        {
            Some(app) => app.windows.push(AppWindow(window)),
            None => apps.push(RunningApp {
                name: app_id
                    .as_deref()
                    .and_then(name_in_apps_folder)
                    .or(relaunch_name)
                    .unwrap_or_else(|| app_name(&program_path, window_title(window))),
                app_id,
                program_path,
                windows: vec![AppWindow(window)],
            }),
        }
    }
    apps
}

/// The last window of another program that was in front, as a number (0 for none yet).
static LAST_FOREGROUND: AtomicIsize = AtomicIsize::new(0);

/// Starts noting which window of another program is in front. Clicking the dock puts Vision's
/// own window in front, so at click time the foreground window is the dock, not the app the
/// user was looking at: this remembers the one before. Call once, on the thread that runs the
/// windows' message loop (the hook's events arrive through it).
pub fn track_foreground_window() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        // SAFETY: the callback is a plain function that lives for the whole program; reading
        // the current foreground window is always allowed.
        unsafe {
            LAST_FOREGROUND.store(GetForegroundWindow().0 as isize, Ordering::Relaxed);
            // Vision's own windows (the dock, the island) are skipped, so they never replace it.
            let _ = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(note_foreground),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
        }
    });
}

unsafe extern "system" fn note_foreground(
    _hook: HWINEVENTHOOK,
    _event: u32,
    window: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if !window.is_invalid() {
        LAST_FOREGROUND.store(window.0 as isize, Ordering::Relaxed);
    }
}

/// The app window the user was looking at: the window in front, or, when that is Vision's dock
/// (just clicked), the window that was in front before it. A dialog counts as its owner window.
fn window_in_front(app: &RunningApp) -> Option<AppWindow> {
    // SAFETY: these calls accept any window handle.
    unsafe {
        let mut front = GetForegroundWindow();
        let mut process_id = 0;
        GetWindowThreadProcessId(front, Some(&mut process_id));
        if process_id == std::process::id() {
            front = HWND(LAST_FOREGROUND.load(Ordering::Relaxed) as _);
        }
        let owner = GetAncestor(front, GA_ROOTOWNER);
        app.windows
            .iter()
            .copied()
            .find(|window| window.0 == front || window.0 == owner)
    }
}

/// Clicking an app in the dock: brings its window to the front, or minimizes it if it already is.
pub fn activate_or_minimize(app: &RunningApp) {
    let Some(AppWindow(main_window)) = app.windows.first().copied() else {
        return;
    };
    // SAFETY: these calls accept any window handle; a closed window simply makes them do nothing.
    unsafe {
        if let Some(AppWindow(front)) = window_in_front(app)
            && IsWindowVisible(front).as_bool()
            && !IsIconic(front).as_bool()
        {
            let _ = ShowWindow(front, SW_MINIMIZE);
        } else {
            if IsIconic(main_window).as_bool() {
                let _ = ShowWindow(main_window, SW_RESTORE);
            }
            let _ = SetForegroundWindow(main_window);
        }
    }
}

thread_local! {
    /// The windows the last "show desktop" minimized, front-most first, to bring them back.
    static MINIMIZED_FOR_DESKTOP: RefCell<Vec<AppWindow>> = RefCell::default();
}

/// Shows the desktop by minimizing every open app's window, or brings them back when none is
/// left open. Windows + D would also hide Vision's own windows, so the dock does it itself.
pub fn toggle_desktop() {
    // SAFETY: these calls accept any window handle; a closed window makes them do nothing.
    let is_open = |window: &AppWindow| unsafe { !IsIconic(window.0).as_bool() };
    let open: Vec<AppWindow> = running_apps()
        .into_iter()
        .flat_map(|app| app.windows)
        .filter(is_open)
        .collect();
    if open.is_empty() {
        let minimized = MINIMIZED_FOR_DESKTOP.take();
        // The back-most first, so the one that was in front ends up in front again.
        for window in minimized.iter().rev() {
            // SAFETY: see above.
            let _ = unsafe { ShowWindow(window.0, SW_RESTORE) };
        }
        if let Some(front) = minimized.first() {
            front.activate();
        }
        return;
    }
    for window in &open {
        // SAFETY: see above. SW_MINIMIZE also lets the next window take the focus.
        let _ = unsafe { ShowWindow(window.0, SW_MINIMIZE) };
    }
    MINIMIZED_FOR_DESKTOP.set(open);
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

    /// The link data of "wt.exe", the command of Windows Terminal.
    fn terminal_command_data(tag: u32) -> Vec<u8> {
        let mut data = tag.to_le_bytes().to_vec();
        data.extend([0; 4]); // sizes
        data.extend(3u32.to_le_bytes()); // format version
        for piece in [
            "Microsoft.WindowsTerminal_8wekyb3d8bbwe",
            "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App",
            "C:\\Program Files\\WindowsApps\\WindowsTerminal.exe",
        ] {
            data.extend(piece.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        }
        data
    }

    #[test]
    fn a_packaged_app_command_tells_its_app_id() {
        assert_eq!(
            app_id_in_command_data(&terminal_command_data(APP_COMMAND_TAG)).as_deref(),
            Some("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App")
        );
        assert_eq!(app_id_in_command_data(&terminal_command_data(0xA000_000C)), None);
        assert_eq!(app_id_in_command_data(&[1, 2]), None);
    }

    #[test]
    fn a_packaged_app_pinned_through_the_apps_folder_matches_it_when_open() {
        let terminal = RunningApp {
            program_path: PathBuf::from("C:\\Program Files\\WindowsApps\\Terminal_1.22\\WindowsTerminal.exe"),
            name: "WindowsTerminal".into(),
            windows: Vec::new(),
            app_id: Some("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App".into()),
        };
        let pinned = pinned_program("shell:AppsFolder\\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App").unwrap();
        assert!(terminal.is(&pinned));
        assert_eq!(pinned_program(&terminal.pin_target()), Some(pinned));
        assert!(!terminal.is(&PinnedProgram::File("c:\\windows\\notepad.exe".into())));
    }

    #[test]
    fn a_web_app_is_not_its_browser() {
        let browser = PathBuf::from("C:\\Chrome\\chrome.exe");
        let nexus = RunningApp {
            program_path: browser.clone(),
            name: "Nexus".into(),
            windows: Vec::new(),
            app_id: Some("Chrome._crx_pmbbdlnbfapafgggibpfkpgaoc".into()),
        };
        let chrome = RunningApp {
            app_id: Some("Chrome".into()),
            name: "Google Chrome".into(),
            ..nexus.clone()
        };
        let pinned_chrome = PinnedProgram::File("c:\\chrome\\chrome.exe".into());
        assert!(chrome.is(&pinned_chrome));
        assert!(!nexus.is(&pinned_chrome));
        assert!(nexus.is(&PinnedProgram::PackagedApp(
            "chrome._crx_pmbbdlnbfapafgggibpfkpgaoc".into()
        )));
    }
}
