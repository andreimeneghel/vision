//! Shows what Claude Code is doing in each of your sessions.
//!
//! How it works:
//! 1. Claude Code runs a command on certain events ("hooks"). The user configures it to run
//!    `vision.exe claude-hook` (see the README). Claude Code sends the event as JSON on stdin.
//! 2. [`record_hook_event`] turns the event into an activity (working, waiting for you, finished)
//!    and writes it to a small file, one per session, in `%APPDATA%\vision\claude-sessions`.
//! 3. The running Vision app calls [`read_sessions`] every second and shows the result.
//!
//! Usage percentages come the same way from the status line: Claude Code runs
//! `vision.exe claude-statusline` to draw the line at the bottom of its screen, and sends it
//! the context window usage and, for Pro / Max subscribers, the 5-hour and weekly limits.
//! [`record_status_line`] saves them (`claude-usage.json`) and prints a short status line.
//!
//! Plain files keep the two programs independent: Vision does not need to be running when
//! Claude Code reports an event, and you can open the files to see what is going on.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::settings;

/// Sessions not updated for this long are hidden (for example, a terminal closed while Claude was working).
const FORGET_SESSION_AFTER_SECONDS: u64 = 30 * 60;
/// How long "finished" stays in the small island before it goes back to its normal state.
const SHOW_FINISHED_FOR_SECONDS: u64 = 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaudeActivity {
    Working,
    WaitingForYou,
    Finished,
}

/// The state of one Claude Code session, as stored in its file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionStatus {
    /// Name of the folder Claude Code is working in, for example "vision".
    pub project: String,
    pub activity: ClaudeActivity,
    /// When the last event arrived, in seconds since 1970 (Unix time).
    pub updated_at: u64,
    /// How full the conversation is, 0 to 100, from the status line. `None` until it reports.
    #[serde(default)]
    pub context_percent: Option<u8>,
}

/// How much of the Claude subscription limits is used, as stored in `claude-usage.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UsageLimits {
    /// The rolling 5-hour window.
    pub five_hour: Option<LimitWindow>,
    /// The weekly window.
    pub seven_day: Option<LimitWindow>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LimitWindow {
    /// 0 to 100.
    pub used_percentage: f32,
    /// When the window starts over, in seconds since 1970 (Unix time).
    pub resets_at: u64,
}

/// The fields we use from the JSON that Claude Code sends to the status line. Other fields are ignored.
#[derive(Debug, Default, Deserialize)]
struct StatusLineInput {
    #[serde(default)]
    session_id: String,
    #[serde(default)]
    model: Option<StatusLineModel>,
    #[serde(default)]
    context_window: Option<StatusLineContext>,
    #[serde(default)]
    rate_limits: Option<UsageLimits>,
}

#[derive(Debug, Deserialize)]
struct StatusLineModel {
    #[serde(default)]
    display_name: String,
}

#[derive(Debug, Deserialize)]
struct StatusLineContext {
    /// May be missing or null early in a session.
    #[serde(default)]
    used_percentage: Option<f32>,
}

/// The fields we use from the JSON that Claude Code sends to hooks. Other fields are ignored.
#[derive(Debug, Deserialize)]
struct HookEvent {
    session_id: String,
    hook_event_name: String,
    #[serde(default)]
    cwd: String,
}

/// What a hook event means for the session.
#[derive(Debug, PartialEq, Eq)]
enum SessionChange {
    SetActivity(ClaudeActivity),
    EndSession,
    Nothing,
}

/// Called by `vision.exe claude-hook`: reads one Claude Code event and records it.
pub fn record_hook_event(event_json: &str) -> Result<()> {
    let event: HookEvent = serde_json::from_str(event_json).context("Claude Code sent an event Vision cannot read")?;
    let file_name = safe_file_name(&event.session_id);
    if file_name.is_empty() {
        bail!("Claude Code sent an event without a usable session id");
    }
    let session_file = sessions_folder()?.join(format!("{file_name}.json"));

    match change_for_event(&event.hook_event_name) {
        SessionChange::SetActivity(activity) => {
            // Keep the context percentage the status line wrote earlier.
            let context_percent = read_session_file(&session_file).and_then(|previous| previous.context_percent);
            let status = SessionStatus {
                project: project_name(&event.cwd),
                activity,
                updated_at: seconds_since_1970(),
                context_percent,
            };
            let folder = sessions_folder()?;
            fs::create_dir_all(&folder).with_context(|| format!("could not create {}", folder.display()))?;
            fs::write(&session_file, serde_json::to_string_pretty(&status)?)
                .with_context(|| format!("could not write {}", session_file.display()))?;
        }
        SessionChange::EndSession => {
            // The file may not exist (for example, a session that never started working).
            let _ = fs::remove_file(&session_file);
        }
        SessionChange::Nothing => {}
    }
    Ok(())
}

