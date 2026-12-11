//! Connects Vision to Claude Code (or disconnects it), by adding Vision's hooks and status line
//! to Claude Code's settings file, `~/.claude/settings.json`.
//!
//! The Windows installer does it when the user ticks "Show Claude Code status". Linux has no
//! installer, so there Vision does it itself when it starts (see `connect_unless_declined`).
//! On any system, `vision connect-claude` and `vision disconnect-claude` do it too. Everything else in the file is kept as it is, and a copy
//! of the original is saved next to it the first time.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};

/// The Claude Code events Vision listens to (see `claude.rs`).
const HOOK_EVENTS: [&str; 5] = ["UserPromptSubmit", "PreToolUse", "Notification", "Stop", "SessionEnd"];

/// Adds Vision's hooks and status line, for the program at `vision_program`.
pub fn connect(vision_program: &Path) -> Result<()> {
    let _ = fs::remove_file(declined_marker()?);
    let settings_path = claude_settings_path()?;
    let original = read_or_empty(&settings_path)?;
    let updated = with_vision(&original, &command_for(vision_program))?;
    save(&settings_path, &original, &updated)
}

/// Connects Claude Code if the user uses it (its folder exists) and never ran
/// `vision disconnect-claude`. Like the Windows installer's box, which comes ticked.
#[cfg(target_os = "linux")]
pub fn connect_unless_declined(vision_program: &Path) -> Result<()> {
    let claude_folder = claude_settings_path()?.parent().map(Path::to_path_buf);
    if declined_marker()?.exists() || !claude_folder.is_some_and(|folder| folder.exists()) {
        return Ok(());
    }
    connect(vision_program)
}

/// Remembers that the user disconnected Claude Code, so Vision does not connect it again.
fn declined_marker() -> Result<PathBuf> {
    Ok(crate::settings::settings_folder()?.join("claude-disconnected"))
}

/// Removes every hook and status line that runs Vision.
pub fn disconnect() -> Result<()> {
    let marker = declined_marker()?;
    if let Some(folder) = marker.parent() {
        fs::create_dir_all(folder).with_context(|| format!("could not create {}", folder.display()))?;
    }
    fs::write(&marker, "").with_context(|| format!("could not write {}", marker.display()))?;
    let settings_path = claude_settings_path()?;
    if !settings_path.exists() {
        return Ok(());
    }
    let original = read_or_empty(&settings_path)?;
    let updated = without_vision(&original)?;
    save(&settings_path, &original, &updated)
}

fn claude_settings_path() -> Result<PathBuf> {
    let home = crate::platform::folders::home().context("could not find the user's folder")?;
    Ok(home.join(".claude").join("settings.json"))
}

fn read_or_empty(path: &Path) -> Result<String> {
    if !path.exists() {
        return Ok("{}".to_owned());
    }
    fs::read_to_string(path).with_context(|| format!("could not read {}", path.display()))
}

fn save(path: &Path, original: &str, updated: &str) -> Result<()> {
    if original.trim() == updated.trim() {
        return Ok(());
    }
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).with_context(|| format!("could not create {}", folder.display()))?;
    }
    let backup = path.with_file_name("settings.before-vision.json");
    if path.exists() && !backup.exists() {
        fs::copy(path, &backup).with_context(|| format!("could not back up {}", path.display()))?;
    }
    fs::write(path, updated).with_context(|| format!("could not save {}", path.display()))
}

/// How Claude Code should start Vision: the path with forward slashes, in quotes so a user
/// name with spaces still works.
fn command_for(vision_program: &Path) -> String {
    format!("\"{}\"", vision_program.display().to_string().replace('\\', "/"))
}

/// `settings_json` with a Vision hook on every event that has none yet, and Vision as the
/// status line if there is no status line yet (another one is never replaced).
fn with_vision(settings_json: &str, vision_command: &str) -> Result<String> {
    let mut settings = parse_object(settings_json)?;

    let hooks = settings
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .context("\"hooks\" in Claude Code's settings is not an object")?;
    for event in HOOK_EVENTS {
        let groups = hooks
            .entry(event)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .with_context(|| format!("\"hooks.{event}\" in Claude Code's settings is not a list"))?;
        let already_there = groups.iter().any(|group| group_runs_vision(group, "claude-hook"));
        if !already_there {
            groups.push(json!({
                "hooks": [{ "type": "command", "command": format!("{vision_command} claude-hook"), "timeout": 5 }]
            }));
        }
    }

    if !settings.contains_key("statusLine") {
        settings.insert(
            "statusLine".to_owned(),
            json!({ "type": "command", "command": format!("{vision_command} claude-statusline") }),
        );
    }
    Ok(serde_json::to_string_pretty(&settings)? + "\n")
}

