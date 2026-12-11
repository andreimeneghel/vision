//! The menu that opens above a dock icon on right-click. Its look is in `ui/dock_menu.slint`.
//!
//! Whoever opens it gives the choices, each with what to do when it is picked.

use std::cell::RefCell;
use std::rc::Rc;

use anyhow::Result;
use slint::{ComponentHandle, ModelRc, PhysicalPosition, VecModel};

use crate::popup::{self, PopupState};
use crate::ui::{DockMenuItem, DockMenuWindow, Theme, ThemeData};

/// One line of the menu: its icon, its text and what happens when it is picked.
pub struct DockMenuChoice {
    /// A character of Vision's icon font (see `FluentIcon` in `ui/components.slint`).
    pub glyph: &'static str,
    pub label: String,
    /// Shown in red: for what cannot be undone.
    pub danger: bool,
    pub action: Box<dyn Fn()>,
}

impl DockMenuChoice {
    pub fn new(glyph: &'static str, label: String, action: impl Fn() + 'static) -> Self {
        Self {
            glyph,
            label,
            danger: false,
            action: Box::new(action),
        }
    }
}

/// Choices that belong together. Groups are separated by a line; empty groups are left out.
pub struct DockMenuGroup {
    /// A small title above the group, if any.
    pub title: Option<String>,
    pub choices: Vec<DockMenuChoice>,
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
    pub fn open(&self, app_name: &str, groups: Vec<DockMenuGroup>, anchor: PhysicalPosition) {
        let mut items: Vec<DockMenuItem> = Vec::new();
        let mut choices: Vec<DockMenuChoice> = Vec::new();
        for group in groups.into_iter().filter(|group| !group.choices.is_empty()) {
            for (index, choice) in group.choices.into_iter().enumerate() {
                let first_of_group = index == 0;
                items.push(DockMenuItem {
                    glyph: choice.glyph.into(),
                    label: choice.label.as_str().into(),
                    group_title: if first_of_group {
                        group.title.as_deref().unwrap_or_default().into()
                    } else {
                        Default::default()
                    },
                    // The first group needs no line: the app's name is above it.
                    starts_group: first_of_group && !choices.is_empty(),
                    danger: choice.danger,
                });
                choices.push(choice);
            }
        }
        if choices.is_empty() {
            return;
        }
        self.window.set_app_name(app_name.into());
        self.window.set_choices(ModelRc::new(VecModel::from(items)));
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
