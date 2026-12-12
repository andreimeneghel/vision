//! Installs and uninstalls Vision.
//!
//! The same program is the installer: when its file name contains "setup" (the release
//! publishes a copy called `Vision-Setup.exe`), or when started as `vision.exe install`, it
//! shows the setup window (`ui/setup.slint`) instead of the island and the dock.
//!
//! Installing, for the current user only (no administrator rights):
//! 1. closes a running Vision (it brings the taskbar back on its way out);
//! 2. copies the program to `%LOCALAPPDATA%\Programs\vision\vision.exe`;
//! 3. saves the chosen options to `config.toml`;
//! 4. adds a Start menu shortcut, the entry in Settings > Apps, and optionally starts with
//!    Windows and connects Claude Code (`claude_setup.rs`);
//! 5. starts the installed Vision.
//!
//! Windows' Uninstall button runs `vision.exe uninstall`, which undoes all of that but keeps
//! the user's settings.

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use slint::ComponentHandle;
use slint::winit_030::WinitWindowAccessor;

use crate::claude_setup;
use crate::language::{self, tr};
use crate::platform::install::{self, InstalledApp};
use crate::platform::{app_badges, single_instance, startup, taskbar};
use crate::settings;
use crate::ui::{SetupStep, SetupWindow};

const PROGRAM_FILE_NAME: &str = "vision.exe";
/// How long a running Vision gets to close by itself before it is stopped.
const WAIT_FOR_VISION_TO_CLOSE: Duration = Duration::from_secs(5);
/// Windows process flag: run without showing a console window.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// What the user chose in the setup window.
#[derive(Clone, Debug)]
struct Choices {
    hide_taskbar: bool,
    auto_hide_dock: bool,
    show_island: bool,
    start_with_windows: bool,
    connect_claude: bool,
    theme: &'static str,
}

/// Whether this program should act as the installer: it is called something like
/// `Vision-Setup.exe`.
pub fn is_setup_program() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.file_name().map(|name| name.to_string_lossy().to_lowercase()))
        .is_some_and(|name| name.contains("setup"))
}

/// Shows the setup window until the user closes it.
pub fn run() -> Result<()> {
    let window = Rc::new(SetupWindow::new()?);
    use_chosen_language();
    let folder = install_folder()?;
    window.set_version(tr("version {}").replace("{}", env!("CARGO_PKG_VERSION")).into());
    window.set_install_folder(folder.display().to_string().into());
    window.set_already_installed(folder.join(PROGRAM_FILE_NAME).exists());
    window.set_claude_code_found(claude_code_folder().is_some_and(|claude_folder| claude_folder.exists()));
    show_current_choices(&window);

    window.on_close_requested(|| {
        let _ = slint::quit_event_loop();
    });
    let window_for_moving = window.as_weak();
    window.on_move_window(move || {
        if let Some(window) = window_for_moving.upgrade() {
            window.window().with_winit_window(|native_window| {
                let _ = native_window.drag_window();
            });
        }
    });
    let window_for_install = window.as_weak();
    window.on_install(move || {
        let Some(window) = window_for_install.upgrade() else {
            return;
        };
        let choices = Choices {
            hide_taskbar: window.get_hide_taskbar(),
            auto_hide_dock: window.get_auto_hide_dock(),
            show_island: window.get_show_island(),
            start_with_windows: window.get_start_with_windows(),
            connect_claude: window.get_connect_claude(),
            theme: if window.get_light_theme() { "light" } else { "dark" },
        };
        window.set_step(SetupStep::Installing);
        window.set_message("".into());
        // Installing takes a few seconds (closing Vision, copying): keep the window responsive.
        let window = window.as_weak();
        thread::spawn(move || {
            let report = |step: SetupStep, message: String| {
                let window = window.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(window) = window.upgrade() {
                        window.set_step(step);
                        window.set_message(message.into());
                    }
                });
            };
            let progress = |message: &str| report(SetupStep::Installing, message.to_owned());
            match install(&choices, &progress) {
                Ok(()) => report(
                    SetupStep::Done,
                    tr("Vision is running: the island is at the top of the screen and the dock at the bottom. Click its icon in the tray for the menu."),
                ),
                Err(error) => report(SetupStep::Failed, format!("{error:#}")),
            }
        });
    });

    window.show()?;
    crate::platform::screen::place_in_middle(window.window());
    slint::run_event_loop_until_quit()?;
    Ok(())
}

