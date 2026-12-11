//! Everything Vision asks of the operating system: windows of other apps, sound, media,
//! the clipboard, icons, the screen...
//!
//! Each system has its own folder with the same modules and the same functions:
//! `windows/` (the Windows API) and `linux/` (X11, D-Bus and the usual desktop tools). The
//! rest of Vision only uses `crate::platform::...`, so it does not care which one it runs on.
//! These are the only places in Vision with `unsafe` code.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use self::linux::*;

/// An image in memory: `width * height` pixels, 4 bytes each (red, green, blue, alpha),
/// with the colors already multiplied by alpha ("premultiplied"), row by row from the top.
#[derive(Clone, Debug, PartialEq)]
pub struct ImagePixels {
    pub width: u32,
    pub height: u32,
    pub premultiplied_rgba: Vec<u8>,
}
