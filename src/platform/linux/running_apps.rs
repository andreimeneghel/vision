//! Lists the apps that have a window open (the ones a Linux taskbar would show), and brings
//! them to the front, minimizes or closes them, through the window manager (EWMH:
//! https://specifications.freedesktop.org/wm-spec/).

use std::path::{Path, PathBuf};

use x11rb::protocol::xproto::{AtomEnum, Window};

use super::desktop_files;
use super::x11::{self, Display};

/// A window that belongs on the taskbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppWindow(Window);

impl AppWindow {
    pub fn title(self) -> String {
        x11::with(|display| window_title(display, self.0)).unwrap_or_default()
    }

    /// Brings this window to the front, restoring it if it is minimized.
    pub fn activate(self) {
        x11::with(|display| {
            // 2 = "asked by a taskbar or pager", which window managers always obey.
            display.ask_window_manager(self.0, "_NET_ACTIVE_WINDOW", [2, 0, 0, 0, 0]);
            Some(())
        });
    }

    /// Asks the window to close, like clicking its X.
    pub fn close(self) {
        x11::with(|display| {
            display.ask_window_manager(self.0, "_NET_CLOSE_WINDOW", [0, 2, 0, 0, 0]);
            Some(())
        });
    }
}

/// One open app: its `.desktop` file (or its program, when it has none) and its windows,
/// front-most first.
#[derive(Clone, Debug, PartialEq)]
pub struct RunningApp {
    /// The app's `.desktop` file, so it matches the pinned items; the program file otherwise.
    pub program_path: PathBuf,
    /// The name the dock shows, for example "Files".
    pub name: String,
    pub windows: Vec<AppWindow>,
}

impl RunningApp {
    /// Whether this is the app a dock item pinned.
    pub fn is(&self, pinned: &PinnedProgram) -> bool {
        self.program_path == pinned.0
    }

    /// What the dock pins for this app.
    pub fn pin_target(&self) -> String {
        self.program_path.to_string_lossy().into_owned()
    }
}

/// What a pinned dock item starts, to know when it is open: its `.desktop` file or program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinnedProgram(PathBuf);

/// What the dock item `target` starts.
pub fn pinned_program(target: &str) -> Option<PinnedProgram> {
    super::icons::file_path_for(target).map(|path| PinnedProgram(PathBuf::from(path)))
}

/// Whether the app can be pinned: only apps with a `.desktop` file can be started again.
pub fn can_be_pinned(app: &RunningApp) -> bool {
    app.program_path
        .extension()
        .is_some_and(|extension| extension == "desktop")
}

/// Lists the open apps, front-most first.
pub fn running_apps() -> Vec<RunningApp> {
    x11::with(|display| {
        // The window manager keeps this list from the back to the front.
        let mut windows = display.numbers(display.root, "_NET_CLIENT_LIST_STACKING", AtomEnum::WINDOW);
        windows.reverse();

        let mut apps: Vec<RunningApp> = Vec::new();
        for window in windows
            .into_iter()
            .filter(|window| belongs_on_taskbar(display, *window))
        {
            let process_id = display
                .numbers(window, "_NET_WM_PID", AtomEnum::CARDINAL)
                .first()
                .copied();
            // Vision's own windows are not apps the user opened.
            if process_id == Some(std::process::id()) {
                continue;
            }
            let program = process_id
                .and_then(|process_id| std::fs::read_link(format!("/proc/{process_id}/exe")).ok())
                .unwrap_or_default();
            let entry = desktop_files::for_window(&window_classes(display, window), &program);
            let (program_path, name) = match entry {
                Some(entry) => (entry.path.clone(), entry.name.clone()),
                None if program.as_os_str().is_empty() => continue,
                None => (program.clone(), program_name(&program)),
            };
            match apps.iter_mut().find(|app| app.program_path == program_path) {
                Some(app) => app.windows.push(AppWindow(window)),
                None => apps.push(RunningApp {
                    program_path,
                    name,
                    windows: vec![AppWindow(window)],
                }),
            }
        }
        Some(apps)
    })
    .unwrap_or_default()
}

