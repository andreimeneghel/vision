//! The panels that open above the dock, like the flyouts of Windows: the weather (with the
//! next hours and days) when the weather widget is clicked, and the sound (what is playing
//! and the volume) when the music widget or the speaker icon is clicked.
//!
//! The look is in `ui/flyout.slint`. Like the Vision menu, a panel closes when the user
//! clicks somewhere else or presses Escape.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use anyhow::Result;
use slint::{ComponentHandle, PhysicalPosition, PhysicalSize};

use crate::popup::{self, PopupState};
use crate::ui::{FlyoutKind, FlyoutWindow, Theme, ThemeData};
use crate::windows_api::{cursor, screen, shell};

/// Space between the panel and the top of the dock, in logical pixels.
const SPACE_ABOVE_DOCK: f32 = 4.0;

pub struct Flyout {
    window: FlyoutWindow,
    popup: PopupState,
    /// Where the panel was opened: the x of the mouse and the top of the dock, in physical pixels.
    anchor: Cell<(i32, i32)>,
}

impl Flyout {
    pub fn new() -> Result<Rc<Self>> {
        let flyout = Rc::new(Self {
            window: FlyoutWindow::new()?,
            popup: PopupState::default(),
            anchor: Cell::new((0, 0)),
        });

        let weak = Rc::downgrade(&flyout);
        popup::close_when_focus_is_lost(flyout.window.window(), move || {
            if let Some(flyout) = weak.upgrade() {
                flyout.close();
            }
        });
        let weak = Rc::downgrade(&flyout);
        flyout.window.on_escape_pressed(move || {
            if let Some(flyout) = weak.upgrade() {
                flyout.close();
            }
        });
        let weak = Rc::downgrade(&flyout);
        flyout.window.on_open_sound_settings(move || {
            if let Err(error) = shell::open("ms-settings:sound") {
                eprintln!("Could not open the sound settings: {error:#}");
            }
            if let Some(flyout) = weak.upgrade() {
                flyout.close();
            }
        });
        let weak = Rc::downgrade(&flyout);
        flyout.window.on_height_changed(move || {
            let weak = weak.clone();
            // Later: the native window takes its new size only after this change is handled.
            slint::Timer::single_shot(Duration::ZERO, move || {
                if let Some(flyout) = weak.upgrade()
                    && flyout.popup.is_open()
                {
                    let window = flyout.window.window();
                    window.set_position(flyout.place(window.size()));
                }
            });
        });
        Ok(flyout)
    }

    pub fn window(&self) -> &FlyoutWindow {
        &self.window
    }

    pub fn apply_theme(&self, theme: &ThemeData) {
        self.window.global::<Theme>().set_data(theme.clone());
    }

    /// Opens the panel above the dock, centered on the mouse (which is on the widget that was
    /// clicked). `dock_top` is the top of the dock in physical pixels. Clicking the same widget
    /// again closes it.
    pub fn toggle(&self, kind: FlyoutKind, dock_top: i32) {
        if self.popup.is_open() || self.popup.just_closed() {
            self.close();
            return;
        }
        let Some(cursor) = cursor::cursor_position() else {
            return;
        };
        self.anchor.set((cursor.x, dock_top));
        self.window.set_kind(kind);
        self.popup.open(self.window.window(), |size| self.place(size));
    }

    pub fn is_open(&self) -> bool {
        self.popup.is_open()
    }

    pub fn close(&self) {
        self.popup.close(self.window.window());
    }

    /// Above the dock, centered on where it was opened, kept inside the screen.
    fn place(&self, size: PhysicalSize) -> PhysicalPosition {
        let (anchor_x, dock_top) = self.anchor.get();
        let gap = (SPACE_ABOVE_DOCK * self.window.window().scale_factor()) as i32;
        let mut x = anchor_x - size.width as i32 / 2;
        if let Some(work_area) = screen::active_screen_work_area() {
            x = x.clamp(
                work_area.left,
                (work_area.right - size.width as i32).max(work_area.left),
            );
        }
        PhysicalPosition::new(x, dock_top - size.height as i32 - gap)
    }
}
