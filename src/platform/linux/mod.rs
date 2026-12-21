//! Linux (see `src/platform/mod.rs`): the same modules as `windows/`, built on X11, D-Bus and
//! the tools every Ubuntu desktop has (`xdg-open`, `gio`, `wpctl`, `gnome-extensions`...).
//!
//! Vision runs as an X11 app, also in a Wayland session (through XWayland, see `main.rs`):
//! Wayland does not let an app place its own windows or see other apps' windows, which a dock
//! needs. In a Wayland session only apps that also run through XWayland appear in the dock.

pub mod app_badges;
pub mod apps;
pub mod audio;
pub mod clipboard;
pub mod clock;
pub mod cursor;
pub mod file_drop;
pub mod folders;
pub mod icons;
pub mod keyboard;
pub mod location;
pub mod media;
pub mod notifications;
pub mod running_apps;
pub mod screen;
pub mod session;
pub mod shell;
pub mod shell_flyouts;
pub mod shortcuts;
pub mod single_instance;
pub mod sound;
pub mod startup;
pub mod system;
pub mod taskbar;
pub mod thumbnails;

mod desktop_files;
mod x11;
