//! Turns the raw Windows counters into the numbers widgets show: processor and memory
//! usage, network speed, battery, volume and microphone.
//!
//! Usage and speed are differences between two readings, so the monitor remembers the
//! previous one. Call [`SystemMonitor::read`] about once per second.

use std::time::Instant;

use crate::windows_api::audio::{self, Volume};
use crate::windows_api::system::{self, Battery, Connection, NetworkCounters, ProcessorTimes};

/// Everything the system widgets show, read at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SystemReading {
    /// 0 to 1.
    pub processor_usage: f32,
    /// 0 to 1.
    pub memory_usage: f32,
    pub download_bytes_per_second: f64,
    pub upload_bytes_per_second: f64,
    pub connection: Connection,
    pub battery: Option<Battery>,
    pub volume: Option<Volume>,
    pub microphone: Option<Volume>,
}

#[derive(Default)]
pub struct SystemMonitor {
    previous_processor_times: Option<ProcessorTimes>,
    previous_network: Option<(NetworkCounters, Instant)>,
}

impl SystemMonitor {
    pub fn read(&mut self) -> SystemReading {
        let mut reading = SystemReading::default();

        if let Some(processor_times) = system::processor_times() {
            if let Some(previous) = &self.previous_processor_times {
                reading.processor_usage = processor_times.usage_since(previous) / 100.0;
            }
            self.previous_processor_times = Some(processor_times);
        }

        if let Some((used, total)) = system::memory_usage() {
            reading.memory_usage = used as f32 / total.max(1) as f32;
        }

        if let Some(counters) = system::network_counters() {
            let now = Instant::now();
            if let Some((previous, previous_time)) = &self.previous_network {
                let seconds = now.duration_since(*previous_time).as_secs_f64().max(0.001);
                // Counters can go down when an adapter disconnects: count that as no traffic.
                reading.download_bytes_per_second =
                    counters.received_bytes.saturating_sub(previous.received_bytes) as f64 / seconds;
                reading.upload_bytes_per_second =
                    counters.sent_bytes.saturating_sub(previous.sent_bytes) as f64 / seconds;
            }
            reading.connection = counters.connection;
            self.previous_network = Some((counters, now));
        }

        reading.battery = system::battery();
        reading.volume = audio::speaker_volume();
        reading.microphone = audio::microphone_volume();
        reading
    }
}

/// 1_234_567.0 -> "1.2 MB/s"; 850_000.0 -> "830 KB/s"; 0.0 -> "0 KB/s".
pub fn format_speed(bytes_per_second: f64) -> String {
    const KILOBYTE: f64 = 1024.0;
    const MEGABYTE: f64 = 1024.0 * 1024.0;

    if bytes_per_second >= MEGABYTE {
        format!("{:.1} MB/s", bytes_per_second / MEGABYTE)
    } else {
        format!("{:.0} KB/s", bytes_per_second / KILOBYTE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speeds_are_short_and_readable() {
        assert_eq!(format_speed(0.0), "0 KB/s");
        assert_eq!(format_speed(850_000.0), "830 KB/s");
        assert_eq!(format_speed(1_300_000.0), "1.2 MB/s");
    }
}
