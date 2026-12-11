//! Finds the icons of apps, files and folders in the desktop's icon theme
//! (https://specifications.freedesktop.org/icon-theme-spec/) and reads them into pixels.

use std::path::{Path, PathBuf};

use super::desktop_files;
use crate::platform::ImagePixels;

/// Returns the icon for `target` (the same text accepted by [`super::shell::open`]: an app's
/// `.desktop` file, a file, a folder or a website), at about `size` x `size` pixels.
pub fn icon_for(target: &str, size: u32) -> Option<ImagePixels> {
    let icon = icon_name_for(target)?;
    // An app may give the full path of its picture instead of a name.
    let file = if icon.starts_with('/') {
        PathBuf::from(&icon)
    } else {
        find_in_themes(&icon, size)?
    };
    read_picture(&file, size)
}

/// The file that represents `target`, to recognize a pinned app among the open ones: the
/// `.desktop` file for apps, the path itself for files and folders.
pub fn file_path_for(target: &str) -> Option<String> {
    let target = &super::shell::expand_environment_variables(target).ok()?;
    if let Some(entry) = desktop_files::find(target).filter(|_| target.ends_with(".desktop")) {
        return Some(entry.path.to_string_lossy().into_owned());
    }
    Path::new(target).exists().then(|| target.to_owned())
}

fn icon_name_for(target: &str) -> Option<String> {
    let target = &super::shell::expand_environment_variables(target).ok()?;
    if target.ends_with(".desktop") {
        return desktop_files::find(target)?.icon.clone();
    }
    if target.starts_with("http://") || target.starts_with("https://") {
        return Some("web-browser".to_owned());
    }
    if target.starts_with("trash:") {
        return Some("user-trash".to_owned());
    }
    let path = Path::new(target);
    if path.is_dir() {
        return Some("folder".to_owned());
    }
    if path.is_file() {
        // A program without a `.desktop` file often has an icon named like it.
        let name = path.file_name()?.to_string_lossy().into_owned();
        return Some(if find_in_themes(&name, 48).is_some() {
            name
        } else {
            "text-x-generic".to_owned()
        });
    }
    None
}

/// Looks for an icon in the user's theme, then in "hicolor" (where every app puts its icon),
/// then in "/usr/share/pixmaps". Prefers a picture at least `size` big, or a drawing (SVG).
fn find_in_themes(name: &str, size: u32) -> Option<PathBuf> {
    let mut themes = vec![current_theme(), "hicolor".to_owned(), "Adwaita".to_owned()];
    themes.dedup();
    for theme in themes {
        for base in icon_folders() {
            if let Some(found) = best_in_theme(&base.join(&theme), name, size) {
                return Some(found);
            }
        }
    }
    ["png", "svg", "xpm"]
        .iter()
        .map(|extension| Path::new("/usr/share/pixmaps").join(format!("{name}.{extension}")))
        .find(|path| path.exists())
}

/// Inside one theme folder, the best picture named `name`: themes keep one folder per size
/// ("48x48/apps", or "apps/48" in some themes) and one for drawings ("scalable/apps").
fn best_in_theme(theme: &Path, name: &str, size: u32) -> Option<PathBuf> {
    let mut candidates: Vec<(u32, PathBuf)> = Vec::new();
    let Ok(first_level) = std::fs::read_dir(theme) else {
        return None;
    };
    for first in first_level.flatten() {
        let Ok(second_level) = std::fs::read_dir(first.path()) else {
            continue;
        };
        for second in second_level.flatten() {
            let folder = second.path();
            let folder_size = size_of_folder(&first.file_name().to_string_lossy())
                .or_else(|| size_of_folder(&second.file_name().to_string_lossy()));
            for extension in ["svg", "png"] {
                let file = folder.join(format!("{name}.{extension}"));
                if file.exists() {
                    // A drawing is as good as any size.
                    let quality = if extension == "svg" {
                        u32::MAX
                    } else {
                        folder_size.unwrap_or(0)
                    };
                    candidates.push((quality, file));
                }
            }
        }
    }
    // The smallest picture that is big enough, or else the biggest one.
    candidates.sort_by_key(|(quality, _)| *quality);
    candidates
        .iter()
        .find(|(quality, _)| *quality >= size)
        .or(candidates.last())
        .map(|(_, file)| file.clone())
}

/// "48x48" or "48" -> 48; "48x48@2" -> 96; "scalable" and others -> `None`.
fn size_of_folder(name: &str) -> Option<u32> {
    let (size, scale) = match name.split_once('@') {
        Some((size, scale)) => (size, scale.parse::<u32>().ok()?),
        None => (name, 1),
    };
    let size: u32 = size.split('x').next()?.parse().ok()?;
    Some(size * scale)
}

/// The icon theme chosen in the desktop settings, for example "Yaru".
fn current_theme() -> String {
    std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "icon-theme"])
        .output()
        .ok()
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .trim()
                .trim_matches('\'')
                .to_owned()
        })
        .filter(|theme| !theme.is_empty())
        .unwrap_or_else(|| "hicolor".to_owned())
}

/// Where icon themes are installed: the user's folders first.
fn icon_folders() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let data_dirs = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".to_owned());
    let mut folders = vec![home.join(".local/share/icons"), home.join(".icons")];
    folders.extend(
        data_dirs
            .split(':')
            .filter(|dir| !dir.is_empty())
            .map(|dir| Path::new(dir).join("icons")),
    );
    folders.dedup();
    folders
}

/// Reads a PNG or SVG file into premultiplied pixels, about `size` x `size`.
fn read_picture(file: &Path, size: u32) -> Option<ImagePixels> {
    let bytes = std::fs::read(file).ok()?;
    if file.extension().is_some_and(|extension| extension == "svg") {
        return draw_svg(&bytes, size);
    }
    let picture = image::load_from_memory(&bytes).ok()?.into_rgba8();
    let picture = if picture.width() > size {
        image::imageops::resize(
            &picture,
            size,
            size * picture.height() / picture.width().max(1),
            image::imageops::FilterType::Triangle,
        )
    } else {
        picture
    };
    let (width, height) = picture.dimensions();
    let mut pixels = picture.into_raw();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = (u16::from(*channel) * alpha / 255) as u8;
        }
    }
    Some(ImagePixels {
        width,
        height,
        premultiplied_rgba: pixels,
    })
}

fn draw_svg(bytes: &[u8], size: u32) -> Option<ImagePixels> {
    let tree = resvg::usvg::Tree::from_data(bytes, &resvg::usvg::Options::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size)?;
    let drawing_size = tree.size();
    let scale = size as f32 / drawing_size.width().max(drawing_size.height());
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    // tiny-skia already keeps colors multiplied by alpha, like Slint wants.
    Some(ImagePixels {
        width: size,
        height: size,
        premultiplied_rgba: pixmap.take(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_size_of_theme_folders() {
        assert_eq!(size_of_folder("48x48"), Some(48));
        assert_eq!(size_of_folder("32"), Some(32));
        assert_eq!(size_of_folder("48x48@2"), Some(96));
        assert_eq!(size_of_folder("scalable"), None);
    }
}
