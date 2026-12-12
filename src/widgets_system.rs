//! The numbers of the small info widgets of the dock: disk space, uptime, how far the year has
//! gone and the phase of the moon. They change slowly, so [`ExtrasReader`] reads them again
//! only every half minute.
//!
//! The battery and volume widgets use what `system_monitor.rs` already reads every second.

use std::time::{Duration, Instant};

use crate::language::tr;
use crate::platform::{clock, system};

/// How often the slow numbers are read again.
const REFRESH_EVERY: Duration = Duration::from_secs(30);

/// Days between two new moons, on average.
const SYNODIC_MONTH: f64 = 29.530_588_853;
/// A new moon: the Julian day of 2000-01-06 18:14 UTC.
const KNOWN_NEW_MOON: f64 = 2_451_550.1;

/// Everything the disk, uptime, year and moon widgets show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extras {
    pub has_disk: bool,
    /// 0 to 1.
    pub disk_used: f32,
    /// For example "120 GB".
    pub disk_free: String,
    /// For example "3h 12m".
    pub uptime: String,
    /// 1 to 366.
    pub year_day: u32,
    pub year_days: u32,
    /// 0 to 1.
    pub year_progress: f32,
    /// For example "Waxing crescent", in the user's language.
    pub moon_name: String,
    /// SVG path of the lit part of the moon, in a 100 x 100 box.
    pub moon_path: String,
    /// 0 (new moon) to 1 (full moon).
    pub moon_light: f32,
}

#[derive(Default)]
pub struct ExtrasReader {
    last_read: Option<Instant>,
}

impl ExtrasReader {
    /// The new numbers when it is time to read them, `None` the rest of the time.
    pub fn read_when_due(&mut self) -> Option<Extras> {
        if self.last_read.is_some_and(|last| last.elapsed() < REFRESH_EVERY) {
            return None;
        }
        self.last_read = Some(Instant::now());
        Some(read_now())
    }
}

fn read_now() -> Extras {
    let mut extras = Extras::default();

    if let Some((free, total)) = system::disk_usage().filter(|(_, total)| *total > 0) {
        extras.has_disk = true;
        extras.disk_used = (1.0 - free as f64 / total as f64).clamp(0.0, 1.0) as f32;
        extras.disk_free = format_size(free);
    }
    extras.uptime = system::uptime_seconds().map(format_uptime).unwrap_or_default();

    let (year, month, day) = clock::local_date();
    extras.year_days = days_in_year(year);
    extras.year_day = day_of_year(year, month, day);
    extras.year_progress = extras.year_day as f32 / extras.year_days as f32;

    let phase = moon_phase(year, month, day);
    extras.moon_name = tr(phase_name(phase));
    extras.moon_path = moon_path(phase);
    extras.moon_light = illumination(phase);
    extras
}

/// 1_500_000_000 -> "1.4 GB"; 120_000_000_000 -> "112 GB"; 2_000_000_000_000 -> "1.8 TB".
pub fn format_size(bytes: u64) -> String {
    const GIGABYTE: f64 = 1024.0 * 1024.0 * 1024.0;
    let gigabytes = bytes as f64 / GIGABYTE;
    if gigabytes >= 1000.0 {
        format!("{:.1} TB", gigabytes / 1024.0)
    } else if gigabytes >= 10.0 {
        format!("{gigabytes:.0} GB")
    } else {
        format!("{gigabytes:.1} GB")
    }
}

