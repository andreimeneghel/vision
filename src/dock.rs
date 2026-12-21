//! The dock at the bottom of the screen. Its look is in `ui/dock.slint` and
//! `ui/dock_widgets.slint`.
//!
//! This file decides what is in the dock: the items from the settings, plus the apps that
//! are open, and what happens when an icon is clicked, dragged or right-clicked. Changes the
//! user makes with the mouse (moving, pinning, unpinning) are saved to `config.toml`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use anyhow::Result;
use slint::{ComponentHandle, Model, PhysicalPosition, VecModel};

use crate::app_list::AppList;
use crate::auto_hide::{AutoHide, Surroundings};
use crate::dock_menu::{DockMenu, DockMenuChoice, DockMenuGroup};
use crate::language::tr;
use crate::overlay::{InteractiveArea, Overlay, ScreenEdge};
use crate::platform::app_badges::{AppBadges, Badge};
use crate::platform::apps::InstalledApp;
use crate::platform::file_drop::{self, FileDrop};
#[cfg(windows)]
use crate::platform::keyboard;
use crate::platform::running_apps::{self, RunningApp};
use crate::platform::{cursor, icons, screen, shell, system};
use crate::settings::{self, DockItemSettings};
use crate::ui::{self, DockItem, DockItemKind, DockWindow, Theme, ThemeData};
use crate::widget_catalog;
use crate::widget_gallery::WidgetGallery;
use crate::window_previews::{Hover, WindowPreviews};

/// Value of `pointer-x` meaning "the mouse is not over the dock" (see `ui/dock.slint`).
const POINTER_OUTSIDE: f32 = -10000.0;
/// Value of `drop-indicator-x` meaning "nothing is being dragged".
const NO_DROP_INDICATOR: f32 = -1.0;
/// How close to the bottom of the screen the mouse must be to bring a hidden dock back, in
/// physical pixels. Small, so the dock does not pop up while using the bottom of other windows.
const SCREEN_BOTTOM_EDGE: i32 = 2;
/// Size of the icons we ask the system for, in pixels. Bigger than the magnified icon so it stays
/// sharp on high-DPI screens.
const ICON_PIXEL_SIZE: u32 = 128;
/// Distance between the mouse and the bottom of the right-click menu, in logical pixels.
const MENU_SPACE_ABOVE_MOUSE: f32 = 44.0;

/// What clicking an item does.
#[derive(Clone, Debug)]
enum ClickAction {
    /// A pinned item: bring its window to the front if it is open, otherwise open it.
    OpenOrActivate {
        target: String,
        running: Option<RunningApp>,
    },
    /// An open app that is not pinned.
    Activate(RunningApp),
    /// Widgets handle their own clicks.
    Nothing,
}

/// What the dock knows about one row, besides what it shows.
#[derive(Clone, Debug)]
struct RowInfo {
    action: ClickAction,
    /// The settings item the row comes from. Open apps that are not pinned all come from the
    /// `running-apps` item.
    settings_index: usize,
    source: RowSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowSource {
    /// An app, file or folder from the settings.
    PinnedApp,
    /// An open app that is not pinned.
    OpenApp,
    /// A widget (music, weather, Start button...) from the settings.
    Widget,
}

pub struct Dock {
    window: DockWindow,
    overlay: Overlay,
    menu: Rc<DockMenu>,
    /// Live pictures of an app's windows, shown while the mouse rests on its icon.
    previews: Rc<WindowPreviews>,
    /// Every installed app, to open one or pin it (see `app_list.rs`).
    app_list: Rc<AppList>,
    /// Adds, removes and orders the widgets (see `widget_gallery.rs`).
    widget_gallery: Rc<WidgetGallery>,
    state: RefCell<DockState>,
    /// The rows shown by the user interface. Updated in place so unchanged items keep their animations.
    rows: Rc<VecModel<DockItem>>,
    /// True while files are dragged over the dock from File Explorer.
    files_dragged_over: std::cell::Cell<bool>,
    auto_hide: RefCell<AutoHide>,
    /// False until the opening card is gone (see `splash.rs`); the dock waits below the screen.
    arrived: std::cell::Cell<bool>,
    report_error: Box<dyn Fn(&str)>,
}

/// Everything the dock remembers between updates.
#[derive(Default)]
struct DockState {
    configured_items: Vec<DockItemSettings>,
    running_apps: Vec<RunningApp>,
    /// The badges apps put on their taskbar buttons (unread messages), shown on their icons.
    badges: AppBadges,
    /// True when the tray widget holds a battery and the notification bell side by side, so it
    /// needs more room.
    wide_tray: bool,
    /// One entry per row, in the same order as the rows.
    row_infos: Vec<RowInfo>,
    icon_size: f32,
    icon_spacing: f32,
    /// Icons already read from Windows, by target or program path. `None` means "Windows has none".
    icon_cache: HashMap<String, Option<slint::Image>>,
}

impl Dock {
    /// `report_error` is called with a readable message when something the user asked for fails.
    pub fn new(report_error: impl Fn(&str) + 'static) -> Result<Rc<Self>> {
        let window = DockWindow::new()?;
        let rows: Rc<VecModel<DockItem>> = Rc::default();
        window.set_items(rows.clone().into());
        window.set_start_button_is_app_grid(cfg!(target_os = "linux"));

        let dock = Rc::new(Self {
            window,
            overlay: Overlay::new(ScreenEdge::Bottom),
            menu: DockMenu::new()?,
            previews: WindowPreviews::new()?,
            app_list: AppList::new()?,
            widget_gallery: WidgetGallery::new()?,
            state: RefCell::new(DockState {
                wide_tray: cfg!(windows) && system::battery().is_some(),
                ..Default::default()
            }),
            rows,
            files_dragged_over: std::cell::Cell::new(false),
            auto_hide: RefCell::new(AutoHide::new(Instant::now())),
            arrived: std::cell::Cell::new(false),
            report_error: Box::new(report_error),
        });
        dock.connect_mouse_actions();
        dock.connect_app_list();
        dock.connect_widget_gallery();
        // Clicking an open app's icon minimizes it when it was in front.
        #[cfg(windows)]
        running_apps::track_foreground_window();
        Ok(dock)
    }

