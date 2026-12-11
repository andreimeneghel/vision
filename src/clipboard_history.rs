//! The last few things the user copied (texts and pictures), shown in the island's clipboard
//! tab.
//!
//! The history is kept in the settings folder (`clipboard/history.json`, with each picture
//! as a PNG next to it), so it is still there after a restart. "Clear" and the island's "Clear
//! temporary data" delete it. Texts that password managers mark as private are never recorded
//! (see `platform::clipboard::read_text`).

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::platform::clipboard;
use crate::settings;

/// How many copies are remembered.
const HISTORY_LENGTH: usize = 20;

/// One copied thing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Clip {
    Text(String),
    /// A picture, saved as this PNG file in the history folder.
    Picture(String),
}

#[derive(Debug, Default)]
pub struct ClipboardHistory {
    /// Most recent first.
    clips: Vec<Clip>,
    /// The clipboard's change number when we last looked; `None` before the first look.
    last_change_number: Option<u32>,
}

impl ClipboardHistory {
    /// The history saved before, or an empty one.
    pub fn load() -> Self {
        let clips = folder()
            .and_then(|folder| fs::read_to_string(folder.join("history.json")).ok())
            .and_then(|json| serde_json::from_str::<Vec<Clip>>(&json).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|clip| match clip {
                Clip::Text(_) => true,
                Clip::Picture(file) => picture_path(file).is_some_and(|path| path.exists()),
            })
            .collect();
        Self {
            clips,
            last_change_number: None,
        }
    }

    /// Records what is on the clipboard if something new was copied. Returns `true` if the
    /// history changed.
    pub fn check_clipboard(&mut self) -> bool {
        let change_number = clipboard::change_number();
        if self.last_change_number == Some(change_number) {
            return false;
        }
        self.last_change_number = Some(change_number);
        let clip = match clipboard::read_text() {
            Some(text) => Clip::Text(text),
            None => match clipboard::read_picture().and_then(|picture| save_picture(&picture)) {
                Some(file) => Clip::Picture(file),
                None => return false,
            },
        };
        let changed = self.remember(clip);
        if changed {
            self.save();
        }
        changed
    }

    /// Puts an older copy back on the clipboard, ready to paste.
    pub fn copy_again(&self, index: usize) {
        match self.clips.get(index) {
            Some(Clip::Text(text)) => clipboard::write_text(text),
            Some(Clip::Picture(file)) => {
                if let Some(picture) = picture_path(file).and_then(|path| image::open(path).ok()) {
                    clipboard::write_picture(&picture.to_rgba8());
                }
            }
            None => {}
        }
    }

    /// Forgets everything and deletes the saved history.
    pub fn clear(&mut self) {
        self.clips.clear();
        if let Some(folder) = folder() {
            let _ = fs::remove_dir_all(folder);
        }
    }

    pub fn clips(&self) -> &[Clip] {
        &self.clips
    }

    /// Adds `clip` at the top. Copying the same thing again moves it to the top instead of
    /// repeating it.
    fn remember(&mut self, clip: Clip) -> bool {
        if let Clip::Text(text) = &clip
            && text.trim().is_empty()
        {
            return false;
        }
        self.clips.retain(|existing| *existing != clip);
        self.clips.insert(0, clip);
        self.clips.truncate(HISTORY_LENGTH);
        true
    }

    /// Writes the list and deletes pictures that are no longer in it.
    fn save(&self) {
        let Some(folder) = folder() else {
            return;
        };
        if fs::create_dir_all(&folder).is_err() {
            return;
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.clips) {
            let _ = fs::write(folder.join("history.json"), json);
        }
        let kept: Vec<&str> = self
            .clips
            .iter()
            .filter_map(|clip| match clip {
                Clip::Picture(file) => Some(file.as_str()),
                Clip::Text(_) => None,
            })
            .collect();
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".png") && !kept.contains(&name.as_str()) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

/// The history folder (`clipboard` in the settings folder).
fn folder() -> Option<PathBuf> {
    settings::settings_folder().ok().map(|folder| folder.join("clipboard"))
}

pub fn picture_path(file: &str) -> Option<PathBuf> {
    folder().map(|folder| folder.join(file))
}

/// Saves a copied picture as a PNG named after its content (the same picture copied twice is
/// one file). Returns the file name.
fn save_picture(picture: &image::RgbaImage) -> Option<String> {
    let mut hasher = DefaultHasher::new();
    picture.dimensions().hash(&mut hasher);
    picture.as_raw().hash(&mut hasher);
    let file = format!("{:016x}.png", hasher.finish());
    let path = picture_path(&file)?;
    fs::create_dir_all(path.parent()?).ok()?;
    if !path.exists() {
        picture.save(&path).ok()?;
    }
    Some(file)
}

/// One line that fits in the island: the first non-empty line, with spaces tidied up.
pub fn preview(text: &str) -> String {
    let first_line = text.lines().find(|line| !line.trim().is_empty()).unwrap_or("");
    let tidy: Vec<&str> = first_line.split_whitespace().collect();
    let mut preview = tidy.join(" ");
    if text.trim().lines().count() > 1 {
        preview.push_str(" …");
    }
    preview
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Clip {
        Clip::Text(text.to_string())
    }

    #[test]
    fn newest_first_without_repeats_and_limited() {
        let mut history = ClipboardHistory::default();
        assert!(history.remember(text("a")));
        assert!(history.remember(Clip::Picture("1.png".into())));
        assert!(history.remember(text("a")));
        assert_eq!(history.clips(), [text("a"), Clip::Picture("1.png".into())]);
        assert!(!history.remember(text("   ")));

        for number in 0..30 {
            history.remember(text(&number.to_string()));
        }
        assert_eq!(history.clips().len(), HISTORY_LENGTH);
        assert_eq!(history.clips()[0], text("29"));
    }

    #[test]
    fn the_saved_list_reads_back() {
        let clips = vec![text("hello"), Clip::Picture("ab.png".into())];
        let json = serde_json::to_string(&clips).unwrap();
        assert_eq!(json, r#"[{"text":"hello"},{"picture":"ab.png"}]"#);
        assert_eq!(serde_json::from_str::<Vec<Clip>>(&json).unwrap(), clips);
    }

    #[test]
    fn preview_is_one_tidy_line() {
        assert_eq!(preview("  hello   world "), "hello world");
        assert_eq!(preview("\n\nfirst\nsecond"), "first …");
    }
}