/// Clicking an app in the dock: brings its window to the front, or minimizes it if it already is.
pub fn activate_or_minimize(app: &RunningApp) {
    let Some(main_window) = app.windows.first().copied() else {
        return;
    };
    x11::with(|display| {
        let is_in_front = display.active_window() == Some(main_window.0);
        if is_in_front && !is_minimized(display, main_window.0) {
            // ICCCM's way to minimize: WM_CHANGE_STATE with 3 ("iconic").
            display.ask_window_manager(main_window.0, "WM_CHANGE_STATE", [3, 0, 0, 0, 0]);
        } else {
            main_window.activate();
        }
        Some(())
    });
}

/// Shows the desktop, or brings the windows back if it is already shown: the window manager's
/// own "show desktop" (EWMH `_NET_SHOWING_DESKTOP`), which leaves docks like Vision alone.
pub fn toggle_desktop() {
    x11::with(|display| {
        let showing = display
            .numbers(display.root, "_NET_SHOWING_DESKTOP", AtomEnum::CARDINAL)
            .first()
            .is_some_and(|value| *value != 0);
        display.ask_window_manager(display.root, "_NET_SHOWING_DESKTOP", [u32::from(!showing), 0, 0, 0, 0]);
        Some(())
    });
}

/// Asks every window of the app to close, like clicking its X. The app may still ask to save first.
pub fn close(app: &RunningApp) {
    for window in &app.windows {
        window.close();
    }
}

/// Whether "End task" is offered: not for the desktop's own programs.
pub fn can_end_task(app: &RunningApp) -> bool {
    !app.windows.is_empty()
        && !app
            .program_path
            .file_name()
            .is_some_and(|name| ["gnome-shell", "Xwayland", "nautilus-desktop"].contains(&&*name.to_string_lossy()))
}

/// Ends the app at once, like "Force Quit": its processes stop without asking to save anything.
pub fn end_task(app: &RunningApp) {
    let mut process_ids: Vec<u32> = x11::with(|display| {
        Some(
            app.windows
                .iter()
                .filter_map(|window| {
                    display
                        .numbers(window.0, "_NET_WM_PID", AtomEnum::CARDINAL)
                        .first()
                        .copied()
                })
                .collect(),
        )
    })
    .unwrap_or_default();
    process_ids.sort_unstable();
    process_ids.dedup();
    for process_id in process_ids.into_iter().filter(|id| *id != std::process::id()) {
        // SAFETY: `kill` only sends a signal to the process with this id; no memory is touched.
        unsafe {
            libc::kill(process_id as libc::pid_t, libc::SIGKILL);
        }
    }
}

/// Normal windows that did not ask to stay off the taskbar.
fn belongs_on_taskbar(display: &Display, window: Window) -> bool {
    let types = display.numbers(window, "_NET_WM_WINDOW_TYPE", AtomEnum::ATOM);
    let normal = display.atom("_NET_WM_WINDOW_TYPE_NORMAL");
    let dialog = display.atom("_NET_WM_WINDOW_TYPE_DIALOG");
    let is_normal = types.is_empty() || types.iter().any(|kind| Some(*kind) == normal || Some(*kind) == dialog);
    let skips_taskbar = display
        .atom("_NET_WM_STATE_SKIP_TASKBAR")
        .is_some_and(|skip| display.numbers(window, "_NET_WM_STATE", AtomEnum::ATOM).contains(&skip));
    is_normal && !skips_taskbar
}

fn is_minimized(display: &Display, window: Window) -> bool {
    display.atom("_NET_WM_STATE_HIDDEN").is_some_and(|hidden| {
        display
            .numbers(window, "_NET_WM_STATE", AtomEnum::ATOM)
            .contains(&hidden)
    })
}

fn window_title(display: &Display, window: Window) -> Option<String> {
    display
        .text(window, "_NET_WM_NAME")
        .or_else(|| display.text(window, "WM_NAME"))
}

/// Both parts of `WM_CLASS`, for example ["Navigator", "firefox"].
fn window_classes(display: &Display, window: Window) -> Vec<String> {
    display
        .text(window, "WM_CLASS")
        .map(|classes| {
            classes
                .split('\0')
                .filter(|class| !class.is_empty())
                .map(str::to_owned)
                .rev()
                .collect()
        })
        .unwrap_or_default()
}

/// "/usr/lib/firefox/firefox" -> "Firefox".
fn program_name(program: &Path) -> String {
    let name = program
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut letters = name.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_without_a_desktop_file_are_named_after_their_program() {
        assert_eq!(program_name(Path::new("/usr/lib/firefox/firefox")), "Firefox");
    }
}
