//! The list of installed apps that opens above the dock: from the dock's Apps button on Linux
//! (GNOME does not let other programs open its own app grid) and from "Add apps…" in the
//! dock's right-click menu, on every system. It is how apps are added to the dock without
//! dragging them: each app has a pin button.
//!
//! The look is in `ui/app_list.slint`. The apps come from `platform::apps`, read on a
//! background thread when Vision starts and again each time the list opens (so new apps
//! appear). Icons are read a few at a time after the list opens, so it opens at once even with
//! hundreds of apps.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use anyhow::Result;
use slint::{ComponentHandle, Model, PhysicalPosition, PhysicalSize, Timer, TimerMode, VecModel};

use crate::platform::apps::{self, InstalledApp};
use crate::platform::{cursor, icons, screen, shell};
use crate::popup::{self, PopupState};
use crate::ui::{self, AppListItem, AppListWindow, Theme, ThemeData};

/// Space between the list and the top of the dock, in logical pixels.
const SPACE_ABOVE_DOCK: f32 = 4.0;
/// Size of the icons read for the list, in pixels (shown at 30 logical pixels).
const ICON_PIXEL_SIZE: u32 = 64;
/// How many icons are read each time the timer fires (about 60 times per second).
const ICONS_PER_STEP: usize = 6;

/// What the dock does when an app's pin button is pressed: the app, and whether to pin it
/// (true) or take it out of the dock (false).
type PinChange = Box<dyn Fn(&InstalledApp, bool)>;

pub struct AppList {
    window: AppListWindow,
    popup: PopupState,
    rows: Rc<VecModel<AppListItem>>,
    /// Every installed app.
    all_apps: RefCell<Vec<InstalledApp>>,
    /// The apps being read on a background thread, until they arrive.
    apps_being_read: RefCell<Option<Receiver<Vec<InstalledApp>>>>,
    /// The apps that match the search, in the order of `rows`.
    shown_apps: RefCell<Vec<InstalledApp>>,
    search: RefCell<String>,
    /// Targets of the apps pinned to the dock, in lowercase.
    pinned_targets: RefCell<Vec<String>>,
    /// Icons already read, by target (`None`: the app has no icon).
    icons: RefCell<HashMap<String, Option<slint::Image>>>,
    icon_timer: Timer,
    on_pin_changed: RefCell<Option<PinChange>>,
    /// Where the list was opened: the x of the mouse and the top of the dock, in physical pixels.
    anchor: Cell<(i32, i32)>,
}

impl AppList {
    pub fn new() -> Result<Rc<Self>> {
        let rows: Rc<VecModel<AppListItem>> = Rc::default();
        let window = AppListWindow::new()?;
        window.set_apps(rows.clone().into());
        let app_list = Rc::new(Self {
            window,
            popup: PopupState::default(),
            rows,
            all_apps: RefCell::default(),
            apps_being_read: RefCell::default(),
            shown_apps: RefCell::default(),
            search: RefCell::default(),
            pinned_targets: RefCell::default(),
            icons: RefCell::default(),
            icon_timer: Timer::default(),
            on_pin_changed: RefCell::default(),
            anchor: Cell::new((0, 0)),
        });

        let weak = Rc::downgrade(&app_list);
        popup::close_when_focus_is_lost(app_list.window.window(), move || {
            if let Some(app_list) = weak.upgrade() {
                app_list.close();
            }
        });
        let weak = Rc::downgrade(&app_list);
        app_list.window.on_escape_pressed(move || {
            if let Some(app_list) = weak.upgrade() {
                app_list.close();
            }
        });
        let weak = Rc::downgrade(&app_list);
        app_list.window.on_search_changed(move |search| {
            if let Some(app_list) = weak.upgrade() {
                *app_list.search.borrow_mut() = search.to_string();
                app_list.show_matching_apps();
            }
        });
        let weak = Rc::downgrade(&app_list);
        app_list.window.on_open_app(move |index| {
            if let Some(app_list) = weak.upgrade() {
                app_list.open_app(index as usize);
            }
        });
        let weak = Rc::downgrade(&app_list);
        app_list.window.on_toggle_pin(move |index| {
            if let Some(app_list) = weak.upgrade() {
                app_list.toggle_pin(index as usize);
            }
        });
        app_list.start_reading_apps();
        Ok(app_list)
    }

    pub fn apply_theme(&self, theme: &ThemeData) {
        self.window.global::<Theme>().set_data(theme.clone());
    }

    /// What to do when an app's pin button is pressed (the dock changes its items).
    pub fn on_pin_changed(&self, change: impl Fn(&InstalledApp, bool) + 'static) {
        *self.on_pin_changed.borrow_mut() = Some(Box::new(change));
    }

