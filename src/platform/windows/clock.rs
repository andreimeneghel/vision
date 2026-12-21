//! Reads the current local date and time.

use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Globalization::{ENUM_DATE_FORMATS_FLAGS, GetDateFormatEx};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::core::{PCWSTR, w};

/// The current date and time, ready to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Today {
    /// "HH:MM", for example "09:05".
    pub time: String,
    /// Short weekday name in Vision's language, in capitals, for example "THU" or "QUI".
    pub weekday: String,
    /// Day of the month, 1 to 31.
    pub day: u16,
    /// Minutes since midnight, 0 to 1439: the clock widget's sky follows the time of day.
    pub minute_of_day: u16,
}

/// `language` is a language code like "en" or "pt-BR", for the weekday name.
pub fn today(language: &str) -> Today {
    // SAFETY: GetLocalTime has no preconditions and only returns a plain struct.
    let now = unsafe { GetLocalTime() };
    Today {
        time: format!("{:02}:{:02}", now.wHour, now.wMinute),
        weekday: short_weekday(&now, language),
        day: now.wDay,
        minute_of_day: now.wHour * 60 + now.wMinute,
    }
}

/// Today's date as (year, month 1 to 12, day 1 to 31).
pub fn local_date() -> (i32, u32, u32) {
    // SAFETY: GetLocalTime has no preconditions and only returns a plain struct.
    let now = unsafe { GetLocalTime() };
    (i32::from(now.wYear), u32::from(now.wMonth), u32::from(now.wDay))
}

/// The short name of the weekday of a date, in capitals, in `language` (for example "THU"
/// or "QUI"). Empty if Windows does not know the date.
pub fn weekday_of(year: u16, month: u16, day: u16, language: &str) -> String {
    let date = SYSTEMTIME {
        wYear: year,
        wMonth: month,
        wDay: day,
        ..Default::default()
    };
    short_weekday(&date, language)
}

fn short_weekday(date: &SYSTEMTIME, language: &str) -> String {
    // Windows wants a country with English to know which names to use.
    let locale: Vec<u16> = (if language == "en" { "en-US" } else { language })
        .encode_utf16()
        .chain([0])
        .collect();
    let mut buffer = [0u16; 32];
    // SAFETY: the format and `locale` are null-terminated and outlive the call, and Windows
    // writes at most `buffer.len()` characters. Windows works out the weekday from the date.
    let written_length = unsafe {
        GetDateFormatEx(
            PCWSTR(locale.as_ptr()),
            ENUM_DATE_FORMATS_FLAGS(0),
            Some(date),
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
    // Some languages end abbreviations with a dot ("qui."): drop it, it looks odd on a calendar.
    weekday.trim_end_matches('.').to_uppercase()
}

/// The language Windows shows its own texts in, for example "pt-BR".
pub fn user_language() -> String {
    use windows::Win32::Globalization::GetUserDefaultLocaleName;
    let mut buffer = [0u16; 85];
    // SAFETY: Windows writes at most `buffer.len()` characters, including the final null.
    let length = unsafe { GetUserDefaultLocaleName(&mut buffer) };
    if length <= 1 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..length as usize - 1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_weekday_of_a_date() {
        // 10 December 2026 is a Thursday.
        assert_eq!(weekday_of(2026, 12, 10, "en"), "THU");
        assert_eq!(weekday_of(2026, 12, 10, "pt-BR"), "QUI");
    }
}
