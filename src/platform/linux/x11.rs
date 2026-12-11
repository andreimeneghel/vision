//! The connection to the X server, shared by the modules that read windows, the screen and
//! the mouse. One connection per thread, opened the first time it is needed.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{Atom, AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, Window};
use x11rb::rust_connection::RustConnection;

pub struct Display {
    pub connection: RustConnection,
    pub root: Window,
    atoms: RefCell<HashMap<&'static str, Atom>>,
}

thread_local! {
    static DISPLAY: Option<Display> = connect();
}

/// Whether Vision runs in a Wayland session, through XWayland (see `screen::use_x11`).
static THROUGH_XWAYLAND: AtomicBool = AtomicBool::new(false);

pub fn remember_if_through_xwayland(through_xwayland: bool) {
    THROUGH_XWAYLAND.store(through_xwayland, Ordering::Relaxed);
}

/// In a Wayland session, XWayland only knows where the mouse is while it is over an X11
/// window; elsewhere it keeps reporting the last place it saw it.
pub fn runs_through_xwayland() -> bool {
    THROUGH_XWAYLAND.load(Ordering::Relaxed)
}

fn connect() -> Option<Display> {
    let (connection, screen_number) = x11rb::connect(None).ok()?;
    let root = connection.setup().roots.get(screen_number)?.root;
    Some(Display {
        connection,
        root,
        atoms: RefCell::default(),
    })
}

/// Runs `use_display` with this thread's connection, or returns `None` without an X server.
pub fn with<T>(use_display: impl FnOnce(&Display) -> Option<T>) -> Option<T> {
    DISPLAY.with(|display| display.as_ref().and_then(use_display))
}

impl Display {
    /// The number X uses for a name like "_NET_ACTIVE_WINDOW", asked once and remembered.
    pub fn atom(&self, name: &'static str) -> Option<Atom> {
        if let Some(atom) = self.atoms.borrow().get(name) {
            return Some(*atom);
        }
        let atom = self
            .connection
            .intern_atom(false, name.as_bytes())
            .ok()?
            .reply()
            .ok()?
            .atom;
        self.atoms.borrow_mut().insert(name, atom);
        Some(atom)
    }

    /// A property made of 32-bit numbers (window lists, ids, states, rectangles).
    pub fn numbers(&self, window: Window, property: &'static str, kind: AtomEnum) -> Vec<u32> {
        let Some(property) = self.atom(property) else {
            return Vec::new();
        };
        self.connection
            .get_property(false, window, property, kind, 0, u32::MAX / 4)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .and_then(|reply| reply.value32().map(Iterator::collect))
            .unwrap_or_default()
    }

    /// A text property: `_NET_WM_NAME` style (UTF-8) or the old `WM_NAME` style.
    pub fn text(&self, window: Window, property: &'static str) -> Option<String> {
        let property = self.atom(property)?;
        let reply = self
            .connection
            .get_property(false, window, property, AtomEnum::ANY, 0, 4096)
            .ok()?
            .reply()
            .ok()?;
        (!reply.value.is_empty()).then(|| String::from_utf8_lossy(&reply.value).into_owned())
    }

    /// Asks the window manager to do something with `window`, like the taskbar of any Linux
    /// desktop does ("_NET_ACTIVE_WINDOW", "_NET_CLOSE_WINDOW"...).
    pub fn ask_window_manager(&self, window: Window, message: &'static str, data: [u32; 5]) {
        let Some(message_type) = self.atom(message) else {
            return;
        };
        let event = ClientMessageEvent::new(32, window, message_type, data);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        let _ = self.connection.send_event(false, self.root, mask, event);
        let _ = self.connection.flush();
    }

    /// The window that has the keyboard focus, as the window manager reports it.
    pub fn active_window(&self) -> Option<Window> {
        self.numbers(self.root, "_NET_ACTIVE_WINDOW", AtomEnum::WINDOW)
            .first()
            .copied()
            .filter(|window| *window != 0)
    }
}