/// Called by `vision.exe claude-statusline`: saves the usage numbers and returns the line
/// Claude Code should show, for example "Opus 5.5 · context 8% · 5h 23% · week 41%".
pub fn record_status_line(input_json: &str) -> Result<String> {
    let input: StatusLineInput =
        serde_json::from_str(input_json).context("Claude Code sent status data Vision cannot read")?;
    let context_percent = input
        .context_window
        .as_ref()
        .and_then(|context| context.used_percentage)
        .map(|percent| percent.round().clamp(0.0, 100.0) as u8);

    // Update this session's context percentage, if its hooks already created it.
    let file_name = safe_file_name(&input.session_id);
    if !file_name.is_empty() {
        let session_file = sessions_folder()?.join(format!("{file_name}.json"));
        if let Some(mut status) = read_session_file(&session_file)
            && status.context_percent != context_percent
        {
            status.context_percent = context_percent;
            fs::write(&session_file, serde_json::to_string_pretty(&status)?)
                .with_context(|| format!("could not write {}", session_file.display()))?;
        }
    }

    // The limits are the same for every session, so they live in one file.
    if let Some(limits) = &input.rate_limits {
        let usage_file = usage_file()?;
        if let Some(folder) = usage_file.parent() {
            fs::create_dir_all(folder).with_context(|| format!("could not create {}", folder.display()))?;
        }
        fs::write(&usage_file, serde_json::to_string_pretty(limits)?)
            .with_context(|| format!("could not write {}", usage_file.display()))?;
    }

    Ok(status_line_text(&input, context_percent))
}

fn status_line_text(input: &StatusLineInput, context_percent: Option<u8>) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(model) = input.model.as_ref().filter(|model| !model.display_name.is_empty()) {
        parts.push(model.display_name.clone());
    }
    if let Some(percent) = context_percent {
        parts.push(format!("context {percent}%"));
    }
    let limits = input.rate_limits.clone().unwrap_or_default();
    if let Some(window) = limits.five_hour {
        parts.push(format!("5h {:.0}%", window.used_percentage));
    }
    if let Some(window) = limits.seven_day {
        parts.push(format!("week {:.0}%", window.used_percentage));
    }
    parts.join(" · ")
}

/// The subscription limits last reported by the status line. Windows that already started
/// over are left out, because their percentage no longer means anything.
pub fn read_usage_limits() -> UsageLimits {
    let saved: UsageLimits = usage_file()
        .ok()
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let now = seconds_since_1970();
    let still_running = |window: &LimitWindow| window.resets_at > now;
    UsageLimits {
        five_hour: saved.five_hour.filter(still_running),
        seven_day: saved.seven_day.filter(still_running),
    }
}

/// "2h 10m", "3d 4h" or "5m": how long until `resets_at`.
pub fn time_until(resets_at: u64) -> String {
    let seconds = resets_at.saturating_sub(seconds_since_1970());
    let minutes = seconds.div_ceil(60);
    let (days, hours, minutes) = (minutes / (24 * 60), minutes / 60 % 24, minutes % 60);
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

/// Reads every recent session, most recently updated first.
pub fn read_sessions() -> Vec<SessionStatus> {
    let Ok(folder) = sessions_folder() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(&folder) else {
        return Vec::new();
    };

    let now = seconds_since_1970();
    let mut sessions: Vec<SessionStatus> = entries
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| read_session_file(&entry.path()))
        .filter(|session| now.saturating_sub(session.updated_at) < FORGET_SESSION_AFTER_SECONDS)
        .collect();
    sessions.sort_by_key(|session| std::cmp::Reverse(session.updated_at));
    sessions
}

/// The single activity to show in the small island, if any: a session waiting for you is
/// the most important, then one that is working, then one that just finished.
pub fn headline_activity(sessions: &[SessionStatus]) -> Option<ClaudeActivity> {
    let now = seconds_since_1970();
    let has = |activity: ClaudeActivity| sessions.iter().any(|session| session.activity == activity);

    if has(ClaudeActivity::WaitingForYou) {
        Some(ClaudeActivity::WaitingForYou)
    } else if has(ClaudeActivity::Working) {
        Some(ClaudeActivity::Working)
    } else if sessions.iter().any(|session| {
        session.activity == ClaudeActivity::Finished
            && now.saturating_sub(session.updated_at) < SHOW_FINISHED_FOR_SECONDS
    }) {
        Some(ClaudeActivity::Finished)
    } else {
        None
    }
}

/// Maps Claude Code hook events (https://docs.claude.com/en/docs/claude-code/hooks) to session changes.
fn change_for_event(hook_event_name: &str) -> SessionChange {
    match hook_event_name {
        "UserPromptSubmit" | "PreToolUse" | "PostToolUse" | "SubagentStop" => {
            SessionChange::SetActivity(ClaudeActivity::Working)
        }
        // Claude needs permission for a tool, or has been waiting for your answer.
        "Notification" => SessionChange::SetActivity(ClaudeActivity::WaitingForYou),
        "Stop" => SessionChange::SetActivity(ClaudeActivity::Finished),
        "SessionEnd" => SessionChange::EndSession,
        _ => SessionChange::Nothing,
    }
}

