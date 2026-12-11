//! Starting Vision when the user signs in: a `.desktop` file in "~/.config/autostart", the
//! folder every Linux desktop reads at sign-in.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::folders;

pub fn is_enabled() -> bool {
    autostart_file().is_some_and(|file| file.exists())
}

/// Turns starting with the desktop on (for this copy of Vision) or off.
pub fn set_enabled(enabled: bool) -> Result<()> {
    if enabled {
        let program = std::env::current_exe().context("could not find Vision's own program file")?;
        return enable_for(&program);
    }
    match autostart_file() {
        Some(file) if file.exists() => {
            std::fs::remove_file(&file).context("could not turn off starting with the desktop")
        }
        _ => Ok(()),
    }
}

pub fn enable_for(program_path: &Path) -> Result<()> {
    let file = autostart_file().context("could not find the settings folder")?;
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=Vision\nComment=A macOS-style dock with a Dynamic Island\nExec=\"{}\"\nIcon=vision\nX-GNOME-Autostart-enabled=true\n",
        program_path.display()
    );
    std::fs::write(&file, entry).with_context(|| format!("could not write {}", file.display()))
}

fn autostart_file() -> Option<PathBuf> {
    Some(folders::app_settings()?.join("autostart").join("vision.desktop"))
}
