//! `vision.exe screenshots <folder>`: draws the island, the dock and the menu with sample
//! data and saves them as PNG pictures, for the README.
//!
//! Nothing is taken from the real screen: the windows are drawn in memory by Slint's software
//! renderer, so the pictures never show the user's desktop, apps or data. The sample data is
//! made up; app icons come from programs that every Windows has (File Explorer, Notepad...).

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use image::{Rgba, RgbaImage};
use slint::platform::software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, Model, ModelRc, PhysicalSize, SharedPixelBuffer, VecModel};

use crate::dock;
use crate::platform::icons;
use crate::settings::{self, DockItemSettings};
use crate::theme;
use crate::ui::{
    self, AppListItem, AppListWindow, ClaudeAccountState, ClaudeActivity, ClaudeLimit, ClaudeSession, ClaudeUsage,
    DateInfo, DockWindow, FlyoutKind, FlyoutWindow, IslandTab, IslandWindow, LiveData, MediaInfo, MenuWindow,
    NetworkConnection, SetupWindow, ShelfFile, SplashWindow, SystemInfo, Theme, ThemeData, TimerInfo, TimerState,
    WeatherCondition, WeatherDay, WeatherHour, WeatherInfo,
};

/// Pictures are drawn at twice the normal size, so they stay sharp on high-resolution screens.
const SCALE: f32 = 2.0;
/// Space around each window in the final picture, in logical pixels.
const MARGIN: u32 = 24;

/// A Slint platform that draws into memory and lets us move time forward, so animations
/// (the island growing, fades) are finished before each picture is taken.
struct ScreenshotPlatform {
    /// The window created last; each component gets its own.
    last_window: Rc<RefCell<Option<Rc<MinimalSoftwareWindow>>>>,
    clock: Rc<Cell<Duration>>,
}

impl Platform for ScreenshotPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        *self.last_window.borrow_mut() = Some(window.clone());
        Ok(window)
    }

    fn duration_since_start(&self) -> Duration {
        self.clock.get()
    }
}

