//! Live window pictures, like the previews of the Windows taskbar.
//!
//! Windows' compositor (DWM) can draw a live copy of one window inside a rectangle of another
//! window, updated as the window changes, even when it is minimized or behind others. We only
//! say which window to copy and where to put it; Windows does the drawing.

use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE,
    DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
};

use super::running_apps::AppWindow;

/// A rectangle inside the destination window, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// A live picture of one window, shown until this value is dropped.
pub struct LiveThumbnail(isize);

impl Drop for LiveThumbnail {
    fn drop(&mut self) {
        // SAFETY: `self.0` was returned by DwmRegisterThumbnail and is unregistered only here.
        let _ = unsafe { DwmUnregisterThumbnail(self.0) };
    }
}

/// Shows a live picture of `source` inside `area` of `destination`, as big as fits without
/// stretching it. Returns `None` when Windows cannot (the window just closed, for example).
pub fn show(destination: &slint::Window, source: AppWindow, area: Area) -> Option<LiveThumbnail> {
    let destination = native_handle(destination)?;
    // SAFETY: both handles are windows; Windows checks that they still exist.
    let thumbnail = unsafe { DwmRegisterThumbnail(destination, source.handle()) }.ok()?;
    let thumbnail = LiveThumbnail(thumbnail);

    // SAFETY: `thumbnail.0` was just registered; the size is written into a local value.
    let source_size = unsafe { DwmQueryThumbnailSourceSize(thumbnail.0) }.ok()?;
    let fitted = fit(area, source_size.cx, source_size.cy);
    let properties = DWM_THUMBNAIL_PROPERTIES {
        dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY | DWM_TNP_SOURCECLIENTAREAONLY,
        rcDestination: RECT {
            left: fitted.x,
            top: fitted.y,
            right: fitted.x + fitted.width,
            bottom: fitted.y + fitted.height,
        },
        opacity: 255,
        fVisible: true.into(),
        // The whole window, with its title bar, like the taskbar shows it.
        fSourceClientAreaOnly: false.into(),
        ..Default::default()
    };
    // SAFETY: `thumbnail.0` is registered and `properties` is a valid, fully set structure.
    unsafe { DwmUpdateThumbnailProperties(thumbnail.0, &properties) }.ok()?;
    Some(thumbnail)
}

/// The biggest rectangle with the source's proportions that fits in `area`, centered in it.
fn fit(area: Area, source_width: i32, source_height: i32) -> Area {
    if source_width <= 0 || source_height <= 0 {
        return area;
    }
    let scale = (area.width as f32 / source_width as f32).min(area.height as f32 / source_height as f32);
    let width = (source_width as f32 * scale).round() as i32;
    let height = (source_height as f32 * scale).round() as i32;
    Area {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

fn native_handle(window: &slint::Window) -> Option<HWND> {
    window
        .with_winit_window(|native_window| match native_window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut _)),
            _ => None,
        })
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_a_wide_window_in_the_middle() {
        let area = Area {
            x: 10,
            y: 20,
            width: 200,
            height: 120,
        };
        // 16:9 is wider than the area: full width, centered vertically.
        assert_eq!(
            fit(area, 1600, 900),
            Area {
                x: 10,
                y: 23,
                width: 200,
                height: 113
            }
        );
    }

    #[test]
    fn fits_a_tall_window_in_the_middle() {
        let area = Area {
            x: 0,
            y: 0,
            width: 200,
            height: 100,
        };
        assert_eq!(
            fit(area, 500, 1000),
            Area {
                x: 75,
                y: 0,
                width: 50,
                height: 100
            }
        );
    }
}
