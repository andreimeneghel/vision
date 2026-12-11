//! Behavior shared by Vision's two windows (the island and the dock), called "overlays".
//!
//! An overlay is a transparent window that floats above every other window. Only part of
//! it is visible (the pill, the dock bar); the rest must not block the mouse.
//!
//! On Windows there is no "click through the transparent pixels" option for this kind of
//! window, so we:
//!
//! 1. ask Windows for the cursor position about 60 times per second,
//! 2. compare it with the visible part of the overlay (the "interactive area"),
//! 3. let the window receive the mouse only while the cursor is inside that area.
//!
//! On Linux, X11 lets a window receive the mouse only in some areas, so we give it the
//! interactive area plus a thin strip along its screen edge. The strip matters in a Wayland
//! session: there Vision only knows where the mouse is while it is over one of its own areas,
//! and the strip is how a hidden overlay notices the mouse touching the screen edge.

#[cfg(windows)]
use std::cell::Cell;

#[cfg(windows)]
use slint::winit_030::WinitWindowAccessor;
use slint::{LogicalPosition, PhysicalPosition};

use crate::platform::{cursor, screen};

/// Height of the strip along the screen edge that always receives the mouse on Linux (see the
/// top of this file), in logical pixels.
#[cfg(target_os = "linux")]
const EDGE_STRIP: f32 = 3.0;

/// Which edge of the screen an overlay sticks to. It is always centered horizontally.
#[derive(Clone, Copy, Debug)]
pub enum ScreenEdge {
    Top,
    Bottom,
}

/// The visible part of an overlay, in logical pixels, relative to the window's top-left corner.
#[derive(Clone, Copy, Debug)]
pub struct InteractiveArea {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl InteractiveArea {
    fn contains(&self, point: LogicalPosition) -> bool {
        point.x >= self.x && point.x < self.x + self.width && point.y >= self.y && point.y < self.y + self.height
    }
}

/// Keeps one overlay window in place and decides whether it receives the mouse.
pub struct Overlay {
    edge: ScreenEdge,
    /// Whether the window currently receives mouse input. Remembered so that we only
    /// call Windows when it changes.
    #[cfg(windows)]
    receives_mouse: Cell<bool>,
    /// Where the window receives the mouse now. Remembered so that we only tell X11 when it changes.
    #[cfg(target_os = "linux")]
    mouse_areas: std::cell::RefCell<Vec<cursor::MouseArea>>,
}

impl Overlay {
    pub fn new(edge: ScreenEdge) -> Self {
        Self {
            edge,
            // Windows start by receiving the mouse; the first `refresh` corrects it.
            #[cfg(windows)]
            receives_mouse: Cell::new(true),
            #[cfg(target_os = "linux")]
            mouse_areas: std::cell::RefCell::default(),
        }
    }

    /// Moves the window to its screen edge (in case the screen or the window size changed)
    /// and updates whether it receives the mouse.
    ///
    /// Returns the cursor position relative to the window, in logical pixels,
    /// when the cursor is inside `interactive_area`; otherwise `None`.
    pub fn refresh(&self, window: &slint::Window, interactive_area: InteractiveArea) -> Option<LogicalPosition> {
        self.keep_at_screen_edge(window);
        #[cfg(target_os = "linux")]
        self.receive_mouse_in(window, interactive_area);

        let cursor_position = cursor::cursor_position()?;
        let window_position = window.position();
        let scale_factor = window.scale_factor();
        let cursor_in_window = LogicalPosition::new(
            (cursor_position.x - window_position.x) as f32 / scale_factor,
            (cursor_position.y - window_position.y) as f32 / scale_factor,
        );

        let cursor_is_inside = interactive_area.contains(cursor_in_window);
        #[cfg(windows)]
        self.set_receives_mouse(window, cursor_is_inside);

        cursor_is_inside.then_some(cursor_in_window)
    }

    /// Shows the window already at its screen edge. Without this, Windows first shows it
    /// wherever it likes (often the middle of the screen) and it jumps on the next refresh.
    pub fn show(&self, window: &slint::Window) -> Result<(), slint::PlatformError> {
        self.keep_at_screen_edge(window);
        window.show()?;
        // The size is only final once the window is shown.
        self.keep_at_screen_edge(window);
        Ok(())
    }

    fn keep_at_screen_edge(&self, window: &slint::Window) {
        let Some(work_area) = screen::active_screen_work_area() else {
            return;
        };
        let window_size = window.size();
        let x = work_area.left + (work_area.width() - window_size.width as i32) / 2;
        let y = match self.edge {
            ScreenEdge::Top => work_area.top,
            ScreenEdge::Bottom => work_area.bottom - window_size.height as i32,
        };

        let wanted_position = PhysicalPosition::new(x, y);
        if window.position() != wanted_position {
            window.set_position(wanted_position);
        }
    }

    #[cfg(windows)]
    fn set_receives_mouse(&self, window: &slint::Window, receives_mouse: bool) {
        if self.receives_mouse.get() == receives_mouse {
            return;
        }
        // "Hit testing" is winit's name for whether a window receives the mouse.
        // If the native window does not exist yet, we try again on the next refresh.
        let changed = window
            .with_winit_window(|native_window| native_window.set_cursor_hittest(receives_mouse).is_ok())
            .unwrap_or(false);
        if changed {
            self.receives_mouse.set(receives_mouse);
        }
    }

    /// Lets the window receive the mouse in `interactive_area` and in the strip along its
    /// screen edge (see the top of this file).
    #[cfg(target_os = "linux")]
    fn receive_mouse_in(&self, window: &slint::Window, interactive_area: InteractiveArea) {
        let scale_factor = window.scale_factor();
        let size = window.size();
        let strip_height = (EDGE_STRIP * scale_factor).ceil() as i32;
        let strip = cursor::MouseArea {
            x: 0,
            y: match self.edge {
                ScreenEdge::Top => 0,
                ScreenEdge::Bottom => size.height as i32 - strip_height,
            },
            width: size.width as i32,
            height: strip_height,
        };
        let interactive = cursor::MouseArea {
            x: (interactive_area.x * scale_factor).round() as i32,
            y: (interactive_area.y * scale_factor).round() as i32,
            width: (interactive_area.width * scale_factor).round() as i32,
            height: (interactive_area.height * scale_factor).round() as i32,
        };
        let areas = vec![interactive, strip];
        // If the native window does not exist yet, we try again on the next refresh.
        if *self.mouse_areas.borrow() != areas && cursor::receive_mouse_only_in(window, &areas) {
            *self.mouse_areas.borrow_mut() = areas;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interactive_area_includes_its_top_left_corner_but_not_its_far_edges() {
        let area = InteractiveArea {
            x: 10.0,
            y: 20.0,
            width: 100.0,
            height: 50.0,
        };
        assert!(area.contains(LogicalPosition::new(10.0, 20.0)));
        assert!(area.contains(LogicalPosition::new(109.9, 69.9)));
        assert!(!area.contains(LogicalPosition::new(110.0, 30.0)));
        assert!(!area.contains(LogicalPosition::new(50.0, 70.0)));
        assert!(!area.contains(LogicalPosition::new(9.9, 30.0)));
    }
}
