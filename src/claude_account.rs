//! The Claude Code account: whether Claude Code is installed and signed in, and the button in
//! the island's Claude tab that signs in or opens Claude Code.
//!
//! Vision never touches the login itself: it asks the `claude` command
//! (`claude auth status --json`) and, to sign in, opens a terminal running `claude auth login`,
//! which opens the browser like Claude Code always does.

use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use serde::Deserialize;

use crate::windows_api::shell;

/// How often the account is checked again (signing in or out from a terminal is noticed then).
const CHECK_EVERY: Duration = Duration::from_secs(10 * 60);
/// Where people get Claude Code when it is not installed.
const INSTALL_PAGE: &str = "https://code.claude.com/docs/en/setup";
/// Windows process flags: run without showing a console window, or in a new console window.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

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
    let mut state = read_state();
    report(state.clone());
    loop {
        match clicks.recv_timeout(CHECK_EVERY) {
            Ok(ButtonClicked) => press_button(&state),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        state = read_state();
        report(state.clone());
    }
}

/// Signs in, opens Claude Code, or shows where to get it. Waits while the user signs in, so
/// the state read right after is already the new one.
fn press_button(state: &AccountState) {
    let result = match state {
        AccountState::NotInstalled => shell::open(INSTALL_PAGE),
        AccountState::SignedOut => run_in_terminal("claude auth login").and_then(|mut terminal| {
            terminal.wait()?;
            Ok(())
        }),
        AccountState::SignedIn { .. } => run_in_terminal("claude").map(|_terminal| ()),
    };
    if let Err(error) = result {
        eprintln!("Claude account button: {error:#}");
    }
}

/// Opens a terminal window in the user's home folder running `command`. The window closes when
/// the command ends.
fn run_in_terminal(command: &str) -> anyhow::Result<std::process::Child> {
    let home = std::env::var_os("USERPROFILE").unwrap_or_default();
    let terminal = Command::new("cmd.exe")
        .args(["/c", command])
        .current_dir(home)
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn()?;
    Ok(terminal)
}

fn read_state() -> AccountState {
    // `cmd /c` finds `claude` whether it was installed as claude.exe or as claude.cmd (npm).
    let output = Command::new("cmd.exe")
        .args(["/c", "claude", "auth", "status", "--json"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match output {
        Ok(output) => state_from_status(&String::from_utf8_lossy(&output.stdout)),
        Err(_) => AccountState::NotInstalled,
    }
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

/// Turns the output of `claude auth status --json` into a state. Anything that is not that
/// JSON means the command did not run, so Claude Code is not installed.
fn state_from_status(json: &str) -> AccountState {
    let Ok(status) = serde_json::from_str::<Status>(json.trim()) else {
        return AccountState::NotInstalled;
    };
    if !status.logged_in {
        return AccountState::SignedOut;
    }
    let plan = match status.subscription_type.as_deref() {
        Some(subscription) if !subscription.is_empty() => capitalized(subscription),
        _ if status.auth_method.contains("console") || status.auth_method.contains("api") => "API".to_owned(),
        _ => String::new(),
    };
    AccountState::SignedIn { plan }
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
            AccountState::SignedIn { plan: "Pro".to_owned() }
        );
    }

    #[test]
    fn signed_in_with_an_api_key() {
        let json = r#"{"loggedIn":true,"authMethod":"console"}"#;
        assert_eq!(
            state_from_status(json),
            AccountState::SignedIn { plan: "API".to_owned() }
        );
    }

    #[test]
    fn signed_out() {
        assert_eq!(state_from_status(r#"{"loggedIn":false}"#), AccountState::SignedOut);
    }

    #[test]
    fn anything_else_means_not_installed() {
        let message = "'claude' is not recognized as an internal or external command";
        assert_eq!(state_from_status(message), AccountState::NotInstalled);
        assert_eq!(state_from_status(""), AccountState::NotInstalled);
    }
}
