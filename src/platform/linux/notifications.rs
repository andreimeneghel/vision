//! The notification total for the dock's bell. Linux desktops keep their notifications to
//! themselves (GNOME has no public way to list them), so the bell is not shown there.

/// Never calls `on_change`: see the module comment.
pub fn start_watching(_on_change: impl Fn(u32) + Send + 'static) {}