pub fn save_screenshots(folder: &Path, language: &str) -> Result<()> {
    std::fs::create_dir_all(folder).with_context(|| format!("could not create {}", folder.display()))?;
    let last_window = Rc::new(RefCell::new(None));
    let clock = Rc::new(Cell::new(Duration::ZERO));
    slint::platform::set_platform(Box::new(ScreenshotPlatform {
        last_window: Rc::clone(&last_window),
        clock: Rc::clone(&clock),
    }))
    .map_err(|error| anyhow!("could not start the drawing: {error:?}"))?;
    let camera = Camera { last_window, clock };

    let dark_theme = theme::default_theme().to_ui_theme();
    let light_theme = theme::load_theme("light", Path::new(""))?.to_ui_theme();
    let glass_theme = theme::load_theme("glass", Path::new(""))?.to_ui_theme();

    // ---- Island ----
    let island = IslandWindow::new()?;
    // After the first window: the language applies to every window from then on.
    crate::language::apply(language);
    let island_window = camera.window_of_last_component()?;
    island.global::<Theme>().set_data(dark_theme.clone());
    fill_live_data(&island.global::<LiveData>());
    island.set_shelf_files(ModelRc::new(VecModel::from(sample_shelf_files())));
    island.set_in_view(true);
    island.show()?;
    let island_size = (
        dark_theme.island_expanded_width + 48.0,
        dark_theme.island_expanded_height + 24.0,
    );

    island.set_expanded(false);
    camera.save(&island_window, island_size, &folder.join("island-compact.png"))?;
    island.set_announcing_track(true);
    camera.save(&island_window, island_size, &folder.join("island-new-song.png"))?;
    island.set_announcing_track(false);
    island.set_update_notice("0.4.0".into());
    island.set_update_notice_ready(true);
    camera.save(&island_window, island_size, &folder.join("island-update.png"))?;
    island.set_update_notice("".into());
    island.set_expanded(true);
    for (tab, file_name) in [
        (IslandTab::Home, "island-home.png"),
        (IslandTab::Music, "island-music.png"),
        (IslandTab::Timer, "island-timer.png"),
        (IslandTab::Claude, "island-claude.png"),
        (IslandTab::Files, "island-files.png"),
        (IslandTab::Clipboard, "island-clipboard.png"),
    ] {
        island.set_tab(tab);
        camera.save(&island_window, island_size, &folder.join(file_name))?;
    }

    // ---- Dock, in each built-in theme ----
    let other_themes = ["ocean", "sunset", "mint", "rose", "kitty", "snow", "sakura", "starry"].map(|name| {
        theme::load_theme(name, Path::new("")).map(|theme| (theme.to_ui_theme(), format!("dock-{name}.png")))
    });
    let mut dock_themes = vec![
        (dark_theme.clone(), "dock-dark.png".to_string()),
        (light_theme.clone(), "dock-light.png".to_string()),
        (glass_theme, "dock-glass.png".to_string()),
    ];
    for other in other_themes {
        dock_themes.push(other?);
    }
    for (dock_theme, file_name) in &dock_themes {
        let dock = DockWindow::new()?;
        let dock_window = camera.window_of_last_component()?;
        dock.global::<Theme>().set_data(dock_theme.clone());
        fill_live_data(&dock.global::<LiveData>());
        let items_width = fill_dock(&dock, dock_theme);
        dock.set_slid_away(false);
        dock.show()?;
        let magnification = dock_theme.dock_icon_magnified_size - dock_theme.dock_icon_size;
        let dock_size = (
            items_width + 16.0 + 4.0 * magnification + 160.0,
            dock_theme.dock_icon_magnified_size + 16.0 + 8.0 + 40.0,
        );
        // Point at the third icon, so the picture shows the magnification.
        camera.resize(&dock_window, dock_size);
        let third_icon_center = dock
            .get_items()
            .row_data(2)
            .map(|row| row.resting_center_x)
            .unwrap_or(0.0);
        dock.set_pointer_x(dock.get_items_left() + third_icon_center);
        camera.save(&dock_window, dock_size, &folder.join(file_name))?;
    }

    // ---- Menu ----
    let menu = MenuWindow::new()?;
    let menu_window = camera.window_of_last_component()?;
    menu.global::<Theme>().set_data(dark_theme.clone());
    fill_live_data(&menu.global::<LiveData>());
    let theme_names: Vec<String> = [
        "dark", "light", "glass", "ocean", "sunset", "mint", "rose", "kitty", "snow", "sakura", "starry",
    ]
    .map(String::from)
    .to_vec();
    menu.set_theme_rows(crate::menu::theme_rows(&theme_names));
    menu.set_current_theme("dark".into());
    menu.set_current_theme_name(crate::theme::display_name("dark").into());
    menu.set_current_language_name(crate::language::choices()[0].clone().into());
    menu.set_language_rows(crate::menu::language_rows());
    menu.set_current_language(crate::language::choice_for_setting(crate::language::AUTOMATIC) as i32);
    menu.set_hide_taskbar(true);
    menu.set_auto_hide_dock(true);
    menu.set_show_island(true);
    menu.set_auto_hide_island(false);
    menu.set_start_with_windows(true);
    menu.set_version("0.3.0".into());
    menu.set_update_version("0.4.0".into());
    menu.set_update_ready(true);
    menu.show()?;
    camera.save(&menu_window, (340.0, 830.0), &folder.join("menu.png"))?;

    // ---- Weather and sound panels ----
    for (kind, file_name, height) in [
        (FlyoutKind::Weather, "weather-panel.png", 520.0),
        (FlyoutKind::Sound, "sound-panel.png", 290.0),
    ] {
        let flyout = FlyoutWindow::new()?;
        let flyout_window = camera.window_of_last_component()?;
        flyout.global::<Theme>().set_data(dark_theme.clone());
        fill_live_data(&flyout.global::<LiveData>());
        flyout.set_kind(kind);
        flyout.show()?;
        camera.save(&flyout_window, (340.0, height), &folder.join(file_name))?;
    }

    // ---- App list ----
    let app_list = AppListWindow::new()?;
    let app_list_window = camera.window_of_last_component()?;
    app_list.global::<Theme>().set_data(dark_theme.clone());
    app_list.set_apps(ModelRc::new(VecModel::from(sample_app_list())));
    app_list.show()?;
    camera.save(&app_list_window, (380.0, 520.0), &folder.join("app-list.png"))?;

    // ---- Opening card ----
    let splash = SplashWindow::new()?;
    let splash_window = camera.window_of_last_component()?;
    splash.set_appeared(true);
    splash.show()?;
    camera.save(&splash_window, (280.0, 360.0), &folder.join("opening.png"))?;

    // ---- Installer ----
    let setup = SetupWindow::new()?;
    let setup_window = camera.window_of_last_component()?;
    setup.set_version(crate::language::tr("version {}").replace("{}", "0.3.0").into());
    setup.set_install_folder("C:\\Users\\you\\AppData\\Local\\Programs\\vision".into());
    setup.set_claude_code_found(true);
    setup.show()?;
    camera.save(&setup_window, (480.0, 680.0), &folder.join("installer.png"))?;

    // ---- Installer ----
    let setup = SetupWindow::new()?;
    let setup_window = camera.window_of_last_component()?;
    setup.set_version(crate::language::tr("version {}").replace("{}", "0.3.0").into());
    setup.set_install_folder("C:\\Users\\you\\AppData\\Local\\Programs\\vision".into());
    setup.set_claude_code_found(true);
    setup.show()?;
    camera.save(&setup_window, (480.0, 680.0), &folder.join("installer.png"))?;

    Ok(())
}

