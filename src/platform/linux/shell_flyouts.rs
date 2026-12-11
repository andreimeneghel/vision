//! The desktop's panels that the dock's tray buttons open. GNOME has no hidden tray icons and
//! keeps its quick settings in the top bar, so these open the Settings app instead.

use std::process::{Command, Stdio};

pub fn open_quick_settings_above_cursor() {
    let _ = Command::new("gnome-control-center")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn open_hidden_icons_above_cursor() {
    open_quick_settings_above_cursor();
}
