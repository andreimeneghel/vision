//! The Dynamic Island at the top of the screen. Its look is in `ui/island.slint`; the
//! information it shows comes from `LiveData` (see `src/live_data.rs`).
//!
//! The island also receives files dragged onto it, for its Files tab (see `src/file_shelf.rs`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use anyhow::Result;
use slint::winit_030::winit::event::WindowEvent;
use slint::winit_030::{EventResult, WinitWindowAccessor};
use slint::{ComponentHandle, Image, ModelRc, VecModel};

use crate::file_shelf::{self, FileShelf};
use crate::overlay::{InteractiveArea, Overlay, ScreenEdge};
use crate::ui::{self, IslandWindow, ShelfFile, Theme, ThemeData};
use crate::windows_api::{clipboard, icons, shell};

/// Size of the file icons in the Files tab, in pixels.
const FILE_ICON_PIXEL_SIZE: u32 = 64;

pub struct Island {
    window: IslandWindow,
    overlay: Overlay,
    shelf: RefCell<FileShelf>,
    /// Icons already loaded, by file. `None` when Windows had no icon.
    file_icons: RefCell<HashMap<PathBuf, Option<Image>>>,
}

impl Island {
    pub fn new() -> Result<Rc<Self>> {
        let island = Rc::new(Self {
            window: IslandWindow::new()?,
            overlay: Overlay::new(ScreenEdge::Top),
            shelf: RefCell::default(),
            file_icons: RefCell::default(),
        });
        island.connect_file_shelf();
        Ok(island)
    }

    /// Receives files dropped on the island and connects the Files tab buttons.
    fn connect_file_shelf(self: &Rc<Self>) {
        let island = Rc::downgrade(self);
        self.window.window().on_winit_window_event(move |_, event| {
            if let Some(island) = island.upgrade() {
                match event {
                    WindowEvent::HoveredFile(_) => island.window.set_file_drag_over(true),
                    WindowEvent::HoveredFileCancelled => island.window.set_file_drag_over(false),
                    WindowEvent::DroppedFile(path) => {
                        island.window.set_file_drag_over(false);
                        island.shelf.borrow_mut().add(path.clone());
                        island.show_shelf();
                    }
                    _ => {}
                }
            }
            EventResult::Propagate
        });

        let with_file = |island: Weak<Self>, action: fn(&Path) -> Result<()>, what: &'static str| {
            move |index: i32| {
                let Some(island) = island.upgrade() else {
                    return;
                };
                let path = usize::try_from(index)
                    .ok()
                    .and_then(|index| island.shelf.borrow().get(index).map(Path::to_path_buf));
                if let Some(path) = path
                    && let Err(error) = action(&path)
                {
                    island.set_status(&format!("Could not {what}: {error:#}"));
                }
            }
        };
        self.window.on_open_shelf_file(with_file(
            Rc::downgrade(self),
            |path| shell::open(&path.to_string_lossy()),
            "open the file",
        ));
        self.window.on_show_shelf_file_in_folder(with_file(
            Rc::downgrade(self),
            shell::show_in_folder,
            "show the file",
        ));
        self.window.on_copy_shelf_file(with_file(
            Rc::downgrade(self),
            |path| {
                clipboard::write_files(&[path.to_path_buf()]);
                Ok(())
            },
            "copy the file",
        ));

        let island = Rc::downgrade(self);
        self.window.on_remove_shelf_file(move |index| {
            if let (Some(island), Ok(index)) = (island.upgrade(), usize::try_from(index)) {
                island.shelf.borrow_mut().remove(index);
                island.show_shelf();
            }
        });
        let island = Rc::downgrade(self);
        self.window.on_clear_shelf(move || {
            if let Some(island) = island.upgrade() {
                island.shelf.borrow_mut().clear();
                island.show_shelf();
            }
        });
    }

    fn show_shelf(&self) {
        let mut file_icons = self.file_icons.borrow_mut();
        let files: Vec<ShelfFile> = self
            .shelf
            .borrow()
            .files()
            .iter()
            .map(|path| {
                let icon = file_icons
                    .entry(path.clone())
                    .or_insert_with(|| {
                        icons::icon_for(&path.to_string_lossy(), FILE_ICON_PIXEL_SIZE)
                            .map(|pixels| ui::image_from_pixels(&pixels))
                    })
                    .clone();
                ShelfFile {
                    name: file_shelf::display_name(path).into(),
                    has_icon: icon.is_some(),
                    icon: icon.unwrap_or_default(),
                }
            })
            .collect();
        self.window.set_shelf_files(ModelRc::new(VecModel::from(files)));
    }

    pub fn window(&self) -> &IslandWindow {
        &self.window
    }

    pub fn show(&self) -> Result<()> {
        self.overlay.show(self.window.window())?;
        Ok(())
    }

    /// Drops the pill in from above the screen, after the opening card.
    pub fn arrive(&self) {
        self.window.set_arrived(true);
    }

    pub fn hide(&self) -> Result<()> {
        self.window.hide()?;
        Ok(())
    }

    pub fn apply_theme(&self, theme: &ThemeData) {
        self.window.global::<Theme>().set_data(theme.clone());
    }

    pub fn is_pinned(&self) -> bool {
        self.window.get_pinned()
    }

    pub fn set_pinned(&self, pinned: bool) {
        self.window.set_pinned(pinned);
    }

    /// Shows a short message in the expanded island, or clears it when `text` is empty.
    pub fn set_status(&self, text: &str) {
        self.window.set_status_text(text.into());
    }

    /// Called many times per second: expands the island while the mouse is over it (or while pinned).
    pub fn refresh(&self) {
        let interactive_area = InteractiveArea {
            x: self.window.get_interactive_x(),
            y: self.window.get_interactive_y(),
            width: self.window.get_interactive_width(),
            height: self.window.get_interactive_height(),
        };
        let mouse_is_over_island = self.overlay.refresh(self.window.window(), interactive_area).is_some();

        let should_expand = mouse_is_over_island || self.window.get_pinned();
        if self.window.get_expanded() != should_expand {
            self.window.set_expanded(should_expand);
        }
    }
}
