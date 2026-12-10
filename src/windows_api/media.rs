//! Reads and controls the media playing anywhere in Windows: Spotify, YouTube in a browser,
//! the Media Player app... Any app that shows up in the Windows volume flyout works here too.
//!
//! These are "WinRT" APIs: they are safe to call from Rust, so there is no `unsafe` here
//! except to start COM. Every call waits for its answer (`join`), so use this module from a
//! background thread, never from the user interface thread.

use anyhow::{Context, Result};
use windows::Graphics::Imaging::{
    BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode,
};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as MediaSession,
    GlobalSystemMediaTransportControlsSessionManager as MediaSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

use crate::windows_api::ImagePixels;

/// What is playing right now.
#[derive(Clone, Debug, PartialEq)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub is_playing: bool,
}

/// Connection to the Windows media controls.
pub struct MediaControls {
    manager: MediaSessionManager,
}

impl MediaControls {
    /// Connects to the Windows media controls. Call this on the background thread that will use it.
    pub fn connect() -> Result<Self> {
        // WinRT needs COM started on the calling thread. Starting it twice is harmless.
        // SAFETY: no reserved pointer is passed, as documented.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };

        let manager = MediaSessionManager::RequestAsync()
            .and_then(|request| request.join())
            .context("could not connect to the Windows media controls")?;
        Ok(Self { manager })
    }

    /// Returns what is playing, or `None` when no app is playing or paused.
    pub fn now_playing(&self) -> Option<NowPlaying> {
        let session = self.current_session()?;
        let properties = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let status = session.GetPlaybackInfo().ok()?.PlaybackStatus().ok()?;

        let title = properties.Title().ok()?.to_string_lossy();
        if title.is_empty() {
            return None;
        }
        Some(NowPlaying {
            title,
            artist: properties
                .Artist()
                .map(|artist| artist.to_string_lossy())
                .unwrap_or_default(),
            is_playing: status == PlaybackStatus::Playing,
        })
    }

    /// Returns the album art (or video thumbnail) resized to `size` x `size` pixels.
    pub fn artwork(&self, size: u32) -> Option<ImagePixels> {
        let session = self.current_session()?;
        let properties = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let stream = properties.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;

        let decoder = BitmapDecoder::CreateAsync(&stream).ok()?.join().ok()?;
        let resize = BitmapTransform::new().ok()?;
        resize.SetScaledWidth(size).ok()?;
        resize.SetScaledHeight(size).ok()?;
        let pixels = decoder
            .GetPixelDataTransformedAsync(
                BitmapPixelFormat::Rgba8,
                BitmapAlphaMode::Premultiplied,
                &resize,
                ExifOrientationMode::RespectExifOrientation,
                ColorManagementMode::DoNotColorManage,
            )
            .ok()?
            .join()
            .ok()?
            .DetachPixelData()
            .ok()?;

        Some(ImagePixels {
            width: size,
            height: size,
            premultiplied_rgba: pixels.to_vec(),
        })
    }

    pub fn toggle_play_pause(&self) {
        if let Some(session) = self.current_session() {
            // The result only says whether the app accepted the request; nothing to do if it did not.
            let _ = session.TryTogglePlayPauseAsync().and_then(|request| request.join());
        }
    }

    pub fn skip_to_next(&self) {
        if let Some(session) = self.current_session() {
            let _ = session.TrySkipNextAsync().and_then(|request| request.join());
        }
    }

    pub fn skip_to_previous(&self) {
        if let Some(session) = self.current_session() {
            let _ = session.TrySkipPreviousAsync().and_then(|request| request.join());
        }
    }

    /// The app Windows considers "current" (the one shown in the volume flyout).
    fn current_session(&self) -> Option<MediaSession> {
        self.manager.GetCurrentSession().ok()
    }
}
