//! The list of files in the island's Files tab.
//!
//! Dropping a file on the island only remembers where it is: the file is never moved,
//! copied or changed. The list lives in memory and is empty again when Vision restarts.

use std::path::{Path, PathBuf};

/// How many files the tab keeps; dropping more forgets the oldest.
const MAX_FILES: usize = 30;

#[derive(Debug, Default)]
pub struct FileShelf {
    /// Most recently dropped first.
    files: Vec<PathBuf>,
}

impl FileShelf {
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
