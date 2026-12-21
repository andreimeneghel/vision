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
    let mut expanded_target = expand_environment_variables(target)?;
    // A program pinned from a version folder the app has since deleted (see `newer_version_of`).
    if !std::path::Path::new(&expanded_target).exists()
        && let Some(newer) = super::icons::newer_version_of(std::path::Path::new(&expanded_target))
    {
        expanded_target = newer;
    }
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

/// A command that runs `program` without showing a window. `cmd /c` finds the program
/// whether it is an .exe or a script like the .cmd files npm installs.
pub fn hidden_command(program: &str, arguments: &[&str]) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = std::process::Command::new("cmd.exe");
    command
        .arg("/c")
        .arg(program)
        .args(arguments)
        .creation_flags(CREATE_NO_WINDOW);
    command
}

/// Whether `program` (a name without extension, like "claude") can be run from the command
/// line: like `cmd`, tries each extension in `PATHEXT` (".exe", ".cmd"...) in the search path.
pub fn program_exists(program: &str) -> bool {
    let extensions = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_owned());
    extensions
        .split(';')
        .filter(|extension| !extension.is_empty())
        .any(|extension| super::icons::find_program_in_search_path(&format!("{program}{extension}")).is_some())
}

/// Opens a console window in the user's folder running `command`. The window closes when the
/// command ends.
pub fn run_in_terminal(command: &str) -> Result<std::process::Child> {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    let home = std::env::var_os("USERPROFILE").unwrap_or_default();
    let terminal = std::process::Command::new("cmd.exe")
        .args(["/c", command])
        .current_dir(home)
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn()?;
    Ok(terminal)
}

/// Opens the sound page of the Settings app.
pub fn open_sound_settings() -> Result<()> {
    open("ms-settings:sound")
}