/// Starts from the user's current settings when Vision was installed before; otherwise from
/// the installer's defaults (taskbar hidden, dock hiding itself, everything on).
fn show_current_choices(window: &SetupWindow) {
    // Every option starts on (the defaults in setup.slint), even when Vision was installed
    // before; only the theme is kept from the user's current settings.
    window.set_hide_taskbar(true);
    window.set_auto_hide_dock(true);
    window.set_show_island(true);
    window.set_start_with_windows(true);
    window.set_connect_claude(true);
    let has_settings = settings::settings_file_path().is_ok_and(|path| path.exists());
    if !has_settings {
        return;
    }
    if let Ok(current) = settings::load_settings() {
        window.set_light_theme(current.theme == "light");
    }
}

fn install(choices: &Choices, progress: &dyn Fn(&str)) -> Result<()> {
    let folder = install_folder()?;
    let program = folder.join(PROGRAM_FILE_NAME);

    progress(&tr("Closing Vision…"));
    stop_running_vision();
    let result = copy_and_start(&folder, &program, choices, progress);
    if result.is_err() {
        // The closed Vision left apps' badges for the new copy, which is not coming.
        app_badges::stop_receiving();
    }
    result
}

fn copy_and_start(folder: &Path, program: &Path, choices: &Choices, progress: &dyn Fn(&str)) -> Result<()> {
    progress(&tr("Copying Vision…"));
    fs::create_dir_all(folder).with_context(|| format!("could not create {}", folder.display()))?;
    let this_program = std::env::current_exe().context("could not find the installer's own file")?;
    if this_program != program {
        copy_with_retries(&this_program, program)?;
    }

    progress(&tr("Saving your choices…"));
    settings::load_settings()?; // Creates config.toml on the first install.
    settings::save_setting("hide_windows_taskbar", choices.hide_taskbar)?;
    settings::save_setting("auto_hide_dock", choices.auto_hide_dock)?;
    settings::save_setting("show_island", choices.show_island)?;
    settings::save_setting("theme", choices.theme)?;
    if choices.start_with_windows {
        startup::enable_for(program)?;
    } else {
        startup::set_enabled(false)?;
    }

    progress(&tr("Adding Vision to the Start menu…"));
    install::create_shortcut(
        &start_menu_shortcut()?,
        program,
        "A macOS-style dock with a Dynamic Island",
    )?;
    let size_in_kilobytes = fs::metadata(program).map_or(0, |metadata| (metadata.len() / 1024) as u32);
    install::register_installed_app(&InstalledApp {
        name: "Vision",
        version: env!("CARGO_PKG_VERSION"),
        publisher: "Vision",
        program,
        folder,
        uninstall_command: &format!("\"{}\" uninstall", program.display()),
        size_in_kilobytes,
    })?;

    install::register_pin_command(program, &tr("Pin to Vision Dock"))?;

    if choices.connect_claude {
        progress(&tr("Connecting Claude Code…"));
        claude_setup::connect(program)?;
    }

    progress(&tr("Starting Vision…"));
    Command::new(program)
        // If the old copy is still finishing closing, the new one waits for it instead of
        // thinking Vision is already open and leaving.
        .arg(crate::updater::AFTER_UPDATE_FLAG)
        .current_dir(folder)
        .spawn()
        .with_context(|| format!("could not start {}", program.display()))?;
    Ok(())
}

/// The language from the settings of an earlier install, or the language of Windows.
fn use_chosen_language() {
    let setting =
        settings::load_settings().map_or_else(|_| language::AUTOMATIC.to_owned(), |settings| settings.language);
    language::apply(&setting);
}