/// 45 -> "0m"; 3000 -> "50m"; 11_520 -> "3h 12m"; 191_000 -> "2d 5h".
pub fn format_uptime(seconds: u64) -> String {
    let minutes = seconds / 60;
    let (days, hours, minutes) = (minutes / (60 * 24), minutes / 60 % 24, minutes % 60);
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub fn days_in_year(year: i32) -> u32 {
    if is_leap_year(year) { 366 } else { 365 }
}

/// 1 for January 1st, up to 365 (366 in a leap year) for December 31st.
pub fn day_of_year(year: i32, month: u32, day: u32) -> u32 {
    const DAYS_BEFORE_MONTH: [u32; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let month = month.clamp(1, 12);
    let leap_day = u32::from(month > 2 && is_leap_year(year));
    DAYS_BEFORE_MONTH[month as usize - 1] + leap_day + day.max(1)
}

/// The Julian day number of a date, at noon.
fn julian_day(year: i32, month: u32, day: u32) -> f64 {
    let shifted = i64::from(14 - month) / 12;
    let year = i64::from(year) + 4800 - shifted;
    let month = i64::from(month) + 12 * shifted - 3;
    let number = i64::from(day) + (153 * month + 2) / 5 + 365 * year + year / 4 - year / 100 + year / 400 - 32045;
    number as f64
}

/// Where the moon is in its cycle: 0 is the new moon, 0.25 the first quarter, 0.5 the full
/// moon and 0.75 the last quarter.
pub fn moon_phase(year: i32, month: u32, day: u32) -> f64 {
    let age = (julian_day(year, month, day) - KNOWN_NEW_MOON).rem_euclid(SYNODIC_MONTH);
    age / SYNODIC_MONTH
}

/// 0 for the new moon, 1 for the full moon.
pub fn illumination(phase: f64) -> f32 {
    ((1.0 - (phase * std::f64::consts::TAU).cos()) / 2.0) as f32
}

/// The English name of the phase (also a key of the translation files).
pub fn phase_name(phase: f64) -> &'static str {
    const NAMES: [&str; 8] = [
        "New moon",
        "Waxing crescent",
        "First quarter",
        "Waxing gibbous",
        "Full moon",
        "Waning gibbous",
        "Last quarter",
        "Waning crescent",
    ];
    NAMES[(phase * 8.0 + 0.5).floor() as usize % 8]
}

/// The lit part of the moon as an SVG path in a 100 x 100 box: half of the disc on the lit
/// side, closed by the terminator, an ellipse half that bulges one way or the other.
pub fn moon_path(phase: f64) -> String {
    const CENTER: f64 = 50.0;
    const RADIUS: f64 = 48.0;
    let waxing = phase < 0.5;
    let terminator_width = (RADIUS * (phase * std::f64::consts::TAU).cos().abs()).max(0.5);
    // Seen from the bottom up, a clockwise arc passes through the left side.
    let (outer_sweep, terminator_sweep) = match (waxing, phase) {
        // Waxing: lit on the right. A crescent's terminator bulges right, a gibbous one left.
        (true, phase) if phase < 0.25 => (1, 0),
        (true, _) => (1, 1),
        // Waning: lit on the left. A gibbous terminator bulges right, a crescent's left.
        (false, phase) if phase < 0.75 => (0, 0),
        (false, _) => (0, 1),
    };
    let (top, bottom) = (CENTER - RADIUS, CENTER + RADIUS);
    format!(
        "M {CENTER} {top} A {RADIUS} {RADIUS} 0 0 {outer_sweep} {CENTER} {bottom} \
         A {terminator_width:.2} {RADIUS} 0 0 {terminator_sweep} {CENTER} {top} Z"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_known_new_moon_is_a_new_moon() {
        // 2000-01-06 is the reference date (to within a day).
        let phase = moon_phase(2000, 1, 6);
        assert!(phase < 0.03 || phase > 0.97, "phase was {phase}");
        assert_eq!(phase_name(phase), "New moon");
    }

    #[test]
    fn known_full_and_quarter_moons() {
        // Full moon: 2000-01-21. First quarter: 2000-01-14. Last quarter: 2000-01-28.
        assert_eq!(phase_name(moon_phase(2000, 1, 21)), "Full moon");
        assert_eq!(phase_name(moon_phase(2000, 1, 14)), "First quarter");
        assert_eq!(phase_name(moon_phase(2000, 1, 28)), "Last quarter");
        // Full moon of 2024-12-15 (09:02 UTC).
        assert_eq!(phase_name(moon_phase(2024, 12, 15)), "Full moon");
    }

    #[test]
    fn light_follows_the_phase() {
        assert!(illumination(0.0) < 0.01);
        assert!((illumination(0.25) - 0.5).abs() < 0.01);
        assert!(illumination(0.5) > 0.99);
        assert!((illumination(0.75) - 0.5).abs() < 0.01);
    }

    #[test]
    fn phase_names_cover_the_whole_cycle() {
        assert_eq!(phase_name(0.0), "New moon");
        assert_eq!(phase_name(0.125), "Waxing crescent");
        assert_eq!(phase_name(0.375), "Waxing gibbous");
        assert_eq!(phase_name(0.625), "Waning gibbous");
        assert_eq!(phase_name(0.875), "Waning crescent");
        // The end of the cycle wraps to the new moon.
        assert_eq!(phase_name(0.99), "New moon");
    }

    #[test]
    fn the_lit_path_is_closed_and_never_degenerate() {
        for step in 0..=100 {
            let path = moon_path(f64::from(step) / 100.0);
            assert!(path.starts_with("M 50 2 A 48 48 0 0 "), "{path}");
            assert!(path.ends_with(" 50 2 Z"), "{path}");
            assert!(!path.contains("A 0.00 "), "{path}");
        }
    }

    #[test]
    fn days_of_the_year() {
        assert_eq!(day_of_year(2026, 1, 1), 1);
        assert_eq!(day_of_year(2026, 12, 31), 365);
        assert_eq!(day_of_year(2024, 12, 31), 366);
        assert_eq!(day_of_year(2024, 3, 1), 61);
        assert_eq!(day_of_year(2026, 3, 1), 60);
        assert_eq!(days_in_year(2024), 366);
        assert_eq!(days_in_year(2100), 365);
        assert_eq!(days_in_year(2000), 366);
    }

    #[test]
    fn uptime_is_short_and_readable() {
        assert_eq!(format_uptime(45), "0m");
        assert_eq!(format_uptime(3000), "50m");
        assert_eq!(format_uptime(3 * 3600 + 12 * 60), "3h 12m");
        assert_eq!(format_uptime(2 * 86400 + 5 * 3600 + 59), "2d 5h");
    }

    #[test]
    fn sizes_are_short_and_readable() {
        assert_eq!(format_size(5 * 1024 * 1024 * 1024 + 512 * 1024 * 1024), "5.5 GB");
        assert_eq!(format_size(120 * 1024 * 1024 * 1024), "120 GB");
        assert_eq!(format_size(2 * 1024 * 1024 * 1024 * 1024), "2.0 TB");
    }
}
