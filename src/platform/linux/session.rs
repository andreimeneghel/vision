//! The user's session.

/// Locks the screen, like Super+L.
pub fn lock_computer() {
    let _ = std::process::Command::new("loginctl").arg("lock-session").spawn();
}
