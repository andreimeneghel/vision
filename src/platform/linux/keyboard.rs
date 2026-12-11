//! Opens the desktop's own apps, like the Windows keyboard shortcuts do there. (The dock's
//! Apps button opens Vision's own app list on Linux: see `src/app_list.rs`.)

use std::process::{Command, Stdio};

/// The calendar: GNOME Calendar, when it is installed.
pub fn open_calendar() {
    let _ = Command::new("gnome-calendar")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}
