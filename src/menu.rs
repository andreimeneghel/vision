//! The Vision menu that opens above the tray icon. Its look is in `ui/menu.slint`; what its
//! buttons do is connected in `main.rs`, which knows the settings and the other windows.
//!
//! It closes like any Windows menu: when the user clicks somewhere else or presses Escape.

use std::rc::Rc;

use anyhow::Result;
use slint::{ComponentHandle, PhysicalPosition};

use crate::popup::{self, PopupState};
use crate::ui::{MenuWindow, Theme, ThemeData};
use crate::windows_api::screen;

/// Space between the menu and the corner of the screen, in physical pixels.
const SCREEN_MARGIN: i32 = 8;

pub struct Menu {
    window: MenuWindow,
    popup: PopupState,
}

impl Menu {
    pub fn new() -> Result<Rc<Self>> {
        let menu = Rc::new(Self {
            window: MenuWindow::new()?,
            popup: PopupState::default(),
        });

        let menu_for_focus = Rc::downgrade(&menu);
        popup::close_when_focus_is_lost(menu.window.window(), move || {
            if let Some(menu) = menu_for_focus.upgrade() {
                menu.close();
            }
        });
        let menu_for_escape = Rc::downgrade(&menu);
        menu.window.on_escape_pressed(move || {
            if let Some(menu) = menu_for_escape.upgrade() {
                menu.close();
            }
        });

        Ok(menu)
    }

    pub fn window(&self) -> &MenuWindow {
        &self.window
    }

    pub fn apply_theme(&self, theme: &ThemeData) {
        self.window.global::<Theme>().set_data(theme.clone());
    }

    /// Opens the menu, or closes it if it is open. `fill` updates what it shows just before it opens.
    pub fn toggle(&self, fill: impl FnOnce(&MenuWindow)) {
        if self.popup.is_open() {
            self.close();
            return;
        }
        if self.popup.just_closed() {
            return;
        }
        fill(&self.window);
        // The bottom-right corner of the screen, above the taskbar: where the tray icon is.
        self.popup.open(self.window.window(), |size| {
            let Some(work_area) = screen::main_screen_work_area() else {
                return PhysicalPosition::default();
            };
            PhysicalPosition::new(
                work_area.right - size.width as i32 - SCREEN_MARGIN,
                work_area.bottom - size.height as i32 - SCREEN_MARGIN,
            )
        });
    }

    pub fn close(&self) {
        self.popup.close(self.window.window());
    }
}
