//! Window previews above the dock, like the taskbar's: rest the mouse on an open app and its
//! windows appear as live pictures; click one to bring it to the front, or close it.
//!
//! The dock calls [`WindowPreviews::update`] about 60 times per second with the app under the
//! mouse. The previews open after a short pause (so moving across the dock does not flash
//! them), and stay open while the mouse is on the app or on the previews.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::Result;
use slint::{ComponentHandle, ModelRc, PhysicalPosition, VecModel};

use crate::ui::{PreviewWindow, WindowPreview};
use crate::windows_api::running_apps::{AppWindow, RunningApp};
use crate::windows_api::thumbnails::{self, Area, LiveThumbnail};
use crate::windows_api::{cursor, screen};

/// How long the mouse rests on an app before its previews open.
const OPEN_AFTER: Duration = Duration::from_millis(450);
/// How long the previews stay after the mouse leaves the app and the previews.
const CLOSE_AFTER: Duration = Duration::from_millis(300);
/// Space between the previews and the dock, in logical pixels.
const SPACE_ABOVE_DOCK: f32 = 6.0;

/// The open app under the mouse, and where its icon is on the screen (physical pixels).
pub struct Hover {
    pub app: RunningApp,
    pub icon_center_x: i32,
    pub dock_top: i32,
    pub scale_factor: f32,
}

pub struct WindowPreviews {
    window: PreviewWindow,
    state: RefCell<State>,
}

#[derive(Default)]
struct State {
    /// The app whose previews are open, and its windows in the order of the cards.
    shown_app: Option<PathBuf>,
    windows: Vec<AppWindow>,
    /// The live pictures; dropping them removes them.
    thumbnails: Vec<LiveThumbnail>,
    /// The app under the mouse and since when.
    hovered_since: Option<(PathBuf, Instant)>,
    /// When the mouse left both the app and the previews.
    left_at: Option<Instant>,
}

impl WindowPreviews {
    pub fn new() -> Result<Rc<Self>> {
        let previews = Rc::new(Self {
            window: PreviewWindow::new()?,
            state: RefCell::default(),
        });

        let weak = Rc::downgrade(&previews);
        previews.window.on_preview_clicked(move |index| {
            if let Some(previews) = weak.upgrade() {
                if let Some(window) = previews.window_at(index) {
                    window.activate();
                }
                previews.close();
            }
        });
        let weak = Rc::downgrade(&previews);
        previews.window.on_close_clicked(move |index| {
            if let Some(previews) = weak.upgrade() {
                if let Some(window) = previews.window_at(index) {
                    window.close();
                }
                // If the mouse is still on the app, the previews come back without that window.
                previews.close();
            }
        });
        Ok(previews)
    }

    pub fn window(&self) -> &PreviewWindow {
        &self.window
    }

    pub fn is_open(&self) -> bool {
        self.state.borrow().shown_app.is_some()
    }

    pub fn update(&self, hover: Option<Hover>) {
        let now = Instant::now();
        let Some(hover) = hover else {
            self.state.borrow_mut().hovered_since = None;
            if !self.is_open() {
                return;
            }
            if self.pointer_is_inside() {
                self.state.borrow_mut().left_at = None;
                return;
            }
            let left_at = *self.state.borrow_mut().left_at.get_or_insert(now);
            if now.duration_since(left_at) >= CLOSE_AFTER {
                self.close();
            }
            return;
        };

        let program = hover.app.program_path.clone();
        let (already_shown, same_windows, waited_enough, other_app_shown) = {
            let mut state = self.state.borrow_mut();
            state.left_at = None;
            let already_shown = state.shown_app.as_ref() == Some(&program);
            let same_windows = state.windows == hover.app.windows;
            let since = match &state.hovered_since {
                Some((hovered, since)) if *hovered == program => *since,
                _ => {
                    state.hovered_since = Some((program.clone(), now));
                    now
                }
            };
            let other_app_shown = state.shown_app.is_some() && !already_shown;
            (
                already_shown,
                same_windows,
                now.duration_since(since) >= OPEN_AFTER,
                other_app_shown,
            )
        };

        // Moving from one app to the next while previews are open switches at once, like the taskbar.
        if (already_shown && !same_windows) || (!already_shown && (waited_enough || other_app_shown)) {
            self.open(&hover);
        }
    }

