//! Where the mouse is, and where Vision's windows receive it.
//!
//! In an X11 session the X server always knows where the mouse is. In a Wayland session,
//! XWayland only learns it while the mouse is over one of its windows; elsewhere it keeps
//! reporting the last place it saw it. So there the position is trusted only while the mouse
//! is inside one of Vision's mouse areas (see [`receive_mouse_only_in`]): the X server says
//! when the mouse enters and leaves them.

use std::cell::RefCell;
use std::collections::HashSet;

use slint::PhysicalPosition;
use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::{
    ChangeWindowAttributesAux, ClipOrdering, ConnectionExt as _, EventMask, NotifyDetail, Rectangle, Window,
};

use super::x11::{self, Display};

/// A rectangle inside a window, in physical pixels from its top-left corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MouseArea {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

thread_local! {
    /// Vision's windows the mouse is in now (only followed in a Wayland session).
    static WINDOWS_UNDER_MOUSE: RefCell<HashSet<Window>> = RefCell::default();
}

/// The mouse position on the screen, in physical pixels, or `None` when it is not known.
pub fn cursor_position() -> Option<PhysicalPosition> {
    x11::with(|display| {
        if x11::runs_through_xwayland() {
            follow_enter_and_leave(display);
            if WINDOWS_UNDER_MOUSE.with(|windows| windows.borrow().is_empty()) {
                return None;
            }
        }
        let pointer = display.connection.query_pointer(display.root).ok()?.reply().ok()?;
        Some(PhysicalPosition::new(
            i32::from(pointer.root_x),
            i32::from(pointer.root_y),
        ))
    })
}

/// Lets `window` receive the mouse only inside `areas`; anywhere else, the mouse and its
/// clicks go to whatever is below (X11 calls this the window's "input shape"). Returns false
/// when the window does not exist yet.
pub fn receive_mouse_only_in(window: &slint::Window, areas: &[MouseArea]) -> bool {
    let Some(window_id) = x11_window_of(window) else {
        return false;
    };
    x11::with(|display| {
        let rectangles: Vec<Rectangle> = areas
            .iter()
            .map(|area| Rectangle {
                x: clamp_to_i16(area.x),
                y: clamp_to_i16(area.y),
                width: area.width.clamp(0, i32::from(u16::MAX)) as u16,
                height: area.height.clamp(0, i32::from(u16::MAX)) as u16,
            })
            .collect();
        let _ = display.connection.shape_rectangles(
            SO::SET,
            SK::INPUT,
            ClipOrdering::UNSORTED,
            window_id,
            0,
            0,
            &rectangles,
        );
        // Ask to be told when the mouse enters and leaves (see the top of this file). Only
        // there: in an X11 session nobody would read the events.
        if x11::runs_through_xwayland() {
            let events = ChangeWindowAttributesAux::new().event_mask(EventMask::ENTER_WINDOW | EventMask::LEAVE_WINDOW);
            let _ = display.connection.change_window_attributes(window_id, &events);
        }
        let _ = display.connection.flush();
        Some(())
    })
    .is_some()
}

/// Reads the enter and leave events the X server sent since the last call.
fn follow_enter_and_leave(display: &Display) {
    while let Ok(Some(event)) = display.connection.poll_for_event() {
        WINDOWS_UNDER_MOUSE.with(|windows| {
            let mut windows = windows.borrow_mut();
            match event {
                Event::EnterNotify(enter) => {
                    windows.insert(enter.event);
                }
                // "Inferior" means the mouse moved into a part of the same window.
                Event::LeaveNotify(leave) if leave.detail != NotifyDetail::INFERIOR => {
                    windows.remove(&leave.event);
                }
                _ => {}
            }
        });
    }
}

/// The X11 window behind a Slint window, once it exists.
fn x11_window_of(window: &slint::Window) -> Option<Window> {
    window
        .with_winit_window(|native_window| match native_window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Xlib(handle) => Some(handle.window as Window),
            RawWindowHandle::Xcb(handle) => Some(handle.window.get()),
            _ => None,
        })
        .flatten()
}

fn clamp_to_i16(value: i32) -> i16 {
    value.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
}
