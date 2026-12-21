//! Vision: a macOS-style dock for Windows and Linux, with a Dynamic Island on top.
//!
//! How the program is organized:
//! - `ui/*.slint`         what everything looks like (layout, animations)
//! - `island.rs`          the island at the top of the screen: a pill that opens into a panel with tabs
//! - `dock.rs`            the dock at the bottom of the screen: apps and widgets
//! - `menu.rs`            the menu that opens when the tray icon is clicked
//! - `file_shelf.rs`      the files dropped on the island, for its Files tab
//! - `tools.rs`           the island's timer and clipboard history (`countdown.rs`, `clipboard_history.rs`)
//! - `overlay.rs`         what both windows share: staying in place, letting clicks through
//! - `live_data.rs`       the information both windows show, and their buttons
//! - `media.rs`           what is playing, watched on a background thread
//! - `weather.rs`         the forecast, fetched on a background thread
//! - `widget_gallery.rs`  the panel that adds, removes and orders the dock's widgets (`widget_catalog.rs`)
//! - `system_monitor.rs`  processor, memory, network, battery and volume
//! - `widgets_system.rs`  disk, uptime, year progress and moon phase (the slow numbers)
//! - `claude_usage_stats.rs` tokens used, read from Claude Code's conversations
//! - `claude.rs`          Claude Code status, written by `vision claude-hook`, read by the island
//! - `updater.rs`         installs new versions published on GitHub
//! - `settings.rs`        the user's settings file
//! - `theme.rs`           theme files (colors and sizes)
//! - `platform/`          the only code that talks to the system directly (`windows/` and `linux/`)

// In release builds, do not open a console window next to the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_list;
mod app_reader;
mod auto_hide;
mod claude;
mod claude_account;
mod claude_setup;
mod claude_usage_stats;
mod clipboard_history;
mod countdown;
mod dock;
mod dock_menu;
mod file_shelf;
mod flyout;
#[cfg(windows)]
mod installer;
mod island;
mod language;
mod live_data;
mod media;
mod menu;
mod overlay;
mod pin_requests;
mod platform;
mod popup;
mod screenshots;
mod settings;
mod splash;
mod system_monitor;
mod theme;
mod tools;
mod ui;
mod updater;
mod weather;
mod widget_catalog;
mod widget_gallery;
mod widgets_shortcuts;
mod widgets_system;
mod widgets_time;
mod window_previews;

use std::cell::Cell;
use std::io::Read;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use anyhow::{Context, Result};
use slint::{ComponentHandle, Timer, TimerMode};

use crate::dock::Dock;
use crate::flyout::Flyout;
use crate::island::Island;
use crate::language::tr;
use crate::live_data::LiveDataWriter;
use crate::menu::Menu;
use crate::platform::{app_badges, clock, cursor, notifications, screen, shell, single_instance, startup, taskbar};
use crate::settings::WeatherSettings;
use crate::system_monitor::SystemMonitor;
use crate::tools::Tools;
use crate::ui::{FlyoutKind, LiveData, MenuWindow, ThemeData, VisionTray};
use crate::updater::{UpdateCommand, UpdateStatus};

/// How often we check where the mouse is. 16 ms is about 60 times per second,
/// which makes the dock magnification feel smooth.
const MOUSE_CHECK_INTERVAL: Duration = Duration::from_millis(16);
/// How often the timer moves forward, new copies are recorded, and full screen apps are checked.
const TOOLS_UPDATE_INTERVAL: Duration = Duration::from_millis(250);
/// How often the clock, open apps, system numbers and Claude Code status are updated.
const STATUS_UPDATE_INTERVAL: Duration = Duration::from_secs(1);
/// Where the menu's "Buy me a coffee" button leads: the author's page there.
const SUPPORT_PAGE: &str = "https://buymeacoffee.com/andreimeneghel";