    fn connect_mouse_actions(self: &Rc<Self>) {
        let dock = Rc::downgrade(self);
        self.window.on_item_clicked(move |row| {
            if let (Some(dock), Ok(row)) = (dock.upgrade(), usize::try_from(row)) {
                dock.click(row);
            }
        });

        let dock = Rc::downgrade(self);
        self.window.on_item_right_clicked(move |row| {
            if let (Some(dock), Ok(row)) = (dock.upgrade(), usize::try_from(row)) {
                dock.open_menu(row);
            }
        });

        let dock = Rc::downgrade(self);
        self.window.on_item_drag_ended(move |row| {
            if let (Some(dock), Ok(row)) = (dock.upgrade(), usize::try_from(row)) {
                dock.window.set_dragged_row(-1);
                dock.drop_row_at_pointer(row);
            }
        });
    }

    pub fn window(&self) -> &DockWindow {
        &self.window
    }

    pub fn show(self: &Rc<Self>) -> Result<()> {
        self.overlay.show(self.window.window())?;
        // Files and programs dragged from File Explorer are pinned where they are dropped. The
        // native window exists once shown.
        let dock = Rc::downgrade(self);
        file_drop::receive_files(self.window.window(), move |drop| {
            let Some(dock) = dock.upgrade() else {
                return;
            };
            match drop {
                FileDrop::Hovered => dock.files_dragged_over.set(true),
                FileDrop::Cancelled => dock.files_dragged_over.set(false),
                FileDrop::Dropped(files) => {
                    dock.files_dragged_over.set(false);
                    for file in files {
                        dock.pin_file_at_pointer(&file);
                    }
                }
            }
        });
        Ok(())
    }

    pub fn hide(&self) -> Result<()> {
        self.window.hide()?;
        Ok(())
    }

    pub fn apply_theme(&self, theme: &ThemeData) {
        self.window.global::<Theme>().set_data(theme.clone());
        self.menu.apply_theme(theme);
        self.previews.window().global::<Theme>().set_data(theme.clone());
        self.app_list.apply_theme(theme);
        self.widget_gallery.apply_theme(theme);
        {
            let mut state = self.state.borrow_mut();
            state.icon_size = theme.dock_icon_size;
            state.icon_spacing = theme.dock_icon_spacing;
        }
        self.rebuild();
    }

    pub fn set_items(&self, items: &[DockItemSettings]) {
        self.state.borrow_mut().configured_items = items.to_vec();
        self.widget_gallery.set_items(items);
        crate::widgets_time::configure(&self.window, items);
        self.rebuild();
    }

    /// Called about once per second: updates the open apps and their dots.
    pub fn update_running_apps(&self) {
        let mut running_apps = running_apps::running_apps();
        // Windows lists them front-most first; keep each app where it was, so clicking one does
        // not move it. Newly opened apps go after the others.
        {
            let state = self.state.borrow();
            running_apps.sort_by_key(|app| {
                let target = app.pin_target();
                state
                    .running_apps
                    .iter()
                    .position(|known| known.pin_target() == target)
                    .unwrap_or(usize::MAX)
            });
        }
        if self.state.borrow().running_apps == running_apps {
            return;
        }
        self.state.borrow_mut().running_apps = running_apps;
        self.rebuild();
    }

    /// Shows the badges apps put on their taskbar buttons as red badges on their icons.
    pub fn show_badges(&self, badges: AppBadges) {
        if self.state.borrow().badges == badges {
            return;
        }
        self.state.borrow_mut().badges = badges;
        self.rebuild();
    }

    /// Called many times per second: tells the dock where the mouse is, for the magnification
    /// effect and for the line that shows where a dragged item would land.
    pub fn refresh(&self) {
        let interactive_area = InteractiveArea {
            x: self.window.get_interactive_x(),
            y: self.window.get_interactive_y(),
            width: self.window.get_interactive_width(),
            height: self.window.get_interactive_height(),
        };
        let cursor_in_dock = self.overlay.refresh(self.window.window(), interactive_area);
        let pointer_x = match cursor_in_dock {
            Some(cursor_in_window) => cursor_in_window.x,
            None => POINTER_OUTSIDE,
        };
        if self.window.get_pointer_x() != pointer_x {
            self.window.set_pointer_x(pointer_x);
        }

        let something_is_dragged = self.window.get_dragged_row() >= 0 || self.files_dragged_over.get();
        let indicator_x = if something_is_dragged && pointer_x != POINTER_OUTSIDE {
            let rows: Vec<DockItem> = self.rows.iter().collect();
            let gap = insertion_row(&rows, self.pointer_from_items_left());
            drop_indicator_x(&rows, gap, self.state.borrow().icon_spacing)
        } else {
            NO_DROP_INDICATOR
        };
        if self.window.get_drop_indicator_x() != indicator_x {
            self.window.set_drop_indicator_x(indicator_x);
        }

        let hover = if something_is_dragged || self.menu.is_open() {
            None
        } else {
            self.open_app_under_pointer()
        };
        self.previews.update(hover);

        let surroundings = Surroundings {
            pointer_on_window: cursor_in_dock.is_some(),
            pointer_at_screen_edge: self.pointer_at_screen_bottom_below_dock(),
            in_use: something_is_dragged || self.menu.is_open() || self.previews.is_open(),
        };
        let slid_away = !self.arrived.get() || self.auto_hide.borrow_mut().update(surroundings, Instant::now());
        if self.window.get_slid_away() != slid_away {
            self.window.set_slid_away(slid_away);
        }
    }