    /// Opens the list above the dock, at the mouse. `pinned_targets` are the dock's pinned
    /// apps; `dock_top` is the top of the dock in physical pixels. Opening it again closes it.
    pub fn toggle(self: &Rc<Self>, pinned_targets: &[String], dock_top: i32) {
        if self.popup.is_open() || self.popup.just_closed() {
            self.close();
            return;
        }
        // The first time, the apps may still be on their way: wait for them.
        let still_reading = self.all_apps.borrow().is_empty();
        self.take_apps_read(still_reading);
        let anchor_x = match (cursor::cursor_position(), screen::active_screen_work_area()) {
            (Some(cursor), _) => cursor.x,
            (None, Some(work_area)) => work_area.left + work_area.width() / 2,
            (None, None) => 0,
        };
        self.anchor.set((anchor_x, dock_top));
        self.search.borrow_mut().clear();
        self.set_pinned(pinned_targets);
        self.window.invoke_start();
        self.popup.open(self.window.window(), |size| self.place(size));
        self.read_icons_in_the_background();
        // Read again for next time, in case apps were installed or removed.
        self.start_reading_apps();
    }

    fn start_reading_apps(&self) {
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            // Ignoring the error is fine: it only fails if Vision is closing.
            let _ = sender.send(apps::installed_apps());
        });
        *self.apps_being_read.borrow_mut() = Some(receiver);
    }

    /// Uses the apps read on the background thread, if they arrived (or, with `wait`, once they
    /// arrive). Returns true when they arrived.
    fn take_apps_read(&self, wait: bool) -> bool {
        let Some(receiver) = self.apps_being_read.borrow_mut().take() else {
            return false;
        };
        let apps = if wait {
            receiver.recv().ok()
        } else {
            receiver.try_recv().ok()
        };
        match apps {
            Some(apps) => {
                *self.all_apps.borrow_mut() = apps;
                true
            }
            None => {
                // Not there yet: keep waiting for them.
                if !wait {
                    *self.apps_being_read.borrow_mut() = Some(receiver);
                }
                false
            }
        }
    }

    /// Updates the pin buttons after the dock changed.
    pub fn set_pinned(&self, pinned_targets: &[String]) {
        *self.pinned_targets.borrow_mut() = pinned_targets.iter().map(|target| target.to_lowercase()).collect();
        self.show_matching_apps();
    }

    pub fn is_open(&self) -> bool {
        self.popup.is_open()
    }

    pub fn close(&self) {
        self.icon_timer.stop();
        self.popup.close(self.window.window());
    }

    fn open_app(&self, index: usize) {
        let Some(app) = self.shown_apps.borrow().get(index).cloned() else {
            return;
        };
        self.close();
        if let Err(error) = shell::open(&app.target) {
            eprintln!("Could not open {}: {error:#}", app.name);
        }
    }

    fn toggle_pin(&self, index: usize) {
        let Some(app) = self.shown_apps.borrow().get(index).cloned() else {
            return;
        };
        let pin = !self.is_pinned(&app);
        if let Some(change) = self.on_pin_changed.borrow().as_ref() {
            change(&app, pin);
        }
    }

    fn is_pinned(&self, app: &InstalledApp) -> bool {
        self.pinned_targets.borrow().contains(&app.target.to_lowercase())
    }

    /// Shows the apps whose name contains the search, ignoring case.
    fn show_matching_apps(&self) {
        let search = self.search.borrow().to_lowercase();
        let shown: Vec<InstalledApp> = self
            .all_apps
            .borrow()
            .iter()
            .filter(|app| app.name.to_lowercase().contains(search.trim()))
            .cloned()
            .collect();
        let rows: Vec<AppListItem> = shown.iter().map(|app| self.row_for(app)).collect();
        *self.shown_apps.borrow_mut() = shown;
        self.rows.set_vec(rows);
    }

    fn row_for(&self, app: &InstalledApp) -> AppListItem {
        let icon = self.icons.borrow().get(&app.target).cloned().flatten();
        AppListItem {
            name: app.name.as_str().into(),
            has_icon: icon.is_some(),
            icon: icon.unwrap_or_default(),
            letter: app
                .name
                .chars()
                .next()
                .map(|letter| letter.to_uppercase().to_string())
                .unwrap_or_default()
                .into(),
            pinned: self.is_pinned(app),
        }
    }

    /// Reads the icons that are missing, a few at a time, and shows each as it arrives.
    fn read_icons_in_the_background(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.icon_timer
            .start(TimerMode::Repeated, Duration::from_millis(16), move || {
                let Some(app_list) = weak.upgrade() else {
                    return;
                };
                let missing: Vec<String> = app_list
                    .all_apps
                    .borrow()
                    .iter()
                    .map(|app| app.target.clone())
                    .filter(|target| !app_list.icons.borrow().contains_key(target))
                    .take(ICONS_PER_STEP)
                    .collect();
                if missing.is_empty() {
                    app_list.icon_timer.stop();
                    return;
                }
                for target in missing {
                    let icon = icons::icon_for(&target, ICON_PIXEL_SIZE).map(|pixels| ui::image_from_pixels(&pixels));
                    app_list.icons.borrow_mut().insert(target, icon);
                }
                app_list.show_new_icons();
            });
    }

    /// Updates the rows whose icon was just read (only those, so the list does not jump).
    fn show_new_icons(&self) {
        let shown = self.shown_apps.borrow();
        for (index, app) in shown.iter().enumerate() {
            let has_icon_now = self.icons.borrow().get(&app.target).is_some_and(Option::is_some);
            if has_icon_now && self.rows.row_data(index).is_some_and(|row| !row.has_icon) {
                self.rows.set_row_data(index, self.row_for(app));
            }
        }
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