fn main() -> Result<()> {
    // `vision.exe claude-hook` is run by Claude Code on each event (see README): record it and exit.
    if std::env::args().nth(1).as_deref() == Some("claude-hook") {
        let mut event_json = String::new();
        std::io::stdin().read_to_string(&mut event_json)?;
        return claude::record_hook_event(&event_json);
    }
    // `vision.exe claude-statusline` is Claude Code's status line (see README): save the usage and print the line.
    if std::env::args().nth(1).as_deref() == Some("claude-statusline") {
        let mut status_json = String::new();
        std::io::stdin().read_to_string(&mut status_json)?;
        println!("{}", claude::record_status_line(&status_json)?);
        return Ok(());
    }

    // `Vision-Setup.exe` (or `vision.exe install`) is the installer; Windows' Uninstall button
    // runs `vision.exe uninstall`. See installer.rs.
    #[cfg(windows)]
    {
        if installer::is_setup_program() || std::env::args().nth(1).as_deref() == Some("install") {
            return installer::run();
        }
        if std::env::args().nth(1).as_deref() == Some("uninstall") {
            return installer::uninstall();
        }
    }

    // `vision.exe read-apps <folder>` is the helper that reads the installed apps and their
    // icons for the app list (see app_reader.rs).
    if std::env::args().nth(1).as_deref() == Some(app_reader::COMMAND) {
        let folder = std::env::args_os().nth(2).context("read-apps needs a folder")?;
        return app_reader::write_apps(std::path::Path::new(&folder));
    }

    // `vision.exe pin <file>...` is "Pin to Vision Dock" in File Explorer's right-click menu:
    // it hands the files to the running Vision (see pin_requests.rs).
    if std::env::args().nth(1).as_deref() == Some("pin") {
        for file in std::env::args_os().skip(2) {
            pin_requests::request(std::path::Path::new(&file))?;
        }
        return Ok(());
    }

    // `vision connect-claude` / `vision disconnect-claude` do what the Windows installer's
    // "Show Claude Code status" box does (see claude_setup.rs); on Linux there is no installer.
    match std::env::args().nth(1).as_deref() {
        Some("connect-claude") => {
            claude_setup::connect(&std::env::current_exe()?)?;
            println!("Vision now shows Claude Code's status. Restart Claude Code to see it.");
            return Ok(());
        }
        Some("disconnect-claude") => {
            claude_setup::disconnect()?;
            println!("Vision no longer shows Claude Code's status.");
            return Ok(());
        }
        _ => {}
    }

    // `vision.exe screenshots <folder> [language]` draws the windows with sample data for the
    // README, in English unless a language code like "pt-BR" is given.
    if std::env::args().nth(1).as_deref() == Some("screenshots") {
        let folder = std::env::args().nth(2).unwrap_or_else(|| "screenshots".to_string());
        let language = std::env::args().nth(3).unwrap_or_else(|| "en".to_string());
        return screenshots::save_screenshots(std::path::Path::new(&folder), &language);
    }

    // A second copy would draw a second island and dock on top of the first. After an update,
    // the new version waits for the old one to finish closing.
    let started_by_update = std::env::args().any(|argument| argument == updater::AFTER_UPDATE_FLAG);
    let Some(_single_instance) = claim_single_instance(started_by_update) else {
        eprintln!("Vision is already running.");
        return Ok(());
    };
    updater::remove_previous_version();

    // Whatever happens, never leave the user without their taskbar.
    let default_panic_handler = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        taskbar::show_taskbar();
        app_badges::stop_receiving();
        default_panic_handler(panic_info);
    }));

    let result = run_app();
    taskbar::show_taskbar();
    // Apps send their badges to the window they found when they last looked, and look again
    // only once it is gone. Closing to start again, the taskbar is left pointing at this copy's
    // window: when it closes, apps find the next copy's window. Given back to the taskbar's
    // own, they would keep sending there until restarted, and the dock would miss their
    // updates (a badge it already showed would never clear).
    if !NEXT_COPY_TAKES_OVER.load(Ordering::Relaxed) {
        app_badges::stop_receiving();
    }
    result
}

