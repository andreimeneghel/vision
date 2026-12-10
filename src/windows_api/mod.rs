//! Thin, safe wrappers around the Windows API.
//!
//! This is the only place in Vision that uses `unsafe` code. Every function here hides
//! the raw Windows call behind a small, safe Rust function, so the rest of the program
//! never has to deal with pointers or Windows-specific types.

pub mod audio;
pub mod clipboard;
pub mod clock;
pub mod cursor;
pub mod icons;
pub mod install;
pub mod keyboard;
pub mod media;
pub mod running_apps;
pub mod screen;
pub mod session;
pub mod shell;
pub mod shell_flyouts;
pub mod single_instance;
pub mod sound;
pub mod startup;
pub mod system;
pub mod taskbar;
pub mod thumbnails;

/// An image in memory: `width * height` pixels, 4 bytes each (red, green, blue, alpha),
/// with the colors already multiplied by alpha ("premultiplied"), row by row from the top.
#[derive(Clone, Debug, PartialEq)]
pub struct ImagePixels {
    pub width: u32,
    pub height: u32,
    pub premultiplied_rgba: Vec<u8>,
}