/// Removes Vision, after asking. Settings in `%APPDATA%\vision` are kept.
pub fn uninstall() -> Result<()> {
    use_chosen_language();
    let question = tr(
        "Remove Vision from this computer?\n\nYour settings (in %APPDATA%\\vision) are kept, so installing again starts where you left off.",
    );
    if !install::ask_yes_no(&tr("Uninstall Vision"), &question) {
        return Ok(());
    }

    stop_running_vision();
    // A Vision asked to close leaves apps' badges for a next copy; there will be none.
    app_badges::stop_receiving();
    if let Err(error) = startup::set_enabled(false) {
        eprintln!("{error:#}");
    }
    if let Ok(shortcut) = start_menu_shortcut() {
        let _ = fs::remove_file(shortcut);
    }
    if let Err(error) = claude_setup::disconnect() {
        eprintln!("Claude Code settings not changed: {error:#}");
    }
    install::unregister_installed_app();
    install::unregister_pin_command();
    remove_folder_after_exit(&install_folder()?)?;

    install::tell("Vision", &tr("Vision was removed."));
    Ok(())
}

/// Asks a running Vision to close and waits for it. Older versions do not listen: those are
/// stopped, and the taskbar they hid is shown again.
fn stop_running_vision() {
    if !single_instance::is_running() {
        return;
    }
    if single_instance::ask_running_copy_to_quit() && wait_until_vision_closed(WAIT_FOR_VISION_TO_CLOSE) {
        return;
    }
    // Every vision.exe except this process (the uninstaller may itself be vision.exe).
    let _ = Command::new("taskkill.exe")
        .args(["/F", "/IM", PROGRAM_FILE_NAME, "/FI"])
        .arg(format!("PID ne {}", std::process::id()))
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    taskbar::show_after_vision_was_stopped();
    app_badges::stop_receiving();
    wait_until_vision_closed(Duration::from_secs(3));
}

fn wait_until_vision_closed(how_long: Duration) -> bool {
    let started = Instant::now();
    while started.elapsed() < how_long {
        if !single_instance::is_running() {
            return true;
        }
        thread::sleep(Duration::from_millis(100));
    }
    false
}

/// Copies the program, retrying for a moment: right after Vision closes, Windows may still
/// hold its file for a split second.
fn copy_with_retries(from: &Path, to: &Path) -> Result<()> {
    let mut last_error = None;
    for _ in 0..20 {
        match fs::copy(from, to) {
            Ok(_) => return Ok(()),
            Err(error) => last_error = Some(error),
        }
        thread::sleep(Duration::from_millis(250));
    }
    Err(last_error.map_or_else(|| anyhow::anyhow!("unknown error"), anyhow::Error::from))
        .with_context(|| format!("could not copy Vision to {}", to.display()))
}

/// A running program cannot delete its own file, so a hidden command deletes the folder two
/// seconds after this program exits.
fn remove_folder_after_exit(folder: &Path) -> Result<()> {
    // Only ever delete Vision's own folder, never anything else by mistake.
    if !folder.ends_with(Path::new("Programs").join("vision")) {
        bail!("refusing to delete {}", folder.display());
    }
    Command::new("cmd.exe")
        .raw_arg(format!(
            "/c ping -n 3 127.0.0.1 > nul & rmdir /s /q \"{}\"",
            folder.display()
        ))
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .context("could not remove Vision's folder")?;
    Ok(())
}

fn install_folder() -> Result<PathBuf> {
    let local_app_data = std::env::var_os("LOCALAPPDATA").context("could not find %LOCALAPPDATA%")?;
    Ok(Path::new(&local_app_data).join("Programs").join("vision"))
}

fn start_menu_shortcut() -> Result<PathBuf> {
    let app_data = std::env::var_os("APPDATA").context("could not find %APPDATA%")?;
    Ok(Path::new(&app_data)
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("Vision.lnk"))
}

fn claude_code_folder() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|home| Path::new(&home).join(".claude"))
}
