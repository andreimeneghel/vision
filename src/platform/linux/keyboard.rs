//! Opens the desktop's own panels, like the Windows keyboard shortcuts do there.

use std::process::{Command, Stdio};

/// The Start button: GNOME's app grid ("Show Applications").
pub fn open_start_menu() {
    let _ = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.gnome.Shell",
            "--object-path",
            "/org/gnome/Shell",
            "--method",
            "org.gnome.Shell.ShowApplications",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// The calendar: GNOME Calendar, when it is installed.
pub fn open_calendar() {
    let _ = Command::new("gnome-calendar")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}