    /// True while the user is doing something with the dock: dragging, a menu or previews open.
    pub fn is_in_use(&self) -> bool {
        self.window.get_dragged_row() >= 0
            || self.files_dragged_over.get()
            || self.menu.is_open()
            || self.previews.is_open()
            || self.app_list.is_open()
            || self.widget_gallery.is_open()
    }

    /// Opens (or closes) the list of installed apps above the dock.
    pub fn toggle_app_list(&self) {
        self.app_list.toggle(&self.pinned_targets(), self.top());
    }

    /// Opens (or closes) the widget gallery above the dock: at the mouse, or in the middle of
    /// the screen when `centered` (asked for from the tray menu).
    pub fn toggle_widget_gallery(&self, centered: bool) {
        self.widget_gallery.toggle(self.top(), centered);
    }

    /// The gallery's buttons add, remove and move widgets in the dock.
    fn connect_widget_gallery(self: &Rc<Self>) {
        let dock = Rc::downgrade(self);
        self.widget_gallery.on_toggle(move |widget| {
            if let Some(dock) = dock.upgrade() {
                dock.change_items(|items| widget_catalog::toggle_widget(items, widget));
            }
        });
        let dock = Rc::downgrade(self);
        self.widget_gallery.on_move(move |widget, to_the_right| {
            if let Some(dock) = dock.upgrade() {
                let visible: Vec<DockItemSettings> =
                    widget_catalog::catalog().into_iter().map(|info| info.kind).collect();
                dock.change_items(|items| widget_catalog::move_widget(items, widget, to_the_right, &visible));
            }
        });
    }

    /// The targets of the apps pinned to the dock.
    fn pinned_targets(&self) -> Vec<String> {
        self.state
            .borrow()
            .configured_items
            .iter()
            .filter_map(|item| match item {
                DockItemSettings::App { target, .. } => Some(target.clone()),
                _ => None,
            })
            .collect()
    }

    /// The Start button: the Windows Start menu, or on Linux Vision's app list (GNOME does not
    /// let other programs open its own app grid). The app list's pin buttons change the dock.
    fn connect_app_list(self: &Rc<Self>) {
        #[cfg(windows)]
        self.window.on_start_button_clicked(keyboard::open_start_menu);
        #[cfg(target_os = "linux")]
        {
            let dock = Rc::downgrade(self);
            self.window.on_start_button_clicked(move || {
                if let Some(dock) = dock.upgrade() {
                    dock.toggle_app_list();
                }
            });
        }
        let dock = Rc::downgrade(self);
        self.app_list.on_pin_changed(move |app, pin| {
            if let Some(dock) = dock.upgrade() {
                dock.change_items(|items| pin_or_unpin(items, app, pin));
                dock.app_list.set_pinned(&dock.pinned_targets());
            }
        });
    }

    /// Pins the files asked for with "Pin to Vision Dock" (see pin_requests.rs), after the
    /// pinned apps. Files already in the dock stay where they are.
    pub fn pin_requested_files(&self) {
        let files = crate::pin_requests::take();
        if files.is_empty() {
            return;
        }
        self.change_items(|items| {
            for file in files {
                // A folder keeps its whole name ("My.Project"); a drive ("C:\") has none, so it
                // is named by its path.
                let name_part = if file.is_dir() {
                    file.file_name()
                } else {
                    file.file_stem()
                };
                let app = InstalledApp {
                    name: name_part
                        .map_or_else(
                            || std::borrow::Cow::Owned(file.to_string_lossy().trim_end_matches('\\').to_owned()),
                            |name| name.to_string_lossy(),
                        )
                        .into_owned(),
                    target: file.to_string_lossy().into_owned(),
                };
                let already_pinned = items.iter().any(|item| {
                    matches!(item, DockItemSettings::App { target, .. } if target.eq_ignore_ascii_case(&app.target))
                });
                if !already_pinned {
                    pin_or_unpin(items, &app, true);
                }
            }
        });
        self.app_list.set_pinned(&self.pinned_targets());
    }

    /// The top of the dock bar on the screen, in physical pixels (panels open above it).
    pub fn top(&self) -> i32 {
        let window = self.window.window();
        window.position().y + (self.window.get_interactive_y() * window.scale_factor()) as i32
    }

    /// Slides the dock up from below the screen, and keeps it there for a moment before
    /// auto-hide may take it away.
    pub fn arrive(&self) {
        const SHOWN_AFTER_ARRIVING: std::time::Duration = std::time::Duration::from_secs(3);
        self.auto_hide
            .borrow_mut()
            .show_for(SHOWN_AFTER_ARRIVING, Instant::now());
        self.arrived.set(true);
    }

    /// Turns auto-hide on or off (the `auto_hide_dock` setting).
    pub fn set_auto_hide(&self, enabled: bool) {
        self.auto_hide.borrow_mut().set_enabled(enabled, Instant::now());
    }

