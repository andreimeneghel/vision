//! The last few texts the user copied, shown in the island's clipboard tab.
//!
//! The history lives only in memory: nothing is written to disk, and it is gone when Vision
//! closes. Texts that password managers mark as private are never recorded (see
//! `windows_api::clipboard::read_text`).

use crate::windows_api::clipboard;

/// How many texts are remembered.
const HISTORY_LENGTH: usize = 12;

#[derive(Debug, Default)]
pub struct ClipboardHistory {
    /// Most recent first.
    texts: Vec<String>,
    /// The clipboard's change number when we last looked; `None` before the first look.
    last_change_number: Option<u32>,
}

impl ClipboardHistory {
    /// Records the clipboard text if something new was copied. Returns `true` if the history changed.
    pub fn check_clipboard(&mut self) -> bool {
        let change_number = clipboard::change_number();
        if self.last_change_number == Some(change_number) {
            return false;
        }
        self.last_change_number = Some(change_number);
        match clipboard::read_text() {
            Some(text) => self.remember(text),
            None => false,
        }
    }

    /// Puts an older text back on the clipboard, ready to paste.
    pub fn copy_again(&self, index: usize) {
        if let Some(text) = self.texts.get(index) {
            clipboard::write_text(text);
        }
    }

    pub fn clear(&mut self) {
        self.texts.clear();
    }

    pub fn texts(&self) -> &[String] {
        &self.texts
    }

    /// Adds `text` at the top. Copying the same text again moves it to the top instead of repeating it.
    fn remember(&mut self, text: String) -> bool {
        if text.trim().is_empty() {
            return false;
        }
        self.texts.retain(|existing| *existing != text);
        self.texts.insert(0, text);
        self.texts.truncate(HISTORY_LENGTH);
        true
    }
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

    #[test]
    fn newest_first_without_repeats_and_limited() {
        let mut history = ClipboardHistory::default();
        assert!(history.remember("a".to_string()));
        assert!(history.remember("b".to_string()));
        assert!(history.remember("a".to_string()));
        assert_eq!(history.texts(), ["a", "b"]);
        assert!(!history.remember("   ".to_string()));

        for number in 0..20 {
            history.remember(number.to_string());
        }
        assert_eq!(history.texts().len(), HISTORY_LENGTH);
        assert_eq!(history.texts()[0], "19");
    }

    #[test]
    fn preview_is_one_tidy_line() {
        assert_eq!(preview("  hello   world "), "hello world");
        assert_eq!(preview("\n\nfirst\nsecond"), "first …");
    }
}
