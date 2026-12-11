//! Receives files dragged from the file manager onto the dock or the island. Vision only
//! remembers where a dropped file is; the file stays where it was.

use std::path::PathBuf;

use slint::winit_030::winit::event::WindowEvent;
use slint::winit_030::{EventResult, WinitWindowAccessor};

/// What happens while files are dragged over a window.
pub enum FileDrop {
    /// Files are being dragged over the window.
    Hovered,
    /// They left the window without being dropped.
    Cancelled,
    Dropped(Vec<PathBuf>),
}

/// Lets `window` receive dragged files, calling `on_drop` for each step.
pub fn receive_files(window: &slint::Window, on_drop: impl Fn(FileDrop) + 'static) {
    window.on_winit_window_event(move |_, event| {
        match event {
            WindowEvent::HoveredFile(_) => on_drop(FileDrop::Hovered),
            WindowEvent::HoveredFileCancelled => on_drop(FileDrop::Cancelled),
            WindowEvent::DroppedFile(path) => on_drop(FileDrop::Dropped(vec![path.clone()])),
            _ => {}
        }
        EventResult::Propagate
    });
}
