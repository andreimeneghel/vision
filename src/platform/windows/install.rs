//! What the installer needs from Windows: a Start menu shortcut, the entry in
//! Settings > Apps > Installed apps (with its Uninstall button), "Pin to Vision Dock" in File
//! Explorer's right-click menu, and simple message boxes.
//! Everything is per user (no administrator rights needed).

use std::path::Path;

use anyhow::{Context, Result};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW,
    RegDeleteTreeW, RegSetValueExW,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_YESNO, MessageBoxW,
};
use windows::core::{HSTRING, Interface, PCWSTR, w};

/// The registry key Windows reads to list installed apps for the current user.
const UNINSTALL_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Vision");

/// What Settings > Apps shows about Vision.
pub struct InstalledApp<'a> {
    pub name: &'a str,
    pub version: &'a str,
    pub publisher: &'a str,
    pub program: &'a Path,
    pub folder: &'a Path,
    /// The command Windows runs when the user clicks Uninstall.
    pub uninstall_command: &'a str,
    pub size_in_kilobytes: u32,
}

/// Creates (or replaces) a shortcut file at `shortcut` that starts `target`.
pub fn create_shortcut(shortcut: &Path, target: &Path, description: &str) -> Result<()> {
    // SAFETY: COM must be started on this thread before creating COM objects. If it is already
    // started (in any mode) the call fails harmlessly and COM stays usable.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };

    // SAFETY: ShellLink is the system's shortcut object; all strings are owned HSTRINGs that
    // live until each call returns.
    unsafe {
        let link: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).context("could not create a shortcut")?;
        link.SetPath(&HSTRING::from(target.as_os_str()))?;
        if let Some(folder) = target.parent() {
            link.SetWorkingDirectory(&HSTRING::from(folder.as_os_str()))?;
        }
        link.SetDescription(&HSTRING::from(description))?;
        let file: IPersistFile = link.cast()?;
        file.Save(&HSTRING::from(shortcut.as_os_str()), true)
            .with_context(|| format!("could not save {}", shortcut.display()))?;
    }
    Ok(())
}

/// Adds Vision to Settings > Apps > Installed apps.
pub fn register_installed_app(app: &InstalledApp) -> Result<()> {
    let mut key = HKEY::default();
    // SAFETY: the key name is a valid wide string literal and `key` receives the opened key,
    // which is closed below.
    unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            UNINSTALL_KEY,
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        )
    }
    .ok()
    .context("could not add Vision to the installed apps")?;

    let program = app.program.display().to_string();
    let result = (|| -> Result<()> {
        set_text(key, w!("DisplayName"), app.name)?;
        set_text(key, w!("DisplayVersion"), app.version)?;
        set_text(key, w!("Publisher"), app.publisher)?;
        set_text(key, w!("DisplayIcon"), &program)?;
        set_text(key, w!("InstallLocation"), &app.folder.display().to_string())?;
        set_text(key, w!("UninstallString"), app.uninstall_command)?;
        // There is nothing to "modify" or "repair": hide those buttons.
        set_number(key, w!("NoModify"), 1)?;
        set_number(key, w!("NoRepair"), 1)?;
        set_number(key, w!("EstimatedSize"), app.size_in_kilobytes)
    })();
    // SAFETY: `key` was opened above and is not used after this.
    let _ = unsafe { RegCloseKey(key) };
    result
}

/// What gets "Pin to Vision Dock": every file (`*`, so programs and shortcuts too), folders and
/// drives.
const PIN_COMMAND_KEYS: [&str; 3] = [
    "Software\\Classes\\*\\shell\\VisionPin",
    "Software\\Classes\\Directory\\shell\\VisionPin",
    "Software\\Classes\\Drive\\shell\\VisionPin",
];

