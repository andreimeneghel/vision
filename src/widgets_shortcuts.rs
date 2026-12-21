//! The dock's shortcut widgets: Recycle Bin, Downloads, Screenshot, Lock screen and Calculator
//! (see `ui/widgets_shortcuts.slint`).
//!
//! Their buttons open things through `crate::platform::shortcuts`. Two of them also show a
//! number (is the Recycle Bin full, how many files arrived in Downloads today), which a
//! background thread refreshes every few seconds.

use std::path::Path;
use std::thread;
use std::time::{Duration, SystemTime};

use slint::ComponentHandle;

use crate::platform::shortcuts;
use crate::ui::{DockWindow, Shortcuts};

/// How often the Recycle Bin and the Downloads folder are looked at again.
const REFRESH_EVERY: Duration = Duration::from_secs(15);
/// Downloads counts the files that arrived in this long.
const RECENT: Duration = Duration::from_secs(24 * 60 * 60);
/// A Downloads folder with more entries than this is not counted past it.
const MOST_ENTRIES_LOOKED_AT: usize = 5_000;

/// Connects the shortcut widgets of `dock` and keeps their numbers up to date.
pub fn start(dock: &DockWindow) {
    let shortcuts_of_dock = dock.global::<Shortcuts>();
    shortcuts_of_dock.on_open_recycle_bin(|| report("the Recycle Bin", shortcuts::open_recycle_bin()));
    shortcuts_of_dock.on_open_downloads(|| match shortcuts::downloads_folder() {
        Some(folder) => report("Downloads", crate::platform::shell::open(&folder.to_string_lossy())),
        None => eprintln!("Could not find the Downloads folder"),
    });
    shortcuts_of_dock.on_open_screenshot(|| report("the screenshot tool", shortcuts::open_screenshot_tool()));
    shortcuts_of_dock.on_open_calculator(|| report("the Calculator", shortcuts::open_calculator()));
    shortcuts_of_dock.on_open_settings(|| report("the settings", shortcuts::open_settings()));
    shortcuts_of_dock.on_show_desktop(crate::platform::running_apps::toggle_desktop);

    let dock = dock.as_weak();
    thread::spawn(move || {
        loop {
            let recycle_bin_items = shortcuts::recycle_bin_items().unwrap_or(0);
            let recent_downloads = shortcuts::downloads_folder()
                .map(|folder| count_recent_files(&folder, SystemTime::now()))
                .unwrap_or(0);

            let dock = dock.clone();
            let shown = slint::invoke_from_event_loop(move || {
                if let Some(dock) = dock.upgrade() {
                    let shortcuts_of_dock = dock.global::<Shortcuts>();
                    shortcuts_of_dock.set_recycle_bin_items(i32::try_from(recycle_bin_items).unwrap_or(i32::MAX));
                    shortcuts_of_dock.set_recent_downloads(i32::try_from(recent_downloads).unwrap_or(i32::MAX));
                }
            });
            // It only fails when the app is closing.
            if shown.is_err() {
                return;
            }
            thread::sleep(REFRESH_EVERY);
        }
    });
}

/// Empties the Recycle Bin. Called from the widget's right-click menu. Windows asks to confirm
/// and may take a while, so it runs away from the user interface thread.
pub fn empty_recycle_bin() {
    thread::spawn(shortcuts::empty_recycle_bin);
}

fn report(what: &str, result: anyhow::Result<()>) {
    if let Err(error) = result {
        eprintln!("Could not open {what}: {error:#}");
    }
}

/// How many files in `folder` were changed in the 24 hours before `now`. Folders, hidden files
/// and downloads that are not finished (".crdownload", ".part"...) are not counted.
fn count_recent_files(folder: &Path, now: SystemTime) -> usize {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 0;
    };
    entries
        .take(MOST_ENTRIES_LOOKED_AT)
        .filter_map(Result::ok)
        .filter(|entry| !is_unfinished_or_hidden(&entry.file_name().to_string_lossy()))
        .filter_map(|entry| entry.metadata().ok())
        .filter(|metadata| metadata.is_file())
        .filter_map(|metadata| metadata.modified().ok())
        .filter(|modified| now.duration_since(*modified).is_ok_and(|age| age <= RECENT))
        .count()
}

fn is_unfinished_or_hidden(name: &str) -> bool {
    let name = name.to_lowercase();
    name.starts_with('.')
        || name == "desktop.ini"
        || [".crdownload", ".part", ".tmp", ".download", ".opdownload"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unfinished_downloads_and_system_files_are_skipped() {
        assert!(is_unfinished_or_hidden("video.mp4.crdownload"));
        assert!(is_unfinished_or_hidden("Unconfirmed 123.CRDOWNLOAD"));
        assert!(is_unfinished_or_hidden("desktop.ini"));
        assert!(is_unfinished_or_hidden(".hidden"));
        assert!(!is_unfinished_or_hidden("invoice.pdf"));
    }

    #[test]
    fn only_files_from_the_last_day_are_counted() {
        let folder = std::env::temp_dir().join(format!("vision-downloads-test-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("a folder")).unwrap();
        std::fs::write(folder.join("new.txt"), "x").unwrap();
        std::fs::write(folder.join("half.crdownload"), "x").unwrap();

        let now = SystemTime::now();
        assert_eq!(count_recent_files(&folder, now), 1);
        // Two days later, the same file is old.
        assert_eq!(
            count_recent_files(&folder, now + Duration::from_secs(2 * 24 * 60 * 60)),
            0
        );
        // A folder that does not exist counts nothing.
        assert_eq!(count_recent_files(&folder.join("missing"), now), 0);

        std::fs::remove_dir_all(&folder).unwrap();
    }
}
