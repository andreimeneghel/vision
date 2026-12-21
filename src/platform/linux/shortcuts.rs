//! What the dock's shortcut widgets do: the Trash, the Downloads folder, screenshots and the
//! Calculator.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use anyhow::{Result, bail};

use super::{folders, shell};

/// How many things are in the Trash, or `None` when the folder cannot be read.
pub fn recycle_bin_items() -> Option<u64> {
    let trash = folders::home()?.join(".local/share/Trash/files");
    if !trash.exists() {
        return Some(0);
    }
    Some(fs::read_dir(trash).ok()?.count() as u64)
}

/// Empties the Trash.
pub fn empty_recycle_bin() {
    if let Err(error) = Command::new("gio").args(["trash", "--empty"]).status() {
        eprintln!("Trash not emptied: {error}");
    }
}

pub fn open_recycle_bin() -> Result<()> {
    shell::open("trash:///")
}

/// The user's Downloads folder: "~/Downloads" unless `xdg-user-dir` says otherwise.
pub fn downloads_folder() -> Option<PathBuf> {
    let from_xdg = Command::new("xdg-user-dir")
        .arg("DOWNLOAD")
        .stderr(Stdio::null())
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|text| PathBuf::from(text.trim()))
        .filter(|path| path.is_dir());
    from_xdg.or_else(|| folders::home().map(|home| home.join("Downloads")))
}

/// Starts the desktop's screenshot tool.
pub fn open_screenshot_tool() -> Result<()> {
    for (program, arguments) in [
        ("gnome-screenshot", &["--interactive"][..]),
        ("flameshot", &["gui"][..]),
        ("spectacle", &[][..]),
    ] {
        if Command::new(program).args(arguments).spawn().is_ok() {
            return Ok(());
        }
    }
    bail!("could not find a screenshot tool")
}

pub fn open_calculator() -> Result<()> {
    for program in ["gnome-calculator", "kcalc", "galculator"] {
        if Command::new(program).spawn().is_ok() {
            return Ok(());
        }
    }
    bail!("could not find a calculator")
}

/// The desktop's settings app.
pub fn open_settings() -> Result<()> {
    for program in ["gnome-control-center", "systemsettings", "xfce4-settings-manager"] {
        if Command::new(program).spawn().is_ok() {
            return Ok(());
        }
    }
    bail!("could not find the settings app")
}
