//! The Claude Code account: whether Claude Code is installed and signed in, and the button in
//! the island's Claude tab that signs in or opens Claude Code.
//!
//! Vision never touches the login itself: it asks the `claude` command
//! (`claude auth status --json`) and, to sign in, opens a terminal running `claude auth login`,
//! which opens the browser like Claude Code always does.

use std::process::Stdio;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::platform::shell;

/// How often the account is checked again (signing in or out from a terminal is noticed then).
const CHECK_EVERY: Duration = Duration::from_secs(10 * 60);
/// How long `claude auth status` may take. It normally answers in a second or two, but it can
/// hang (no network, an update in progress), and the button must not wait for it forever.
const STATUS_TIMEOUT: Duration = Duration::from_secs(20);
/// Where people get Claude Code when it is not installed.
const INSTALL_PAGE: &str = "https://code.claude.com/docs/en/setup";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountState {
    /// The `claude` command was not found.
    NotInstalled,
    SignedOut,
    /// `plan` is a short name for the screen, for example "Pro", "Max" or "API".
    SignedIn {
        plan: String,
    },
}

/// The island's account button was clicked. What it does depends on the current state.
pub struct ButtonClicked;

/// Checks the account now and every few minutes, and does what the button asks.
/// `report` is called (on this background thread) each time the state is known.
pub fn start_watching(report: impl Fn(AccountState) + Send + 'static) -> Sender<ButtonClicked> {
    let (clicks, received_clicks) = mpsc::channel();
    thread::spawn(move || watch(&received_clicks, &report));
    clicks
}

fn watch(clicks: &Receiver<ButtonClicked>, report: &dyn Fn(AccountState)) {
    let mut state = read_state(None);
    report(state.clone());
    loop {
        match clicks.recv_timeout(CHECK_EVERY) {
            Ok(ButtonClicked) => {
                // Claude Code may have been installed since the last check: look again before
                // sending the user to the install page.
                if state == AccountState::NotInstalled {
                    state = read_state(None);
                    report(state.clone());
                }
                press_button(&state);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        state = read_state(Some(&state));
        report(state.clone());
    }
}

/// Signs in, opens Claude Code, or shows where to get it. Waits while the user signs in, so
/// the state read right after is already the new one.
fn press_button(state: &AccountState) {
    let result = match state {
        AccountState::NotInstalled => shell::open(INSTALL_PAGE),
        AccountState::SignedOut => shell::run_in_terminal("claude auth login").and_then(|mut terminal| {
            terminal.wait()?;
            Ok(())
        }),
        AccountState::SignedIn { .. } => shell::run_in_terminal("claude").map(|_terminal| ()),
    };
    if let Err(error) = result {
        eprintln!("Claude account button: {error:#}");
    }
}

/// Asks `claude auth status`. Only a missing `claude` command means "not installed": when it
/// is slow or answers something unexpected, the state stays as it was (or, the first time,
/// installed and signed in, so the button opens Claude Code, which asks to sign in if needed).
fn read_state(previous: Option<&AccountState>) -> AccountState {
    if !shell::program_exists("claude") {
        return AccountState::NotInstalled;
    }
    let unknown = || {
        previous
            .cloned()
            .unwrap_or(AccountState::SignedIn { plan: String::new() })
    };
    match run_status_command() {
        Ok(Some(output)) => state_from_status(&String::from_utf8_lossy(&output.stdout)).unwrap_or_else(unknown),
        Ok(None) | Err(_) => unknown(),
    }
}

/// Runs `claude auth status --json`. Returns `None` when it takes longer than [`STATUS_TIMEOUT`].
fn run_status_command() -> std::io::Result<Option<std::process::Output>> {
    let mut child = shell::hidden_command("claude", &["auth", "status", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    // Read what it prints on another thread, so a full pipe cannot block it while we wait.
    let mut stdout = child.stdout.take().expect("stdout was piped above");
    let printed = thread::spawn(move || {
        let mut text = Vec::new();
        let _ = std::io::Read::read_to_end(&mut stdout, &mut text);
        text
    });
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if started.elapsed() > STATUS_TIMEOUT {
            let _ = child.kill();
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(100));
    };
    let stdout = printed.join().unwrap_or_default();
    Ok(Some(std::process::Output {
        status,
        stdout,
        stderr: Vec::new(),
    }))
}

/// The fields of `claude auth status --json` that Vision uses.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Status {
    logged_in: bool,
    #[serde(default)]
    auth_method: String,
    #[serde(default)]
    subscription_type: Option<String>,
}

/// Turns the output of `claude auth status --json` into a state, or `None` when it has no
/// such JSON. Lines printed around the JSON (an update notice, a warning) are skipped.
fn state_from_status(output: &str) -> Option<AccountState> {
    let json = &output[output.find('{')?..=output.rfind('}')?];
    let status = serde_json::from_str::<Status>(json).ok()?;
    if !status.logged_in {
        return Some(AccountState::SignedOut);
    }
    let plan = match status.subscription_type.as_deref() {
        Some(subscription) if !subscription.is_empty() => capitalized(subscription),
        _ if status.auth_method.contains("console") || status.auth_method.contains("api") => "API".to_owned(),
        _ => String::new(),
    };
    Some(AccountState::SignedIn { plan })
}

fn capitalized(word: &str) -> String {
    let mut letters = word.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_in_with_a_subscription() {
        let json = r#"{"loggedIn":true,"authMethod":"claude.ai","subscriptionType":"pro","email":"x"}"#;
        assert_eq!(
            state_from_status(json),
            Some(AccountState::SignedIn { plan: "Pro".to_owned() })
        );
    }

    #[test]
    fn signed_in_with_an_api_key() {
        let json = r#"{"loggedIn":true,"authMethod":"console"}"#;
        assert_eq!(
            state_from_status(json),
            Some(AccountState::SignedIn { plan: "API".to_owned() })
        );
    }

    #[test]
    fn signed_out() {
        assert_eq!(
            state_from_status(r#"{"loggedIn":false}"#),
            Some(AccountState::SignedOut)
        );
    }

    #[test]
    fn notices_around_the_json_are_skipped() {
        let output = "Update available: 2.1.0\n{\"loggedIn\":false}\n";
        assert_eq!(state_from_status(output), Some(AccountState::SignedOut));
    }

    #[test]
    fn output_without_the_json_is_unknown() {
        // Not "not installed": that is only decided by the program missing (see `read_state`).
        assert_eq!(state_from_status("Error: network timeout"), None);
        assert_eq!(state_from_status(""), None);
    }
}
