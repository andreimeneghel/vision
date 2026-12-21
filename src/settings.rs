//! The user's settings, read from `%APPDATA%\vision\config.toml`.
//!
//! The format is documented in `config.example.toml` at the root of the repository.

use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// The settings file written on the first run, with apps of the system Vision runs on. It is
/// also the documentation of the format.
#[cfg(windows)]
const EXAMPLE_SETTINGS: &str = include_str!("../config.example.toml");
#[cfg(target_os = "linux")]
const EXAMPLE_SETTINGS: &str = include_str!("../config.example.linux.toml");

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Name of the theme to use, for example "dark".
    pub theme: String,
    /// "auto" (the language Windows is in), or a language code like "en" or "pt-BR"
    /// (see `src/language.rs`).
    #[serde(default = "automatic_language")]
    pub language: String,
    /// "small", "medium" (the theme's size) or "large": scales the dock's icons and widgets.
    #[serde(default)]
    pub dock_size: DockSize,
    /// Hide the Windows taskbar while Vision is open (it comes back when Vision closes).
    #[serde(default)]
    pub hide_windows_taskbar: bool,
    /// Slide the dock out of sight when the mouse leaves it; it comes back when the mouse
    /// touches the bottom of the screen (see `src/auto_hide.rs`).
    #[serde(default = "yes")]
    pub auto_hide_dock: bool,
    /// Show the Dynamic Island at the top of the screen.
    #[serde(default = "yes")]
    pub show_island: bool,
    /// Slide the island up out of sight when the mouse leaves it; it comes back when the mouse
    /// touches the top of the screen, or when Claude Code needs you.
    #[serde(default)]
    pub auto_hide_island: bool,
    /// Download and install new versions of Vision from GitHub by itself (see `src/updater.rs`).
    #[serde(default = "yes")]
    pub auto_update: bool,
    #[serde(default)]
    pub weather: WeatherSettings,
    #[serde(default)]
    pub dock: DockSettings,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeatherSettings {
    /// City for the weather widget, for example "Lisbon". No city, no weather requests.
    #[serde(default)]
    pub city: Option<String>,
    /// "celsius" (default) or "fahrenheit".
    #[serde(default)]
    pub temperature_unit: TemperatureUnit,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl DockSize {
    /// In the order of the menu.
    pub const ALL: [DockSize; 3] = [DockSize::Small, DockSize::Medium, DockSize::Large];

    /// How much bigger than the theme's sizes the dock is.
    pub fn scale(self) -> f32 {
        match self {
            DockSize::Small => 0.8,
            DockSize::Medium => 1.0,
            DockSize::Large => 1.25,
        }
    }

    /// The value written in `config.toml`.
    pub fn setting(self) -> &'static str {
        match self {
            DockSize::Small => "small",
            DockSize::Medium => "medium",
            DockSize::Large => "large",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TemperatureUnit {
    #[default]
    Celsius,
    Fahrenheit,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DockSettings {
    /// Everything in the dock, from left to right.
    #[serde(default)]
    pub items: Vec<DockItemSettings>,
}

/// One entry of `[[dock.items]]`. The `type` key says which kind it is.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum DockItemSettings {
    /// A pinned program, folder, file or website.
    App {
        /// Name shown when the mouse is over the item.
        label: String,
        /// What to open: a program, a folder, a file or a website address.
        target: String,
    },
    /// Where open apps that are not pinned appear.
    RunningApps,
    StartButton,
    Separator,
    Music,
    Calendar,
    Clock,
    Weather,
    System,
    Network,
    /// Battery, network and volume, plus the button that shows the hidden tray icons.
    Tray,
    /// How much of the Claude 5-hour and weekly limits is used.
    Claude,
    /// The battery: charge and charging state. Click opens the quick settings.
    Battery,
    /// The sound volume. Click mutes, the mouse wheel changes it.
    Volume,
    /// How full the system drive is, and how much is free.
    Disk,
    /// How long the computer has been on.
    Uptime,
    /// The day of the year and how much of the year has gone.
    YearProgress,
    /// The phase of the moon tonight.
    MoonPhase,
    /// How much of today has gone, as a ring.
    DayProgress,
    /// Today's sunrise and sunset where the weather is.
    Sun,
    /// The Recycle Bin: click opens it; its right-click menu empties it.
    RecycleBin,
    /// The Downloads folder, with how many files arrived in the last 24 hours.
    Downloads,
    /// Starts a screenshot (the Snipping Tool on Windows).
    Screenshot,
    /// Locks the computer.
    LockScreen,
    /// Opens the Calculator.
    Calculator,
    /// Opens the system's Settings app.
    SystemSettings,
    /// Minimizes every window to show the desktop; a second click brings them back.
    ShowDesktop,
    /// A stopwatch: click to start and pause, right-click or double-click to reset.
    Stopwatch,
    /// A Pomodoro timer: 25 minutes of focus, 5 of rest. Click to start and pause.
    Pomodoro,
    /// Days left until a date, for example `date = "2027-01-01"` and `label = "New Year"`.
    Countdown {
        #[serde(default)]
        label: String,
        /// "YYYY-MM-DD". Empty until the user writes one.
        #[serde(default)]
        date: String,
    },
    /// The time in another city or time zone, for example `city = "Tokyo"` or `city = "UTC-3"`.
    WorldClock {
        /// A city Vision knows (see `src/widgets_time.rs`) or an offset like "UTC+5:30".
        #[serde(default)]
        city: String,
    },
    /// A sticky note. Click it to write in `note.txt`, in the settings folder.
    Note,
}

/// Used by serde for settings that are on unless the user turns them off.
fn yes() -> bool {
    true
}

fn automatic_language() -> String {
    crate::language::AUTOMATIC.to_owned()
}

/// The settings shipped with Vision, used until the user's own settings are loaded.
pub fn example_settings() -> Settings {
    toml::from_str(EXAMPLE_SETTINGS).expect("config.example.toml must always be valid")
}

/// The folder that holds `config.toml` and the user's own themes.
pub fn settings_folder() -> Result<PathBuf> {
    let app_settings = crate::platform::folders::app_settings().context("could not find the settings folder")?;
    Ok(app_settings.join("vision"))
}

pub fn settings_file_path() -> Result<PathBuf> {
    Ok(settings_folder()?.join("config.toml"))
}

/// Reads the user's settings. On the first run, creates them from the example settings.
pub fn load_settings() -> Result<Settings> {
    let folder = settings_folder()?;
    let settings_path = settings_file_path()?;

    if !settings_path.exists() {
        fs::create_dir_all(&folder).with_context(|| format!("could not create {}", folder.display()))?;
        fs::write(&settings_path, EXAMPLE_SETTINGS)
            .with_context(|| format!("could not create {}", settings_path.display()))?;
    }

    let settings_text =
        fs::read_to_string(&settings_path).with_context(|| format!("could not read {}", settings_path.display()))?;
    toml::from_str(&settings_text).with_context(|| format!("{} has a mistake", settings_path.display()))
}

/// Changes one top-level setting in `config.toml` (for example `theme`), keeping the rest of
/// the file, comments included, exactly as the user wrote it.
pub fn save_setting(key: &str, value: impl Into<toml_edit::Value>) -> Result<()> {
    let settings_path = settings_file_path()?;
    let settings_text =
        fs::read_to_string(&settings_path).with_context(|| format!("could not read {}", settings_path.display()))?;
    let new_text = with_setting(&settings_text, key, value.into())
        .with_context(|| format!("{} has a mistake", settings_path.display()))?;
    fs::write(&settings_path, new_text).with_context(|| format!("could not save {}", settings_path.display()))
}

/// `settings_text` with the top-level `key` set to `value`. A comment at the end of the line is kept.
fn with_setting(settings_text: &str, key: &str, value: toml_edit::Value) -> Result<String> {
    let mut document: toml_edit::DocumentMut = settings_text.parse()?;
    match document.get_mut(key).and_then(toml_edit::Item::as_value_mut) {
        Some(existing) => {
            let decoration = existing.decor().clone();
            *existing = value;
            *existing.decor_mut() = decoration;
        }
        None => {
            document.insert(key, toml_edit::Item::Value(value));
        }
    }
    Ok(document.to_string())
}

/// Saves the dock items (after the user dragged, pinned or unpinned something), keeping the
/// rest of `config.toml` as it was. The comment above the first dock item is kept too; comments
/// between dock items are not, because the items are written again from scratch.
pub fn save_dock_items(items: &[DockItemSettings]) -> Result<()> {
    let settings_path = settings_file_path()?;
    let settings_text =
        fs::read_to_string(&settings_path).with_context(|| format!("could not read {}", settings_path.display()))?;
    let new_text =
        with_dock_items(&settings_text, items).with_context(|| format!("{} has a mistake", settings_path.display()))?;
    fs::write(&settings_path, new_text).with_context(|| format!("could not save {}", settings_path.display()))
}

fn with_dock_items(settings_text: &str, items: &[DockItemSettings]) -> Result<String> {
    let mut document: toml_edit::DocumentMut = settings_text.parse()?;

    // The documentation comment usually sits right above the first `[[dock.items]]`.
    let first_item_comment = document
        .get("dock")
        .and_then(|dock| dock.get("items"))
        .and_then(toml_edit::Item::as_array_of_tables)
        .and_then(|old_items| old_items.get(0))
        .map(|first_item| first_item.decor().clone());

    let mut new_items = toml_edit::ArrayOfTables::new();
    for item in items {
        // Write the item with the same names the settings file uses, then read it back as a table.
        let item_text = toml::to_string(item)?;
        let item_document: toml_edit::DocumentMut = item_text.parse()?;
        new_items.push(item_document.as_table().clone());
    }
    if let (Some(comment), Some(first_item)) = (first_item_comment, new_items.get_mut(0)) {
        *first_item.decor_mut() = comment;
    }

    if !document.contains_key("dock") {
        let mut dock_table = toml_edit::Table::new();
        dock_table.set_implicit(true);
        document.insert("dock", toml_edit::Item::Table(dock_table));
    }
    let dock_table = document["dock"]
        .as_table_mut()
        .context("`dock` must be a table, written as [dock] or [[dock.items]]")?;
    dock_table.insert("items", toml_edit::Item::ArrayOfTables(new_items));
    Ok(document.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_settings_are_valid() {
        // Both systems' examples, whichever system the tests run on.
        for example in [
            include_str!("../config.example.toml"),
            include_str!("../config.example.linux.toml"),
        ] {
            let settings: Settings = toml::from_str(example).unwrap();
            assert_eq!(settings.theme, "dark");
            assert!(!settings.dock.items.is_empty());
            assert!(!settings.hide_windows_taskbar);
        }
        assert!(!example_settings().dock.items.is_empty());
    }

    #[test]
    fn dock_items_are_read_by_type() {
        let settings: Settings = toml::from_str(
            "theme = \"dark\"\n[[dock.items]]\ntype = \"music\"\n[[dock.items]]\ntype = \"app\"\nlabel = \"A\"\ntarget = \"a.exe\"",
        )
        .unwrap();
        assert_eq!(settings.dock.items[0], DockItemSettings::Music);
        assert_eq!(
            settings.dock.items[1],
            DockItemSettings::App {
                label: "A".to_string(),
                target: "a.exe".to_string()
            }
        );
    }

    #[test]
    fn saving_a_setting_keeps_comments() {
        let original = "# My settings\ntheme = \"dark\" # the look\n\n[weather]\ncity = \"Porto\"\n";
        let changed = with_setting(original, "theme", "light".into()).unwrap();
        assert_eq!(changed, original.replace("dark", "light"));

        let added = with_setting(original, "hide_windows_taskbar", true.into()).unwrap();
        let settings: Settings = toml::from_str(&added).unwrap();
        assert!(settings.hide_windows_taskbar);
        assert!(added.starts_with("# My settings\n"));
    }

    #[test]
    fn saving_dock_items_keeps_the_rest_of_the_file() {
        let original =
            "theme = \"dark\"\n\n[weather]\ncity = \"Porto\"\n\n# The dock\n[[dock.items]]\ntype = \"music\"\n";
        let items = [
            DockItemSettings::App {
                label: "Notepad".to_string(),
                target: "notepad.exe".to_string(),
            },
            DockItemSettings::Music,
        ];
        let saved = with_dock_items(original, &items).unwrap();
        let settings: Settings = toml::from_str(&saved).unwrap();
        assert_eq!(settings.dock.items, items);
        assert_eq!(settings.weather.city.as_deref(), Some("Porto"));
        assert!(saved.contains("# The dock\n[[dock.items]]"));
    }

    #[test]
    fn time_widgets_are_read_and_saved() {
        let text = "theme = \"dark\"\n[[dock.items]]\ntype = \"stopwatch\"\n[[dock.items]]\ntype = \"pomodoro\"\n\
            [[dock.items]]\ntype = \"countdown\"\nlabel = \"Trip\"\ndate = \"2027-01-01\"\n\
            [[dock.items]]\ntype = \"world-clock\"\ncity = \"Tokyo\"\n[[dock.items]]\ntype = \"note\"\n\
            [[dock.items]]\ntype = \"countdown\"\n";
        let settings: Settings = toml::from_str(text).unwrap();
        let items = settings.dock.items;
        assert_eq!(items[0], DockItemSettings::Stopwatch);
        assert_eq!(items[1], DockItemSettings::Pomodoro);
        assert_eq!(
            items[2],
            DockItemSettings::Countdown {
                label: "Trip".to_string(),
                date: "2027-01-01".to_string()
            }
        );
        assert_eq!(
            items[3],
            DockItemSettings::WorldClock {
                city: "Tokyo".to_string()
            }
        );
        assert_eq!(items[4], DockItemSettings::Note);
        // Without a label and a date, the widget still exists: it asks for them.
        assert_eq!(
            items[5],
            DockItemSettings::Countdown {
                label: String::new(),
                date: String::new()
            }
        );
        let saved = with_dock_items("theme = \"dark\"\n", &items).unwrap();
        let again: Settings = toml::from_str(&saved).unwrap();
        assert_eq!(again.dock.items, items);
    }

    #[test]
    fn unknown_setting_is_reported() {
        let result: Result<Settings, _> = toml::from_str("theme = \"dark\"\ncolour = \"red\"");
        assert!(result.is_err());
    }
}
