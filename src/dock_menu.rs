//! The menu that opens above a dock icon on right-click. Its look is in `ui/dock_menu.slint`.
//!
//! Whoever opens it gives the choices, each with what to do when it is picked.

use std::cell::RefCell;
use std::rc::Rc;

use anyhow::Result;
use slint::{ComponentHandle, ModelRc, PhysicalPosition, VecModel};

use crate::popup::{self, PopupState};
use crate::ui::{DockMenuWindow, Theme, ThemeData};

/// One line of the menu: its text and what happens when it is picked.
pub struct DockMenuChoice {
    pub label: String,
    pub action: Box<dyn Fn()>,
}

pub struct DockMenu {
    window: DockMenuWindow,
    popup: PopupState,
    /// The choices of the menu currently open, in the order they are shown.
    choices: RefCell<Vec<DockMenuChoice>>,
}

impl DockMenu {
    pub fn new() -> Result<Rc<Self>> {
        let menu = Rc::new(Self {
            window: DockMenuWindow::new()?,
            popup: PopupState::default(),
            choices: RefCell::default(),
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
        let menu_for_choice = Rc::downgrade(&menu);
        menu.window.on_chosen(move |index| {
            let Some(menu) = menu_for_choice.upgrade() else {
                return;
            };
            menu.close();
            // Take the choices out first: the action may change the dock and open the menu again.
            let choices = menu.choices.take();
            if let Some(choice) = usize::try_from(index).ok().and_then(|index| choices.get(index)) {
                (choice.action)();
            }
        });

        Ok(menu)
    }

    pub fn apply_theme(&self, theme: &ThemeData) {
        self.window.global::<Theme>().set_data(theme.clone());
    }

    /// Opens the menu with its bottom-center at `anchor` (in physical pixels on the screen).
    pub fn open(&self, app_name: &str, choices: Vec<DockMenuChoice>, anchor: PhysicalPosition) {
        if choices.is_empty() {
            return;
        }
        let labels: Vec<slint::SharedString> = choices.iter().map(|choice| choice.label.as_str().into()).collect();
        self.window.set_app_name(app_name.into());
        self.window.set_choices(ModelRc::new(VecModel::from(labels)));
        *self.choices.borrow_mut() = choices;

        self.popup.open(self.window.window(), |size| {
            PhysicalPosition::new(anchor.x - size.width as i32 / 2, anchor.y - size.height as i32)
        });
    }

    pub fn is_open(&self) -> bool {
        self.popup.is_open()
    }

    pub fn close(&self) {
        self.popup.close(self.window.window());
    }
}
