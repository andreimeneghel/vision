//! Keeps Vision up to date with the releases published on GitHub.
//!
//! How it works:
//! 1. A background thread asks GitHub for the latest release a little after Vision starts,
//!    then every few hours. Only the version number goes back and forth; nothing about the
//!    user is sent.
//! 2. When the release is newer than this copy, its `Vision-Setup.exe` is downloaded (the
//!    installer is the same program: installed as `vision.exe`, it runs Vision) and put in
//!    place of the running program: Windows lets a running program be renamed, so
//!    the old file becomes `vision.exe.old` and the new one takes its name.
//! 3. The menu then offers "Restart to update". The new version starts, waits for the old one
//!    to close, and deletes `vision.exe.old`.
//!
//! Copies built from source (inside a `target` folder) are never replaced automatically,
//! so developers do not lose their own build; the menu offers the update instead.
//!
//! On Linux, Vision is installed by a `.deb` package in a system folder only the
//! administrator can change, so the update is never installed here: "Install update" opens the
//! release page, where the new package is downloaded.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

#[cfg(windows)]
use anyhow::bail;
use anyhow::{Context, Result};
use serde::Deserialize;

/// The GitHub repository whose releases are installed, as "owner/name".
pub const REPOSITORY: &str = "andreimeneghel/vision";
/// The files a release may contain with the program, in order of preference. Releases up to
/// 0.2.0 also had a separate `vision.exe`; newer ones only have the installer.
#[cfg(windows)]
const RELEASE_FILE_NAMES: [&str; 2] = ["Vision-Setup.exe", "vision.exe"];
/// This copy's version, from Cargo.toml.
const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const FIRST_CHECK_DELAY: Duration = Duration::from_secs(20);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
/// A Vision program is a few megabytes; anything far bigger is not one.
#[cfg(windows)]
const MAX_DOWNLOAD_BYTES: u64 = 100 * 1024 * 1024;
/// Command-line flag of a copy started by [`restart`]: it waits for the old copy to close.
pub const AFTER_UPDATE_FLAG: &str = "--after-update";

/// What the updater tells the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateStatus {
    /// A newer version exists but was not installed (a copy built from source, or automatic
    /// updates turned off). The user can install it from the menu.
    Available {
        version: String,
    },
    /// A newer version is installed and starts at the next restart (only on Windows: see the
    /// top of this file).
    #[cfg_attr(not(windows), allow(dead_code))]
    ReadyToRestart {
        version: String,
    },
    /// Only for a check the user asked for: it started, found nothing newer, or failed.
    Checking,
    UpToDate,
    CheckFailed,
}

/// What the menu can ask the updater to do.
pub enum UpdateCommand {
    /// Download and install the newer version the menu shows.
    InstallNow,
    /// The user pressed "Check for updates".
    CheckNow,
}

/// The parts of GitHub's "latest release" answer that we use.
#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    assets: Vec<ReleaseFile>,
}

#[derive(Debug, Deserialize)]
struct ReleaseFile {
    name: String,
    #[cfg_attr(not(windows), allow(dead_code))]
    browser_download_url: String,
    #[cfg_attr(not(windows), allow(dead_code))]
    size: u64,
}

/// Starts checking for updates in the background. `on_status` is called from that thread.
pub fn start_watching(
    install_automatically: bool,
    on_status: impl Fn(UpdateStatus) + Send + 'static,
) -> Sender<UpdateCommand> {
    let (command_sender, command_receiver) = mpsc::channel::<UpdateCommand>();
    thread::spawn(move || watch(install_automatically, &on_status, &command_receiver));
    command_sender
}

