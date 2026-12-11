//! The user's folders.

use std::path::PathBuf;

/// The user's folder, for example "C:\\Users\\Ana".
pub fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(PathBuf::from)
}

/// Where apps keep their settings: "%APPDATA%", for example "C:\\Users\\Ana\\AppData\\Roaming".
pub fn app_settings() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}
