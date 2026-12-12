//! The Vision menu that opens above the tray icon. Its look is in `ui/menu.slint`; what its
//! buttons do is connected in `main.rs`, which knows the settings and the other windows.
//!
//! It closes like any Windows menu: when the user clicks somewhere else or presses Escape.

use std::rc::Rc;

use anyhow::Result;
use slint::{ComponentHandle, ModelRc, PhysicalPosition, VecModel};

use crate::language;
use crate::platform::screen;
use crate::popup::{self, PopupState};
use crate::theme;
use crate::ui::{LanguageChoice, MenuWindow, Theme, ThemeChoice, ThemeData};

/// How many language or theme chips fit on one row of the menu.
const CHIPS_PER_ROW: usize = 4;

/// The language choices ("Automatic", then each language), in rows that fit the menu.
pub fn language_rows() -> ModelRc<ModelRc<LanguageChoice>> {
    let choices: Vec<LanguageChoice> = language::choices()
        .into_iter()
        .enumerate()
        .map(|(index, name)| LanguageChoice {
            name: name.into(),
            index: index as i32,
        })
        .collect();
    in_rows(&choices)
}

/// The themes `names`, each with the name shown for it, in rows that fit the menu.
pub fn theme_rows(names: &[String]) -> ModelRc<ModelRc<ThemeChoice>> {
    let choices: Vec<ThemeChoice> = names
        .iter()
        .map(|name| ThemeChoice {
            id: name.as_str().into(),
            name: theme::display_name(name).into(),
        })
        .collect();
    in_rows(&choices)
}

fn in_rows<T: Clone + 'static>(choices: &[T]) -> ModelRc<ModelRc<T>> {
    let rows: Vec<ModelRc<T>> = choices
        .chunks(CHIPS_PER_ROW)
        .map(|row| ModelRc::new(VecModel::from(row.to_vec())))
        .collect();
    ModelRc::new(VecModel::from(rows))
}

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

        let menu_for_height = Rc::downgrade(&menu);
        menu.window.on_height_changed(move || {
            let menu = menu_for_height.clone();
            // Later: the native window takes its new size only after this change is handled.
            slint::Timer::single_shot(std::time::Duration::ZERO, move || {
                if let Some(menu) = menu.upgrade()
                    && menu.popup.is_open()
                {
                    let window = menu.window.window();
                    window.set_position(in_screen_corner(window.size()));
                }
            });
        });

        menu.window.set_version(env!("CARGO_PKG_VERSION").into());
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
        self.limit_height_to_screen();
        self.popup.open(self.window.window(), in_screen_corner);
    }

    /// A menu taller than the screen scrolls instead of being cut off.
    fn limit_height_to_screen(&self) {
        if let Some(work_area) = screen::main_screen_work_area() {
            let available = (work_area.bottom - work_area.top - 2 * SCREEN_MARGIN).max(200);
            let scale = self.window.window().scale_factor();
            self.window.set_screen_limit_height(available as f32 / scale);
        }
    }

    pub fn is_open(&self) -> bool {
        self.popup.is_open()
    }

    pub fn close(&self) {
        self.popup.close(self.window.window());
    }
}

/// The corner of the screen where the tray icon is: bottom-right above the taskbar on Windows,
/// top-right below the top bar on Ubuntu.
fn in_screen_corner(size: slint::PhysicalSize) -> PhysicalPosition {
    let Some(work_area) = screen::main_screen_work_area() else {
        return PhysicalPosition::default();
    };
    let top = if cfg!(target_os = "linux") {
        work_area.top + SCREEN_MARGIN
    } else {
        work_area.bottom - size.height as i32 - SCREEN_MARGIN
    };
    PhysicalPosition::new(
        work_area.right - size.width as i32 - SCREEN_MARGIN,
        top.max(work_area.top + SCREEN_MARGIN),
    )
}
