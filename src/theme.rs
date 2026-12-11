//! Themes: TOML files that describe every color and size of the island and the dock.
//!
//! Vision ships with the themes in the `themes/` folder of the repository. Users can add
//! their own by putting a `.toml` file in `%APPDATA%\vision\themes`; a user theme with the
//! same name as a built-in theme replaces it.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::language::tr;
use crate::ui::ThemeData;

/// Themes compiled into the program, as (name, file contents).
const BUILT_IN_THEMES: [(&str, &str); 11] = [
    ("dark", include_str!("../themes/dark.toml")),
    ("light", include_str!("../themes/light.toml")),
    ("glass", include_str!("../themes/glass.toml")),
    ("ocean", include_str!("../themes/ocean.toml")),
    ("sunset", include_str!("../themes/sunset.toml")),
    ("mint", include_str!("../themes/mint.toml")),
    ("rose", include_str!("../themes/rose.toml")),
    ("kitty", include_str!("../themes/kitty.toml")),
    ("snow", include_str!("../themes/snow.toml")),
    ("sakura", include_str!("../themes/sakura.toml")),
    ("starry", include_str!("../themes/starry.toml")),
];

/// The name the menu shows for a theme: built-in themes in the user's language, the user's
/// own themes by their file name.
pub fn display_name(theme: &str) -> String {
    match theme {
        "dark" => tr("Dark"),
        "light" => tr("Light"),
        "glass" => tr("Glass"),
        "ocean" => tr("Ocean"),
        "sunset" => tr("Sunset"),
        "mint" => tr("Mint"),
        "rose" => tr("Rose"),
        "kitty" => tr("Kitty"),
        "snow" => tr("Snow"),
        "sakura" => tr("Sakura"),
        "starry" => tr("Starry night"),
        own => own.to_string(),
    }
}

/// The contents of a theme file. Field names match the keys in the file.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeFile {
    pub font_family: String,
    pub island: IslandTheme,
    pub claude: ClaudeTheme,
    pub dock: DockTheme,
    pub animation: AnimationTheme,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IslandTheme {
    pub background: HexColor,
    pub text: HexColor,
    pub text_secondary: HexColor,
    pub accent: HexColor,
    pub collapsed_width: f32,
    pub collapsed_height: f32,
    pub activity_width: f32,
    pub expanded_width: f32,
    pub expanded_height: f32,
    pub corner_radius: f32,
    /// Optional effects, so theme files written before them still load.
    /// A thin line around the island.
    #[serde(default = "no_color")]
    pub border: HexColor,
    /// The shadow under the open island; a bright color makes it a glow.
    #[serde(default = "default_island_shadow")]
    pub shadow: HexColor,
    #[serde(default = "default_island_shadow_blur")]
    pub shadow_blur: f32,
    /// The shadow's blur while the island is small: none by default, so it looks like a notch.
    #[serde(default)]
    pub shadow_blur_collapsed: f32,
}

fn default_island_shadow() -> HexColor {
    HexColor(slint::Color::from_argb_u8(0x66, 0, 0, 0))
}

fn default_island_shadow_blur() -> f32 {
    20.0
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaudeTheme {
    pub logo: HexColor,
    pub working: HexColor,
    pub waiting_for_you: HexColor,
    pub finished: HexColor,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DockTheme {
    pub background: HexColor,
    pub border: HexColor,
    pub icon_background: HexColor,
    pub icon_text: HexColor,
    pub running_indicator: HexColor,
    pub widget_background: HexColor,
    pub widget_text: HexColor,
    pub widget_text_secondary: HexColor,
    pub corner_radius: f32,
    pub icon_size: f32,
    pub icon_magnified_size: f32,
    pub icon_spacing: f32,
    /// Optional effects, so theme files written before them still load.
    /// A second color the background fades into from left to right. Same as `background` when
    /// missing.
    #[serde(default)]
    pub background_end: Option<HexColor>,
    /// A sheen at the top of the dock that fades out halfway down, for a glass look.
    #[serde(default = "no_color")]
    pub highlight: HexColor,
    /// The shadow under the dock; a bright color makes it a glow.
    #[serde(default = "default_shadow")]
    pub shadow: HexColor,
    #[serde(default = "default_shadow_blur")]
    pub shadow_blur: f32,
    /// A little animation on the dock: "cat", "snow", "petals", "stars", or none.
    #[serde(default)]
    pub decoration: Decoration,
    #[serde(default = "white")]
    pub decoration_color: HexColor,
}

/// The animations a theme can put on the dock (see `ui/dock_decorations.slint`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decoration {
    #[default]
    None,
    Cat,
    Snow,
    Petals,
    Stars,
}

impl Decoration {
    /// The name the user interface knows it by.
    fn name(self) -> &'static str {
        match self {
            Decoration::None => "",
            Decoration::Cat => "cat",
            Decoration::Snow => "snow",
            Decoration::Petals => "petals",
            Decoration::Stars => "stars",
        }
    }
}