/// Keys earlier versions wrote (programs and shortcuts only). `*` covers them now, and keeping
/// them would show the entry twice, so installing and uninstalling remove them.
const OLD_PIN_COMMAND_KEYS: [&str; 2] = [
    "Software\\Classes\\exefile\\shell\\VisionPin",
    "Software\\Classes\\lnkfile\\shell\\VisionPin",
];

/// Adds `label` ("Pin to Vision Dock") to the right-click menu of files, folders, drives and
/// shortcuts in File Explorer; it runs `vision.exe pin <path>`. Windows 11 lists it under "Show more options"
/// (its short menu only takes Store-packaged apps' commands). The Start menu's own menu cannot
/// be changed by apps.
pub fn register_pin_command(program: &Path, label: &str) -> Result<()> {
    let program = program.display().to_string();
    remove_keys(&OLD_PIN_COMMAND_KEYS);
    for key_name in PIN_COMMAND_KEYS {
        let key = create_key(key_name)?;
        let result = set_text(key, PCWSTR::null(), label).and_then(|()| set_text(key, w!("Icon"), &program));
        // SAFETY: `key` was opened by `create_key` and is not used after this.
        let _ = unsafe { RegCloseKey(key) };
        result?;

        let key = create_key(&format!("{key_name}\\command"))?;
        let result = set_text(key, PCWSTR::null(), &format!("\"{program}\" pin \"%1\""));
        // SAFETY: as above.
        let _ = unsafe { RegCloseKey(key) };
        result?;
    }
    Ok(())
}

/// Removes "Pin to Vision Dock" from File Explorer.
pub fn unregister_pin_command() {
    remove_keys(&PIN_COMMAND_KEYS);
    remove_keys(&OLD_PIN_COMMAND_KEYS);
}

fn remove_keys(key_names: &[&str]) {
    for key_name in key_names {
        // SAFETY: the key name is an owned wide string. "Not found" is fine: already removed.
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(*key_name)) };
    }
}

/// Opens (creating if needed) a key under HKEY_CURRENT_USER, to write; close it with RegCloseKey.
fn create_key(name: &str) -> Result<HKEY> {
    let mut key = HKEY::default();
    // SAFETY: the key name is an owned wide string and `key` receives the opened key.
    unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(name),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        )
    }
    .ok()
    .with_context(|| format!("could not open the registry key {name}"))?;
    Ok(key)
}

/// Removes Vision from Settings > Apps > Installed apps.
pub fn unregister_installed_app() {
    // SAFETY: the key name is a valid wide string literal. "Not found" is fine: already removed.
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, UNINSTALL_KEY) };
}

fn set_text(key: HKEY, name: PCWSTR, value: &str) -> Result<()> {
    let text: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: the bytes are the null-terminated UTF-16 text, as REG_SZ expects.
    let bytes = unsafe { std::slice::from_raw_parts(text.as_ptr().cast::<u8>(), text.len() * 2) };
    // SAFETY: `key` is an open key with write access; `name` is a valid wide string literal.
    unsafe { RegSetValueExW(key, name, None, REG_SZ, Some(bytes)) }
        .ok()
        .context("could not write to the registry")
}

fn set_number(key: HKEY, name: PCWSTR, value: u32) -> Result<()> {
    // SAFETY: `key` is an open key with write access; the bytes are one 32-bit number.
    unsafe { RegSetValueExW(key, name, None, REG_DWORD, Some(&value.to_le_bytes())) }
        .ok()
        .context("could not write to the registry")
}

/// Asks a yes / no question in a standard Windows message box.
pub fn ask_yes_no(title: &str, question: &str) -> bool {
    // SAFETY: both texts are owned HSTRINGs that live until the call returns.
    let answer = unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(question),
            &HSTRING::from(title),
            MB_YESNO | MB_ICONQUESTION,
        )
    };
    answer == IDYES
}

pub fn tell(title: &str, message: &str) {
    // SAFETY: both texts are owned HSTRINGs that live until the call returns.
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(message),
            &HSTRING::from(title),
            MB_OK | MB_ICONINFORMATION,
        )
    };
}
