//! "Pin to Vision Dock" in File Explorer's right-click menu runs `vision.exe pin <file>`.
//! That short-lived copy leaves the file in a list (`pin-requests.txt` in the settings folder);
//! the running Vision takes the list every second and pins each file. If Vision is not running,
//! it pins them when it starts.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::settings;

fn list_path() -> Result<PathBuf> {
    Ok(settings::settings_folder()?.join("pin-requests.txt"))
}

/// Adds `file` to the list for the running Vision.
pub fn request(file: &Path) -> Result<()> {
    let list = list_path()?;
    if let Some(folder) = list.parent() {
        fs::create_dir_all(folder).with_context(|| format!("could not create {}", folder.display()))?;
    }
    let mut list_file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&list)
        .with_context(|| format!("could not open {}", list.display()))?;
    writeln!(list_file, "{}", file.display()).with_context(|| format!("could not write {}", list.display()))
}

/// The files waiting to be pinned, emptying the list.
pub fn take() -> Vec<PathBuf> {
    let Ok(list) = list_path() else {
        return Vec::new();
    };
    // Renamed first, so a request written at the same moment goes to a new list instead of
    // being lost.
    let taken = list.with_extension("taken");
    if fs::rename(&list, &taken).is_err() {
        return Vec::new();
    }
    let text = fs::read_to_string(&taken).unwrap_or_default();
    let _ = fs::remove_file(&taken);
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(PathBuf::from)
        .collect()
}