fn claim_single_instance(wait_for_previous_copy: bool) -> Option<single_instance::SingleInstance> {
    const WAIT_FOR_PREVIOUS_COPY: Duration = Duration::from_secs(15);
    let started = std::time::Instant::now();
    loop {
        if let Some(instance) = single_instance::claim() {
            return Some(instance);
        }
        if !wait_for_previous_copy || started.elapsed() > WAIT_FOR_PREVIOUS_COPY {
            return None;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Adds "Pin to Vision Dock" to File Explorer, in the chosen language. Installs from before it
/// existed get it this way. A copy built from source leaves the installed copy's command alone.
fn add_pin_command() {
    #[cfg(windows)]
    if !updater::is_built_from_source()
        && let Err(error) = std::env::current_exe()
            .map_err(anyhow::Error::from)
            .and_then(|program| platform::install::register_pin_command(&program, &tr("Pin to Vision Dock")))
    {
        eprintln!("Could not add \"Pin to Vision Dock\": {error:#}");
    }
}

fn run_app() -> Result<()> {
    // First of all: an app reads where to send its taskbar badges once, when it starts using
    // them, so the earlier Vision is ready, the more apps that start with Windows it sees.
    // The dock lives on this thread: the badges wait in a channel until the status timer reads them.
    let (badges_sender, badges_receiver) = mpsc::channel();
    app_badges::start_watching(move |badges| {
        // Ignoring the error is fine: it only fails when the app is closing.
        let _ = badges_sender.send(badges);
    });

    configure_windows_before_creation()?;

    // Linux has no installer to connect Claude Code, so Vision does it (see claude_setup.rs).
    #[cfg(target_os = "linux")]
    if let Err(error) = std::env::current_exe()
        .map_err(anyhow::Error::from)
        .and_then(|program| claude_setup::connect_unless_declined(&program))
    {
        eprintln!("Could not connect Claude Code: {error:#}");
    }

    let island = Island::new()?;
    let island_for_dock_errors = Rc::clone(&island);
    let dock = Dock::new(move |message| island_for_dock_errors.set_status(message))?;
    let menu = Menu::new()?;
    let flyout = Flyout::new()?;
    let live_data = LiveDataWriter::new(island.window(), dock.window(), menu.window(), flyout.window());

    // Background work: media and weather report back through `live_data`.
    let live_data_for_media = live_data.clone();
    let media_commands = media::start_watching(move |update| live_data_for_media.show_media(update));
    let live_data_for_account = live_data.clone();
    let claude_account_clicks =
        claude_account::start_watching(move |account| live_data_for_account.show_claude_account(account));
    let live_data_for_claude_stats = live_data.clone();
    let claude_stats_refreshes =
        claude_usage_stats::start_watching(move |stats| live_data_for_claude_stats.show_claude_stats(stats));
    let live_data_for_weather = live_data.clone();
    let weather_settings = weather::start_watching(move |report| live_data_for_weather.show_weather(report));

    let menu_for_updates = menu.window().as_weak();
    let island_for_updates = island.window().as_weak();
    let install_automatically = settings::load_settings().map_or(true, |user_settings| user_settings.auto_update);
    let update_commands = updater::start_watching(install_automatically, move |status| {
        let menu = menu_for_updates.clone();
        let island = island_for_updates.clone();
        // Ignoring the error is fine: it only fails when the app is closing.
        let _ = slint::invoke_from_event_loop(move || {
            if let UpdateStatus::RestartNow { version } = &status {
                match updater::restart() {
                    Ok(()) => return quit_for_next_copy(),
                    // The menu then offers "Restart" so the user can try again.
                    Err(error) => eprintln!("Could not restart into Vision {version}: {error:#}"),
                }
            }
            if let Some(menu) = menu.upgrade() {
                show_update_status(&menu, &status);
            }
            if let Some(island) = island.upgrade() {
                match &status {
                    UpdateStatus::Available { version } => island::announce_update(&island, version, false),
                    UpdateStatus::ReadyToRestart { version } => island::announce_update(&island, version, true),
                    _ => {}
                }
            }
        });
    });

    // The bell shows the notification center's total; the dock shows the apps' own badges.
    live_data.show_notification_count(0);
    let live_data_for_notifications = live_data.clone();
    notifications::start_watching(move |total| live_data_for_notifications.show_notification_count(total));
    let tools = Tools::new(live_data.clone());
    for window_live_data in [
        island.window().global::<LiveData>(),
        dock.window().global::<LiveData>(),
        menu.window().global::<LiveData>(),
        flyout.window().global::<LiveData>(),
    ] {
        live_data::connect_actions(
            &window_live_data,
            media_commands.clone(),
            claude_account_clicks.clone(),
            claude_stats_refreshes.clone(),
        );
        tools.connect(&window_live_data);
    }
    // Recycle Bin, Downloads, Screenshot and Calculator shortcuts in the dock.
    widgets_shortcuts::start(dock.window());
    // The weather and sound panels open above the dock's widgets.
    let dock_live_data = dock.window().global::<LiveData>();
    let (flyout_for_weather, dock_for_weather) = (Rc::clone(&flyout), Rc::clone(&dock));
    dock_live_data
        .on_open_weather_panel(move || flyout_for_weather.toggle(FlyoutKind::Weather, dock_for_weather.top()));
    let (flyout_for_sound, dock_for_sound) = (Rc::clone(&flyout), Rc::clone(&dock));
    dock_live_data.on_open_sound_panel(move || flyout_for_sound.toggle(FlyoutKind::Sound, dock_for_sound.top()));

    let app = Rc::new(App {
        island,
        dock,
        menu,
        flyout,
        weather_settings,
        update_commands,
        hidden_for_full_screen: Cell::new(false),
        island_enabled: Cell::new(true),
    });

    // Start with the built-in look, then apply the user's settings on top of it.
    // If the user's settings have a mistake, the built-in look stays and the island shows the error.
    app.apply_theme(&theme::default_theme().to_ui_theme());
    app.dock.set_items(&settings::example_settings().dock.items);
    app.apply_user_settings();

    // The island and the dock are shown already in place, but wait out of sight until the
    // opening card is gone; then they slide in.
    app.show_or_hide_windows();
    let app_for_opening = Rc::clone(&app);
    splash::play(move || {
        app_for_opening.dock.arrive();
        app_for_opening.island.arrive();
    })?;

    let tray = VisionTray::new()?;
    connect_tray(&tray, &app);
    connect_menu(&app);
    let app_for_island_menu = Rc::clone(&app);
    app.island
        .window()
        .on_open_menu(move || app_for_island_menu.toggle_menu());

    let app_for_mouse = Rc::clone(&app);
    let mouse_timer = Timer::default();
    mouse_timer.start(TimerMode::Repeated, MOUSE_CHECK_INTERVAL, move || {
        if let Some(pointer) = cursor::cursor_position() {
            let in_use =
                app_for_mouse.dock.is_in_use() || app_for_mouse.menu.is_open() || app_for_mouse.flyout.is_open();
            if screen::follow_pointer(pointer, !in_use) {
                // On the new screen the dock shows itself for a moment, so the user sees where it went.
                app_for_mouse.dock.arrive();
            }
        }
        app_for_mouse.island.refresh();
        app_for_mouse.dock.refresh();
        taskbar::keep_hidden();
    });

    let app_for_tools = Rc::clone(&app);
    let tools_timer = Timer::default();
    // The installer asks a running Vision to close before replacing it (or removing it: the
    // uninstaller then gives the badges back to the taskbar itself).
    let quit_requests = single_instance::QuitRequests::listen();
    tools_timer.start(TimerMode::Repeated, TOOLS_UPDATE_INTERVAL, move || {
        tools.refresh();
        app_for_tools.hide_during_full_screen();
        if quit_requests
            .as_ref()
            .is_some_and(single_instance::QuitRequests::received)
        {
            quit_for_next_copy();
        }
    });

    let app_for_status = Rc::clone(&app);
    let mut system_monitor = SystemMonitor::default();
    let mut extras_reader = widgets_system::ExtrasReader::default();
    let update_status = move || {
        live_data.show_date(clock::today(language::current().code));
        live_data.show_claude(claude::read_sessions(), claude::read_usage_limits());
        live_data.show_system(system_monitor.read());
        if let Some(extras) = extras_reader.read_when_due() {
            live_data.show_extras(extras);
        }
        app_for_status.dock.update_running_apps();
        app_for_status.dock.pin_requested_files();
        if let Some(badges) = badges_receiver.try_iter().last() {
            app_for_status.dock.show_badges(badges);
        }
    };
    let status_timer = Timer::default();
    status_timer.start(TimerMode::Repeated, STATUS_UPDATE_INTERVAL, update_status);

    // Keep running when no window has focus; only "Quit Vision" stops the app.
    slint::run_event_loop_until_quit()?;
    Ok(())
}

/// Options for the native windows that Slint cannot set by itself.
#[cfg(windows)]
fn configure_windows_before_creation() -> Result<()> {
    use slint::winit_030::winit::platform::windows::WindowAttributesExtWindows;

    slint::BackendSelector::new()
        .backend_name("winit".into())
        // Drawn by the processor, not the graphics card: on Windows the OpenGL driver keeps
        // about 80 MB per program for its first window, while these few small windows need a
        // few megabytes drawn in software. Transparent corners work the same.
        .renderer_name("software".into())
        .with_winit_window_attributes_hook(|attributes| {
            attributes
                // The island and the dock are not apps: keep them out of the taskbar and Alt+Tab.
                .with_skip_taskbar(true)
                // Do not take the keyboard focus away from the app the user is working in.
                .with_active(false)
                // Vision receives dragged files itself (see platform/windows/file_drop.rs).
                .with_drag_and_drop(false)
        })
        .select()?;
    Ok(())
}

/// Options for the native windows that Slint cannot set by itself.
///
/// Vision runs as an X11 app, also in a Wayland session (through XWayland): Wayland does not
/// let an app place its own windows or see other apps' windows, which a dock needs.
#[cfg(target_os = "linux")]
fn configure_windows_before_creation() -> Result<()> {
    use slint::winit_030::winit::platform::x11::{WindowAttributesExtX11, WindowType};

    screen::use_x11();
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .with_winit_window_attributes_hook(|attributes| {
            // The island, the dock and the window previews are "dock" windows: the desktop
            // keeps them above the others, on every workspace, and out of the app switcher. The
            // menus and panels are "utility" windows instead: also out of the app switcher, but
            // GNOME gives them the keyboard (to type a search, and to know when the user clicks
            // elsewhere, which closes them); it never does for dock windows.
            let window_type = match attributes.title.as_str() {
                "Vision Island" | "Vision Dock" | "Vision Previews" => WindowType::Dock,
                _ => WindowType::Utility,
            };
            attributes.with_x11_window_type(vec![window_type])
        })
        .select()?;
    Ok(())
}

/// Vision's windows and the settings that affect all of them.
struct App {
    island: Rc<Island>,
    dock: Rc<Dock>,
    menu: Rc<Menu>,
    flyout: Rc<Flyout>,
    weather_settings: Sender<WeatherSettings>,
    update_commands: Sender<UpdateCommand>,
    /// True while the island and the dock are hidden because an app is in full screen.
    hidden_for_full_screen: Cell<bool>,
    /// False when the user turned the island off (the `show_island` setting).
    island_enabled: Cell<bool>,
}

impl App {
    fn apply_theme(&self, theme: &ThemeData) {
        self.island.apply_theme(theme);
        self.dock.apply_theme(theme);
        self.menu.apply_theme(theme);
        self.flyout.apply_theme(theme);
    }

    /// Reads the user's settings and theme and applies them. Errors are shown in the island.
    fn apply_user_settings(&self) {
        let result = settings::load_settings().and_then(|user_settings| {
            let user_theme = theme::load_theme(&user_settings.theme, &settings::settings_folder()?)?;
            Ok((user_settings, user_theme))
        });

        match result {
            Ok((user_settings, user_theme)) => {
                let mut ui_theme = user_theme.to_ui_theme();
                let dock_scale = user_settings.dock_size.scale();
                ui_theme.dock_icon_size *= dock_scale;
                ui_theme.dock_icon_magnified_size *= dock_scale;
                ui_theme.dock_icon_spacing *= dock_scale;
                self.apply_theme(&ui_theme);
                language::apply(&user_settings.language);
                add_pin_command();
                self.dock.set_items(&user_settings.dock.items);
                self.dock.set_auto_hide(user_settings.auto_hide_dock);
                self.island_enabled.set(user_settings.show_island);
                self.island.set_auto_hide(user_settings.auto_hide_island);
                self.show_or_hide_windows();
                // Ignoring the error is fine: it only fails if the weather thread stopped.
                let _ = self.weather_settings.send(user_settings.weather.clone());
                if user_settings.hide_windows_taskbar {
                    taskbar::hide_taskbar();
                } else {
                    taskbar::show_taskbar();
                }
                self.island.set_status("");
            }
            Err(error) => self.show_error("Settings not applied", &error),
        }
    }

    /// Restarts into the new version when it is installed (`ready`), else installs it (Vision
    /// then restarts by itself, see `UpdateStatus::RestartNow`).
    fn update_now(&self, ready: bool) {
        if ready {
            match updater::restart() {
                Ok(()) => quit_for_next_copy(),
                Err(error) => self.show_error("Could not restart Vision", &error),
            }
        } else {
            // Ignoring the error is fine: it only fails if the update thread stopped.
            let _ = self.update_commands.send(UpdateCommand::InstallNow);
            self.menu.close();
        }
    }

    fn show_error(&self, what_failed: &str, error: &anyhow::Error) {
        let message = format!("{what_failed}: {error:#}");
        eprintln!("{message}");
        self.island.set_status(&message);
    }

    fn toggle_menu(&self) {
        self.menu.toggle(|window| self.fill_menu(window));
    }

    /// Shows the current choices in the menu.
    fn fill_menu(&self, window: &MenuWindow) {
        // If the settings file has a mistake, show the defaults; the island already shows the error.
        let current_settings = settings::load_settings().unwrap_or_else(|_| settings::example_settings());
        let theme_names = settings::settings_folder()
            .map(|folder| theme::available_theme_names(&folder))
            .unwrap_or_default();
        window.set_theme_rows(menu::theme_rows(&theme_names));
        window.set_current_theme(current_settings.theme.as_str().into());
        window.set_current_theme_name(theme::display_name(&current_settings.theme).into());
        window.set_language_rows(menu::language_rows());
        window.set_dock_size(
            settings::DockSize::ALL
                .iter()
                .position(|size| *size == current_settings.dock_size)
                .unwrap_or(1) as i32,
        );
        let language_choice = language::choice_for_setting(&current_settings.language);
        window.set_current_language(language_choice as i32);
        window.set_current_language_name(
            language::choices()
                .get(language_choice)
                .cloned()
                .unwrap_or_default()
                .into(),
        );
        window.set_hide_taskbar(current_settings.hide_windows_taskbar);
        window.set_auto_hide_dock(current_settings.auto_hide_dock);
        window.set_show_island(current_settings.show_island);
        window.set_auto_hide_island(current_settings.auto_hide_island);
        window.set_start_with_windows(startup::is_enabled());
        window.set_island_pinned(self.island.is_pinned());
    }

    /// Changes one setting in config.toml, applies it, and shows it in the menu.
    fn change_setting(&self, key: &str, value: impl Into<toml_edit::Value>) {
        match settings::save_setting(key, value) {
            Ok(()) => self.apply_user_settings(),
            Err(error) => self.show_error("Could not save the setting", &error),
        }
        self.fill_menu(self.menu.window());
    }

    /// Hides the island and the dock while a game, video or presentation fills the screen.
    fn hide_during_full_screen(&self) {
        let should_hide = screen::an_app_is_in_full_screen();
        if self.hidden_for_full_screen.replace(should_hide) != should_hide {
            self.show_or_hide_windows();
        }
    }

    /// Shows the island and the dock, except while an app is in full screen. The island also
    /// stays hidden when the user turned it off.
    fn show_or_hide_windows(&self) {
        let full_screen = self.hidden_for_full_screen.get();
        let island_result = if self.island_enabled.get() && !full_screen {
            self.island.show()
        } else {
            self.island.hide()
        };
        let dock_result = if full_screen {
            self.dock.hide()
        } else {
            self.dock.show()
        };
        if let Err(error) = island_result.and(dock_result) {
            eprintln!("Could not show or hide the island or the dock: {error:#}");
        }
    }
}

/// The tray icon: left click opens the Vision menu, right click shows a simple Windows menu.
fn connect_tray(tray: &VisionTray, app: &Rc<App>) {
    let app_for_click = Rc::clone(app);
    tray.on_open_menu_requested(move || app_for_click.toggle_menu());

    let app_for_reload = Rc::clone(app);
    tray.on_reload_requested(move || app_for_reload.apply_user_settings());

    let app_for_folder = Rc::clone(app);
    tray.on_open_settings_folder_requested(move || open_settings_folder(&app_for_folder));

    tray.on_quit_requested(quit);
}

fn connect_menu(app: &Rc<App>) {
    let window = app.menu.window();

    let app_for_theme = Rc::clone(app);
    window.on_theme_chosen(move |name| app_for_theme.change_setting("theme", name.as_str()));

    let app_for_dock_size = Rc::clone(app);
    window.on_dock_size_chosen(move |index| {
        let size = usize::try_from(index)
            .ok()
            .and_then(|index| settings::DockSize::ALL.get(index))
            .copied()
            .unwrap_or_default();
        app_for_dock_size.change_setting("dock_size", size.setting());
    });

    let app_for_language = Rc::clone(app);
    window.on_language_chosen(move |index| {
        let setting = language::setting_for_choice(usize::try_from(index).unwrap_or(0));
        app_for_language.change_setting("language", setting);
    });

    let app_for_taskbar = Rc::clone(app);
    window.on_hide_taskbar_toggled(move || {
        let hidden_now = app_for_taskbar.menu.window().get_hide_taskbar();
        app_for_taskbar.change_setting("hide_windows_taskbar", !hidden_now);
    });

    let app_for_dock = Rc::clone(app);
    window.on_auto_hide_dock_toggled(move || {
        let auto_hide_now = app_for_dock.menu.window().get_auto_hide_dock();
        app_for_dock.change_setting("auto_hide_dock", !auto_hide_now);
    });

    let app_for_island = Rc::clone(app);
    // The Island tile goes On -> Auto-hide -> Off -> On.
    window.on_show_island_toggled(move || {
        let menu = app_for_island.menu.window();
        let (show, auto_hide) = match (menu.get_show_island(), menu.get_auto_hide_island()) {
            (true, false) => (true, true),
            (true, true) => (false, false),
            (false, _) => (true, false),
        };
        // Saved first so the island is never applied half-changed.
        if let Err(error) = settings::save_setting("auto_hide_island", auto_hide) {
            app_for_island.show_error("Could not save the setting", &error);
        }
        app_for_island.change_setting("show_island", show);
    });

    let app_for_startup = Rc::clone(app);
    window.on_start_with_windows_toggled(move || {
        if let Err(error) = startup::set_enabled(!startup::is_enabled()) {
            app_for_startup.show_error("Start with Windows not changed", &error);
        }
        app_for_startup.fill_menu(app_for_startup.menu.window());
    });

    let app_for_pin = Rc::clone(app);
    window.on_island_pin_toggled(move || {
        app_for_pin.island.set_pinned(!app_for_pin.island.is_pinned());
        app_for_pin.fill_menu(app_for_pin.menu.window());
    });

    let app_for_widgets = Rc::clone(app);
    window.on_open_widgets(move || {
        app_for_widgets.menu.close();
        // A moment later: the menu gives the focus away as it closes, and the gallery must keep it.
        let app = Rc::clone(&app_for_widgets);
        slint::Timer::single_shot(std::time::Duration::from_millis(60), move || {
            app.dock.toggle_widget_gallery(true)
        });
    });

    let app_for_edit = Rc::clone(app);
    window.on_edit_settings(move || {
        app_for_edit.menu.close();
        let result = settings::settings_file_path().and_then(|path| shell::edit_text_file(&path));
        if let Err(error) = result {
            app_for_edit.show_error("Could not open the settings", &error);
        }
    });

    let app_for_folder = Rc::clone(app);
    window.on_open_settings_folder(move || {
        app_for_folder.menu.close();
        open_settings_folder(&app_for_folder);
    });

    let app_for_reload = Rc::clone(app);
    window.on_reload_settings(move || {
        app_for_reload.apply_user_settings();
        app_for_reload.fill_menu(app_for_reload.menu.window());
    });

    window.on_quit(quit);

    let app_for_support = Rc::clone(app);
    window.on_support_clicked(move || {
        app_for_support.menu.close();
        if let Err(error) = shell::open(SUPPORT_PAGE) {
            app_for_support.show_error("Could not open the support page", &error);
        }
    });

    let app_for_check = Rc::clone(app);
    window.on_check_for_updates(move || {
        // Ignoring the error is fine: it only fails if the update thread stopped.
        let _ = app_for_check.update_commands.send(UpdateCommand::CheckNow);
    });

    let app_for_update = Rc::clone(app);
    window.on_update_clicked(move || {
        let ready = app_for_update.menu.window().get_update_ready();
        app_for_update.update_now(ready);
    });

    // The same choice, from the notice the island shows when a new version arrives.
    let island_window = app.island.window();
    let app_for_notice = Rc::clone(app);
    island_window.on_update_notice_accepted(move || {
        let ready = app_for_notice.island.window().get_update_notice_ready();
        app_for_notice.island.end_update_notice(false);
        app_for_notice.update_now(ready);
    });
    let app_for_later = Rc::clone(app);
    island_window.on_update_notice_dismissed(move || app_for_later.island.end_update_notice(true));
}

fn show_update_status(menu: &MenuWindow, status: &UpdateStatus) {
    let check_result = match status {
        UpdateStatus::Available { version } => {
            menu.set_update_version(version.as_str().into());
            menu.set_update_ready(false);
            String::new()
        }
        UpdateStatus::ReadyToRestart { version } | UpdateStatus::RestartNow { version } => {
            menu.set_update_version(version.as_str().into());
            menu.set_update_ready(true);
            String::new()
        }
        UpdateStatus::Checking => tr("Checking…"),
        UpdateStatus::UpToDate => tr("Up to date · {}").replace("{}", env!("CARGO_PKG_VERSION")),
        UpdateStatus::CheckFailed => tr("Could not reach GitHub"),
    };
    menu.set_update_check_result(check_result.into());
}

fn open_settings_folder(app: &App) {
    let result = settings::settings_folder().and_then(|folder| shell::open(&folder.to_string_lossy()));
    if let Err(error) = result {
        app.show_error("Could not open the settings folder", &error);
    }
}

fn quit() {
    // Bring the taskbar back before anything else, in case closing goes wrong.
    taskbar::show_taskbar();
    // Ignoring the error is fine: it only fails if the event loop already stopped.
    let _ = slint::quit_event_loop();
}

/// Set when Vision closes only so another copy takes its place (an update or a reinstall).
static NEXT_COPY_TAKES_OVER: AtomicBool = AtomicBool::new(false);

/// Closes Vision for a copy that starts right after: apps' badges go on to that copy.
fn quit_for_next_copy() {
    NEXT_COPY_TAKES_OVER.store(true, Ordering::Relaxed);
    quit();
}
