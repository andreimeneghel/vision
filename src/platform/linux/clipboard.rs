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

/// Puts files on the clipboard, so they can be pasted in the file manager.
pub fn write_files(paths: &[std::path::PathBuf]) {
    CLIPBOARD.with(|clipboard| {
        if let Some(clipboard) = clipboard.borrow_mut().as_mut() {
            let _ = clipboard.set().file_list(paths);
        }
    });
}
