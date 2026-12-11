//! Opens apps, files, folders and websites, like clicking them on the desktop.

use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result};

use super::desktop_files;

/// Opens `target`: an app (its `.desktop` file name, like "org.gnome.Nautilus.desktop"), a
/// file, a folder or a website. `$HOME` and `~` are replaced.
pub fn open(target: &str) -> Result<()> {
    let target = expand_environment_variables(target)?;
    if let Some(entry) = desktop_files::find(&target).filter(|_| target.ends_with(".desktop")) {
        return start(Command::new("gio").arg("launch").arg(&entry.path));
    }
    start(Command::new("xdg-open").arg(&target)).with_context(|| format!("could not open {target}"))
}

/// Opens the sound page of the desktop's Settings app.
pub fn open_sound_settings() -> Result<()> {
    start(Command::new("gnome-control-center").arg("sound"))
}

/// Opens a text file in the user's text editor.
pub fn edit_text_file(path: &Path) -> Result<()> {
    start(Command::new("xdg-open").arg(path))
}

/// Opens the file manager with `path` selected (or its folder, if the file manager cannot).
pub fn show_in_folder(path: &Path) -> Result<()> {
    let uri = format!("file://{}", path.display());
    let shown = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.freedesktop.FileManager1",
            "--object-path",
            "/org/freedesktop/FileManager1",
            "--method",
            "org.freedesktop.FileManager1.ShowItems",
        ])
        .arg(format!("['{uri}']"))
        .arg("")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if shown {
        return Ok(());
    }
    start(Command::new("xdg-open").arg(path.parent().unwrap_or(path)))
}

/// Replaces `$NAME`, `${NAME}` and a leading `~` with their values.
pub fn expand_environment_variables(text: &str) -> Result<String> {
    let text = match text.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => {
            format!("{}{rest}", std::env::var("HOME").unwrap_or_default())
        }
        _ => text.to_owned(),
    };
    let mut expanded = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(start) = rest.find('$') {
        expanded.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let (name, remaining) = if let Some(braced) = after.strip_prefix('{') {
            match braced.find('}') {
                Some(end) => (&braced[..end], &braced[end + 1..]),
                None => ("", after),
            }
        } else {
            let end = after
                .find(|character: char| !character.is_ascii_alphanumeric() && character != '_')
                .unwrap_or(after.len());
            (&after[..end], &after[end..])
        };
        if name.is_empty() {
            expanded.push('$');
        } else {
            expanded.push_str(&std::env::var(name).unwrap_or_default());
        }
        rest = remaining;
    }
    expanded.push_str(rest);
    Ok(expanded)
}

/// A command that runs `program`, found in the user's `PATH` or in the folders where
/// command-line tools install themselves (see [`search_path`]).
pub fn hidden_command(program: &str, arguments: &[&str]) -> Command {
    let mut command = Command::new(program);
    command.args(arguments).env("PATH", search_path());
    command
}

/// Whether `program` (like "claude") is in one of the folders of [`search_path`].
pub fn program_exists(program: &str) -> bool {
    std::env::split_paths(&search_path()).any(|folder| folder.join(program).is_file())
}

/// The user's `PATH`, plus the folders where tools like Claude Code install themselves
/// ("~/.local/bin"...). Ubuntu adds "~/.local/bin" only if it existed when the user signed
/// in, so a tool installed later would not be found until the next sign-in.
fn search_path() -> std::ffi::OsString {
    let mut folders: Vec<std::path::PathBuf> =
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect();
    if let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) {
        for extra in [".local/bin", ".claude/local", ".npm-global/bin", "bin"] {
            let folder = home.join(extra);
            if !folders.contains(&folder) {
                folders.push(folder);
            }
        }
    }
    std::env::join_paths(folders).unwrap_or_default()
}

/// Opens a terminal window in the user's home folder running `command`. The window closes when
/// the command ends.
pub fn run_in_terminal(command: &str) -> Result<std::process::Child> {
    let home = std::env::var_os("HOME").unwrap_or_default();
    // The terminals of Ubuntu (Ptyxis since 25.10, GNOME Terminal before), then the one the
    // system chose, then the oldest one. GNOME Terminal waits for the command with `--wait`.
    let attempts: [(&str, Vec<&str>); 4] = [
        ("ptyxis", vec!["--new-window", "--", "sh", "-c", command]),
        ("gnome-terminal", vec!["--wait", "--", "sh", "-c", command]),
        ("x-terminal-emulator", vec!["-e", "sh", "-c", command]),
        ("xterm", vec!["-e", "sh", "-c", command]),
    ];
    let mut last_error = None;
    for (terminal, arguments) in attempts {
        match Command::new(terminal)
            .args(&arguments)
            .current_dir(&home)
            .env("PATH", search_path())
            .spawn()
        {
            Ok(child) => return Ok(child),
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.map_or_else(|| anyhow::anyhow!("no terminal found"), Into::into))
}

/// Starts a program without waiting for it.
fn start(command: &mut Command) -> Result<()> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .with_context(|| format!("could not start {:?}", command.get_program()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_variables_and_the_home_folder() {
        // SAFETY: tests in this module do not read these variables from other threads.
        unsafe {
            std::env::set_var("HOME", "/home/ana");
            std::env::set_var("VISION_TEST", "x");
        }
        assert_eq!(expand_environment_variables("~/Music").unwrap(), "/home/ana/Music");
        assert_eq!(
            expand_environment_variables("$HOME/a/${VISION_TEST}b").unwrap(),
            "/home/ana/a/xb"
        );
        assert_eq!(expand_environment_variables("cost: 5$").unwrap(), "cost: 5$");
    }
}
