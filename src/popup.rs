//! Small windows that open on top of everything and close when the user clicks somewhere
//! else or presses Escape, like Windows menus. Used by the Vision menu (`menu.rs`) and the
//! menu of dock icons (`dock_menu.rs`).

use std::cell::Cell;
use std::time::{Duration, Instant};

use slint::winit_030::winit::event::WindowEvent;
use slint::winit_030::{EventResult, WinitWindowAccessor};
use slint::{PhysicalPosition, PhysicalSize};

/// Clicking the button that opened a popup, while it is open, first closes the popup (it
/// loses focus), then reports the click. A click this soon after closing is that same click:
/// it must not open the popup again.
const SAME_CLICK_DELAY: Duration = Duration::from_millis(400);

#[derive(Default)]
pub struct PopupState {
    is_open: Cell<bool>,
    closed_at: Cell<Option<Instant>>,
}

impl PopupState {
    pub fn is_open(&self) -> bool {
        self.is_open.get()
    }

    /// True right after the popup closed (see [`SAME_CLICK_DELAY`]).
    pub fn just_closed(&self) -> bool {
        self.closed_at
            .get()
            .is_some_and(|closed_at| closed_at.elapsed() < SAME_CLICK_DELAY)
    }

    /// Shows `window` where `place` says (given the window size), and gives it the focus,
    /// so that clicking anywhere else closes it.
    pub fn open(&self, window: &slint::Window, place: impl Fn(PhysicalSize) -> PhysicalPosition) {
        window.set_position(place(window.size()));
        if let Err(error) = window.show() {
            eprintln!("Could not open a menu: {error}");
            return;
        }
        // The size is only final once the window is shown.
        window.set_position(place(window.size()));
        window.with_winit_window(|native_window| native_window.focus_window());
        self.is_open.set(true);
    }

    pub fn close(&self, window: &slint::Window) {
        if !self.is_open.replace(false) {
            return;
        }
        self.closed_at.set(Some(Instant::now()));
        // Ignoring the error is fine: a window that cannot hide is already gone.
        let _ = window.hide();
    }
}

/// Calls `close` when `window` loses the focus (the user clicked another window).
pub fn close_when_focus_is_lost(window: &slint::Window, close: impl Fn() + 'static) {
    window.on_winit_window_event(move |_, event| {
        if let WindowEvent::Focused(false) = event {
            close();
        }
        EventResult::Propagate
    });
}
