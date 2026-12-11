//! Reads and writes text on the clipboard.

use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};

thread_local! {
    // On Linux the app that copied must keep answering until something else is copied, so the
    // clipboard connection stays open for the life of the thread.
    static CLIPBOARD: RefCell<Option<arboard::Clipboard>> = RefCell::new(arboard::Clipboard::new().ok());
}

/// A number that changes every time different text is copied.
pub fn change_number() -> u32 {
    let mut hasher = DefaultHasher::new();
    read_text().hash(&mut hasher);
    hasher.finish() as u32
}

/// The text on the clipboard, or `None` when it holds no text.
pub fn read_text() -> Option<String> {
    CLIPBOARD
        .with(|clipboard| clipboard.borrow_mut().as_mut()?.get_text().ok())
        .filter(|text| !text.is_empty())
}

pub fn write_text(text: &str) {
    CLIPBOARD.with(|clipboard| {
        if let Some(clipboard) = clipboard.borrow_mut().as_mut() {
            let _ = clipboard.set_text(text);
        }
    });
}

/// `None`: on Linux the clipboard cannot tell cheaply when a new picture was copied (Vision
/// would have to fetch the whole picture every quarter of a second), so the history keeps texts
/// only.
pub fn read_picture() -> Option<image::RgbaImage> {
    None
}

/// Puts a picture on the clipboard, replacing what was there.
pub fn write_picture(picture: &image::RgbaImage) {
    CLIPBOARD.with(|clipboard| {
        if let Some(clipboard) = clipboard.borrow_mut().as_mut() {
            let _ = clipboard.set_image(arboard::ImageData {
                width: picture.width() as usize,
                height: picture.height() as usize,
                bytes: std::borrow::Cow::Borrowed(picture.as_raw()),
            });
        }
    });
}

/// Puts files on the clipboard, so they can be pasted in the file manager.
pub fn write_files(paths: &[std::path::PathBuf]) {
    CLIPBOARD.with(|clipboard| {
        if let Some(clipboard) = clipboard.borrow_mut().as_mut() {
            let _ = clipboard.set().file_list(paths);
        }
    });
}