fn watch(install_automatically: bool, on_status: &dyn Fn(UpdateStatus), commands: &Receiver<UpdateCommand>) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(REQUEST_TIMEOUT))
        .build()
        .into();
    let may_replace_this_copy = cfg!(windows) && install_automatically && !is_built_from_source();
    let mut wait = FIRST_CHECK_DELAY;

    loop {
        // `asked_by_user`: the menu shows the outcome even when there is nothing new.
        let (install_now, asked_by_user) = match commands.recv_timeout(wait) {
            Ok(UpdateCommand::InstallNow) => (true, true),
            Ok(UpdateCommand::CheckNow) => (may_replace_this_copy, true),
            Err(RecvTimeoutError::Timeout) => (may_replace_this_copy, false),
            // The app is closing.
            Err(RecvTimeoutError::Disconnected) => return,
        };
        wait = CHECK_EVERY;

        if asked_by_user {
            on_status(UpdateStatus::Checking);
        }
        match check_and_install(&agent, install_now) {
            Ok(Some(status)) => on_status(status),
            Ok(None) if asked_by_user => on_status(UpdateStatus::UpToDate),
            Ok(None) => {}
            Err(error) => {
                eprintln!("Update check failed: {error:#}");
                if asked_by_user {
                    on_status(UpdateStatus::CheckFailed);
                }
            }
        }
    }
}

/// Looks for a newer release; installs it when `install` is true.
fn check_and_install(agent: &ureq::Agent, install: bool) -> Result<Option<UpdateStatus>> {
    let release: Release = agent
        .get(format!("https://api.github.com/repos/{REPOSITORY}/releases/latest"))
        // GitHub requires a User-Agent; a generic one says nothing about the user.
        .header("User-Agent", "vision-updater")
        .header("Accept", "application/vnd.github+json")
        .call()
        .context("could not reach GitHub")?
        .body_mut()
        .read_json()
        .context("GitHub sent an unexpected answer")?;

    let latest_version = release.tag_name.trim_start_matches('v').to_string();
    if !is_newer(&latest_version, CURRENT_VERSION) {
        return Ok(None);
    }
    let Some(program_file) = program_file_of(&release) else {
        // A release without the program (for example, still being built): try again later.
        return Ok(None);
    };
    if !install {
        return Ok(Some(UpdateStatus::Available {
            version: latest_version,
        }));
    }
    install_release(agent, program_file, latest_version)
}

/// Downloads the release and puts it in place of this program.
#[cfg(windows)]
fn install_release(
    agent: &ureq::Agent,
    program_file: &ReleaseFile,
    latest_version: String,
) -> Result<Option<UpdateStatus>> {
    if program_file.size > MAX_DOWNLOAD_BYTES {
        bail!("the release file is unexpectedly large ({} bytes)", program_file.size);
    }
    let program_bytes = agent
        .get(&program_file.browser_download_url)
        .header("User-Agent", "vision-updater")
        .call()
        .context("could not download the update")?
        .body_mut()
        .with_config()
        .limit(MAX_DOWNLOAD_BYTES)
        .read_to_vec()
        .context("the download was interrupted")?;
    if program_bytes.len() as u64 != program_file.size {
        bail!("the download is incomplete");
    }

    let current_program = std::env::current_exe().context("could not find Vision's own program file")?;
    replace_program(&current_program, &program_bytes)?;
    Ok(Some(UpdateStatus::ReadyToRestart {
        version: latest_version,
    }))
}

/// Opens the release page, where the new `.deb` package is downloaded (see the top of this file).
#[cfg(target_os = "linux")]
fn install_release(
    _agent: &ureq::Agent,
    _package: &ReleaseFile,
    latest_version: String,
) -> Result<Option<UpdateStatus>> {
    crate::platform::shell::open(&format!("https://github.com/{REPOSITORY}/releases/latest"))?;
    Ok(Some(UpdateStatus::Available {
        version: latest_version,
    }))
}

/// The release file for this system: the program on Windows, the `.deb` package on Linux.
fn program_file_of(release: &Release) -> Option<&ReleaseFile> {
    #[cfg(windows)]
    return RELEASE_FILE_NAMES
        .iter()
        .find_map(|wanted| release.assets.iter().find(|file| file.name == *wanted));
    #[cfg(target_os = "linux")]
    return release.assets.iter().find(|file| file.name.ends_with(".deb"));
}

