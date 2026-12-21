//! Thin, safe wrappers around the Windows API (see `src/platform/mod.rs`).
//!
//! Every function here hides the raw Windows call behind a small, safe Rust function, so the
//! rest of the program never has to deal with pointers or Windows-specific types.

pub mod app_badges;
pub mod apps;
pub mod audio;
pub mod clipboard;
pub mod clock;
pub mod cursor;
pub mod file_drop;
pub mod folders;
pub mod icons;
pub mod install;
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