    /// Whether the mouse touches the bottom edge of the screen, within the width of the dock.
    fn pointer_at_screen_bottom_below_dock(&self) -> bool {
        let (Some(cursor), Some(work_area)) = (cursor::cursor_position(), screen::active_screen_work_area()) else {
            return false;
        };
        let window = self.window.window();
        let scale_factor = window.scale_factor();
        let dock_left = window.position().x as f32 + self.window.get_interactive_x() * scale_factor;
        let dock_right = dock_left + self.window.get_interactive_width() * scale_factor;
        let cursor_x = cursor.x as f32;
        cursor.y >= work_area.bottom - SCREEN_BOTTOM_EDGE && cursor_x >= dock_left && cursor_x < dock_right
    }

    /// The open app whose icon is under the mouse, when it has two or more windows (with one
    /// window, clicking the icon already shows it).
    fn open_app_under_pointer(&self) -> Option<Hover> {
        if self.window.get_pointer_x() == POINTER_OUTSIDE {
            return None;
        }
        let pointer_x = self.pointer_from_items_left();
        let rows: Vec<DockItem> = self.rows.iter().collect();
        let row = rows
            .iter()
            .position(|row| (pointer_x - row.resting_center_x).abs() <= row.resting_width / 2.0)?;
        let app = match self.state.borrow().row_infos.get(row).map(|info| info.action.clone())? {
            ClickAction::OpenOrActivate { running: Some(app), .. } | ClickAction::Activate(app) => app,
            _ => return None,
        };
        if app.windows.len() < 2 {
            return None;
        }

        let window = self.window.window();
        let scale_factor = window.scale_factor();
        let icon_center = self.window.get_items_left() + rows[row].resting_center_x;
        Some(Hover {
            app,
            icon_center_x: window.position().x + (icon_center * scale_factor) as i32,
            dock_top: window.position().y + (self.window.get_interactive_y() * scale_factor) as i32,
            scale_factor,
        })
    }

    /// The mouse position measured from the left edge of the first item.
    fn pointer_from_items_left(&self) -> f32 {
        self.window.get_pointer_x() - self.window.get_items_left()
    }

    fn click(&self, row: usize) {
        let action = self.state.borrow().row_infos.get(row).map(|info| info.action.clone());
        match action {
            Some(ClickAction::OpenOrActivate { running: Some(app), .. }) | Some(ClickAction::Activate(app)) => {
                running_apps::activate_or_minimize(&app);
            }
            Some(ClickAction::OpenOrActivate { target, running: None }) => {
                if let Err(error) = shell::open(&target) {
                    (self.report_error)(&format!("{target}: {error:#}"));
                }
            }
            Some(ClickAction::Nothing) | None => {}
        }
    }

    /// An app was dragged and let go: move it (or pin it, if it was only open) where the mouse is.
    fn drop_row_at_pointer(&self, row: usize) {
        let Some(info) = self.state.borrow().row_infos.get(row).cloned() else {
            return;
        };
        let target_index = self.settings_index_at_pointer();
        match (&info.action, info.source) {
            (_, RowSource::PinnedApp | RowSource::Widget) => {
                self.change_items(|items| move_item(items, info.settings_index, target_index));
            }
            (ClickAction::Activate(app), RowSource::OpenApp) if running_apps::can_be_pinned(app) => {
                let pinned_app = pinned_app_for(app);
                self.change_items(|items| pin_item(items, pinned_app, target_index));
            }
            _ => {}
        }
    }

    fn pin_file_at_pointer(&self, path: &Path) {
        let label = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        let item = DockItemSettings::App {
            label,
            target: path.to_string_lossy().into_owned(),
        };
        let target_index = self.settings_index_at_pointer();
        self.change_items(|items| pin_item(items, item, target_index));
    }

    /// Where in the settings list an item dropped at the mouse position should go.
    fn settings_index_at_pointer(&self) -> usize {
        let rows: Vec<DockItem> = self.rows.iter().collect();
        let gap = insertion_row(&rows, self.pointer_from_items_left());
        let state = self.state.borrow();
        state
            .row_infos
            .get(gap)
            .map(|info| info.settings_index)
            .unwrap_or(state.configured_items.len())
    }

