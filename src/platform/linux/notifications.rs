//! Notification counts for the dock's badges and bell. Linux desktops keep their notifications
//! to themselves (GNOME has no public way to list them), so the dock shows none there.

use super::running_apps::{PinnedProgram, RunningApp};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WaitingNotifications;

impl WaitingNotifications {
    pub fn total(&self) -> u32 {
        0
    }

    pub fn count_for(&self, _pinned: Option<&PinnedProgram>, _running: Option<&RunningApp>) -> u32 {
        0
    }
}

/// Never calls `on_change`: see the module comment.
pub fn start_watching(_on_change: impl Fn(WaitingNotifications) + Send + 'static) {}
