//! Information about the screens: their size, the part panels leave free, and which one
//! Vision is on.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use x11rb::connection::Connection as _;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::AtomEnum;

use super::x11::{self, Display};

/// A rectangle on the screen, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenArea {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl ScreenArea {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    fn overlap(&self, other: &ScreenArea) -> Option<ScreenArea> {
        let area = ScreenArea {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        };
        (area.left < area.right && area.top < area.bottom).then_some(area)
    }
}

/// One monitor: its whole area, and whether it is the main one.
struct Monitor {
    area: ScreenArea,
    is_main: bool,
}

/// Makes the windows Vision opens X11 windows, also in a Wayland session (through XWayland):
/// see `src/platform/linux/mod.rs`. Call it before the first window, while Vision has only one
/// thread.
pub fn use_x11() {
    x11::remember_if_through_xwayland(std::env::var_os("WAYLAND_DISPLAY").is_some());
    // SAFETY: Vision has started no other thread yet, so nothing reads the variables meanwhile.
    unsafe { std::env::remove_var("WAYLAND_DISPLAY") };
}

/// The part of the main screen that panels (like GNOME's top bar) leave free.
pub fn main_screen_work_area() -> Option<ScreenArea> {
    x11::with(|display| {
        let monitors = monitors(display);
        let main = monitors.iter().find(|monitor| monitor.is_main).or(monitors.first())?;
        Some(work_area_of(display, main.area))
    })
}

/// The screen Vision is on: the dock and the island follow the mouse to another screen, like
/// the macOS dock (see [`follow_pointer`]). Stored as the screen's whole area.
#[derive(Default)]
struct ActiveScreen {
    area: Option<ScreenArea>,
    /// Another screen the mouse is on, and since when.
    candidate: Option<(ScreenArea, Instant)>,
}

thread_local! {
    static ACTIVE_SCREEN: RefCell<ActiveScreen> = RefCell::default();
}

/// How long the mouse stays on another screen before Vision moves there.
const MOVE_TO_SCREEN_AFTER: Duration = Duration::from_millis(700);

/// The part of the screen Vision is on that panels leave free.
pub fn active_screen_work_area() -> Option<ScreenArea> {
    let area = ACTIVE_SCREEN.with(|active| active.borrow().area);
    match area {
        Some(area) => x11::with(|display| Some(work_area_of(display, area))),
        None => main_screen_work_area(),
    }
}

/// Called many times per second with the mouse position: moves Vision to the screen the mouse
/// has stayed on. Returns true when it moved. `may_move` is false while Vision is in use.
pub fn follow_pointer(pointer: slint::PhysicalPosition, may_move: bool) -> bool {
    let Some(under_pointer) = x11::with(|display| {
        monitors(display)
            .into_iter()
            .find(|monitor| monitor.area.contains(pointer.x, pointer.y))
            .map(|monitor| monitor.area)
    }) else {
        return false;
    };
    let now = Instant::now();
    ACTIVE_SCREEN.with(|active| {
        let mut active = active.borrow_mut();
        let current = *active.area.get_or_insert(under_pointer);
        if under_pointer == current {
            active.candidate = None;
            return false;
        }
        let since = match active.candidate {
            Some((candidate, since)) if candidate == under_pointer => since,
            _ => {
                active.candidate = Some((under_pointer, now));
                now
            }
        };
        if may_move && now.duration_since(since) >= MOVE_TO_SCREEN_AFTER {
            active.area = Some(under_pointer);
            active.candidate = None;
            return true;
        }
        false
    })
}

/// Whether the app in front fills the screen: a game, a video in full screen, a presentation.
pub fn an_app_is_in_full_screen() -> bool {
    x11::with(|display| {
        let window = display.active_window()?;
        let full_screen = display.atom("_NET_WM_STATE_FULLSCREEN")?;
        Some(
            display
                .numbers(window, "_NET_WM_STATE", AtomEnum::ATOM)
                .contains(&full_screen),
        )
    })
    .unwrap_or(false)
}

/// Moves a window to the middle of the main screen. Call it after `show()`: the size is only
/// known then.
pub fn place_in_middle(window: &slint::Window) {
    let Some(work_area) = main_screen_work_area() else {
        return;
    };
    let size = window.size();
    window.set_position(slint::PhysicalPosition::new(
        work_area.left + (work_area.width() - size.width as i32) / 2,
        work_area.top + (work_area.bottom - work_area.top - size.height as i32) / 2,
    ));
}

/// The monitors, from RandR. Without it (an old X server), the whole screen as one monitor.
fn monitors(display: &Display) -> Vec<Monitor> {
    let found: Vec<Monitor> = display
        .connection
        .randr_get_monitors(display.root, true)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .map(|reply| {
            reply
                .monitors
                .iter()
                .map(|monitor| Monitor {
                    area: ScreenArea {
                        left: i32::from(monitor.x),
                        top: i32::from(monitor.y),
                        right: i32::from(monitor.x) + i32::from(monitor.width),
                        bottom: i32::from(monitor.y) + i32::from(monitor.height),
                    },
                    is_main: monitor.primary,
                })
                .collect()
        })
        .unwrap_or_default();
    if !found.is_empty() {
        return found;
    }
    let screen = &display.connection.setup().roots[0];
    vec![Monitor {
        area: ScreenArea {
            left: 0,
            top: 0,
            right: i32::from(screen.width_in_pixels),
            bottom: i32::from(screen.height_in_pixels),
        },
        is_main: true,
    }]
}

/// The part of a monitor that panels leave free. The window manager publishes one free
/// rectangle for all monitors together (`_NET_WORKAREA`); on each monitor we keep its overlap.
fn work_area_of(display: &Display, monitor: ScreenArea) -> ScreenArea {
    let numbers = display.numbers(display.root, "_NET_WORKAREA", AtomEnum::CARDINAL);
    let [left, top, width, height] = match numbers.get(..4) {
        Some(&[left, top, width, height]) => [left, top, width, height].map(|value| value as i32),
        _ => return monitor,
    };
    let free = ScreenArea {
        left,
        top,
        right: left + width,
        bottom: top + height,
    };
    monitor.overlap(&free).unwrap_or(monitor)
}