    /// Opens the right-click menu of a row, above the mouse.
    fn open_menu(self: &Rc<Self>, row: usize) {
        let Some(info) = self.state.borrow().row_infos.get(row).cloned() else {
            return;
        };
        let settings_item = self.state.borrow().configured_items.get(info.settings_index).cloned();
        let title = match (info.source, &settings_item) {
            (RowSource::Widget, Some(widget)) => tr(widget_name(widget)),
            _ => self
                .rows
                .row_data(row)
                .map(|item| item.label.to_string())
                .unwrap_or_default(),
        };
        let running_app = match &info.action {
            ClickAction::OpenOrActivate { running, .. } => running.clone(),
            ClickAction::Activate(app) => Some(app.clone()),
            ClickAction::Nothing => None,
        };

        // First group: keep it in the dock or not.
        let mut item_choices: Vec<DockMenuChoice> = Vec::new();
        if info.source != RowSource::OpenApp {
            let dock = Rc::downgrade(self);
            let (glyph, label) = if info.source == RowSource::Widget {
                // "Remove": the widget comes back from "Add to the dock" in this same menu.
                let name = settings_item
                    .as_ref()
                    .map(|widget| tr(widget_name(widget)))
                    .unwrap_or_default();
                ("\u{E738}", tr("Hide {}").replace("{}", &name))
            } else {
                // "Unpin"
                ("\u{E77A}", tr("Unpin from dock"))
            };
            item_choices.push(DockMenuChoice::new(glyph, label, move || {
                if let Some(dock) = dock.upgrade() {
                    dock.change_items(|items| remove_item(items, info.settings_index));
                }
            }));
            // The Recycle Bin also empties itself from here.
            if settings_item == Some(DockItemSettings::RecycleBin) {
                // "Delete"
                let mut empty = DockMenuChoice::new(
                    "\u{E74D}",
                    tr("Empty Recycle Bin"),
                    crate::widgets_shortcuts::empty_recycle_bin,
                );
                empty.danger = true;
                item_choices.push(empty);
            }
        } else if let Some(app) = running_app.clone().filter(running_apps::can_be_pinned) {
            let dock = Rc::downgrade(self);
            let pinned_app = pinned_app_for(&app);
            // Pinned apps go just before the open ones, like on the taskbar.
            let position = info.settings_index;
            // "Pin"
            item_choices.push(DockMenuChoice::new("\u{E718}", tr("Pin to dock"), move || {
                if let Some(dock) = dock.upgrade() {
                    dock.change_items(|items| pin_item(items, pinned_app.clone(), position));
                }
            }));
        }

        // Second group: apps (from the app list) and the widgets that are not in the dock,
        // added right after this item.
        let dock = Rc::downgrade(self);
        // "All apps"
        let mut add_choices = vec![DockMenuChoice::new("\u{E71D}", tr("Apps…"), move || {
            if let Some(dock) = dock.upgrade() {
                dock.toggle_app_list();
            }
        })];
        // Every widget is in the gallery, which also takes them out and puts them in order.
        let dock = Rc::downgrade(self);
        // "Grid"
        add_choices.push(DockMenuChoice::new("\u{E8A9}", tr("Widgets…"), move || {
            if let Some(dock) = dock.upgrade() {
                dock.toggle_widget_gallery(false);
            }
        }));

        // Last group: the app's windows, like the taskbar's menu.
        let mut window_choices: Vec<DockMenuChoice> = Vec::new();
        if let Some(app) = running_app {
            // Starting the program again opens another window (a new browser window, for example),
            // like clicking the taskbar button with Shift held.
            // Store apps without an app id only have the shared window host to start (see `can_be_pinned`).
            if running_apps::can_be_pinned(&app) {
                let target = app.pin_target();
                let dock = Rc::downgrade(self);
                // "Add"
                window_choices.push(DockMenuChoice::new("\u{E710}", tr("New window"), move || {
                    if let Err(error) = shell::open(&target)
                        && let Some(dock) = dock.upgrade()
                    {
                        (dock.report_error)(&format!("{target}: {error:#}"));
                    }
                }));
            }
            let label = if app.windows.len() > 1 {
                tr("Close {} windows").replace("{}", &app.windows.len().to_string())
            } else {
                tr("Close window")
            };
            let app_to_close = app.clone();
            // "Cancel" (an X)
            window_choices.push(DockMenuChoice::new("\u{E711}", label, move || {
                running_apps::close(&app_to_close)
            }));
            if running_apps::can_end_task(&app) {
                // "Stop"
                let mut end_task =
                    DockMenuChoice::new("\u{E71A}", tr("End task"), move || running_apps::end_task(&app));
                end_task.danger = true;
                window_choices.push(end_task);
            }
        }

        let groups = vec![
            DockMenuGroup {
                title: None,
                choices: item_choices,
            },
            DockMenuGroup {
                title: Some(tr("Add to the dock")),
                choices: add_choices,
            },
            DockMenuGroup {
                title: None,
                choices: window_choices,
            },
        ];

        let Some(cursor_position) = cursor::cursor_position() else {
            return;
        };
        let space_above_mouse = (MENU_SPACE_ABOVE_MOUSE * self.window.window().scale_factor()) as i32;
        let anchor = PhysicalPosition::new(cursor_position.x, cursor_position.y - space_above_mouse);
        self.menu.open(&title, groups, anchor);
    }

    /// Changes the dock items, saves them to the settings file and shows the result.
    fn change_items(&self, change: impl FnOnce(&mut Vec<DockItemSettings>)) {
        let mut items = self.state.borrow().configured_items.clone();
        change(&mut items);
        match settings::save_dock_items(&items) {
            Ok(()) => self.set_items(&items),
            Err(error) => (self.report_error)(&format!("Could not save the dock: {error:#}")),
        }
    }

