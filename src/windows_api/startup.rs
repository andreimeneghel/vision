//! "Start with Windows": an entry in the user's Run registry key, the same place the
//! Task Manager's "Startup apps" page reads from. Only affects the current user.

use anyhow::{Context, Result};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::w;

const RUN_KEY: windows::core::PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE_NAME: windows::core::PCWSTR = w!("Vision");

pub fn is_enabled() -> bool {
    // SAFETY: both names are valid wide string literals; no output buffer is passed,
    // so Windows only checks that the value exists.
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, VALUE_NAME, RRF_RT_REG_SZ, None, None, None) }.is_ok()
}

/// Starts this copy of Vision when the user signs in to Windows (or stops doing so).
pub fn set_enabled(enabled: bool) -> Result<()> {
    if enabled {
        let program_path = std::env::current_exe().context("could not find Vision's own program file")?;
        return enable_for(&program_path);
    }
    // SAFETY: both names are valid wide string literals.
    let result = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, VALUE_NAME) };
    // "Not found" means it was already off, which is what we wanted.
    if result.is_err() && is_enabled() {
        return Err(windows::core::Error::from(result.to_hresult())).context("could not turn off start with Windows");
    }
    Ok(())
}

/// Starts `program_path` when the user signs in to Windows (the installer uses this for the
/// installed copy).
pub fn enable_for(program_path: &std::path::Path) -> Result<()> {
    // Quotes keep paths with spaces working.
    let command: Vec<u16> = format!("\"{}\"", program_path.display())
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let byte_count = u32::try_from(command.len() * size_of::<u16>()).context("program path too long")?;

    // SAFETY: `command` is a null-terminated UTF-16 string of exactly `byte_count` bytes.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            VALUE_NAME,
            REG_SZ.0,
            Some(command.as_ptr().cast()),
            byte_count,
        )
    }
    .ok()
    .context("could not turn on start with Windows")
}
