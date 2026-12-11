//! The list of files in the island's Files tab.
//!
//! Dropping a file on the island only remembers where it is, like a shortcut: the file is
//! never moved, copied or changed. The list is kept in the settings folder (`shelf.json`), so
//! it is still there after a restart; the island's "Clear temporary data" empties it.

use std::fs;
use std::path::{Path, PathBuf};

use crate::settings;

/// How many files the tab keeps; dropping more forgets the oldest.
const MAX_FILES: usize = 30;

#[derive(Debug, Default)]
pub struct FileShelf {
    /// Most recently dropped first.
    files: Vec<PathBuf>,
}

impl FileShelf {
    /// The list saved before, without files that were deleted or moved since.
    pub fn load() -> Self {
        let files = list_path()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|json| serde_json::from_str::<Vec<PathBuf>>(&json).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|file| file.exists())
            .collect();
        Self { files }
    }

    /// Writes the list, to find it again after a restart.
    pub fn save(&self) {
        let Some(path) = list_path() else {
            return;
        };
        if let (Some(folder), Ok(json)) = (path.parent(), serde_json::to_string_pretty(&self.files))
            && fs::create_dir_all(folder).is_ok()
        {
            let _ = fs::write(path, json);
        }
    }
    /// Adds a dropped file at the front. Dropping it again moves it to the front.
    pub fn add(&mut self, path: PathBuf) {
        self.files.retain(|existing| *existing != path);
        self.files.insert(0, path);
        self.files.truncate(MAX_FILES);
    }

    pub fn remove(&mut self, index: usize) {
        if index < self.files.len() {
            self.files.remove(index);
        }
    }

    pub fn clear(&mut self) {
        self.files.clear();
    }

    pub fn get(&self, index: usize) -> Option<&Path> {
        self.files.get(index).map(PathBuf::as_path)
    }

    pub fn files(&self) -> &[PathBuf] {
        &self.files
    }
}

fn list_path() -> Option<PathBuf> {
    settings::settings_folder().ok().map(|folder| folder.join("shelf.json"))
}

/// The name shown under a file: "report.pdf" for "C:\Users\me\report.pdf".
pub fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_without_repeats() {
        let mut shelf = FileShelf::default();
        shelf.add(PathBuf::from("C:\\a.txt"));
        shelf.add(PathBuf::from("C:\\b.txt"));
        shelf.add(PathBuf::from("C:\\a.txt"));
        assert_eq!(shelf.files(), [PathBuf::from("C:\\a.txt"), PathBuf::from("C:\\b.txt")]);

        shelf.remove(0);
        shelf.remove(5);
        assert_eq!(shelf.get(0), Some(Path::new("C:\\b.txt")));
    }

    #[test]
    fn keeps_a_limited_number() {
        let mut shelf = FileShelf::default();
        for number in 0..40 {
            shelf.add(PathBuf::from(format!("C:\\{number}.txt")));
        }
        assert_eq!(shelf.files().len(), MAX_FILES);
    }

    #[test]
    fn display_name_is_the_file_name() {
        assert_eq!(display_name(&Path::new("documents").join("report.pdf")), "report.pdf");
        // A drive or the root folder has no file name: it is shown as it is.
        let root = if cfg!(windows) { "C:\\" } else { "/" };
        assert_eq!(display_name(Path::new(root)), root);
    }
}