    /// Recomputes every row from the settings and the open apps, then updates the user interface.
    fn rebuild(&self) {
        let (items, row_infos, items_width) = self.state.borrow_mut().build_rows();
        self.state.borrow_mut().row_infos = row_infos;
        update_rows_in_place(&self.rows, items);
        self.window.set_items_width(items_width);
    }
}

impl DockState {
    /// Returns the rows, what the dock knows about each, and the total width of all items with spacing.
    fn build_rows(&mut self) -> (Vec<DockItem>, Vec<RowInfo>, f32) {
        let mut items = Vec::new();
        let mut row_infos = Vec::new();

        // What the pinned apps start, so open apps that are pinned are not shown twice.
        let pinned_programs: Vec<running_apps::PinnedProgram> = self
            .configured_items
            .iter()
            .filter_map(|item| match item {
                DockItemSettings::App { target, .. } => running_apps::pinned_program(target),
                _ => None,
            })
            .collect();

        for (settings_index, configured_item) in self.configured_items.clone().into_iter().enumerate() {
            match configured_item {
                DockItemSettings::App { label, target } => {
                    let running = running_apps::pinned_program(&target)
                        .and_then(|pinned| self.running_apps.iter().find(|app| app.is(&pinned)).cloned());
                    let badge = running.as_ref().and_then(|app| self.badges.badge_of(app));
                    let icon = self.cached_icon(&target);
                    items.push(app_row(&label, icon, running.is_some(), badge));
                    row_infos.push(RowInfo {
                        action: ClickAction::OpenOrActivate { target, running },
                        settings_index,
                        source: RowSource::PinnedApp,
                    });
                }
                DockItemSettings::RunningApps => {
                    for app in self.running_apps.clone() {
                        if pinned_programs.iter().any(|pinned| app.is(pinned)) {
                            continue;
                        }
                        let badge = self.badges.badge_of(&app);
                        let icon = self.cached_icon(&app.pin_target());
                        items.push(app_row(&app.name, icon, true, badge));
                        row_infos.push(RowInfo {
                            action: ClickAction::Activate(app),
                            settings_index,
                            source: RowSource::OpenApp,
                        });
                    }
                }
                widget => {
                    let mut row = widget_row(widget_kind(&widget));
                    // These widgets find their own text by this number (see `widgets_time.rs`).
                    if matches!(
                        widget,
                        DockItemSettings::Countdown { .. } | DockItemSettings::WorldClock { .. }
                    ) {
                        row.label = settings_index.to_string().into();
                    }
                    items.push(row);
                    row_infos.push(RowInfo {
                        action: ClickAction::Nothing,
                        settings_index,
                        source: RowSource::Widget,
                    });
                }
            }
        }

        // Lay the items out side by side, as the user interface will when nothing is magnified.
        let mut next_left = 0.0;
        for item in &mut items {
            item.resting_width = resting_width(item.kind, self.icon_size, self.wide_tray);
            item.resting_center_x = next_left + item.resting_width / 2.0;
            next_left += item.resting_width + self.icon_spacing;
        }
        let items_width = (next_left - self.icon_spacing).max(0.0);

        (items, row_infos, items_width)
    }

