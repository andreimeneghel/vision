//! Processor, memory, battery and network numbers, read from the files Linux keeps in `/proc`
//! and `/sys`.

use std::fs;

/// Total processor time counters. Usage is the difference between two readings.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProcessorTimes {
    idle: u64,
    busy_and_idle: u64,
}

impl ProcessorTimes {
    /// Percentage of time (0 to 100) the processor was busy between `earlier` and `self`.
    pub fn usage_since(&self, earlier: &ProcessorTimes) -> f32 {
        let total = self.busy_and_idle.saturating_sub(earlier.busy_and_idle);
        if total == 0 {
            return 0.0;
        }
        let idle = self.idle.saturating_sub(earlier.idle);
        100.0 * (1.0 - idle as f32 / total as f32)
    }
}

/// From the first line of `/proc/stat`: "cpu user nice system idle iowait irq softirq ...".
pub fn processor_times() -> Option<ProcessorTimes> {
    let stat = fs::read_to_string("/proc/stat").ok()?;
    let numbers: Vec<u64> = stat
        .lines()
        .next()?
        .split_whitespace()
        .skip(1)
        .filter_map(|number| number.parse().ok())
        .collect();
    let idle = numbers.get(3)? + numbers.get(4).copied().unwrap_or(0);
    Some(ProcessorTimes {
        idle,
        busy_and_idle: numbers.iter().take(8).sum(),
    })
}

/// Memory in use, as (used bytes, total bytes).
pub fn memory_usage() -> Option<(u64, u64)> {
    let meminfo = fs::read_to_string("/proc/meminfo").ok()?;
    let kilobytes = |key: &str| {
        meminfo
            .lines()
            .find(|line| line.starts_with(key))?
            .split_whitespace()
            .nth(1)?
            .parse::<u64>()
            .ok()
    };
    let total = kilobytes("MemTotal:")? * 1024;
    let available = kilobytes("MemAvailable:")? * 1024;
    Some((total.saturating_sub(available), total))
}

/// Free and total bytes of the drive holding `/`, as (free, total).
pub fn disk_usage() -> Option<(u64, u64)> {
    let root = std::ffi::CString::new("/").ok()?;
    // SAFETY: `stats` is a plain struct we own, and `statvfs` only writes into it.
    let stats = unsafe {
        let mut stats: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(root.as_ptr(), &mut stats) != 0 {
            return None;
        }
        stats
    };
    let block = u64::from(stats.f_frsize);
    Some((u64::from(stats.f_bavail) * block, u64::from(stats.f_blocks) * block))
}

/// Seconds since the computer started, from `/proc/uptime`.
pub fn uptime_seconds() -> Option<u64> {
    let uptime = fs::read_to_string("/proc/uptime").ok()?;
    let seconds: f64 = uptime.split_whitespace().next()?.parse().ok()?;
    Some(seconds as u64)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery {
    /// 0 to 100.
    pub percent: u8,
    pub is_charging: bool,
}

/// Returns `None` on computers without a battery.
pub fn battery() -> Option<Battery> {
    let battery = fs::read_dir("/sys/class/power_supply")
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| fs::read_to_string(path.join("type")).is_ok_and(|kind| kind.trim() == "Battery"))?;
    let percent: u8 = fs::read_to_string(battery.join("capacity")).ok()?.trim().parse().ok()?;
    let status = fs::read_to_string(battery.join("status")).unwrap_or_default();
    Some(Battery {
        percent: percent.min(100),
        is_charging: matches!(status.trim(), "Charging" | "Full"),
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Connection {
    #[default]
    Offline,
    Ethernet,
    Wifi,
}

/// Network state: how the computer is connected and the total bytes received and sent so far.
#[derive(Clone, Copy, Debug, Default)]
pub struct NetworkCounters {
    pub connection: Connection,
    pub received_bytes: u64,
    pub sent_bytes: u64,
}

/// Adds up every physical network adapter that is connected (virtual ones, like Docker's, are
/// skipped: they have no `device` in `/sys/class/net`).
pub fn network_counters() -> Option<NetworkCounters> {
    let mut counters = NetworkCounters::default();
    for adapter in fs::read_dir("/sys/class/net").ok()?.flatten() {
        let path = adapter.path();
        let is_up = fs::read_to_string(path.join("operstate")).is_ok_and(|state| state.trim() == "up");
        if !path.join("device").exists() || !is_up {
            continue;
        }
        let number = |name: &str| {
            fs::read_to_string(path.join("statistics").join(name))
                .ok()
                .and_then(|text| text.trim().parse::<u64>().ok())
                .unwrap_or(0)
        };
        counters.received_bytes += number("rx_bytes");
        counters.sent_bytes += number("tx_bytes");
        let kind = if path.join("wireless").exists() {
            Connection::Wifi
        } else {
            Connection::Ethernet
        };
        // Wired wins when both are connected, like on Windows.
        if counters.connection != Connection::Ethernet {
            counters.connection = kind;
        }
    }
    Some(counters)
}
