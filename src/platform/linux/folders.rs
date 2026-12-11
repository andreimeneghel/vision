//! The user's folders.

use std::path::PathBuf;

/// The user's home folder, for example "/home/ana".
pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// Where apps keep their settings: `$XDG_CONFIG_HOME`, usually "~/.config".
pub fn app_settings() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| home().map(|home| home.join(".config")))
}
