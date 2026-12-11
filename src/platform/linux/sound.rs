//! Short system sounds.

use std::process::{Command, Stdio};

/// The sound of the timer finishing: the desktop's "complete" sound.
pub fn play_alert() {
    let played = Command::new("canberra-gtk-play")
        .args(["--id", "complete"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok();
    if !played {
        let _ = Command::new("paplay")
            .arg("/usr/share/sounds/freedesktop/stereo/complete.oga")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}