fn white() -> HexColor {
    HexColor(slint::Color::from_rgb_u8(255, 255, 255))
}

fn no_color() -> HexColor {
    HexColor(slint::Color::from_argb_u8(0, 0, 0, 0))
}

fn default_shadow() -> HexColor {
    HexColor(slint::Color::from_argb_u8(0x55, 0, 0, 0))
}

fn default_shadow_blur() -> f32 {
    18.0
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnimationTheme {
    pub duration_ms: u32,
}

/// A color written as "#RRGGBB" or "#RRGGBBAA" in a theme file.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(try_from = "String")]
pub struct HexColor(pub slint::Color);

impl TryFrom<String> for HexColor {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        parse_hex_color(&text)
            .map(HexColor)
            .ok_or_else(|| format!("\"{text}\" is not a color, use \"#RRGGBB\" or \"#RRGGBBAA\""))
    }
}

/// Turns "#RRGGBB" or "#RRGGBBAA" into a color. Returns `None` for anything else.
fn parse_hex_color(text: &str) -> Option<slint::Color> {
    let digits = text.strip_prefix('#')?;
    let has_alpha = match digits.len() {
        6 => false,
        8 => true,
        _ => return None,
    };

    let byte_at = |index: usize| u8::from_str_radix(digits.get(index..index + 2)?, 16).ok();
    let red = byte_at(0)?;
    let green = byte_at(2)?;
    let blue = byte_at(4)?;
    let alpha = if has_alpha { byte_at(6)? } else { 255 };

    Some(slint::Color::from_argb_u8(alpha, red, green, blue))
}

/// Loads the theme called `name`, looking first in the user's themes folder,
/// then in the themes built into Vision.
pub fn load_theme(name: &str, settings_folder: &Path) -> Result<ThemeFile> {
    let user_theme_path = settings_folder.join("themes").join(format!("{name}.toml"));

    let theme_text = if user_theme_path.exists() {
        fs::read_to_string(&user_theme_path).with_context(|| format!("could not read {}", user_theme_path.display()))?
    } else if let Some((_, built_in_text)) = BUILT_IN_THEMES.iter().find(|(built_in_name, _)| *built_in_name == name) {
        built_in_text.to_string()
    } else {
        let built_in_names: Vec<&str> = BUILT_IN_THEMES
            .iter()
            .map(|(built_in_name, _)| *built_in_name)
            .collect();
        bail!(
            "there is no theme called \"{name}\". Built-in themes: {}. Your own themes go in {}",
            built_in_names.join(", "),
            settings_folder.join("themes").display()
        );
    };

    toml::from_str(&theme_text).with_context(|| format!("the theme \"{name}\" has a mistake"))
}

/// The names of every theme the user can pick: the built-in ones, then their own sorted by name.
pub fn available_theme_names(settings_folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir(settings_folder.join("themes")) {
        for entry in entries.flatten() {
            let path = entry.path();
            let is_theme_file = path.extension().is_some_and(|extension| extension == "toml");
            if let (true, Some(name)) = (is_theme_file, path.file_stem().and_then(|stem| stem.to_str())) {
                names.push(name.to_string());
            }
        }
    }
    names.sort();
    // The built-in themes first, in their order (dark and light first), then the user's own.
    let built_in = BUILT_IN_THEMES.iter().map(|(name, _)| name.to_string());
    let own: Vec<String> = names
        .into_iter()
        .filter(|name| !BUILT_IN_THEMES.iter().any(|(built_in_name, _)| built_in_name == name))
        .collect();
    built_in.chain(own).collect()
}

