//! Reads and changes the volume of the default speakers and microphone, through `wpctl`
//! (PipeWire's control tool, part of every recent Ubuntu).

use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Volume {
    /// 0 to 100.
    pub percent: u8,
    pub is_muted: bool,
}

const SPEAKERS: &str = "@DEFAULT_AUDIO_SINK@";
const MICROPHONE: &str = "@DEFAULT_AUDIO_SOURCE@";

/// The volume of the default speakers, or `None` when there are none.
pub fn speaker_volume() -> Option<Volume> {
    read_volume(SPEAKERS)
}

/// The volume of the default microphone, or `None` when there is none.
pub fn microphone_volume() -> Option<Volume> {
    read_volume(MICROPHONE)
}

/// Sets the speaker volume (0 to 100) and unmutes the speakers.
pub fn set_speaker_volume(percent: u8) {
    let volume = format!("{:.2}", f32::from(percent.min(100)) / 100.0);
    run(&["set-volume", SPEAKERS, &volume]);
    run(&["set-mute", SPEAKERS, "0"]);
}

pub fn toggle_speaker_mute() {
    run(&["set-mute", SPEAKERS, "toggle"]);
}

pub fn toggle_microphone_mute() {
    run(&["set-mute", MICROPHONE, "toggle"]);
}

fn read_volume(device: &str) -> Option<Volume> {
    let output = Command::new("wpctl")
        .args(["get-volume", device])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    parse_volume(&String::from_utf8_lossy(&output.stdout))
}

/// "Volume: 0.45 [MUTED]" -> 45%, muted.
fn parse_volume(text: &str) -> Option<Volume> {
    let fraction: f32 = text.strip_prefix("Volume:")?.split_whitespace().next()?.parse().ok()?;
    Some(Volume {
        percent: (fraction * 100.0).round().clamp(0.0, 100.0) as u8,
        is_muted: text.contains("[MUTED]"),
    })
}

fn run(arguments: &[&str]) {
    let _ = Command::new("wpctl")
        .args(arguments)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_wpctl_prints() {
        assert_eq!(
            parse_volume("Volume: 0.45\n"),
            Some(Volume {
                percent: 45,
                is_muted: false
            })
        );
        assert_eq!(
            parse_volume("Volume: 1.00 [MUTED]\n"),
            Some(Volume {
                percent: 100,
                is_muted: true
            })
        );
        assert_eq!(parse_volume(""), None);
    }
}
