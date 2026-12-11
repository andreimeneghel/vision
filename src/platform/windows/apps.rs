//! The apps installed for the user: the "All apps" list of the Start menu (Windows' Apps
//! folder, `shell:AppsFolder`), with Store apps like Calculator and Terminal, for the dock's
//! app list (`src/app_list.rs`).

use std::path::Path;

use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Storage::EnhancedStorage::{PKEY_Link_Arguments, PKEY_Link_TargetParsingPath};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2, KF_FLAG_DEFAULT,
    SHCreateItemInKnownFolder, SHGetKnownFolderItem, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};
use windows::core::{HSTRING, Interface, PWSTR};

/// An app as the dock pins it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledApp {
    pub name: String,
    /// What the dock opens: the program when the app only starts it (so the dock can show when
    /// it is open), else the app's place in the Apps folder, like
    /// "shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".
    pub target: String,
}

/// Every app in the Start menu's "All apps", sorted by name. Uninstallers and documents
/// (help files, web links) are left out. Takes a moment: call it on a background thread.
pub fn installed_apps() -> Vec<InstalledApp> {
    // The Apps folder uses COM, which must be started on this thread. Starting it twice is
    // harmless: the call then only reports that it was already started.
    // SAFETY: no reserved pointer is passed, as documented.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };

    let mut apps: Vec<InstalledApp> = all_items().iter().filter_map(app_of).collect();
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps.dedup_by(|second, first| first.name.eq_ignore_ascii_case(&second.name));
    apps
}

/// The items of the Apps folder.
fn all_items() -> Vec<IShellItem> {
    let mut items = Vec::new();
    // SAFETY: FOLDERID_AppsFolder is a known folder id; the enumerator fills one slot at a
    // time and tells how many it filled.
    unsafe {
        let Ok(folder) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) else {
            return items;
        };
        let Ok(enumerator) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else {
            return items;
        };
        loop {
            let mut slot = [None];
            let mut fetched = 0;
            if enumerator.Next(&mut slot, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            if let Some(item) = slot[0].take() {
                items.push(item);
            }
        }
    }
    items
}

fn app_of(item: &IShellItem) -> Option<InstalledApp> {
    let name = display_name(item, SIGDN_NORMALDISPLAY)?;
    let lowercase = name.to_lowercase();
    if lowercase.contains("uninstall") || lowercase.contains("desinstalar") {
        return None;
    }
    let in_apps_folder = format!("shell:AppsFolder\\{}", display_name(item, SIGDN_PARENTRELATIVEPARSING)?);

    // A desktop app's entry is a Start menu shortcut: look at what it starts.
    let item2: IShellItem2 = item.cast().ok()?;
    let Some(link_target) = property_text(&item2, &PKEY_Link_TargetParsingPath) else {
        // Store apps (and apps without a shortcut) are opened through the Apps folder.
        return Some(InstalledApp {
            name,
            target: in_apps_folder,
        });
    };
    if !link_target.to_lowercase().ends_with(".exe") {
        // A help file, a web page, a folder...: not an app.
        return None;
    }
    let has_arguments = property_text(&item2, &PKEY_Link_Arguments).is_some_and(|arguments| !arguments.is_empty());
    let target = if !has_arguments && Path::new(&link_target).exists() {
        link_target
    } else {
        in_apps_folder
    };
    Some(InstalledApp { name, target })
}

/// The program the app `app_id` starts, for a desktop app whose Start menu shortcut carries an
/// app id. `None` for a Store app or an unknown id. COM must be started on this thread.
pub fn program_of(app_id: &str) -> Option<String> {
    // SAFETY: `app_id` is an owned HSTRING; an unknown id is an error, read as `None`.
    let item: IShellItem2 =
        unsafe { SHCreateItemInKnownFolder(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, &HSTRING::from(app_id)) }.ok()?;
    property_text(&item, &PKEY_Link_TargetParsingPath)
}

fn display_name(item: &IShellItem, kind: SIGDN) -> Option<String> {
    // SAFETY: Windows returns a string it allocated; it is copied, then freed with CoTaskMemFree.
    unsafe {
        let text = item.GetDisplayName(kind).ok()?;
        take_string(text)
    }
}

fn property_text(item: &IShellItem2, key: &PROPERTYKEY) -> Option<String> {
    // SAFETY: as in `display_name`; a missing property is an error, read as `None`.
    unsafe {
        let text = item.GetString(key).ok()?;
        take_string(text)
    }
}

/// Copies a string Windows allocated with CoTaskMemAlloc, then frees it.
///
/// # Safety
/// `text` must come from a call that hands its ownership to the caller.
unsafe fn take_string(text: PWSTR) -> Option<String> {
    // SAFETY: `text` is a valid null-terminated string owned by us (see above).
    let copy = unsafe { text.to_string() }.ok();
    // SAFETY: freed exactly once, after the copy.
    unsafe { CoTaskMemFree(Some(text.0.cast())) };
    copy.filter(|text| !text.is_empty())
}
