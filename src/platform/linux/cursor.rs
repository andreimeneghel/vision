//! Where the mouse is.

use slint::PhysicalPosition;
use x11rb::protocol::xproto::ConnectionExt;

use super::x11;

/// The mouse position on the screen, in physical pixels.
pub fn cursor_position() -> Option<PhysicalPosition> {
    x11::with(|display| {
        let pointer = display.connection.query_pointer(display.root).ok()?.reply().ok()?;
        Some(PhysicalPosition::new(
            i32::from(pointer.root_x),
            i32::from(pointer.root_y),
        ))
    })
}
