//! The list of installed apps that opens above the dock: from the dock's Apps button on Linux
//! (GNOME does not let other programs open its own app grid) and from "Add apps…" in the
//! dock's right-click menu, on every system. It is how apps are added to the dock without
//! dragging them: each app has a pin button.
//!
//! The look is in `ui/app_list.slint`. The apps and their icons are read by a helper process
//! (`src/app_reader.rs`, to keep Vision's memory low), on a background thread when Vision
//! starts and again each time the list opens, so new apps appear.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use anyhow::Result;
use slint::{ComponentHandle, PhysicalPosition, PhysicalSize, Timer, TimerMode, VecModel};

use crate::app_reader::{self, AppWithIcon};
use crate::platform::apps::{self, InstalledApp};
use crate::platform::{cursor, screen, shell};
use crate::popup::{self, PopupState};
use crate::ui::{self, AppListItem, AppListWindow, Theme, ThemeData};

/// Space between the list and the top of the dock, in logical pixels.
const SPACE_ABOVE_DOCK: f32 = 4.0;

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
    apps_being_read: RefCell<Option<Receiver<Vec<AppWithIcon>>>>,
    /// The apps that match the search, in the order of `rows`.
    shown_apps: RefCell<Vec<InstalledApp>>,
    search: RefCell<String>,
    /// Targets of the apps pinned to the dock, in lowercase.
    pinned_targets: RefCell<Vec<String>>,
    /// The apps' icons, by target (apps without an icon are missing).
    icons: RefCell<HashMap<String, slint::Image>>,
    /// While the list is open before the apps arrived: checks for them.
    arrival_timer: Timer,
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
            arrival_timer: Timer::default(),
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
        self.take_apps_read();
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
        if self.all_apps.borrow().is_empty() {
            // The first time, the apps may still be on their way: show them when they arrive.
            self.show_apps_when_they_arrive();
        } else {
            // Read again for next time, in case apps were installed or removed.
            self.start_reading_apps();
        }
    }

    fn start_reading_apps(&self) {
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let apps = app_reader::read_apps().unwrap_or_else(|error| {
                // Without the helper, the apps are still listed, with letters for icons.
                eprintln!("Could not read the apps in a helper process: {error:#}");
                apps::installed_apps()
                    .into_iter()
                    .map(|app| AppWithIcon { app, icon: None })
                    .collect()
            });
            // Ignoring the error is fine: it only fails if Vision is closing.
            let _ = sender.send(apps);
        });
        *self.apps_being_read.borrow_mut() = Some(receiver);
    }

    fn show_apps_when_they_arrive(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.arrival_timer
            .start(TimerMode::Repeated, Duration::from_millis(100), move || {
                let Some(app_list) = weak.upgrade() else {
                    return;
                };
                if app_list.take_apps_read() {
                    app_list.arrival_timer.stop();
                    app_list.show_matching_apps();
                }
            });
    }

    /// Uses the apps read on the background thread, if they arrived. Returns true when they did.
    fn take_apps_read(&self) -> bool {
        let Some(receiver) = self.apps_being_read.borrow_mut().take() else {
            return false;
        };
        match receiver.try_recv().ok() {
            Some(apps) => {
                let mut icons = HashMap::new();
                let mut all_apps = Vec::with_capacity(apps.len());
                for AppWithIcon { app, icon } in apps {
                    if let Some(pixels) = icon {
                        icons.insert(app.target.clone(), ui::image_from_pixels(&pixels));
                    }
                    all_apps.push(app);
                }
                *self.icons.borrow_mut() = icons;
                *self.all_apps.borrow_mut() = all_apps;
                true
            }
            None => {
                // Not there yet: keep waiting for them.
                *self.apps_being_read.borrow_mut() = Some(receiver);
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
        self.arrival_timer.stop();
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
        let icon = self.icons.borrow().get(&app.target).cloned();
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