/// Puts `new_program` in place of `current_program`, keeping the old file as `.old` until the next start.
#[cfg(windows)]
fn replace_program(current_program: &Path, new_program: &[u8]) -> Result<()> {
    // Every Windows program starts with "MZ". Anything else is not a program and must not be run.
    if !new_program.starts_with(b"MZ") {
        bail!("the downloaded file is not a Windows program");
    }
    let new_path = sibling_with_suffix(current_program, ".new");
    let old_path = sibling_with_suffix(current_program, ".old");

    std::fs::write(&new_path, new_program).with_context(|| format!("could not write {}", new_path.display()))?;
    // A leftover from an earlier update would block the rename below.
    let _ = std::fs::remove_file(&old_path);
    std::fs::rename(current_program, &old_path).context("could not move the current version aside")?;
    if let Err(error) = std::fs::rename(&new_path, current_program) {
        // Put the current version back, so Vision still starts next time.
        let _ = std::fs::rename(&old_path, current_program);
        return Err(error).context("could not put the new version in place");
    }
    Ok(())
}

/// Deletes the previous version left by the last update. Called when Vision starts. The old
/// copy may still be closing (Windows keeps its file until it is fully gone), so this tries
/// again for a few seconds, in the background.
pub fn remove_previous_version() {
    let Ok(current_program) = std::env::current_exe() else {
        return;
    };
    let previous_version = sibling_with_suffix(&current_program, ".old");
    if !previous_version.exists() {
        return;
    }
    thread::spawn(move || {
        for _ in 0..30 {
            if std::fs::remove_file(&previous_version).is_ok() || !previous_version.exists() {
                return;
            }
            thread::sleep(Duration::from_secs(1));
        }
    });
}

/// Starts the updated program and closes this one.
pub fn restart() -> Result<()> {
    let current_program = std::env::current_exe().context("could not find Vision's own program file")?;
    std::process::Command::new(current_program)
        .arg(AFTER_UPDATE_FLAG)
        .spawn()
        .context("could not start the new version")?;
    Ok(())
}

/// "C:\apps\vision.exe" + ".old" -> "C:\apps\vision.exe.old".
fn sibling_with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// True for a copy built with `cargo build` (it lives in a `target` folder).
fn is_built_from_source() -> bool {
    std::env::current_exe().is_ok_and(|path| path.components().any(|part| part.as_os_str() == "target"))
}

/// Compares versions like "1.2.10" and "1.2.9" number by number. Anything unreadable is not newer.
fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(candidate), Some(current)) => candidate > current,
        _ => false,
    }
}

fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let mut numbers = text.trim().split('.').map(|part| part.parse::<u64>().ok());
    let major = numbers.next()??;
    let minor = numbers.next().unwrap_or(Some(0))?;
    let patch = numbers.next().unwrap_or(Some(0))?;
    Some((major, minor, patch))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(is_newer("0.2.0", "0.1.9"));
        assert!(is_newer("1.2.10", "1.2.9"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
        assert!(!is_newer("not-a-version", "0.1.0"));
    }

    #[test]
    fn old_and_new_files_sit_next_to_the_program() {
        let program = Path::new("C:\\apps\\vision.exe");
        assert_eq!(
            sibling_with_suffix(program, ".old"),
            PathBuf::from("C:\\apps\\vision.exe.old")
        );
    }

    #[test]
    fn reads_the_github_release_answer() {
        let json = r#"{"tag_name":"v0.2.0","name":"Vision 0.2.0","assets":[
            {"name":"vision.exe","browser_download_url":"https://github.com/x/y/releases/download/v0.2.0/vision.exe","size":9000000}
        ]}"#;
        let release: Release = serde_json::from_str(json).unwrap();
        assert_eq!(release.tag_name, "v0.2.0");
        assert_eq!(release.assets[0].size, 9_000_000);
    }

    #[test]
    #[cfg(windows)]
    fn a_file_that_is_not_a_program_is_refused() {
        let folder = std::env::temp_dir().join(format!("vision-update-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let program = folder.join("vision.exe");
        std::fs::write(&program, b"MZ old").unwrap();

        assert!(replace_program(&program, b"<html>not found</html>").is_err());
        assert_eq!(std::fs::read(&program).unwrap(), b"MZ old");

        replace_program(&program, b"MZ new").unwrap();
        assert_eq!(std::fs::read(&program).unwrap(), b"MZ new");
        assert_eq!(std::fs::read(sibling_with_suffix(&program, ".old")).unwrap(), b"MZ old");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
