//! Information about the screen.

use windows::Win32::Foundation::RECT;
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};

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
}

/// Returns the part of the main screen that is not covered by the Windows taskbar.
///
/// Returns `None` if Windows refuses to answer, which should not happen in practice.
pub fn main_screen_work_area() -> Option<ScreenArea> {
    let mut area = RECT::default();

    // SAFETY: for SPI_GETWORKAREA, Windows writes one RECT into the pointer we pass.
    // `area` is a valid, writable RECT that lives until the call returns.
    let result = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut area as *mut RECT).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };

    result.ok().map(|()| ScreenArea {
        left: area.left,
        top: area.top,
        right: area.right,
        bottom: area.bottom,
    })
}

/// The screen Vision is on: the dock and the island follow the mouse to another screen, like
/// the macOS dock (see [`follow_pointer`]). Stored as the monitor handle Windows gives.
#[derive(Default)]
struct ActiveScreen {
    monitor: Option<isize>,
    /// Another screen the mouse is on, and since when.
    candidate: Option<(isize, std::time::Instant)>,
}

thread_local! {
    static ACTIVE_SCREEN: std::cell::RefCell<ActiveScreen> = std::cell::RefCell::default();
}

/// How long the mouse stays on another screen before Vision moves there. Long enough that
/// crossing a screen on the way to something does not move it.
const MOVE_TO_SCREEN_AFTER: std::time::Duration = std::time::Duration::from_millis(700);

/// The part of the screen Vision is on that the Windows taskbar does not cover.
pub fn active_screen_work_area() -> Option<ScreenArea> {
    let monitor = ACTIVE_SCREEN.with(|active| active.borrow().monitor);
    monitor.and_then(work_area_of_monitor).or_else(main_screen_work_area)
}

/// Called many times per second with the mouse position: moves Vision to the screen the mouse
/// has stayed on. Returns true when it moved. `may_move` is false while Vision is in use (a
/// menu is open, something is dragged), so it never moves away from under the user.
pub fn follow_pointer(pointer: slint::PhysicalPosition, may_move: bool) -> bool {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint};

    // SAFETY: MonitorFromPoint only reads the point; it always returns a monitor here.
    let monitor = unsafe {
        MonitorFromPoint(
            POINT {
                x: pointer.x,
                y: pointer.y,
            },
            MONITOR_DEFAULTTONEAREST,
        )
    }
    .0 as isize;
    let now = std::time::Instant::now();

    ACTIVE_SCREEN.with(|active| {
        let mut active = active.borrow_mut();
        // At start Vision is on the main screen, which is where the mouse usually is.
        let current = *active.monitor.get_or_insert(monitor);
        if monitor == current {
            active.candidate = None;
            return false;
        }
        let since = match active.candidate {
            Some((candidate, since)) if candidate == monitor => since,
            _ => {
                active.candidate = Some((monitor, now));
                now
            }
        };
        if may_move && now.duration_since(since) >= MOVE_TO_SCREEN_AFTER {
            active.monitor = Some(monitor);
            active.candidate = None;
            return true;
        }
        false
    })
}

fn work_area_of_monitor(monitor: isize) -> Option<ScreenArea> {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITORINFO};

    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is a valid MONITORINFO with its size set; a monitor that was unplugged
    // makes the call fail, and then the main screen is used.
    let found = unsafe { GetMonitorInfoW(HMONITOR(monitor as *mut _), &mut info) };
    found.as_bool().then_some(ScreenArea {
        left: info.rcWork.left,
        top: info.rcWork.top,
        right: info.rcWork.right,
        bottom: info.rcWork.bottom,
    })
}

/// Whether an app is filling the screen: a game, a video in full screen, a presentation.
///
/// This is the same check Windows uses to hold back notifications, so it agrees with what
/// the user sees ("do not disturb while in full screen").
pub fn an_app_is_in_full_screen() -> bool {
    use windows::Win32::UI::Shell::{
        QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState,
    };

    // SAFETY: no pointers; Windows only returns a value.
    match unsafe { SHQueryUserNotificationState() } {
        Ok(state) => [QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE].contains(&state),
        Err(_) => false,
    }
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
