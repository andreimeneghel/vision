//! Vision's languages.
//!
//! Texts are written in English in the code: `@tr("...")` in the `.slint` files and
//! [`tr`] in Rust. Each other language is one file, `lang/<code>/LC_MESSAGES/vision.po`,
//! with the English text (`msgid`) and its translation (`msgstr`). The same file serves both
//! sides: `build.rs` puts it into the user interface, and [`tr`] reads it for the few texts
//! made in Rust (the dock's right-click menu, update messages...).
//!
//! To add a language: copy `lang/pt-BR`, translate every `msgstr`, and add a line to
//! [`LANGUAGES`]. The tests check that nothing is left out.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Language {
    /// The folder name in `lang/`, for example "pt-BR". "en" is the text in the code.
    pub code: &'static str,
    /// The name people know their language by, written in that language.
    pub name: &'static str,
    /// The contents of the `.po` file; empty for English.
    translations: &'static str,
}

pub const LANGUAGES: [Language; 6] = [
    Language {
        code: "en",
        name: "English",
        translations: "",
    },
    Language {
        code: "pt-BR",
        name: "Português",
        translations: include_str!("../lang/pt-BR/LC_MESSAGES/vision.po"),
    },
    Language {
        code: "es",
        name: "Español",
        translations: include_str!("../lang/es/LC_MESSAGES/vision.po"),
    },
    Language {
        code: "fr",
        name: "Français",
        translations: include_str!("../lang/fr/LC_MESSAGES/vision.po"),
    },
    Language {
        code: "de",
        name: "Deutsch",
        translations: include_str!("../lang/de/LC_MESSAGES/vision.po"),
    },
    Language {
        code: "ru",
        name: "Русский",
        translations: include_str!("../lang/ru/LC_MESSAGES/vision.po"),
    },
];

/// The `language` setting meaning "the language the system is in".
pub const AUTOMATIC: &str = "auto";

/// Index in [`LANGUAGES`] of the language in use.
static CURRENT: AtomicUsize = AtomicUsize::new(0);

/// Switches every window and [`tr`] to the language of the `language` setting: a code from
/// [`LANGUAGES`], or [`AUTOMATIC`]. Must be called after the first window was created.
pub fn apply(setting: &str) {
    let index = index_for_setting(setting, &crate::platform::clock::user_language());
    CURRENT.store(index, Ordering::Relaxed);
    if let Err(error) = slint::select_bundled_translation(LANGUAGES[index].code) {
        eprintln!("Could not switch the language: {error}");
    }
}

/// The choices of the menu: "Automatic", then every language by its own name.
pub fn choices() -> Vec<String> {
    std::iter::once(tr("Automatic"))
        .chain(LANGUAGES.iter().map(|language| language.name.to_owned()))
        .collect()
}

/// The index in [`choices`] of the `language` setting.
pub fn choice_for_setting(setting: &str) -> usize {
    LANGUAGES
        .iter()
        .position(|language| language.code == setting)
        .map_or(0, |index| index + 1)
}

/// The `language` setting for the index of a choice in [`choices`].
pub fn setting_for_choice(choice: usize) -> &'static str {
    choice
        .checked_sub(1)
        .and_then(|index| LANGUAGES.get(index))
        .map_or(AUTOMATIC, |language| language.code)
}

/// The language in use.
pub fn current() -> &'static Language {
    &LANGUAGES[CURRENT.load(Ordering::Relaxed)]
}

/// `english` in the language in use. Texts without a translation stay in English.
pub fn tr(english: &str) -> String {
    let index = CURRENT.load(Ordering::Relaxed);
    translations(index)
        .get(english)
        .cloned()
        .unwrap_or_else(|| english.to_owned())
}

fn index_for_setting(setting: &str, system_language: &str) -> usize {
    let wanted = if setting == AUTOMATIC { system_language } else { setting };
    let base = |code: &str| code.split(['-', '_']).next().unwrap_or_default().to_lowercase();
    LANGUAGES
        .iter()
        .position(|language| language.code.eq_ignore_ascii_case(wanted))
        // "pt-PT" or "pt" still gets Portuguese.
        .or_else(|| {
            LANGUAGES
                .iter()
                .position(|language| base(language.code) == base(wanted))
        })
        .unwrap_or(0)
}

/// The translations of `LANGUAGES[index]`, read once.
fn translations(index: usize) -> &'static HashMap<String, String> {
    static READ: [OnceLock<HashMap<String, String>>; LANGUAGES.len()] = [const { OnceLock::new() }; LANGUAGES.len()];
    READ[index].get_or_init(|| read_po(LANGUAGES[index].translations))
}

/// Reads the `msgid` / `msgstr` pairs of a `.po` file. Texts with plural forms are only used by
/// the user interface (Slint reads them itself), so they are skipped here.
fn read_po(po: &str) -> HashMap<String, String> {
    let mut translations = HashMap::new();
    let mut english: Option<String> = None;
    let mut translated: Option<String> = None;
    // Which of the two the next "continued" line belongs to.
    let mut reading_translation = false;

    let mut finish = |english: &mut Option<String>, translated: &mut Option<String>| {
        if let (Some(english), Some(translated)) = (english.take(), translated.take())
            && !english.is_empty()
            && !translated.is_empty()
        {
            translations.insert(english, translated);
        }
    };

    for line in po.lines().map(str::trim) {
        if let Some(text) = line.strip_prefix("msgid ") {
            finish(&mut english, &mut translated);
            english = Some(unquote(text));
            reading_translation = false;
        } else if let Some(text) = line.strip_prefix("msgstr ") {
            translated = Some(unquote(text));
            reading_translation = true;
        } else if line.starts_with("msgid_plural") || line.starts_with("msgstr[") {
            english = None;
            translated = None;
        } else if line.starts_with('"') {
            let target = if reading_translation {
                &mut translated
            } else {
                &mut english
            };
            if let Some(text) = target {
                text.push_str(&unquote(line));
            }
        }
    }
    finish(&mut english, &mut translated);
    translations
}

