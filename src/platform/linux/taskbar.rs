//! Hiding Ubuntu's own dock while Vision's dock is in its place.
//!
//! Ubuntu's dock is a GNOME Shell extension ("ubuntu-dock@ubuntu.com"); Vision turns it off with
//! `gnome-extensions` and turns it back on when Vision closes. A small file remembers that it
//! was Vision who turned it off, so a dock the user turned off themselves stays off.

use std::path::PathBuf;
use std::process::{Command, Stdio};

const UBUNTU_DOCK: &str = "ubuntu-dock@ubuntu.com";

pub fn hide_taskbar() {
    let Some(marker) = marker_file() else {
        return;
    };
    if marker.exists() || !ubuntu_dock_is_on() {
        return;
    }
    if gnome_extensions("disable") {
        let _ = std::fs::write(&marker, "");
    }
}

pub fn show_taskbar() {
    let Some(marker) = marker_file() else {
        return;
    };
    if marker.exists() && gnome_extensions("enable") {
        let _ = std::fs::remove_file(&marker);
    }
}

/// Only Windows needs this (it shows its taskbar again by itself).
pub fn keep_hidden() {}

fn ubuntu_dock_is_on() -> bool {
    Command::new("gnome-extensions")
        .args(["info", UBUNTU_DOCK])
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|output| {
            let info = String::from_utf8_lossy(&output.stdout);
            info.lines().any(|line| {
                let line = line.trim();
                line == "Enabled: Yes" || line == "State: ACTIVE" || line == "State: ENABLED"
            })
        })
}

fn gnome_extensions(action: &str) -> bool {
    Command::new("gnome-extensions")
        .args([action, UBUNTU_DOCK])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// In the user's runtime folder, emptied at every sign-in.
fn marker_file() -> Option<PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    Some(PathBuf::from(runtime).join("vision-hid-ubuntu-dock"))
}
