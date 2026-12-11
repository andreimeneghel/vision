//! Badges of open apps (unread counts). Not read on Linux yet, so the dock shows none there.

use super::running_apps::RunningApp;

// Shared with the Windows code, where badges are made; never made here yet.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    Dot,
    Count(u32),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppBadges;

impl AppBadges {
    pub fn badge_of(&self, _app: &RunningApp) -> Option<Badge> {
        None
    }
}

/// Never calls `on_change`: see the module comment.
pub fn start_watching(_on_change: impl Fn(AppBadges) + Send + 'static) {}

pub fn stop_receiving() {}
