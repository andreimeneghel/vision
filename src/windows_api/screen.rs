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