fn read_session_file(path: &Path) -> Option<SessionStatus> {
    if path.extension()? != "json" {
        return None;
    }
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

fn sessions_folder() -> Result<PathBuf> {
    Ok(settings::settings_folder()?.join("claude-sessions"))
}

fn usage_file() -> Result<PathBuf> {
    Ok(settings::settings_folder()?.join("claude-usage.json"))
}

/// "C:\Users\me\projects\vision" -> "vision".
fn project_name(working_folder: &str) -> String {
    Path::new(working_folder)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Claude".to_string())
}

/// Keeps only letters, digits, '-' and '_', so a session id can never point outside the sessions folder.
fn safe_file_name(session_id: &str) -> String {
    session_id
        .chars()
        .filter(|character| character.is_ascii_alphanumeric() || *character == '-' || *character == '_')
        .collect()
}

fn seconds_since_1970() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(activity: ClaudeActivity, seconds_ago: u64) -> SessionStatus {
        SessionStatus {
            project: "project".to_string(),
            activity,
            updated_at: seconds_since_1970() - seconds_ago,
            context_percent: None,
        }
    }

    #[test]
    fn events_map_to_activities() {
        assert_eq!(
            change_for_event("UserPromptSubmit"),
            SessionChange::SetActivity(ClaudeActivity::Working)
        );
        assert_eq!(
            change_for_event("Notification"),
            SessionChange::SetActivity(ClaudeActivity::WaitingForYou)
        );
        assert_eq!(
            change_for_event("Stop"),
            SessionChange::SetActivity(ClaudeActivity::Finished)
        );
        assert_eq!(change_for_event("SessionEnd"), SessionChange::EndSession);
        assert_eq!(change_for_event("SomethingNew"), SessionChange::Nothing);
    }

    #[test]
    fn waiting_for_you_wins_over_working() {
        let sessions = [
            session(ClaudeActivity::Working, 1),
            session(ClaudeActivity::WaitingForYou, 5),
        ];
        assert_eq!(headline_activity(&sessions), Some(ClaudeActivity::WaitingForYou));
    }

    #[test]
    fn finished_is_only_shown_for_a_moment() {
        assert_eq!(
            headline_activity(&[session(ClaudeActivity::Finished, 2)]),
            Some(ClaudeActivity::Finished)
        );
        assert_eq!(headline_activity(&[session(ClaudeActivity::Finished, 60)]), None);
    }

    #[test]
    fn session_ids_cannot_escape_the_folder() {
        assert_eq!(safe_file_name("..\\..\\windows"), "windows");
        assert_eq!(safe_file_name("abc-123_x"), "abc-123_x");
    }

    #[test]
    fn project_name_is_the_last_folder() {
        let folder = Path::new("projects").join("vision");
        assert_eq!(project_name(&folder.to_string_lossy()), "vision");
        assert_eq!(project_name(""), "Claude");
    }

    #[test]
    fn status_line_shows_model_context_and_limits() {
        let json = r#"{
            "session_id": "abc",
            "model": { "id": "claude-opus-5-5", "display_name": "Opus 5.5" },
            "context_window": { "used_percentage": 8.4, "context_window_size": 200000 },
            "rate_limits": {
                "five_hour": { "used_percentage": 23.5, "resets_at": 1738425600 },
                "seven_day": { "used_percentage": 41.2, "resets_at": 1738857600 }
            }
        }"#;
        let input: StatusLineInput = serde_json::from_str(json).unwrap();
        assert_eq!(
            status_line_text(&input, Some(8)),
            "Opus 5.5 · context 8% · 5h 24% · week 41%"
        );
    }

    #[test]
    fn status_line_works_without_limits_or_context() {
        let input: StatusLineInput =
            serde_json::from_str(r#"{"session_id":"abc","context_window":{"used_percentage":null}}"#).unwrap();
        assert!(input.context_window.unwrap().used_percentage.is_none());
        assert_eq!(status_line_text(&StatusLineInput::default(), None), "");
    }

    #[test]
    fn time_until_is_short_and_readable() {
        let now = seconds_since_1970();
        assert_eq!(time_until(now + 5 * 60), "5m");
        assert_eq!(time_until(now + 2 * 3600 + 10 * 60), "2h 10m");
        assert_eq!(time_until(now + 3 * 86400 + 4 * 3600), "3d 4h");
    }

    #[test]
    fn reads_the_json_claude_code_sends() {
        let json = r#"{"session_id":"abc","transcript_path":"x","cwd":"C:\\p\\vision","hook_event_name":"Stop"}"#;
        let event: HookEvent = serde_json::from_str(json).unwrap();
        assert_eq!(event.session_id, "abc");
        assert_eq!(event.hook_event_name, "Stop");
    }
}