/// `settings_json` without the hooks and status line that run Vision.
fn without_vision(settings_json: &str) -> Result<String> {
    let mut settings = parse_object(settings_json)?;

    if let Some(hooks) = settings.get_mut("hooks").and_then(Value::as_object_mut) {
        for groups in hooks.values_mut().filter_map(Value::as_array_mut) {
            for group in groups.iter_mut() {
                if let Some(commands) = group.get_mut("hooks").and_then(Value::as_array_mut) {
                    commands.retain(|command| !runs_vision(command, "claude-hook"));
                }
            }
            // A group left with no command does nothing: remove it.
            groups.retain(|group| {
                group
                    .get("hooks")
                    .and_then(Value::as_array)
                    .is_none_or(|commands| !commands.is_empty())
            });
        }
        hooks.retain(|_, groups| groups.as_array().is_none_or(|groups| !groups.is_empty()));
        if hooks.is_empty() {
            settings.remove("hooks");
        }
    }
    if settings
        .get("statusLine")
        .is_some_and(|status_line| runs_vision(status_line, "claude-statusline"))
    {
        settings.remove("statusLine");
    }
    Ok(serde_json::to_string_pretty(&settings)? + "\n")
}

fn parse_object(settings_json: &str) -> Result<Map<String, Value>> {
    match serde_json::from_str(settings_json).context("Claude Code's settings file is not valid JSON")? {
        Value::Object(settings) => Ok(settings),
        _ => bail!("Claude Code's settings file is not a JSON object"),
    }
}

/// Whether a hook group (`{"hooks": [...]}`) has a command that runs Vision with `subcommand`.
fn group_runs_vision(group: &Value, subcommand: &str) -> bool {
    group
        .get("hooks")
        .and_then(Value::as_array)
        .is_some_and(|commands| commands.iter().any(|command| runs_vision(command, subcommand)))
}

/// Whether a command entry (`{"type": "command", "command": "..."}`) runs Vision with `subcommand`.
fn runs_vision(entry: &Value, subcommand: &str) -> bool {
    entry.get("command").and_then(Value::as_str).is_some_and(|command| {
        let command = command.to_lowercase();
        // "vision.exe" on Windows, "vision" on Linux.
        let program = format!("vision{}", std::env::consts::EXE_SUFFIX);
        command.contains(&program) && command.contains(subcommand)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const VISION: &str = "\"C:/Users/Ana Maria/AppData/Local/Programs/vision/vision.exe\"";

    #[test]
    fn adds_hooks_and_status_line_to_empty_settings() {
        let updated: Value = serde_json::from_str(&with_vision("{}", VISION).unwrap()).unwrap();
        for event in HOOK_EVENTS {
            let command = &updated["hooks"][event][0]["hooks"][0]["command"];
            assert_eq!(command, &json!(format!("{VISION} claude-hook")));
        }
        assert_eq!(
            updated["statusLine"]["command"],
            json!(format!("{VISION} claude-statusline"))
        );
    }

    #[test]
    fn keeps_other_settings_and_hooks_and_their_order() {
        let original = r#"{"model": "opus", "hooks": {"Stop": [{"hooks": [{"type": "command", "command": "say done"}]}]}, "theme": "dark"}"#;
        let updated = with_vision(original, VISION).unwrap();
        let parsed: Value = serde_json::from_str(&updated).unwrap();
        assert_eq!(parsed["model"], json!("opus"));
        assert_eq!(parsed["hooks"]["Stop"][0]["hooks"][0]["command"], json!("say done"));
        assert_eq!(parsed["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert!(updated.find("\"model\"").unwrap() < updated.find("\"theme\"").unwrap());
    }

    #[test]
    fn never_replaces_another_status_line_or_adds_twice() {
        let original = r#"{"statusLine": {"type": "command", "command": "my-line"}}"#;
        let once = with_vision(original, VISION).unwrap();
        let twice = with_vision(&once, VISION).unwrap();
        assert_eq!(once, twice);
        let parsed: Value = serde_json::from_str(&twice).unwrap();
        assert_eq!(parsed["statusLine"]["command"], json!("my-line"));
    }

    #[test]
    fn disconnecting_restores_the_original_settings() {
        let original =
            r#"{"model": "opus", "hooks": {"Stop": [{"hooks": [{"type": "command", "command": "say done"}]}]}}"#;
        let connected = with_vision(original, VISION).unwrap();
        let disconnected: Value = serde_json::from_str(&without_vision(&connected).unwrap()).unwrap();
        assert_eq!(disconnected, serde_json::from_str::<Value>(original).unwrap());
    }

    #[test]
    fn refuses_a_broken_settings_file() {
        assert!(with_vision("{ not json", VISION).is_err());
    }
}
