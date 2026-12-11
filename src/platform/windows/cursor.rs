//! Reads the mouse cursor position anywhere on the screen.

use slint::PhysicalPosition;
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

/// Returns the cursor position on the screen, in physical pixels.
///
/// Returns `None` when Windows cannot tell, for example while the lock screen is shown.
pub fn cursor_position() -> Option<PhysicalPosition> {
    let mut point = POINT::default();

    // SAFETY: `point` is a valid, writable POINT that lives until the call returns.
    let result = unsafe { GetCursorPos(&mut point) };

    result.ok().map(|()| PhysicalPosition::new(point.x, point.y))
}
