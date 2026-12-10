//! Reads the current local date and time.

use windows::Win32::Globalization::{ENUM_DATE_FORMATS_FLAGS, GetDateFormatEx};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::core::{PCWSTR, w};

/// The current date and time, ready to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Today {
    /// "HH:MM", for example "09:05".
    pub time: String,
    /// Short weekday name in the user's language, in capitals, for example "THU" or "QUI".
    pub weekday: String,
    /// Day of the month, 1 to 31.
    pub day: u16,
}

pub fn today() -> Today {
    // SAFETY: GetLocalTime has no preconditions and only returns a plain struct.
    let now = unsafe { GetLocalTime() };

    let mut buffer = [0u16; 32];
    // SAFETY: `now` is a valid date, the format is a null-terminated literal, and Windows writes
    // at most `buffer.len()` characters. A null locale name means "the user's language".
    let written_length = unsafe {
        GetDateFormatEx(
            PCWSTR::null(),
            ENUM_DATE_FORMATS_FLAGS(0),
            Some(&now),
            w!("ddd"),
            Some(&mut buffer),
            PCWSTR::null(),
        )
    };
    // The length includes the final null character; 0 means the call failed.
    let weekday = match written_length {
        0 => String::new(),
        length => String::from_utf16_lossy(&buffer[..length as usize - 1]),
    };

    Today {
        time: format!("{:02}:{:02}", now.wHour, now.wMinute),
        // Some languages end abbreviations with a dot ("qui."): drop it, it looks odd on a calendar.
        weekday: weekday.trim_end_matches('.').to_uppercase(),
        day: now.wDay,
    }
}
