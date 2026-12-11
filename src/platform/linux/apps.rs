//! The apps installed for the user: the `.desktop` files the desktop's own app grid shows, for
//! the dock's app list (`src/app_list.rs`).

use super::desktop_files;

/// An app as the dock pins it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledApp {
    pub name: String,
    /// What the dock opens: the name of the app's `.desktop` file.
    pub target: String,
}

/// Every app in the desktop's app grid, sorted by name.
pub fn installed_apps() -> Vec<InstalledApp> {
    let mut apps: Vec<InstalledApp> = desktop_files::all()
        .iter()
        .map(|entry| InstalledApp {
            name: entry.name.clone(),
            target: entry.id.clone(),
        })
        .collect();
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps
}
