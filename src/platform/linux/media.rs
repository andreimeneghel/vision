//! What is playing, from the music and video apps, through MPRIS: the D-Bus interface every
//! Linux player offers (Spotify, Firefox, Chrome, Rhythmbox, VLC...).
//! https://specifications.freedesktop.org/mpris-spec/latest/

use std::collections::HashMap;

use anyhow::Result;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedValue, Value};

use crate::platform::ImagePixels;

const PLAYER_PREFIX: &str = "org.mpris.MediaPlayer2.";
const PLAYER_PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER_INTERFACE: &str = "org.mpris.MediaPlayer2.Player";

/// What is playing right now.
#[derive(Clone, Debug, PartialEq)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub is_playing: bool,
}

/// Connection to the players.
pub struct MediaControls {
    connection: Connection,
}

impl MediaControls {
    /// Connects to the desktop's message bus. Call this on the background thread that will use it.
    pub fn connect() -> Result<Self> {
        Ok(Self {
            connection: Connection::session()?,
        })
    }

    pub fn now_playing(&self) -> Option<NowPlaying> {
        let player = self.current_player()?;
        let status: String = player.get_property("PlaybackStatus").ok()?;
        let metadata = metadata(&player)?;
        let title = metadata.get("xesam:title").and_then(text).unwrap_or_default();
        if title.is_empty() {
            return None;
        }
        Some(NowPlaying {
            title,
            artist: metadata.get("xesam:artist").and_then(first_text).unwrap_or_default(),
            is_playing: status == "Playing",
        })
    }

    /// Returns the album art resized to `size` x `size` pixels. Players give it as a file or a
    /// web address ("mpris:artUrl").
    pub fn artwork(&self, size: u32) -> Option<ImagePixels> {
        let player = self.current_player()?;
        let address = metadata(&player)?.get("mpris:artUrl").and_then(text)?;
        let bytes = if let Some(path) = address.strip_prefix("file://") {
            std::fs::read(path).ok()?
        } else if address.starts_with("https://") || address.starts_with("http://") {
            let mut response = ureq::get(&address).call().ok()?;
            response
                .body_mut()
                .with_config()
                .limit(10 * 1024 * 1024)
                .read_to_vec()
                .ok()?
        } else {
            return None;
        };
        let picture = image::load_from_memory(&bytes).ok()?;
        let picture = image::imageops::resize(&picture.into_rgba8(), size, size, image::imageops::FilterType::Triangle);
        Some(ImagePixels {
            width: size,
            height: size,
            // Album art has no transparency, so the colors need no multiplying.
            premultiplied_rgba: picture.into_raw(),
        })
    }

    pub fn toggle_play_pause(&self) {
        self.call("PlayPause");
    }

    pub fn skip_to_next(&self) {
        self.call("Next");
    }

    pub fn skip_to_previous(&self) {
        self.call("Previous");
    }

    fn call(&self, method: &str) {
        if let Some(player) = self.current_player() {
            let _ = player.call_method(method, &());
        }
    }

    /// The player that is playing, or else one that is paused, or else any player.
    fn current_player(&self) -> Option<Proxy<'_>> {
        let bus = zbus::blocking::fdo::DBusProxy::new(&self.connection).ok()?;
        let players: Vec<Proxy> = bus
            .list_names()
            .ok()?
            .into_iter()
            .filter(|name| name.starts_with(PLAYER_PREFIX))
            .filter_map(|name| Proxy::new(&self.connection, name.to_string(), PLAYER_PATH, PLAYER_INTERFACE).ok())
            .collect();
        let status_of = |player: &Proxy| player.get_property::<String>("PlaybackStatus").unwrap_or_default();
        let position = players
            .iter()
            .position(|player| status_of(player) == "Playing")
            .or_else(|| players.iter().position(|player| status_of(player) == "Paused"))
            .or(if players.is_empty() { None } else { Some(0) })?;
        players.into_iter().nth(position)
    }
}

fn metadata(player: &Proxy) -> Option<HashMap<String, OwnedValue>> {
    player.get_property("Metadata").ok()
}

fn text(value: &OwnedValue) -> Option<String> {
    match &**value {
        Value::Str(text) => Some(text.to_string()),
        _ => None,
    }
}

/// The first of a list of texts (players give the artists as a list).
fn first_text(value: &OwnedValue) -> Option<String> {
    match &**value {
        Value::Array(items) => items.iter().find_map(|item| match item {
            Value::Str(text) => Some(text.to_string()),
            _ => None,
        }),
        Value::Str(text) => Some(text.to_string()),
        _ => None,
    }
}