/// `"Line one\nsays \"hi\""` -> the text with real line breaks and quotes.
fn unquote(quoted: &str) -> String {
    let inner = quoted.trim().trim_start_matches('"').trim_end_matches('"');
    let mut text = String::with_capacity(inner.len());
    let mut characters = inner.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            text.push(character);
            continue;
        }
        match characters.next() {
            Some('n') => text.push('\n'),
            Some('t') => text.push('\t'),
            Some(other) => text.push(other),
            None => {}
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_the_language_of_the_setting_or_of_windows() {
        assert_eq!(LANGUAGES[index_for_setting("pt-BR", "en-US")].code, "pt-BR");
        assert_eq!(LANGUAGES[index_for_setting("en", "pt-BR")].code, "en");
        assert_eq!(LANGUAGES[index_for_setting(AUTOMATIC, "pt-BR")].code, "pt-BR");
        assert_eq!(LANGUAGES[index_for_setting(AUTOMATIC, "pt-PT")].code, "pt-BR");
        assert_eq!(LANGUAGES[index_for_setting(AUTOMATIC, "es-MX")].code, "es");
        assert_eq!(LANGUAGES[index_for_setting(AUTOMATIC, "ru-RU")].code, "ru");
        assert_eq!(LANGUAGES[index_for_setting(AUTOMATIC, "ja-JP")].code, "en");
        assert_eq!(LANGUAGES[index_for_setting(AUTOMATIC, "")].code, "en");
    }

    #[test]
    fn menu_choices_match_settings() {
        assert_eq!(setting_for_choice(0), AUTOMATIC);
        assert_eq!(choice_for_setting(AUTOMATIC), 0);
        for (index, language) in LANGUAGES.iter().enumerate() {
            assert_eq!(setting_for_choice(index + 1), language.code);
            assert_eq!(choice_for_setting(language.code), index + 1);
        }
    }

    #[test]
    fn reads_po_files() {
        let po = r#"
msgid ""
msgstr "Language: pt-BR\n"

msgid "Clear"
msgstr "Limpar"

msgid "Two\nlines"
msgstr ""
"Duas\n"
"linhas"

msgid "{n} session"
msgid_plural "{n} sessions"
msgstr[0] "{n} sessão"
msgstr[1] "{n} sessões"

msgid "Not translated yet"
msgstr ""
"#;
        let translations = read_po(po);
        assert_eq!(translations.get("Clear").map(String::as_str), Some("Limpar"));
        assert_eq!(translations.get("Two\nlines").map(String::as_str), Some("Duas\nlinhas"));
        assert_eq!(translations.len(), 2);
    }

    /// Every text marked for translation, in the user interface and in Rust, has a translation
    /// in every language, and every translation keeps the `{}` blanks of its English text.
    #[test]
    fn every_text_is_translated() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut marked: Vec<String> = Vec::new();
        for (folder, marker) in [("ui", "@tr(\""), ("src", "tr(\"")] {
            for entry in std::fs::read_dir(root.join(folder)).unwrap() {
                let path = entry.unwrap().path();
                let source = std::fs::read_to_string(&path).unwrap_or_default();
                for (position, _) in source.match_indices(marker) {
                    // A call to `tr` itself, not the end of `push_str` or `from_str`.
                    let before = source[..position].chars().next_back().unwrap_or(' ');
                    if before.is_alphanumeric() || before == '_' {
                        continue;
                    }
                    let piece = &source[position + marker.len()..];
                    marked.push(unquote(&format!("\"{}\"", first_string(piece))));
                }
            }
        }
        // The examples in this file are not real texts.
        marked.retain(|text| !text.is_empty() && !text.starts_with("...") && !text.contains("<code>"));

        for language in LANGUAGES.iter().filter(|language| language.code != "en") {
            let po = language.translations;
            for english in &marked {
                let translated = read_po(po).get(english).cloned();
                // Plural texts are only in the user interface; it is enough that they are in the file.
                let in_file = po.contains(&format!(
                    "msgid \"{}\"",
                    english.replace('\n', "\\n").replace('"', "\\\"")
                ));
                assert!(
                    translated.is_some() || in_file,
                    "{}: no translation for {english:?}",
                    language.code
                );
                if let Some(translated) = translated {
                    assert_eq!(
                        english.matches("{").count(),
                        translated.matches("{").count(),
                        "{}: the blanks of {english:?} differ",
                        language.code
                    );
                }
            }
        }
    }

    /// The text of a string literal that starts `piece`, without its closing quote.
    fn first_string(piece: &str) -> &str {
        let mut escaped = false;
        for (position, character) in piece.char_indices() {
            match character {
                '\\' if !escaped => escaped = true,
                '"' if !escaped => return &piece[..position],
                _ => escaped = false,
            }
        }
        piece
    }
}
