//! Opens programs, folders, files and websites the same way a double-click would.

use anyhow::{Context, Result, bail};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, w};

/// Opens `target`: a program ("notepad.exe"), a folder, a file or a website address.
///
/// Environment variables written like `%USERPROFILE%` are replaced by their values first.
pub fn open(target: &str) -> Result<()> {
    let expanded_target = expand_environment_variables(target)?;
    let target_text = HSTRING::from(expanded_target.as_str());

    // SAFETY: every text parameter is a valid, null-terminated wide string
    // (or None) that lives until the call returns.
    let result = unsafe { ShellExecuteW(None, w!("open"), &target_text, None, None, SW_SHOWNORMAL) };

    // ShellExecuteW reports success with a value greater than 32 (documented Windows behavior).
    if result.0 as usize <= 32 {
        bail!("Windows could not open \"{expanded_target}\"");
    }
    Ok(())
}

/// Opens a text file in the app the user chose for its type, or in Notepad when there is none.
pub fn edit_text_file(path: &std::path::Path) -> Result<()> {
    let path_text = path.to_string_lossy();
    if open(&path_text).is_ok() {
        return Ok(());
    }
    let notepad_argument = HSTRING::from(format!("\"{path_text}\""));
    // SAFETY: every text parameter is a valid, null-terminated wide string that lives until the call returns.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            w!("notepad.exe"),
            &notepad_argument,
            None,
            SW_SHOWNORMAL,
        )
    };
    if result.0 as usize <= 32 {
        bail!("Windows could not open \"{path_text}\"");
    }
    Ok(())
}

/// Opens File Explorer on the folder that holds `path`, with the file selected.
pub fn show_in_folder(path: &std::path::Path) -> Result<()> {
    let arguments = HSTRING::from(format!("/select,\"{}\"", path.display()));
    // SAFETY: every text parameter is a valid, null-terminated wide string that lives until the call returns.
    let result = unsafe { ShellExecuteW(None, w!("open"), w!("explorer.exe"), &arguments, None, SW_SHOWNORMAL) };
    if result.0 as usize <= 32 {
        bail!("Windows could not show \"{}\" in its folder", path.display());
    }
    Ok(())
}

/// Replaces `%NAME%` parts of `text` with the value of the environment variable NAME.
pub fn expand_environment_variables(text: &str) -> Result<String> {
    let source = HSTRING::from(text);

    // First call: ask Windows how many characters the result needs (including the final null).
    // SAFETY: `source` is a valid, null-terminated wide string; no output buffer is passed.
    let needed_length = unsafe { ExpandEnvironmentStringsW(&source, None) };
    if needed_length == 0 {
        bail!("could not read environment variables in \"{text}\"");
    }

    // Second call: write the result into a buffer of exactly that size.
    let mut buffer = vec![0u16; needed_length as usize];
    // SAFETY: `buffer` is writable and has the length Windows asked for.
    let written_length = unsafe { ExpandEnvironmentStringsW(&source, Some(&mut buffer)) };
    if written_length == 0 || written_length > needed_length {
        bail!("could not read environment variables in \"{text}\"");
    }

    // Drop the final null character before converting to a Rust string.
    let text_length = written_length as usize - 1;
    String::from_utf16(&buffer[..text_length])
        .with_context(|| format!("\"{text}\" has characters that are not valid text"))
}