/// Takes the pictures.
struct Camera {
    last_window: Rc<RefCell<Option<Rc<MinimalSoftwareWindow>>>>,
    clock: Rc<Cell<Duration>>,
}

impl Camera {
    fn window_of_last_component(&self) -> Result<Rc<MinimalSoftwareWindow>> {
        self.last_window.borrow().clone().context("the window was not created")
    }

    fn resize(&self, window: &MinimalSoftwareWindow, logical_size: (f32, f32)) {
        window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: SCALE });
        window.set_size(PhysicalSize::new(
            (logical_size.0 * SCALE).round() as u32,
            (logical_size.1 * SCALE).round() as u32,
        ));
    }

    /// Lets every animation finish, draws the window, trims the empty space and saves it on a backdrop.
    fn save(&self, window: &MinimalSoftwareWindow, logical_size: (f32, f32), path: &Path) -> Result<()> {
        self.resize(window, logical_size);
        self.clock.set(self.clock.get() + Duration::from_secs(5));
        slint::platform::update_timers_and_animations();
        window.request_redraw();

        let size = window.size();
        let (width, height) = (size.width as usize, size.height as usize);
        let mut buffer = vec![PremultipliedRgbaColor::default(); width * height];
        window.draw_if_needed(|renderer| {
            renderer.render(&mut buffer, width);
        });

        let drawing = RgbaImage::from_fn(size.width, size.height, |x, y| {
            let pixel = buffer[y as usize * width + x as usize];
            straight_color(pixel)
        });
        let picture = on_backdrop(&trim_transparent_edges(&drawing));
        picture
            .save(path)
            .with_context(|| format!("could not save {}", path.display()))
    }
}

/// Undoes "premultiplied alpha": PNG files store colors that are not multiplied by transparency.
fn straight_color(pixel: PremultipliedRgbaColor) -> Rgba<u8> {
    if pixel.alpha == 0 {
        return Rgba([0, 0, 0, 0]);
    }
    let undo =
        |channel: u8| ((u16::from(channel) * 255 + u16::from(pixel.alpha) / 2) / u16::from(pixel.alpha)).min(255) as u8;
    Rgba([undo(pixel.red), undo(pixel.green), undo(pixel.blue), pixel.alpha])
}

/// Cuts away the fully transparent border around the drawing.
fn trim_transparent_edges(drawing: &RgbaImage) -> RgbaImage {
    let visible = |x: u32, y: u32| drawing.get_pixel(x, y)[3] > 0;
    let (width, height) = drawing.dimensions();
    let columns: Vec<u32> = (0..width).filter(|&x| (0..height).any(|y| visible(x, y))).collect();
    let rows: Vec<u32> = (0..height).filter(|&y| (0..width).any(|x| visible(x, y))).collect();
    let (Some(&left), Some(&right), Some(&top), Some(&bottom)) =
        (columns.first(), columns.last(), rows.first(), rows.last())
    else {
        return drawing.clone();
    };
    image::imageops::crop_imm(drawing, left, top, right - left + 1, bottom - top + 1).to_image()
}

