//! Reads and changes the volume of the default speakers and microphone.

use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{EDataFlow, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eConsole, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx};
use windows::core::GUID;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Volume {
    /// 0 to 100.
    pub percent: u8,
    pub is_muted: bool,
}

/// The volume of the default speakers, or `None` when there are none.
pub fn speaker_volume() -> Option<Volume> {
    read_volume(&volume_control(eRender)?)
}

/// The volume of the default microphone, or `None` when there is none.
pub fn microphone_volume() -> Option<Volume> {
    read_volume(&volume_control(eCapture)?)
}

/// Sets the speaker volume (0 to 100) and unmutes the speakers.
pub fn set_speaker_volume(percent: u8) {
    let Some(control) = volume_control(eRender) else {
        return;
    };
    let level = f32::from(percent.min(100)) / 100.0;
    // SAFETY: `control` is a valid COM object; a null event context GUID is allowed.
    unsafe {
        let _ = control.SetMasterVolumeLevelScalar(level, &GUID::zeroed());
        let _ = control.SetMute(false, &GUID::zeroed());
    }
}

pub fn toggle_speaker_mute() {
    toggle_mute(eRender);
}

pub fn toggle_microphone_mute() {
    toggle_mute(eCapture);
}

fn toggle_mute(flow: EDataFlow) {
    let Some(control) = volume_control(flow) else {
        return;
    };
    // SAFETY: `control` is a valid COM object; a null event context GUID is allowed.
    unsafe {
        if let Ok(is_muted) = control.GetMute() {
            let _ = control.SetMute(!is_muted.as_bool(), &GUID::zeroed());
        }
    }
}

/// The volume control of the default speakers (`eRender`) or microphone (`eCapture`).
fn volume_control(flow: EDataFlow) -> Option<IAudioEndpointVolume> {
    // Audio devices are COM objects. Starting COM twice is harmless, so the result is ignored.
    // SAFETY: no reserved pointer is passed, as documented.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };

    // SAFETY: standard COM calls; every returned object is released automatically when dropped.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = devices.GetDefaultAudioEndpoint(flow, eConsole).ok()?;
        device.Activate(CLSCTX_ALL, None).ok()
    }
}

fn read_volume(control: &IAudioEndpointVolume) -> Option<Volume> {
    // SAFETY: `control` is a valid COM object.
    unsafe {
        let level = control.GetMasterVolumeLevelScalar().ok()?;
        let is_muted = control.GetMute().ok()?.as_bool();
        Some(Volume {
            percent: (level * 100.0).round().clamp(0.0, 100.0) as u8,
            is_muted,
        })
    }
}