    fn cached_icon(&mut self, target_or_program: &str) -> Option<slint::Image> {
        self.icon_cache
            .entry(target_or_program.to_string())
            .or_insert_with(|| {
                icons::icon_for(target_or_program, ICON_PIXEL_SIZE).map(|pixels| ui::image_from_pixels(&pixels))
            })
            .clone()
    }
}

fn app_row(label: &str, icon: Option<slint::Image>, running: bool, badge: Option<Badge>) -> DockItem {
    DockItem {
        kind: DockItemKind::App,
        label: label.into(),
        has_icon: icon.is_some(),
        icon: icon.unwrap_or_default(),
        letter: first_letter_uppercase(label).into(),
        running,
        has_badge: badge.is_some(),
        badge: badge_text(badge).into(),
        ..Default::default()
    }
}

/// The text of a badge: its number ("99+" past 99), or nothing for a plain dot.
fn badge_text(badge: Option<Badge>) -> String {
    match badge {
        Some(Badge::Count(count)) if count > 99 => "99+".to_string(),
        Some(Badge::Count(count)) => count.to_string(),
        Some(Badge::Dot) | None => String::new(),
    }
}

fn widget_row(kind: DockItemKind) -> DockItem {
    DockItem {
        kind,
        ..Default::default()
    }
}

fn widget_kind(item: &DockItemSettings) -> DockItemKind {
    match item {
        DockItemSettings::App { .. } | DockItemSettings::RunningApps => DockItemKind::App,
        DockItemSettings::StartButton => DockItemKind::StartButton,
        DockItemSettings::Separator => DockItemKind::Separator,
        DockItemSettings::Music => DockItemKind::Music,
        DockItemSettings::Calendar => DockItemKind::Calendar,
        DockItemSettings::Clock => DockItemKind::Clock,
        DockItemSettings::Weather => DockItemKind::Weather,
        DockItemSettings::System => DockItemKind::System,
        DockItemSettings::Network => DockItemKind::Network,
        DockItemSettings::Tray => DockItemKind::Tray,
        DockItemSettings::Claude => DockItemKind::Claude,
        DockItemSettings::Battery => DockItemKind::Battery,
        DockItemSettings::Volume => DockItemKind::Volume,
        DockItemSettings::Disk => DockItemKind::Disk,
        DockItemSettings::Uptime => DockItemKind::Uptime,
        DockItemSettings::YearProgress => DockItemKind::YearProgress,
        DockItemSettings::MoonPhase => DockItemKind::MoonPhase,
        DockItemSettings::DayProgress => DockItemKind::DayProgress,
        DockItemSettings::Sun => DockItemKind::Sun,
        DockItemSettings::RecycleBin => DockItemKind::RecycleBin,
        DockItemSettings::Downloads => DockItemKind::Downloads,
        DockItemSettings::Screenshot => DockItemKind::Screenshot,
        DockItemSettings::LockScreen => DockItemKind::LockScreen,
        DockItemSettings::Calculator => DockItemKind::Calculator,
        DockItemSettings::SystemSettings => DockItemKind::SystemSettings,
        DockItemSettings::ShowDesktop => DockItemKind::ShowDesktop,
        DockItemSettings::Stopwatch => DockItemKind::Stopwatch,
        DockItemSettings::Pomodoro => DockItemKind::Pomodoro,
        DockItemSettings::Countdown { .. } => DockItemKind::Countdown,
        DockItemSettings::WorldClock { .. } => DockItemKind::WorldClock,
        DockItemSettings::Note => DockItemKind::Note,
    }
}

/// How wide each kind of item is, as a multiple of the icon size.
fn resting_width(kind: DockItemKind, icon_size: f32, wide_tray: bool) -> f32 {
    let icons_wide = match kind {
        DockItemKind::App | DockItemKind::StartButton | DockItemKind::Calendar => 1.0,
        // The shortcuts are as big as an app icon.
        DockItemKind::RecycleBin
        | DockItemKind::Downloads
        | DockItemKind::Screenshot
        | DockItemKind::LockScreen
        | DockItemKind::Calculator
        | DockItemKind::SystemSettings
        | DockItemKind::ShowDesktop => 1.0,
        DockItemKind::Separator => 0.25,
        DockItemKind::Music => 4.2,
        DockItemKind::Clock => 1.6,
        DockItemKind::Weather => 2.6,
        DockItemKind::System | DockItemKind::Claude => 2.0,
        DockItemKind::Network => 1.9,
        DockItemKind::Battery => 1.9,
        DockItemKind::Volume => 1.7,
        DockItemKind::Disk => 2.3,
        DockItemKind::Uptime => 1.5,
        DockItemKind::YearProgress => 2.3,
        DockItemKind::MoonPhase => 3.2,
        DockItemKind::DayProgress => 2.1,
        DockItemKind::Sun => 2.1,
        DockItemKind::Tray if wide_tray => 1.8,
        DockItemKind::Tray => 1.3,
        DockItemKind::Stopwatch | DockItemKind::Countdown | DockItemKind::WorldClock => 1.9,
        DockItemKind::Pomodoro => 2.2,
        DockItemKind::Note => 2.4,
    };
    icon_size * icons_wide
}

/// The rows for `items` with no open apps, and their total width. Used by `vision.exe screenshots`.
pub fn rows_for(items: &[DockItemSettings], icon_size: f32, icon_spacing: f32) -> (Vec<DockItem>, f32) {
    let mut state = DockState {
        configured_items: items.to_vec(),
        icon_size,
        icon_spacing,
        // The sample data has a battery, and Windows shows the notification bell.
        wide_tray: cfg!(windows),
        ..Default::default()
    };
    let (rows, _, items_width) = state.build_rows();
    (rows, items_width)
}

/// The row a dragged item would be placed before, given the mouse position measured from the
/// left edge of the first item. `rows.len()` means "at the end".
fn insertion_row(rows: &[DockItem], pointer_x: f32) -> usize {
    rows.iter()
        .position(|row| row.resting_center_x > pointer_x)
        .unwrap_or(rows.len())
}

/// Where to draw the line for a drop before `row`: in the middle of the gap between two items.
fn drop_indicator_x(rows: &[DockItem], row: usize, spacing: f32) -> f32 {
    match (rows.get(row), rows.last()) {
        (Some(next), _) => (next.resting_center_x - next.resting_width / 2.0 - spacing / 2.0).max(0.0),
        (None, Some(last)) => last.resting_center_x + last.resting_width / 2.0 + spacing / 2.0,
        (None, None) => 0.0,
    }
}

/// Moves the item at `from` so it ends up just before the item that was at `before`.
fn move_item(items: &mut Vec<DockItemSettings>, from: usize, before: usize) {
    if from >= items.len() || before == from || before == from + 1 {
        return;
    }
    let item = items.remove(from);
    let destination = if before > from { before - 1 } else { before };
    items.insert(destination.min(items.len()), item);
}

/// Pins `item` just before the item at `before`. If the same target is already pinned, it is moved instead.
/// Pins `app` (just before the open apps, like the taskbar) or takes it out of the dock.
fn pin_or_unpin(items: &mut Vec<DockItemSettings>, app: &InstalledApp, pin: bool) {
    let item = DockItemSettings::App {
        label: app.name.clone(),
        target: app.target.clone(),
    };
    if pin {
        let before = items
            .iter()
            .position(|existing| *existing == DockItemSettings::RunningApps)
            .unwrap_or(items.len());
        pin_item(items, item, before);
    } else {
        items.retain(|existing| !same_target(existing, &item));
    }
}

fn pin_item(items: &mut Vec<DockItemSettings>, item: DockItemSettings, before: usize) {
    if let Some(existing) = items
        .iter()
        .position(|existing| *existing == item || same_target(existing, &item))
    {
        move_item(items, existing, before);
        return;
    }
    items.insert(before.min(items.len()), item);
}

/// Removes a pinned app or a widget. The open apps group is never removed: it is where open
/// apps appear.
fn remove_item(items: &mut Vec<DockItemSettings>, index: usize) {
    if items
        .get(index)
        .is_some_and(|item| *item != DockItemSettings::RunningApps)
    {
        items.remove(index);
    }
}

/// The name of a widget in the right-click menu.
pub(crate) fn widget_name(item: &DockItemSettings) -> &'static str {
    match item {
        // Each name is also in the translation files (see `language.rs`).
        DockItemSettings::App { .. } => "App",
        DockItemSettings::RunningApps => "Open apps",
        // On Linux it opens GNOME's "Show Apps", so it is not called Start there.
        DockItemSettings::StartButton if cfg!(target_os = "linux") => "Apps button",
        DockItemSettings::StartButton => "Start button",
        DockItemSettings::Separator => "Separator",
        DockItemSettings::Music => "Music",
        DockItemSettings::Calendar => "Calendar",
        DockItemSettings::Clock => "Clock",
        DockItemSettings::Weather => "Weather",
        DockItemSettings::System => "System",
        DockItemSettings::Network => "Network speed",
        DockItemSettings::Tray => "Tray icons",
        DockItemSettings::Claude => "Claude usage",
        DockItemSettings::Battery => "Battery",
        DockItemSettings::Volume => "Volume",
        DockItemSettings::Disk => "Disk",
        DockItemSettings::Uptime => "Uptime",
        DockItemSettings::YearProgress => "Year progress",
        DockItemSettings::MoonPhase => "Moon phase",
        DockItemSettings::DayProgress => "Day progress",
        DockItemSettings::Sun => "Sunrise and sunset",
        DockItemSettings::RecycleBin => "Recycle Bin",
        DockItemSettings::Downloads => "Downloads",
        DockItemSettings::Screenshot => "Screenshot",
        DockItemSettings::LockScreen => "Lock screen",
        DockItemSettings::Calculator => "Calculator",
        DockItemSettings::SystemSettings => "System settings",
        DockItemSettings::ShowDesktop => "Show desktop",
        DockItemSettings::Stopwatch => "Stopwatch",
        DockItemSettings::Pomodoro => "Pomodoro",
        DockItemSettings::Countdown { .. } => "Countdown",
        DockItemSettings::WorldClock { .. } => "World clock",
        DockItemSettings::Note => "Note",
    }
}

