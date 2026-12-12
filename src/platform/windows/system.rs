//! Processor, memory, battery and network numbers, read directly from Windows.

use std::ffi::c_void;

use windows::Win32::Foundation::FILETIME;
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

/// Interface types from the Windows SDK (ipifcons.h).
const INTERFACE_TYPE_ETHERNET: u32 = 6;
const INTERFACE_TYPE_WIFI: u32 = 71;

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

pub fn processor_times() -> Option<ProcessorTimes> {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: the three FILETIME values are valid, writable and live until the call returns.
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;

    // Kernel time already includes idle time, so kernel + user is the total.
    Some(ProcessorTimes {
        idle: to_u64(idle),
        busy_and_idle: to_u64(kernel) + to_u64(user),
    })
}

/// Memory in use, as (used bytes, total bytes).
pub fn memory_usage() -> Option<(u64, u64)> {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: `status` is writable and its `dwLength` is set, as the function requires.
    unsafe { GlobalMemoryStatusEx(&mut status) }.ok()?;
    Some((status.ullTotalPhys - status.ullAvailPhys, status.ullTotalPhys))
}

/// Free and total bytes of the drive Windows is installed on, as (free, total).
pub fn disk_usage() -> Option<(u64, u64)> {
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_owned());
    let root: Vec<u16> = format!("{drive}\\").encode_utf16().chain(std::iter::once(0)).collect();
    let (mut free, mut total) = (0_u64, 0_u64);
    // SAFETY: `root` is a null-terminated UTF-16 string that lives until the call returns, and
    // `free` and `total` are valid, writable numbers.
    unsafe {
        GetDiskFreeSpaceExW(
            windows::core::PCWSTR(root.as_ptr()),
            Some(&mut free),
            Some(&mut total),
            None,
        )
    }
    .ok()?;
    Some((free, total))
}

/// Seconds since Windows started.
pub fn uptime_seconds() -> Option<u64> {
    // SAFETY: GetTickCount64 has no preconditions.
    #[allow(unused_unsafe)]
    let milliseconds = unsafe { GetTickCount64() };
    Some(milliseconds / 1000)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery {
    /// 0 to 100.
    pub percent: u8,
    pub is_charging: bool,
}

/// Returns `None` on computers without a battery.
pub fn battery() -> Option<Battery> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: `status` is a valid, writable structure.
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;

    // Documented values: BatteryFlag 128 = no battery, BatteryLifePercent 255 = unknown.
    if status.BatteryFlag == 128 || status.BatteryLifePercent == 255 {
        return None;
    }
    Some(Battery {
        percent: status.BatteryLifePercent.min(100),
        is_charging: status.ACLineStatus == 1,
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

/// Reads every physical network adapter that is connected (virtual adapters are skipped).
pub fn network_counters() -> Option<NetworkCounters> {
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    // SAFETY: Windows allocates the table and stores its address in `table`.
    if unsafe { GetIfTable2(&mut table) }.is_err() || table.is_null() {
        return None;
    }

    let mut counters = NetworkCounters::default();
    // SAFETY: on success `table` points to a valid table whose `NumEntries` rows follow `Table`.
    let rows = unsafe { std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize) };
    for row in rows {
        // Bit 0 of these flags is "HardwareInterface": a real network card, not a virtual one.
        let is_hardware = row.InterfaceAndOperStatusFlags._bitfield & 1 != 0;
        if !is_hardware || row.OperStatus != IfOperStatusUp {
            continue;
        }
        counters.received_bytes += row.InOctets;
        counters.sent_bytes += row.OutOctets;
        counters.connection = match (counters.connection, row.Type) {
            (_, INTERFACE_TYPE_ETHERNET) => Connection::Ethernet,
            (Connection::Offline, INTERFACE_TYPE_WIFI) => Connection::Wifi,
            (current, _) => current,
        };
    }

    // SAFETY: `table` was allocated by GetIfTable2 and is not used after this.
    unsafe { FreeMibTable(table as *const c_void) };
    Some(counters)
}

fn to_u64(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processor_usage_is_the_busy_share_of_time() {
        let earlier = ProcessorTimes {
            idle: 100,
            busy_and_idle: 200,
        };
        let later = ProcessorTimes {
            idle: 175,
            busy_and_idle: 300,
        };
        assert_eq!(later.usage_since(&earlier), 25.0);
        assert_eq!(earlier.usage_since(&earlier), 0.0);
    }
}