    pub fn close(&self) {
        let mut state = self.state.borrow_mut();
        state.thumbnails.clear();
        state.windows.clear();
        state.shown_app = None;
        state.left_at = None;
        // Ignoring the error is fine: a window that cannot hide is already gone.
        let _ = self.window.hide();
    }

    fn open(&self, hover: &Hover) {
        let previews: Vec<WindowPreview> = hover
            .app
            .windows
            .iter()
            .map(|window| WindowPreview {
                title: window.title().into(),
            })
            .collect();
        self.state.borrow_mut().thumbnails.clear();
        self.window.set_previews(ModelRc::new(VecModel::from(previews)));

        // Placed before showing (with the dock's scale) so it never appears somewhere else first,
        // and again after, when its real size is known.
        let logical_width = self.window.get_outer_padding() * 2.0
            + hover.app.windows.len() as f32 * self.window.get_card_width()
            + hover.app.windows.len().saturating_sub(1) as f32 * self.window.get_card_spacing();
        let expected_size = slint::PhysicalSize::new((logical_width * hover.scale_factor) as u32, 0);
        self.window
            .window()
            .set_position(position_above(hover, expected_size, hover.scale_factor));
        if let Err(error) = self.window.show() {
            eprintln!("Could not show the window previews: {error}");
            return;
        }
        let scale_factor = self.window.window().scale_factor();
        self.window
            .window()
            .set_position(position_above(hover, self.window.window().size(), scale_factor));

        let thumbnails: Vec<LiveThumbnail> = hover
            .app
            .windows
            .iter()
            .enumerate()
            .filter_map(|(index, window)| {
                thumbnails::show(self.window.window(), *window, self.picture_area(index, scale_factor))
            })
            .collect();

        let mut state = self.state.borrow_mut();
        state.shown_app = Some(hover.app.program_path.clone());
        state.windows = hover.app.windows.clone();
        state.thumbnails = thumbnails;
    }

    /// Where the live picture of card `index` goes, in physical pixels inside the window.
    fn picture_area(&self, index: usize, scale_factor: f32) -> Area {
        let window = &self.window;
        let card_x = window.get_outer_padding() + index as f32 * (window.get_card_width() + window.get_card_spacing());
        let physical = |logical: f32| (logical * scale_factor).round() as i32;
        Area {
            x: physical(card_x + window.get_picture_inset()),
            y: physical(window.get_outer_padding() + window.get_picture_top()),
            width: physical(window.get_card_width() - 2.0 * window.get_picture_inset()),
            height: physical(window.get_picture_height()),
        }
    }

    fn window_at(&self, index: i32) -> Option<AppWindow> {
        let index = usize::try_from(index).ok()?;
        self.state.borrow().windows.get(index).copied()
    }

    fn pointer_is_inside(&self) -> bool {
        let Some(cursor) = cursor::cursor_position() else {
            return false;
        };
        let position = self.window.window().position();
        let size = self.window.window().size();
        cursor.x >= position.x
            && cursor.x < position.x + size.width as i32
            && cursor.y >= position.y
            && cursor.y < position.y + size.height as i32
    }
}

/// Centered above the app's icon, kept inside the screen.
fn position_above(hover: &Hover, size: slint::PhysicalSize, scale_factor: f32) -> PhysicalPosition {
    let gap = (SPACE_ABOVE_DOCK * scale_factor) as i32;
    let mut x = hover.icon_center_x - size.width as i32 / 2;
    if let Some(work_area) = screen::active_screen_work_area() {
        x = x.clamp(
            work_area.left,
            (work_area.right - size.width as i32).max(work_area.left),
        );
    }
    PhysicalPosition::new(x, hover.dock_top - size.height as i32 - gap)
}
