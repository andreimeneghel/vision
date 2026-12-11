//! Live window pictures. X11 has no simple way for an app to show another app's window, so on
//! Linux the window previews show each window's title without a picture.

use super::running_apps::AppWindow;

/// A rectangle inside the destination window, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Never made on Linux (see the top of this file).
pub struct LiveThumbnail;

pub fn show(_destination: &slint::Window, _source: AppWindow, _area: Area) -> Option<LiveThumbnail> {
    None
}