/// The built-in dark theme, used until the user's settings are loaded.
pub fn default_theme() -> ThemeFile {
    let (_, dark_theme_text) = BUILT_IN_THEMES[0];
    toml::from_str(dark_theme_text).expect("themes/dark.toml must always be valid")
}

impl ThemeFile {
    /// Converts the theme into the structure the user interface understands (`ui/theme.slint`).
    pub fn to_ui_theme(&self) -> ThemeData {
        ThemeData {
            font_family: self.font_family.as_str().into(),

            island_background: self.island.background.0,
            island_text: self.island.text.0,
            island_text_secondary: self.island.text_secondary.0,
            island_accent: self.island.accent.0,
            island_collapsed_width: self.island.collapsed_width,
            island_collapsed_height: self.island.collapsed_height,
            island_activity_width: self.island.activity_width,
            island_expanded_width: self.island.expanded_width,
            island_expanded_height: self.island.expanded_height,
            island_corner_radius: self.island.corner_radius,
            island_border: self.island.border.0,
            island_shadow: self.island.shadow.0,
            island_shadow_blur: self.island.shadow_blur,
            island_shadow_blur_collapsed: self.island.shadow_blur_collapsed,

            claude_logo: self.claude.logo.0,
            claude_working: self.claude.working.0,
            claude_waiting_for_you: self.claude.waiting_for_you.0,
            claude_finished: self.claude.finished.0,

            dock_background: self.dock.background.0,
            dock_background_end: self.dock.background_end.unwrap_or(self.dock.background).0,
            dock_border: self.dock.border.0,
            dock_icon_background: self.dock.icon_background.0,
            dock_icon_text: self.dock.icon_text.0,
            dock_running_indicator: self.dock.running_indicator.0,
            dock_widget_background: self.dock.widget_background.0,
            dock_widget_text: self.dock.widget_text.0,
            dock_widget_text_secondary: self.dock.widget_text_secondary.0,
            dock_corner_radius: self.dock.corner_radius,
            dock_icon_size: self.dock.icon_size,
            dock_icon_magnified_size: self.dock.icon_magnified_size,
            dock_icon_spacing: self.dock.icon_spacing,
            dock_highlight: self.dock.highlight.0,
            dock_shadow: self.dock.shadow.0,
            dock_shadow_blur: self.dock.shadow_blur,
            dock_decoration: self.dock.decoration.name().into(),
            dock_decoration_color: self.dock.decoration_color.0,

            animation_duration: i64::from(self.animation.duration_ms),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_theme_is_valid() {
        for (name, text) in BUILT_IN_THEMES {
            let parsed: Result<ThemeFile, _> = toml::from_str(text);
            assert!(parsed.is_ok(), "theme {name} is invalid: {:?}", parsed.err());
        }
    }

    #[test]
    fn built_in_themes_are_listed_without_a_themes_folder() {
        let missing_folder = Path::new("this folder does not exist");
        assert_eq!(
            available_theme_names(missing_folder),
            [
                "dark", "light", "glass", "ocean", "sunset", "mint", "rose", "kitty", "snow", "sakura", "starry"
            ]
        );
    }

    #[test]
    fn parses_colors_with_and_without_transparency() {
        assert_eq!(
            parse_hex_color("#FF8000"),
            Some(slint::Color::from_argb_u8(255, 255, 128, 0))
        );
        assert_eq!(
            parse_hex_color("#FF800080"),
            Some(slint::Color::from_argb_u8(128, 255, 128, 0))
        );
    }

    #[test]
    fn rejects_invalid_colors() {
        assert_eq!(parse_hex_color("FF8000"), None);
        assert_eq!(parse_hex_color("#FF80"), None);
        assert_eq!(parse_hex_color("#GG8000"), None);
        assert_eq!(parse_hex_color("#ÿÿÿ"), None);
    }
}