/// Adds transparent space around the drawing so its shadow is not cut off. The picture has
/// no background, so it looks right on GitHub's light and dark pages alike.
fn on_backdrop(drawing: &RgbaImage) -> RgbaImage {
    let margin = (MARGIN as f32 * SCALE) as u32;
    let mut picture = RgbaImage::new(drawing.width() + 2 * margin, drawing.height() + 2 * margin);
    image::imageops::overlay(&mut picture, drawing, i64::from(margin), i64::from(margin));
    picture
}

/// Made-up information, the same in every window.
fn fill_live_data(live_data: &LiveData) {
    live_data.set_claude_account(ClaudeAccountState::SignedIn);
    live_data.set_claude_plan("Max".into());
    live_data.set_date(DateInfo {
        time: "14:05".into(),
        weekday: "THU".into(),
        day: 10,
        minute_of_day: 14 * 60 + 5,
    });
    live_data.set_media(MediaInfo {
        available: true,
        title: "Midnight Drive".into(),
        artist: "Neon Coast".into(),
        playing: true,
        has_artwork: true,
        artwork: sample_artwork(),
    });
    live_data.set_weather(WeatherInfo {
        available: true,
        city: "Lisbon".into(),
        temperature: "24°".into(),
        feels_like: "25°".into(),
        high: "27°".into(),
        low: "18°".into(),
        condition: WeatherCondition::PartlyCloudy,
        is_day: true,
        sunrise: "06:12".into(),
        sunset: "20:47".into(),
        hours: ModelRc::new(VecModel::from(
            [
                ("Now", "24°", WeatherCondition::PartlyCloudy),
                ("15:00", "25°", WeatherCondition::Clear),
                ("16:00", "25°", WeatherCondition::Clear),
                ("17:00", "23°", WeatherCondition::PartlyCloudy),
                ("18:00", "21°", WeatherCondition::Cloudy),
                ("19:00", "19°", WeatherCondition::Drizzle),
            ]
            .map(|(time, temperature, condition)| WeatherHour {
                time: crate::language::tr(time).into(),
                temperature: temperature.into(),
                condition,
            })
            .to_vec(),
        )),
        days: ModelRc::new(VecModel::from(
            [
                ("Today", "27°", "18°", WeatherCondition::PartlyCloudy),
                ("FRI", "25°", "17°", WeatherCondition::Rain),
                ("SAT", "22°", "15°", WeatherCondition::Storm),
                ("SUN", "24°", "16°", WeatherCondition::Cloudy),
                ("MON", "28°", "18°", WeatherCondition::Clear),
                ("TUE", "29°", "19°", WeatherCondition::Clear),
            ]
            .map(|(name, high, low, condition)| WeatherDay {
                name: crate::language::tr(name).into(),
                high: high.into(),
                low: low.into(),
                condition,
            })
            .to_vec(),
        )),
    });
    live_data.set_system(SystemInfo {
        processor_usage: 0.32,
        memory_usage: 0.58,
        download_speed: "4.2 MB/s".into(),
        upload_speed: "640 KB/s".into(),
        connection: NetworkConnection::Wifi,
        has_battery: true,
        battery_percent: 82,
        battery_charging: false,
        has_speakers: true,
        volume_percent: 64,
        muted: false,
        has_microphone: true,
        microphone_muted: false,
    });
    live_data.set_claude_sessions(ModelRc::new(VecModel::from(vec![
        ClaudeSession {
            project: "vision".into(),
            activity: ClaudeActivity::Working,
            context_percent: 42,
        },
        ClaudeSession {
            project: "website".into(),
            activity: ClaudeActivity::WaitingForYou,
            context_percent: 71,
        },
    ])));
    live_data.set_has_claude_headline(true);
    live_data.set_claude_headline(ClaudeActivity::Working);
    live_data.set_claude_usage(ClaudeUsage {
        five_hour: ClaudeLimit {
            available: true,
            used: 0.38,
            resets_in: "2h 10m".into(),
        },
        week: ClaudeLimit {
            available: true,
            used: 0.61,
            resets_in: "3d 4h".into(),
        },
    });
    live_data.set_timer(TimerInfo {
        state: TimerState::Running,
        remaining: "18:42".into(),
        progress: 0.25,
        minutes: 25,
    });
    let copied = [
        "git commit -m \"Add the Files tab\"",
        "https://github.com/andreimeneghel/vision",
        "Meeting at 3 pm …",
    ];
    let mut items: Vec<ui::ClipboardItem> = copied
        .iter()
        .map(|text| ui::ClipboardItem {
            text: (*text).into(),
            ..Default::default()
        })
        .collect();
    // A copied picture: the sample album art.
    items.insert(
        1,
        ui::ClipboardItem {
            is_picture: true,
            picture: sample_artwork(),
            ..Default::default()
        },
    );
    live_data.set_clipboard_items(ModelRc::new(VecModel::from(items)));
    live_data.set_has_notification_center(cfg!(windows));
    live_data.set_notification_count(5);
}

