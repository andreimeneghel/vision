//! Auto-hide, like the dock on macOS: a window slides out of sight when the mouse leaves it, and
//! comes back when the mouse touches the edge of the screen where it lives. Used by the dock
//! (bottom edge) and the island (top edge).
//!
//! This file only decides *whether* the window should be hidden; `dock.rs` and `island.rs`
//! measure the mouse, and the `.slint` files play the slide animation.

use std::time::{Duration, Instant};

/// How long the window stays after the mouse leaves it, so passing over it quickly or
/// overshooting a little does not make it flicker.
const HIDE_DELAY: Duration = Duration::from_millis(1200);

/// What is happening around the window at one moment.
#[derive(Clone, Copy, Debug, Default)]
pub struct Surroundings {
    /// The mouse is over the visible window.
    pub pointer_on_window: bool,
    /// The mouse touches the edge of the screen, where the window is.
    pub pointer_at_screen_edge: bool,
    /// Something needs the window to stay: for the dock, its right-click menu is open or
    /// something is being dragged; for the island, it is pinned or Claude needs the user.
    pub in_use: bool,
}

pub struct AutoHide {
    enabled: bool,
    hidden: bool,
    /// When the window may hide, if nothing needs it until then.
    hide_at: Instant,
}

impl AutoHide {
    /// Starts with auto-hide off and the window shown.
    pub fn new(now: Instant) -> Self {
        Self {
            enabled: false,
            hidden: false,
            hide_at: now + HIDE_DELAY,
        }
    }

    /// Turns auto-hide on or off. When it is turned on, the window stays for a moment first,
    /// so the user sees where it went.
    pub fn set_enabled(&mut self, enabled: bool, now: Instant) {
        if enabled && !self.enabled {
            self.show_for(HIDE_DELAY, now);
        }
        self.enabled = enabled;
        if !enabled {
            self.hidden = false;
        }
    }

    /// Shows the window and keeps it shown for at least `duration`, for example right after
    /// Vision starts.
    pub fn show_for(&mut self, duration: Duration, now: Instant) {
        self.hidden = false;
        self.hide_at = now + duration;
    }

    /// Returns whether the window should be hidden now.
    pub fn update(&mut self, surroundings: Surroundings, now: Instant) -> bool {
        if !self.enabled {
            return false;
        }
        let needed = surroundings.in_use
            || surroundings.pointer_at_screen_edge
            // While hidden, the window's area is empty screen: only the screen edge brings it back.
            || (surroundings.pointer_on_window && !self.hidden);
        if needed {
            self.show_for(HIDE_DELAY, now);
        } else if now >= self.hide_at {
            self.hidden = true;
        }
        self.hidden
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOBODY_AROUND: Surroundings = Surroundings {
        pointer_on_window: false,
        pointer_at_screen_edge: false,
        in_use: false,
    };

    fn enabled_at(start: Instant) -> AutoHide {
        let mut auto_hide = AutoHide::new(start);
        auto_hide.set_enabled(true, start);
        auto_hide
    }

    #[test]
    fn never_hides_when_disabled() {
        let start = Instant::now();
        let mut auto_hide = AutoHide::new(start);
        assert!(!auto_hide.update(NOBODY_AROUND, start + Duration::from_secs(60)));
    }

    #[test]
    fn hides_only_after_the_delay() {
        let start = Instant::now();
        let mut auto_hide = enabled_at(start);
        assert!(!auto_hide.update(NOBODY_AROUND, start + HIDE_DELAY / 2));
        assert!(auto_hide.update(NOBODY_AROUND, start + HIDE_DELAY));
    }

    #[test]
    fn stays_while_the_mouse_is_on_it_or_it_is_in_use() {
        let start = Instant::now();
        let mut auto_hide = enabled_at(start);
        let later = start + HIDE_DELAY / 2;
        let on_window = Surroundings {
            pointer_on_window: true,
            ..NOBODY_AROUND
        };
        let in_use = Surroundings {
            in_use: true,
            ..NOBODY_AROUND
        };
        assert!(!auto_hide.update(on_window, later));
        assert!(!auto_hide.update(in_use, later + HIDE_DELAY / 2));
        assert!(!auto_hide.update(in_use, later + HIDE_DELAY * 5));
    }

    #[test]
    fn comes_back_when_the_mouse_touches_the_screen_edge() {
        let start = Instant::now();
        let mut auto_hide = enabled_at(start);
        let hidden_moment = start + HIDE_DELAY;
        assert!(auto_hide.update(NOBODY_AROUND, hidden_moment));

        let at_bottom = Surroundings {
            pointer_at_screen_edge: true,
            ..NOBODY_AROUND
        };
        assert!(!auto_hide.update(at_bottom, hidden_moment + Duration::from_millis(16)));
    }

    #[test]
    fn mouse_over_the_empty_place_of_a_hidden_window_does_not_bring_it_back() {
        let start = Instant::now();
        let mut auto_hide = enabled_at(start);
        assert!(auto_hide.update(NOBODY_AROUND, start + HIDE_DELAY));
        let on_window = Surroundings {
            pointer_on_window: true,
            ..NOBODY_AROUND
        };
        assert!(auto_hide.update(on_window, start + HIDE_DELAY * 2));
    }

    #[test]
    fn show_for_keeps_it_shown_for_that_long() {
        let start = Instant::now();
        let mut auto_hide = enabled_at(start);
        auto_hide.show_for(Duration::from_secs(3), start);
        assert!(!auto_hide.update(NOBODY_AROUND, start + Duration::from_secs(2)));
        assert!(auto_hide.update(NOBODY_AROUND, start + Duration::from_secs(3)));
    }

    #[test]
    fn turning_it_off_shows_the_window() {
        let start = Instant::now();
        let mut auto_hide = enabled_at(start);
        assert!(auto_hide.update(NOBODY_AROUND, start + HIDE_DELAY));
        auto_hide.set_enabled(false, start + HIDE_DELAY);
        assert!(!auto_hide.update(NOBODY_AROUND, start + HIDE_DELAY * 2));
    }
}
