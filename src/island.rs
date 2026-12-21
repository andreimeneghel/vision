//! The Dynamic Island at the top of the screen. Its look is in `ui/island.slint`; the
//! information it shows comes from `LiveData` (see `src/live_data.rs`).
//!
//! The island also receives files dragged onto it, for its Files tab (see `src/file_shelf.rs`).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use anyhow::Result;
use slint::{ComponentHandle, Image, ModelRc, VecModel};

use crate::auto_hide::{AutoHide, Surroundings};
use crate::file_shelf::{self, FileShelf};
use crate::overlay::{InteractiveArea, Overlay, ScreenEdge};
use crate::platform::file_drop::{self, FileDrop};
use crate::platform::{clipboard, cursor, icons, screen, shell};
use crate::ui::{self, ClaudeActivity, IslandWindow, LiveData, ShelfFile, Theme, ThemeData};

/// Size of the file icons in the Files tab, in pixels.
const FILE_ICON_PIXEL_SIZE: u32 = 64;
/// How close to the top of the screen the mouse must be to bring a hidden island back, in
/// physical pixels.
const SCREEN_TOP_EDGE: i32 = 2;
/// How long the island stays in view after the opening card, before auto-hide may take it away.
const SHOWN_AFTER_ARRIVING: Duration = Duration::from_secs(3);
/// How long the new song is shown after the music changes.
const TRACK_ANNOUNCEMENT_TIME: Duration = Duration::from_secs(4);

pub struct Island {
    window: IslandWindow,
    overlay: Overlay,
    shelf: RefCell<FileShelf>,
    /// Icons already loaded, by file. `None` when Windows had no icon.
    file_icons: RefCell<HashMap<PathBuf, Option<Image>>>,
    auto_hide: RefCell<AutoHide>,
    /// False until the opening card is gone (see `splash.rs`); the pill waits above the screen.
    arrived: Cell<bool>,
    /// The song last seen (title and artist), to notice when it changes.
    last_track: RefCell<Option<(String, String)>>,
    /// Until when the new song is shown, after it changed.
    announce_track_until: Cell<Option<Instant>>,
}

