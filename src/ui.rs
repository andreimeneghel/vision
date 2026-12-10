//! The Rust types generated from the `.slint` files in the `ui/` folder
//! (for example `IslandWindow`, `DockWindow` and `ThemeData`).

slint::include_modules!();

use crate::windows_api::ImagePixels;

/// Turns pixels read from Windows (icons, album art) into an image the user interface can show.
pub fn image_from_pixels(pixels: &ImagePixels) -> slint::Image {
    let buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
        &pixels.premultiplied_rgba,
        pixels.width,
        pixels.height,
    );
    slint::Image::from_rgba8_premultiplied(buffer)
}
