//! Reads the installed apps and their icons for the app list (`src/app_list.rs`) in a short
//! helper process: `vision.exe read-apps <folder>`.
//!
//! Asking Windows for the icons of a few hundred apps loads its icon machinery and caches into
//! the process that asks, about 45 MB that are never given back, while the icons themselves
//! are about 3 MB. The helper does the asking, writes the apps and icon pixels to a temporary
//! folder and exits, taking that memory with it; Vision only reads the files.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::platform::ImagePixels;
use crate::platform::apps::{self, InstalledApp};
use crate::platform::icons;

/// The first command-line word that runs the helper.
pub const COMMAND: &str = "read-apps";
/// Size of the icons read for the list, in pixels (shown at 30 logical pixels).
const ICON_PIXEL_SIZE: u32 = 64;
const LIST_FILE: &str = "apps.json";

/// An installed app, with its icon when it has one.
pub struct AppWithIcon {
    pub app: InstalledApp,
    pub icon: Option<ImagePixels>,
}

/// One app in the helper's list file.
#[derive(Serialize, Deserialize)]
struct ListedApp {
    name: String,
    target: String,
    /// The icon's file in the same folder, if the app has an icon.
    icon: Option<String>,
}

/// The helper itself: writes every installed app and its icon into `folder`.
pub fn write_apps(folder: &Path) -> Result<()> {
    fs::create_dir_all(folder).with_context(|| format!("could not create {}", folder.display()))?;
    let mut listed = Vec::new();
    for (index, app) in apps::installed_apps().into_iter().enumerate() {
        let icon = match icons::icon_for(&app.target, ICON_PIXEL_SIZE) {
            Some(pixels) => {
                let file_name = format!("{index}.rgba");
                fs::write(folder.join(&file_name), icon_file(&pixels))?;
                Some(file_name)
            }
            None => None,
        };
        listed.push(ListedApp {
            name: app.name,
            target: app.target,
            icon,
        });
    }
    fs::write(folder.join(LIST_FILE), serde_json::to_vec(&listed)?)?;
    Ok(())
}

/// Runs the helper and reads what it wrote. Takes a moment: call it on a background thread.
pub fn read_apps() -> Result<Vec<AppWithIcon>> {
    let folder = std::env::temp_dir().join(format!("vision-apps-{}", std::process::id()));
    let result = run_helper(&folder).and_then(|()| read_folder(&folder));
    // Ignoring the error is fine: a leftover folder in the temporary folder is harmless.
    let _ = fs::remove_dir_all(&folder);
    result
}

fn run_helper(folder: &PathBuf) -> Result<()> {
    let program = std::env::current_exe().context("could not find Vision's own program file")?;
    let mut command = Command::new(program);
    command.arg(COMMAND).arg(folder);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let status = command.status().context("could not start the app reader")?;
    if !status.success() {
        bail!("the app reader stopped with {status}");
    }
    Ok(())
}

fn read_folder(folder: &Path) -> Result<Vec<AppWithIcon>> {
    let listed: Vec<ListedApp> = serde_json::from_slice(&fs::read(folder.join(LIST_FILE))?)?;
    Ok(listed
        .into_iter()
        .map(|listed| AppWithIcon {
            icon: listed
                .icon
                .and_then(|file_name| fs::read(folder.join(file_name)).ok())
                .and_then(|bytes| pixels_from_file(&bytes)),
            app: InstalledApp {
                name: listed.name,
                target: listed.target,
            },
        })
        .collect())
}

/// An icon file: width and height (4 bytes each, little-endian), then the pixels.
fn icon_file(pixels: &ImagePixels) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(8 + pixels.premultiplied_rgba.len());
    bytes.extend_from_slice(&pixels.width.to_le_bytes());
    bytes.extend_from_slice(&pixels.height.to_le_bytes());
    bytes.extend_from_slice(&pixels.premultiplied_rgba);
    bytes
}

fn pixels_from_file(bytes: &[u8]) -> Option<ImagePixels> {
    let width = u32::from_le_bytes(bytes.get(0..4)?.try_into().ok()?);
    let height = u32::from_le_bytes(bytes.get(4..8)?.try_into().ok()?);
    let pixels = bytes.get(8..)?;
    (pixels.len() == (width as usize) * (height as usize) * 4).then(|| ImagePixels {
        width,
        height,
        premultiplied_rgba: pixels.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_icon_file_gives_back_the_same_pixels() {
        let pixels = ImagePixels {
            width: 2,
            height: 1,
            premultiplied_rgba: vec![1, 2, 3, 4, 5, 6, 7, 8],
        };
        let read = pixels_from_file(&icon_file(&pixels)).unwrap();
        assert_eq!((read.width, read.height), (2, 1));
        assert_eq!(read.premultiplied_rgba, pixels.premultiplied_rgba);
    }

    #[test]
    fn a_cut_icon_file_is_ignored() {
        assert!(pixels_from_file(&[2, 0, 0, 0, 1, 0, 0, 0, 9]).is_none());
    }
}
