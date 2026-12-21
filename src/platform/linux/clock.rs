//! Reads the current local date and time.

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
    // SAFETY: `time` with a null pointer only returns the current time; `localtime_r` writes
    // into `now`, a valid struct we own.
    let now = unsafe {
        let seconds = libc::time(std::ptr::null_mut());
        let mut now: libc::tm = std::mem::zeroed();
        libc::localtime_r(&seconds, &mut now);
        now
    };
    Today {
        time: format!("{:02}:{:02}", now.tm_hour, now.tm_min),
        weekday: weekday_name(now.tm_wday as usize, language).to_owned(),
        day: now.tm_mday as u16,
        minute_of_day: (now.tm_hour * 60 + now.tm_min) as u16,
    }
}

/// Today's date as (year, month 1 to 12, day 1 to 31).
pub fn local_date() -> (i32, u32, u32) {
    // SAFETY: `time` with a null pointer only returns the current time; `localtime_r` writes
    // into `now`, a valid struct we own.
    let now = unsafe {
        let seconds = libc::time(std::ptr::null_mut());
        let mut now: libc::tm = std::mem::zeroed();
        libc::localtime_r(&seconds, &mut now);
        now
    };
    (now.tm_year + 1900, (now.tm_mon + 1) as u32, now.tm_mday as u32)
}

/// The short name of the weekday of a date, in capitals, in `language` (for example "THU"
/// or "QUI").
pub fn weekday_of(year: u16, month: u16, day: u16, language: &str) -> String {
    weekday_name(weekday_number(year, month, day), language).to_owned()
}

/// The language the desktop is in, for example "pt-BR" (from `LANG`, like "pt_BR.UTF-8").
pub fn user_language() -> String {
    let lang = std::env::var("LC_ALL")
        .ok()
        .filter(|value| !value.is_empty())
        .or_else(|| std::env::var("LANG").ok())
        .unwrap_or_default();
    lang.split(['.', '@']).next().unwrap_or_default().replace('_', "-")
}

/// 0 = Sunday ... 6 = Saturday (Sakamoto's method, for the Gregorian calendar).
fn weekday_number(year: u16, month: u16, day: u16) -> usize {
    const MONTH_OFFSETS: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let (year, month, day) = (i32::from(year), usize::from(month.clamp(1, 12)), i32::from(day));
    let year = if month < 3 { year - 1 } else { year };
    ((year + year / 4 - year / 100 + year / 400 + MONTH_OFFSETS[month - 1] + day).rem_euclid(7)) as usize
}

/// Linux has no simple way to ask for weekday names in a chosen language, so Vision's
/// languages have their own list.
fn weekday_name(weekday: usize, language: &str) -> &'static str {
    const ENGLISH: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];
    const PORTUGUESE: [&str; 7] = ["DOM", "SEG", "TER", "QUA", "QUI", "SEX", "SÁB"];
    const SPANISH: [&str; 7] = ["DOM", "LUN", "MAR", "MIÉ", "JUE", "VIE", "SÁB"];
    const FRENCH: [&str; 7] = ["DIM", "LUN", "MAR", "MER", "JEU", "VEN", "SAM"];
    const GERMAN: [&str; 7] = ["SO", "MO", "DI", "MI", "DO", "FR", "SA"];
    const RUSSIAN: [&str; 7] = ["ВС", "ПН", "ВТ", "СР", "ЧТ", "ПТ", "СБ"];
    let names = match language.split('-').next().unwrap_or_default() {
        "pt" => PORTUGUESE,
        "es" => SPANISH,
        "fr" => FRENCH,
        "de" => GERMAN,
        "ru" => RUSSIAN,
        _ => ENGLISH,
    };
    names[weekday % 7]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_weekday_of_a_date() {
        // 10 December 2026 is a Thursday; 1 January 2000 was a Saturday.
        assert_eq!(weekday_of(2026, 12, 10, "en"), "THU");
        assert_eq!(weekday_of(2026, 12, 10, "pt-BR"), "QUI");
        assert_eq!(weekday_of(2026, 12, 10, "ru"), "ЧТ");
        assert_eq!(weekday_of(2000, 1, 1, "en"), "SAT");
    }
}