/// Fills the dock with the example settings, using icons every Windows has. Returns its width.
fn fill_dock(dock: &DockWindow, dock_theme: &ThemeData) -> f32 {
    let mut items = settings::example_settings().dock.items;
    // Add a few more apps that every Windows has, so the dock looks lived in.
    let more_apps = [
        ("Paint", "mspaint.exe"),
        ("Calculator", "calc.exe"),
        ("Control Panel", "control.exe"),
    ];
    let insert_at = items
        .iter()
        .position(|item| *item == DockItemSettings::RunningApps)
        .unwrap_or(items.len());
    for (offset, (label, target)) in more_apps.into_iter().enumerate() {
        items.insert(
            insert_at + offset,
            DockItemSettings::App {
                label: label.to_string(),
                target: target.to_string(),
            },
        );
    }

    let (mut rows, items_width) = dock::rows_for(&items, dock_theme.dock_icon_size, dock_theme.dock_icon_spacing);
    // Show the "open" dot under a few apps.
    for row in rows.iter_mut().filter(|row| row.kind == ui::DockItemKind::App).take(3) {
        row.running = true;
    }
    // And an unread badge on one of them.
    if let Some(row) = rows.iter_mut().filter(|row| row.kind == ui::DockItemKind::App).nth(1) {
        row.has_badge = true;
        row.badge = "3".into();
    }
    dock.set_items(ModelRc::new(VecModel::from(rows)));
    dock.set_items_width(items_width);
    items_width
}

/// Apps every Windows has, the first ones pinned.
fn sample_app_list() -> Vec<AppListItem> {
    [
        ("Calculator", "calc.exe", false),
        ("Command Prompt", "cmd.exe", false),
        ("File Explorer", "explorer.exe", true),
        ("Notepad", "notepad.exe", true),
        ("Paint", "mspaint.exe", false),
        ("Registry Editor", "regedit.exe", false),
        ("Task Manager", "taskmgr.exe", false),
        ("Windows PowerShell", "powershell.exe", false),
    ]
    .into_iter()
    .map(|(name, target, pinned)| {
        let icon = icons::icon_for(target, 64).map(|pixels| ui::image_from_pixels(&pixels));
        AppListItem {
            name: name.into(),
            has_icon: icon.is_some(),
            icon: icon.unwrap_or_default(),
            letter: name[..1].into(),
            pinned,
        }
    })
    .collect()
}

fn sample_shelf_files() -> Vec<ShelfFile> {
    let files = [
        "C:\\Windows\\Web\\Wallpaper\\Windows\\img0.jpg",
        "C:\\Windows\\System32",
        "C:\\Windows\\notepad.exe",
        "C:\\Windows\\win.ini",
    ];
    files
        .iter()
        .map(|path| {
            let icon = icons::icon_for(path, 64).map(|pixels| ui::image_from_pixels(&pixels));
            ShelfFile {
                name: crate::file_shelf::display_name(Path::new(path)).into(),
                has_icon: icon.is_some(),
                icon: icon.unwrap_or_default(),
            }
        })
        .collect()
}

/// A colorful square standing in for album art.
fn sample_artwork() -> slint::Image {
    const SIZE: u32 = 160;
    let mut pixels = SharedPixelBuffer::<slint::Rgba8Pixel>::new(SIZE, SIZE);
    for (index, pixel) in pixels.make_mut_slice().iter_mut().enumerate() {
        let x = (index as u32 % SIZE) as f32 / SIZE as f32;
        let y = (index as u32 / SIZE) as f32 / SIZE as f32;
        *pixel = slint::Rgba8Pixel {
            r: (255.0 * (0.95 - 0.4 * y)) as u8,
            g: (255.0 * (0.35 + 0.3 * x * y)) as u8,
            b: (255.0 * (0.45 + 0.5 * x)) as u8,
            a: 255,
        };
    }
    slint::Image::from_rgba8(pixels)
}
