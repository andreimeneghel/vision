//! The `.desktop` files of the installed apps: the name, icon and command Linux menus and docks
//! show for each app (https://specifications.freedesktop.org/desktop-entry-spec/).
//!
//! Vision uses them to pin apps (a dock item's target is the file's name, like
//! "org.gnome.Nautilus.desktop"), to find their icons, and to recognize an open window's app.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub struct DesktopEntry {
    pub path: PathBuf,
    /// The file name, for example "firefox_firefox.desktop".
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    /// The program the entry starts, for example "firefox" (the first word of `Exec`).
    pub program: Option<String>,
    /// The window class the app's windows have, when it differs from the file name.
    pub window_class: Option<String>,
}

/// Every app installed for this user, read once.
pub fn all() -> &'static [DesktopEntry] {
    static ENTRIES: OnceLock<Vec<DesktopEntry>> = OnceLock::new();
    ENTRIES.get_or_init(|| {
        let mut entries: Vec<DesktopEntry> = Vec::new();
        for folder in application_folders() {
            let Ok(files) = std::fs::read_dir(&folder) else {
                continue;
            };
            for file in files.flatten() {
                let path = file.path();
                // The first folder wins, like on the desktop: the user's own copy hides the system one.
                let id = file.file_name().to_string_lossy().into_owned();
                if id.ends_with(".desktop")
                    && !entries.iter().any(|entry| entry.id == id)
                    && let Some(entry) = read(&path, id)
                {
                    entries.push(entry);
                }
            }
        }
        entries
    })
}

/// The entry for a dock target: a file name ("org.gnome.Nautilus.desktop"), the same without
/// ".desktop", or the full path of a `.desktop` file.
pub fn find(target: &str) -> Option<&'static DesktopEntry> {
    let id = Path::new(target).file_name()?.to_string_lossy();
    let id = if id.ends_with(".desktop") {
        id.into_owned()
    } else {
        format!("{id}.desktop")
    };
    all()
        .iter()
        .find(|entry| entry.id == id || entry.path == Path::new(target))
}

/// The entry of an open window, from its window class (X11's `WM_CLASS`, both parts) or the
/// name of its program.
pub fn for_window(window_classes: &[String], program: &Path) -> Option<&'static DesktopEntry> {
    let program_name = program.file_name().map(|name| name.to_string_lossy().to_lowercase());
    let matches = |entry: &DesktopEntry, wanted: &str| {
        let wanted = wanted.to_lowercase();
        entry.id.trim_end_matches(".desktop").to_lowercase() == wanted
            || entry
                .window_class
                .as_deref()
                .is_some_and(|class| class.to_lowercase() == wanted)
    };
    window_classes
        .iter()
        .find_map(|class| all().iter().find(|entry| matches(entry, class)))
        .or_else(|| {
            let program_name = program_name?;
            all().iter().find(|entry| {
                entry.program.as_deref().is_some_and(|entry_program| {
                    Path::new(entry_program)
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().to_lowercase() == program_name)
                })
            })
        })
}

/// Where apps put their `.desktop` files: the user's folder first, then the system's
/// (including Snap and Flatpak apps).
fn application_folders() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"));
    let data_dirs = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".to_owned());

    let mut folders = vec![data_home.join("applications")];
    folders.extend(
        data_dirs
            .split(':')
            .filter(|dir| !dir.is_empty())
            .map(|dir| Path::new(dir).join("applications")),
    );
    for extra in [
        PathBuf::from("/var/lib/snapd/desktop/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
        home.join(".local/share/flatpak/exports/share/applications"),
    ] {
        if !folders.contains(&extra) {
            folders.push(extra);
        }
    }
    folders
}

fn read(path: &Path, id: String) -> Option<DesktopEntry> {
    let text = std::fs::read_to_string(path).ok()?;
    parse(&text, path.to_path_buf(), id)
}

/// Reads the `[Desktop Entry]` group. Entries that are hidden or not apps are left out.
fn parse(text: &str, path: PathBuf, id: String) -> Option<DesktopEntry> {
    let mut in_main_group = false;
    let mut entry = DesktopEntry {
        path,
        id,
        name: String::new(),
        icon: None,
        program: None,
        window_class: None,
    };
    let mut is_application = false;

    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_main_group = line == "[Desktop Entry]";
            continue;
        }
        let Some((key, value)) = line.split_once('=').filter(|_| in_main_group) else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            // The name without a language ("Name[pt_BR]" is a translation, skipped).
            "Name" => entry.name = value.to_owned(),
            "Icon" => entry.icon = Some(value.to_owned()),
            "Exec" => entry.program = program_of(value),
            "StartupWMClass" => entry.window_class = Some(value.to_owned()),
            "Type" => is_application = value == "Application",
            "NoDisplay" | "Hidden" if value == "true" => return None,
            _ => {}
        }
    }
    (is_application && !entry.name.is_empty()).then_some(entry)
}

/// The program of an `Exec` line: "env GDK_BACKEND=x11 /usr/bin/app %U" -> "/usr/bin/app".
fn program_of(exec: &str) -> Option<String> {
    exec.split_whitespace()
        .map(|word| word.trim_matches('"'))
        .find(|word| *word != "env" && !word.contains('='))
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_app_entry() {
        let text = "[Desktop Entry]\nName=Files\nName[pt_BR]=Arquivos\nExec=nautilus --new-window %U\n\
                    Icon=org.gnome.Nautilus\nType=Application\nStartupWMClass=org.gnome.Nautilus\n\
                    [Desktop Action new-window]\nName=New Window\n";
        let entry = parse(
            text,
            PathBuf::from("/x/org.gnome.Nautilus.desktop"),
            "org.gnome.Nautilus.desktop".into(),
        )
        .expect("an app");
        assert_eq!(entry.name, "Files");
        assert_eq!(entry.icon.as_deref(), Some("org.gnome.Nautilus"));
        assert_eq!(entry.program.as_deref(), Some("nautilus"));
        assert_eq!(entry.window_class.as_deref(), Some("org.gnome.Nautilus"));
    }

    #[test]
    fn skips_hidden_entries_and_reads_env_commands() {
        let hidden = "[Desktop Entry]\nName=Helper\nType=Application\nNoDisplay=true\n";
        assert!(parse(hidden, PathBuf::new(), "h.desktop".into()).is_none());
        assert_eq!(
            program_of("env GDK_BACKEND=x11 /usr/bin/app %U").as_deref(),
            Some("/usr/bin/app")
        );
    }
}
