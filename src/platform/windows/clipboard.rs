//! Reads and writes text, pictures and files on the Windows clipboard.

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable,
    OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Shell::DROPFILES;
use windows::core::w;

/// A number that changes every time anything is copied. Cheap to read, so we can check it often
/// and only read the clipboard when something new was copied.
pub fn change_number() -> u32 {
    // SAFETY: no parameters; always safe to call.
    unsafe { GetClipboardSequenceNumber() }
}

/// The text on the clipboard, or `None` when it holds no text or asked not to be recorded.
///
/// Password managers mark what they copy with the "ExcludeClipboardContentFromMonitorProcessing"
/// format, meaning "clipboard history tools must not keep this". We respect it.
pub fn read_text() -> Option<String> {
    let _open = OpenClipboardGuard::open()?;
    if must_not_record() {
        return None;
    }

    // SAFETY: the clipboard is open; the returned handle belongs to the clipboard and is only read.
    let handle = unsafe { GetClipboardData(u32::from(CF_UNICODETEXT.0)) }.ok()?;
    let memory = HGLOBAL(handle.0);
    // SAFETY: CF_UNICODETEXT data is a global memory block holding null-terminated UTF-16 text.
    // We lock it, copy at most its size, and unlock it before returning.
    unsafe {
        let pointer = GlobalLock(memory) as *const u16;
        if pointer.is_null() {
            return None;
        }
        let max_length = GlobalSize(memory) / size_of::<u16>();
        let characters = std::slice::from_raw_parts(pointer, max_length);
        let text_length = characters
            .iter()
            .position(|&character| character == 0)
            .unwrap_or(max_length);
        let text = String::from_utf16_lossy(&characters[..text_length]);
        let _ = GlobalUnlock(memory);
        Some(text)
    }
}

/// Whether the app that copied asked clipboard history tools not to keep it (see `read_text`).
/// The clipboard must be open.
fn must_not_record() -> bool {
    // SAFETY: the format name is a valid, null-terminated wide string literal.
    let excluded_format = unsafe { RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")) };
    // SAFETY: the caller opened the clipboard; checking a format is always allowed.
    excluded_format != 0 && unsafe { IsClipboardFormatAvailable(excluded_format) }.is_ok()
}

/// The picture on the clipboard (a screenshot, an image copied from a browser...), or `None`
/// when it holds none or asked not to be recorded.
pub fn read_picture() -> Option<image::RgbaImage> {
    {
        let _open = OpenClipboardGuard::open()?;
        if must_not_record() {
            return None;
        }
    }
    let picture = arboard::Clipboard::new().ok()?.get_image().ok()?;
    image::RgbaImage::from_raw(picture.width as u32, picture.height as u32, picture.bytes.into_owned())
}

/// Puts a picture on the clipboard, replacing what was there.
pub fn write_picture(picture: &image::RgbaImage) {
    if let Ok(mut clipboard) = arboard::Clipboard::new() {
        let _ = clipboard.set_image(arboard::ImageData {
            width: picture.width() as usize,
            height: picture.height() as usize,
            bytes: std::borrow::Cow::Borrowed(picture.as_raw()),
        });
    }
}

/// Puts `text` on the clipboard, replacing what was there.
pub fn write_text(text: &str) {
    let Some(_open) = OpenClipboardGuard::open() else {
        return;
    };
    let characters: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_count = characters.len() * size_of::<u16>();

    // SAFETY: the clipboard is open. We allocate a movable block of exactly `byte_count` bytes,
    // copy the text into it while it is locked, and hand it to the clipboard. If the clipboard
    // does not take it, we free it ourselves.
    unsafe {
        let _ = EmptyClipboard();
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, byte_count) else {
            return;
        };
        let pointer = GlobalLock(memory) as *mut u16;
        if pointer.is_null() {
            let _ = GlobalFree(Some(memory));
            return;
        }
        std::ptr::copy_nonoverlapping(characters.as_ptr(), pointer, characters.len());
        let _ = GlobalUnlock(memory);
        if SetClipboardData(u32::from(CF_UNICODETEXT.0), Some(HANDLE(memory.0))).is_err() {
            let _ = GlobalFree(Some(memory));
        }
    }
}

/// Puts files on the clipboard, the same way File Explorer does for Ctrl+C, so they can be
/// pasted in a folder, a chat or an email.
pub fn write_files(paths: &[std::path::PathBuf]) {
    // The format is a DROPFILES header followed by every path as UTF-16, each ending with a
    // null character, and one more null character at the very end.
    let mut path_list: Vec<u16> = Vec::new();
    for path in paths {
        path_list.extend(path.as_os_str().to_string_lossy().encode_utf16());
        path_list.push(0);
    }
    path_list.push(0);
    let header_size = size_of::<DROPFILES>();
    let byte_count = header_size + path_list.len() * size_of::<u16>();

    let Some(_open) = OpenClipboardGuard::open() else {
        return;
    };
    // SAFETY: the clipboard is open. We allocate a movable block of exactly `byte_count` bytes,
    // write the header and the path list into it while it is locked, and hand it to the
    // clipboard. If the clipboard does not take it, we free it ourselves.
    unsafe {
        let _ = EmptyClipboard();
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, byte_count) else {
            return;
        };
        let pointer = GlobalLock(memory) as *mut u8;
        if pointer.is_null() {
            let _ = GlobalFree(Some(memory));
            return;
        }
        let header = DROPFILES {
            pFiles: header_size as u32,
            fWide: true.into(),
            ..Default::default()
        };
        std::ptr::write_unaligned(pointer.cast::<DROPFILES>(), header);
        std::ptr::copy_nonoverlapping(
            path_list.as_ptr().cast::<u8>(),
            pointer.add(header_size),
            path_list.len() * size_of::<u16>(),
        );
        let _ = GlobalUnlock(memory);
        if SetClipboardData(u32::from(CF_HDROP.0), Some(HANDLE(memory.0))).is_err() {
            let _ = GlobalFree(Some(memory));
        }
    }
}

/// Keeps the clipboard open and closes it when dropped. Only one program can have it open.
struct OpenClipboardGuard;

impl OpenClipboardGuard {
    fn open() -> Option<Self> {
        // SAFETY: opening without an owner window is allowed; we always close it in `drop`.
        unsafe { OpenClipboard(None) }.ok().map(|()| Self)
    }
}

impl Drop for OpenClipboardGuard {
    fn drop(&mut self) {
        // SAFETY: the clipboard was opened by `open`.
        let _ = unsafe { CloseClipboard() };
    }
}