fn same_target(first: &DockItemSettings, second: &DockItemSettings) -> bool {
    match (first, second) {
        (DockItemSettings::App { target: first, .. }, DockItemSettings::App { target: second, .. }) => {
            first.to_lowercase() == second.to_lowercase()
        }
        _ => false,
    }
}

/// The dock item that pins an open app.
fn pinned_app_for(app: &RunningApp) -> DockItemSettings {
    DockItemSettings::App {
        label: app.name.clone(),
        target: app.pin_target(),
    }
}

/// Replaces the rows that changed, adds new ones and removes extra ones. Rows that did not
/// change are left alone, so they do not restart their animations.
fn update_rows_in_place(rows: &VecModel<DockItem>, new_rows: Vec<DockItem>) {
    for (index, new_row) in new_rows.iter().enumerate() {
        match rows.row_data(index) {
            Some(current_row) if current_row == *new_row => {}
            Some(_) => rows.set_row_data(index, new_row.clone()),
            None => rows.push(new_row.clone()),
        }
    }
    while rows.row_count() > new_rows.len() {
        rows.remove(rows.row_count() - 1);
    }
}

/// "notepad" -> "N". Shown on a tile when Windows has no icon for an item.
fn first_letter_uppercase(text: &str) -> String {
    text.chars()
        .next()
        .map(|letter| letter.to_uppercase().collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_letter_is_uppercase() {
        assert_eq!(first_letter_uppercase("notepad"), "N");
        assert_eq!(first_letter_uppercase("ético"), "É");
        assert_eq!(first_letter_uppercase(""), "");
    }

    #[test]
    fn items_are_laid_out_side_by_side() {
        let mut state = DockState {
            configured_items: vec![DockItemSettings::StartButton, DockItemSettings::Separator],
            icon_size: 48.0,
            icon_spacing: 8.0,
            ..Default::default()
        };
        let (items, actions, items_width) = state.build_rows();
        assert_eq!(items.len(), 2);
        assert_eq!(actions.len(), 2);
        assert_eq!(items[0].resting_center_x, 24.0);
        // 48 (start button) + 8 (spacing) + 12 (separator)
        assert_eq!(items_width, 68.0);
        assert_eq!(items[1].resting_center_x, 48.0 + 8.0 + 6.0);
    }

    fn app(name: &str) -> DockItemSettings {
        DockItemSettings::App {
            label: name.to_string(),
            target: format!("{name}.exe"),
        }
    }

    #[test]
    fn moving_an_item_places_it_before_the_target() {
        let mut items = vec![app("a"), app("b"), app("c")];
        move_item(&mut items, 0, 3);
        assert_eq!(items, [app("b"), app("c"), app("a")]);
        move_item(&mut items, 2, 0);
        assert_eq!(items, [app("a"), app("b"), app("c")]);
        // Dropping an item right where it is changes nothing.
        move_item(&mut items, 1, 2);
        assert_eq!(items, [app("a"), app("b"), app("c")]);
    }

    #[test]
    fn pinning_inserts_once_and_removing_keeps_the_open_apps_group() {
        let mut items = vec![app("a"), DockItemSettings::RunningApps];
        pin_item(&mut items, app("b"), 1);
        assert_eq!(items, [app("a"), app("b"), DockItemSettings::RunningApps]);
        // Pinning the same program again moves it instead of adding a copy.
        pin_item(&mut items, app("b"), 0);
        assert_eq!(items, [app("b"), app("a"), DockItemSettings::RunningApps]);

        remove_item(&mut items, 2);
        assert_eq!(items.len(), 3);
        remove_item(&mut items, 0);
        assert_eq!(items, [app("a"), DockItemSettings::RunningApps]);
    }

    #[test]
    fn widgets_can_be_moved_and_removed() {
        let mut items = vec![DockItemSettings::Music, app("a"), DockItemSettings::Weather];
        move_item(&mut items, 2, 0);
        assert_eq!(items, [DockItemSettings::Weather, DockItemSettings::Music, app("a")]);
        remove_item(&mut items, 1);
        assert_eq!(items, [DockItemSettings::Weather, app("a")]);
    }

    #[test]
    fn drop_position_follows_the_mouse() {
        let row = |center: f32| DockItem {
            resting_center_x: center,
            resting_width: 48.0,
            ..Default::default()
        };
        let rows = [row(24.0), row(80.0), row(136.0)];
        assert_eq!(insertion_row(&rows, 10.0), 0);
        assert_eq!(insertion_row(&rows, 60.0), 1);
        assert_eq!(insertion_row(&rows, 500.0), 3);
        assert_eq!(drop_indicator_x(&rows, 1, 8.0), 52.0);
        assert_eq!(drop_indicator_x(&rows, 3, 8.0), 164.0);
    }
}
