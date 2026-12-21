//! What the dock's shortcut widgets do: the Recycle Bin, the Downloads folder, screenshots and
//! the Calculator.

use std::path::PathBuf;

use anyhow::{Result, bail};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_Downloads, KF_FLAG_DEFAULT, SHEmptyRecycleBinW, SHGetKnownFolderPath, SHQUERYRBINFO, SHQueryRecycleBinW,
};
use windows::core::PCWSTR;

use super::shell;

/// How many things are in the Recycle Bin (all drives), or `None` when Windows does not say.
pub fn recycle_bin_items() -> Option<u64> {
    let mut info = SHQUERYRBINFO {
        cbSize: size_of::<SHQUERYRBINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: a null root path means all drives; `info` is valid and has its size set, as documented.
    unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info) }.ok()?;
    u64::try_from(info.i64NumItems).ok()
}

/// Empties the Recycle Bin. Windows asks "are you sure?" and shows its own progress.
pub fn empty_recycle_bin() {
    // SAFETY: no window, a null root path (all drives) and no flags: the default behavior.
    if let Err(error) = unsafe { SHEmptyRecycleBinW(None, PCWSTR::null(), 0) } {
        // Emptying an already empty bin (or saying "no" to the question) is not worth a message.
        eprintln!("Recycle Bin not emptied: {error}");
    }
}

pub fn open_recycle_bin() -> Result<()> {
    shell::open("shell:RecycleBinFolder")
}

/// The user's Downloads folder, wherever Windows has it.
pub fn downloads_folder() -> Option<PathBuf> {
    // SAFETY: a valid folder id, no flags, no token (the current user). Windows returns a string
    // it allocated: it is copied, then freed once with CoTaskMemFree.
    unsafe {
        let text = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let path = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast()));
        path.filter(|path| !path.is_empty()).map(PathBuf::from)
    }
}

/// Starts the Snipping Tool, ready to select the part of the screen to copy.
pub fn open_screenshot_tool() -> Result<()> {
    if shell::open("ms-screenclip:").is_ok() {
        return Ok(());
    }
    if shell::open("snippingtool.exe").is_ok() {
        return Ok(());
    }
    bail!("could not open the Snipping Tool")
}

pub fn open_calculator() -> Result<()> {
    shell::open("calc.exe")
}

/// The Settings app.
pub fn open_settings() -> Result<()> {
    shell::open("ms-settings:")
}