thread_local! {
    /// The new version the user answered "Later" to: not announced again until Vision restarts.
    static UPDATE_PUT_OFF: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Brings the island down to say a newer Vision is here, with "Later" and "Restart" (when
/// `ready`, it is installed) or "Install". It stays until the user answers, once per version.
/// Takes the window, not the [`Island`], so the updater's thread can reach it.
pub fn announce_update(window: &IslandWindow, version: &str, ready: bool) {
    if UPDATE_PUT_OFF.with_borrow(|put_off| put_off.as_deref() == Some(version)) {
        return;
    }
    window.set_update_notice(version.into());
    window.set_update_notice_ready(ready);
}

impl Island {
    pub fn new() -> Result<Rc<Self>> {
        let island = Rc::new(Self {
            window: IslandWindow::new()?,
            overlay: Overlay::new(ScreenEdge::Top),
            shelf: RefCell::new(FileShelf::load()),
            file_icons: RefCell::default(),
            auto_hide: RefCell::new(AutoHide::new(Instant::now())),
            arrived: Cell::new(false),
            last_track: RefCell::default(),
            announce_track_until: Cell::new(None),
        });
        island.connect_file_shelf();
        Ok(island)
    }

    /// Receives files dropped on the island and connects the Files tab buttons.
    fn connect_file_shelf(self: &Rc<Self>) {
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

    /// Saves the Files tab's list and shows it.
    fn show_shelf(&self) {
        self.shelf.borrow().save();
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

    pub fn show(self: &Rc<Self>) -> Result<()> {
        self.overlay.show(self.window.window())?;
        // The native window exists once shown.
        let island = Rc::downgrade(self);
        file_drop::receive_files(self.window.window(), move |drop| {
            if let Some(island) = island.upgrade() {
                island.receive_files(drop);
            }
        });
        Ok(())
    }

    /// Files dropped on the island go to its Files tab.
    fn receive_files(&self, drop: FileDrop) {
        match drop {
            FileDrop::Hovered => self.window.set_file_drag_over(true),
            FileDrop::Cancelled => self.window.set_file_drag_over(false),
            FileDrop::Dropped(files) => {
                self.window.set_file_drag_over(false);
                for file in files {
                    self.shelf.borrow_mut().add(file);
                }
                self.show_shelf();
            }
        }
    }

    /// Drops the pill in from above the screen, after the opening card.
    pub fn arrive(&self) {
        self.auto_hide
            .borrow_mut()
            .show_for(SHOWN_AFTER_ARRIVING, Instant::now());
        self.arrived.set(true);
    }

    /// Turns auto-hide on or off (the `auto_hide_island` setting).
    pub fn set_auto_hide(&self, enabled: bool) {
        self.auto_hide.borrow_mut().set_enabled(enabled, Instant::now());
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

    /// Takes the update notice away. With `put_off` ("Later"), this version is not announced again.
    pub fn end_update_notice(&self, put_off: bool) {
        if put_off {
            UPDATE_PUT_OFF.set(Some(self.window.get_update_notice().to_string()));
        }
        self.window.set_update_notice("".into());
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

        let live_data = self.window.global::<LiveData>();
        let announcing_track = self.announce_new_track(&live_data, mouse_is_over_island);
        let announcing_update = !self.window.get_update_notice().is_empty();
        let claude_needs_the_user =
            live_data.get_has_claude_headline() && live_data.get_claude_headline() == ClaudeActivity::WaitingForYou;
        let surroundings = Surroundings {
            pointer_on_window: mouse_is_over_island,
            pointer_at_screen_edge: self.pointer_at_screen_top_above_island(),
            in_use: self.window.get_pinned()
                || self.window.get_claude_details_open()
                || self.window.get_file_drag_over()
                || claude_needs_the_user
                || announcing_track
                || announcing_update,
        };
        let hidden = self.auto_hide.borrow_mut().update(surroundings, Instant::now());
        let in_view = self.arrived.get() && !hidden;
        if self.window.get_in_view() != in_view {
            self.window.set_in_view(in_view);
        }

        // While a new song or a new version is shown, the mouse over it uses its buttons instead of
        // opening the panel.
        // The detailed Claude panel keeps the island open until it is closed.
        let should_expand = in_view
            && (self.window.get_pinned()
                || self.window.get_claude_details_open()
                || (mouse_is_over_island && !announcing_track && !announcing_update));
        if self.window.get_expanded() != should_expand {
            self.window.set_expanded(should_expand);
        }
    }

    /// Shows the new song for a few seconds when the music changes (also when the island is
    /// hidden by auto-hide: it comes down for it). Returns whether the song is being shown.
    fn announce_new_track(&self, live_data: &LiveData, mouse_is_over_island: bool) -> bool {
        let media = live_data.get_media();
        let track = media
            .available
            .then(|| (media.title.to_string(), media.artist.to_string()));
        let previous_track = self.last_track.replace(track.clone());
        // Not when Vision starts (the first song seen is not a change), nor when music stops.
        let song_changed = track.is_some() && previous_track.is_some() && track != previous_track;
        let now = Instant::now();
        if song_changed && self.arrived.get() {
            self.announce_track_until.set(Some(now + TRACK_ANNOUNCEMENT_TIME));
        }
        // Keep it while the mouse is on it, so the buttons can be used.
        if mouse_is_over_island && self.window.get_announcing_track() {
            self.announce_track_until.set(Some(now + TRACK_ANNOUNCEMENT_TIME / 2));
        }
        let announcing = self.announce_track_until.get().is_some_and(|until| now < until);
        if self.window.get_announcing_track() != announcing {
            self.window.set_announcing_track(announcing);
        }
        announcing
    }

    /// Whether the mouse touches the top edge of the screen, within the width of the pill.
    fn pointer_at_screen_top_above_island(&self) -> bool {
        let (Some(cursor), Some(work_area)) = (cursor::cursor_position(), screen::active_screen_work_area()) else {
            return false;
        };
        let window = self.window.window();
        let scale_factor = window.scale_factor();
        let pill_left = window.position().x as f32 + self.window.get_interactive_x() * scale_factor;
        let pill_right = pill_left + self.window.get_interactive_width() * scale_factor;
        let cursor_x = cursor.x as f32;
        cursor.y <= work_area.top + SCREEN_TOP_EDGE && cursor_x >= pill_left && cursor_x < pill_right
    }
}
