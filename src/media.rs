//! Watches what is playing (music, videos) on a background thread and runs the
//! play / pause / next / previous buttons of the island.
//!
//! Asking Windows about media can take a moment, so it never happens on the user
//! interface thread: this module owns a thread that checks every second and reports
//! changes through a callback.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use crate::windows_api::ImagePixels;
use crate::windows_api::media::{MediaControls, NowPlaying};

/// How often we ask Windows what is playing.
const CHECK_INTERVAL: Duration = Duration::from_secs(1);
/// Size of the album art we keep, in pixels. Big enough for the expanded island on high-DPI screens.
const ARTWORK_SIZE: u32 = 160;

/// A button pressed in the island.
#[derive(Clone, Copy, Debug)]
pub enum MediaCommand {
    TogglePlayPause,
    SkipToNext,
    SkipToPrevious,
}

/// What the island should show. Sent every time something changes.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaUpdate {
    /// `None` when nothing is playing or paused.
    pub now_playing: Option<NowPlaying>,
    /// `None` when the app gives no album art (or it is still loading).
    pub artwork: Option<ImagePixels>,
}

/// Starts the media thread. `on_update` is called on that thread whenever what is playing changes.
/// Send button presses through the returned [`Sender`].
pub fn start_watching(on_update: impl Fn(MediaUpdate) + Send + 'static) -> Sender<MediaCommand> {
    let (command_sender, command_receiver) = mpsc::channel::<MediaCommand>();

    thread::spawn(move || {
        let controls = match MediaControls::connect() {
            Ok(controls) => controls,
            Err(error) => {
                eprintln!("Media will not be shown: {error:#}");
                return;
            }
        };

        let mut last_update: Option<MediaUpdate> = None;
        loop {
            match command_receiver.recv_timeout(CHECK_INTERVAL) {
                Ok(command) => run_command(&controls, command),
                Err(RecvTimeoutError::Timeout) => {}
                // The user interface was closed: stop the thread.
                Err(RecvTimeoutError::Disconnected) => return,
            }

            let update = read_media(&controls, last_update.as_ref());
            if last_update.as_ref() != Some(&update) {
                on_update(update.clone());
                last_update = Some(update);
            }
        }
    });

    command_sender
}

fn run_command(controls: &MediaControls, command: MediaCommand) {
    match command {
        MediaCommand::TogglePlayPause => controls.toggle_play_pause(),
        MediaCommand::SkipToNext => controls.skip_to_next(),
        MediaCommand::SkipToPrevious => controls.skip_to_previous(),
    }
}

/// Reads the current media. The album art is only downloaded again when the song changes,
/// or when it was missing (apps often publish it a moment after the title).
fn read_media(controls: &MediaControls, last_update: Option<&MediaUpdate>) -> MediaUpdate {
    let now_playing = controls.now_playing();

    let previous_artwork = last_update
        .filter(|last| is_same_song(last.now_playing.as_ref(), now_playing.as_ref()))
        .and_then(|last| last.artwork.clone());

    let artwork = match (&now_playing, previous_artwork) {
        (None, _) => None,
        (Some(_), Some(artwork)) => Some(artwork),
        (Some(_), None) => controls.artwork(ARTWORK_SIZE),
    };

    MediaUpdate { now_playing, artwork }
}

/// Two states show the same song when the title and artist match (pausing does not change the song).
fn is_same_song(first: Option<&NowPlaying>, second: Option<&NowPlaying>) -> bool {
    match (first, second) {
        (Some(first), Some(second)) => first.title == second.title && first.artist == second.artist,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str, is_playing: bool) -> NowPlaying {
        NowPlaying {
            title: title.to_string(),
            artist: "Artist".to_string(),
            is_playing,
        }
    }

    #[test]
    fn pausing_keeps_the_same_song() {
        assert!(is_same_song(Some(&song("A", true)), Some(&song("A", false))));
    }

    #[test]
    fn different_title_is_a_different_song() {
        assert!(!is_same_song(Some(&song("A", true)), Some(&song("B", true))));
        assert!(!is_same_song(None, Some(&song("A", true))));
    }
}
