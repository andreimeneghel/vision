//! The time and productivity widgets of the dock: a stopwatch, a Pomodoro timer, the days left
//! until a date, the time in another city, and a sticky note.
//!
//! The dock calls [`configure`] whenever its items change. From then on a timer of this module
//! keeps the numbers of the widgets (`TimeWidgets` in `ui/widgets_time.slint`) up to date and
//! answers their buttons. Everything that is only arithmetic (dates, time zones, the stopwatch
//! and Pomodoro clocks) is plain functions, so it can be tested.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use slint::{ComponentHandle, ModelRc, VecModel, Weak};

use crate::language::{self, tr};
use crate::platform::{clock, shell};
use crate::settings::{self, DockItemSettings};
use crate::ui::{DockWindow, TimeTile, TimeWidgets};

/// How often the numbers are refreshed.
const REFRESH_EVERY: Duration = Duration::from_millis(250);
/// How long a widget flashes when a Pomodoro phase ends.
const ALERT_FOR: Duration = Duration::from_secs(8);
/// The file the note widget opens, in the settings folder.
const NOTE_FILE: &str = "note.txt";
/// How many characters of the note the tile shows.
const NOTE_PREVIEW_CHARACTERS: usize = 70;

// ---------------------------------------------------------------------------------------------
// Dates
// ---------------------------------------------------------------------------------------------

/// Days since 1970-01-01 of a date in the Gregorian calendar (negative before it).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_from_march = (month + 9) % 12;
    let day_of_year = (153 * month_from_march + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The year, month (1 to 12) and day of the month of a number of days since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// 0 for Sunday to 6 for Saturday.
fn weekday(days: i64) -> i64 {
    // 1970-01-01 was a Thursday.
    (days + 4).rem_euclid(7)
}

fn days_in_month(year: i64, month: i64) -> i64 {
    let (next_year, next_month) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    days_from_civil(next_year, next_month, 1) - days_from_civil(year, month, 1)
}

/// The day of the month of the `n`th (1 to 5) `wanted` weekday of a month.
fn nth_weekday(year: i64, month: i64, wanted: i64, n: i64) -> i64 {
    let first_weekday = weekday(days_from_civil(year, month, 1));
    1 + (wanted - first_weekday).rem_euclid(7) + (n - 1) * 7
}

/// The day of the month of the last `wanted` weekday of a month.
fn last_weekday(year: i64, month: i64, wanted: i64) -> i64 {
    let last_day = days_in_month(year, month);
    last_day - (weekday(days_from_civil(year, month, last_day)) - wanted).rem_euclid(7)
}

/// "2027-01-31" as days since 1970-01-01. `None` for anything that is not a real date.
fn parse_date(text: &str) -> Option<i64> {
    let mut parts = text.trim().split('-');
    let year: i64 = parts.next()?.trim().parse().ok()?;
    let month: i64 = parts.next()?.trim().parse().ok()?;
    let day: i64 = parts.next()?.trim().parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=days_in_month(year, month)).contains(&day) {
        return None;
    }
    Some(days_from_civil(year, month, day))
}

// ---------------------------------------------------------------------------------------------
// Time zones
// ---------------------------------------------------------------------------------------------

/// When a zone moves its clocks one hour forward.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Summer {
    Never,
    /// Second Sunday of March to first Sunday of November, at 2:00.
    UnitedStates,
    /// Last Sunday of March to last Sunday of October, at 1:00 UTC.
    Europe,
    /// First Sunday of October to first Sunday of April, at 2:00 (standard time).
    Australia,
    /// Last Sunday of September to first Sunday of April, at 2:00 (standard time).
    NewZealand,
}

struct Zone {
    /// Lowercase names without accents.
    names: &'static [&'static str],
    /// Offset from UTC in standard time, in minutes.
    minutes: i64,
    summer: Summer,
}

const fn zone(names: &'static [&'static str], minutes: i64, summer: Summer) -> Zone {
    Zone { names, minutes, summer }
}

const ZONES: &[Zone] = &[
    zone(&["utc", "gmt", "zulu"], 0, Summer::Never),
    zone(&["london", "londres", "lisbon", "lisboa", "dublin"], 0, Summer::Europe),
    zone(
        &[
            "paris",
            "berlin",
            "madrid",
            "rome",
            "roma",
            "amsterdam",
            "brussels",
            "bruxelas",
            "vienna",
            "viena",
            "zurich",
            "stockholm",
            "oslo",
            "copenhagen",
            "prague",
            "praga",
            "warsaw",
            "varsovia",
            "budapest",
        ],
        60,
        Summer::Europe,
    ),
    zone(&["athens", "atenas", "helsinki", "kyiv", "kiev"], 120, Summer::Europe),
    zone(&["johannesburg", "cape town", "cidade do cabo"], 120, Summer::Never),
    zone(&["lagos"], 60, Summer::Never),
    zone(&["istanbul", "moscow", "moscou", "nairobi"], 180, Summer::Never),
    zone(&["dubai"], 240, Summer::Never),
    zone(&["mumbai", "delhi", "new delhi", "kolkata"], 330, Summer::Never),
    zone(&["dhaka"], 360, Summer::Never),
    zone(&["bangkok", "jakarta", "hanoi"], 420, Summer::Never),
    zone(
        &[
            "singapore",
            "singapura",
            "hong kong",
            "beijing",
            "pequim",
            "shanghai",
            "xangai",
            "taipei",
            "manila",
            "perth",
        ],
        480,
        Summer::Never,
    ),
    zone(&["tokyo", "toquio", "seoul", "seul", "osaka"], 540, Summer::Never),
    zone(&["sydney", "melbourne", "canberra"], 600, Summer::Australia),
    zone(&["brisbane"], 600, Summer::Never),
    zone(&["auckland", "wellington"], 720, Summer::NewZealand),
    zone(
        &[
            "new york",
            "nova york",
            "toronto",
            "washington",
            "miami",
            "boston",
            "atlanta",
            "detroit",
        ],
        -300,
        Summer::UnitedStates,
    ),
    zone(&["chicago", "dallas", "houston", "austin"], -360, Summer::UnitedStates),
    zone(&["denver"], -420, Summer::UnitedStates),
    zone(&["phoenix"], -420, Summer::Never),
    zone(
        &[
            "los angeles",
            "san francisco",
            "seattle",
            "vancouver",
            "las vegas",
            "san diego",
        ],
        -480,
        Summer::UnitedStates,
    ),
    zone(&["anchorage"], -540, Summer::UnitedStates),
    zone(&["honolulu"], -600, Summer::Never),
    zone(&["mexico city", "cidade do mexico"], -360, Summer::Never),
    zone(&["bogota", "lima", "quito"], -300, Summer::Never),
    zone(&["caracas", "manaus"], -240, Summer::Never),
    zone(
        &[
            "sao paulo",
            "rio de janeiro",
            "rio",
            "brasilia",
            "florianopolis",
            "criciuma",
            "curitiba",
            "porto alegre",
            "belo horizonte",
            "salvador",
            "recife",
            "fortaleza",
            "buenos aires",
            "montevideo",
        ],
        -180,
        Summer::Never,
    ),
];

/// A time zone chosen in the settings: a city Vision knows or a fixed offset like "UTC+5:30".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TimeZone {
    standard_minutes: i64,
    summer: Summer,
}

/// Lowercase, without the accents of Portuguese, Spanish and French city names.
fn simplified(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .map(|letter| match letter {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

/// "UTC+5:30", "GMT-3", "+05:30" or "-3" as minutes from UTC.
fn parse_offset(text: &str) -> Option<i64> {
    let text = simplified(text);
    let text = text
        .strip_prefix("utc")
        .or_else(|| text.strip_prefix("gmt"))
        .unwrap_or(&text)
        .trim();
    let (sign, digits) = match text.chars().next()? {
        '+' => (1, &text[1..]),
        '-' => (-1, &text[1..]),
        _ => return None,
    };
    let (hours, minutes) = match digits.split_once(':') {
        Some((hours, minutes)) => (hours.trim().parse::<i64>().ok()?, minutes.trim().parse::<i64>().ok()?),
        None => (digits.trim().parse::<i64>().ok()?, 0),
    };
    if !(0..=14).contains(&hours) || !(0..60).contains(&minutes) {
        return None;
    }
    Some(sign * (hours * 60 + minutes))
}

/// The zone for what the user wrote. An empty name means UTC; `None` is a place Vision does not know.
fn find_zone(name: &str) -> Option<TimeZone> {
    let name = simplified(name);
    if name.is_empty() {
        return Some(TimeZone {
            standard_minutes: 0,
            summer: Summer::Never,
        });
    }
    if let Some(known) = ZONES.iter().find(|zone| zone.names.contains(&name.as_str())) {
        return Some(TimeZone {
            standard_minutes: known.minutes,
            summer: known.summer,
        });
    }
    // "UTC" alone is in the table; "UTC+2" and the like are fixed offsets.
    parse_offset(&name).map(|minutes| TimeZone {
        standard_minutes: minutes,
        summer: Summer::Never,
    })
}

impl TimeZone {
    /// Minutes ahead of UTC at the moment `utc_seconds` (seconds since 1970).
    fn offset_minutes(self, utc_seconds: i64) -> i64 {
        let standard = self.standard_minutes;
        // The year in this zone, for the dates when its clocks change.
        let year = civil_from_days((utc_seconds + standard * 60).div_euclid(86_400)).0;
        // A change at `hour` o'clock local standard time on a day, as seconds since 1970 in UTC.
        let at =
            |month: i64, day: i64, hour: i64| (days_from_civil(year, month, day) * 24 + hour) * 3600 - standard * 60;
        let in_summer = match self.summer {
            Summer::Never => false,
            Summer::UnitedStates => {
                // Starts at 2:00 standard time, ends at 2:00 summer time (1:00 standard time).
                let start = at(3, nth_weekday(year, 3, 0, 2), 2);
                let end = at(11, nth_weekday(year, 11, 0, 1), 1);
                (start..end).contains(&utc_seconds)
            }
            Summer::Europe => {
                let start = (days_from_civil(year, 3, last_weekday(year, 3, 0)) * 24 + 1) * 3600;
                let end = (days_from_civil(year, 10, last_weekday(year, 10, 0)) * 24 + 1) * 3600;
                (start..end).contains(&utc_seconds)
            }
            Summer::Australia => {
                let end = at(4, nth_weekday(year, 4, 0, 1), 2);
                let start = at(10, nth_weekday(year, 10, 0, 1), 2);
                utc_seconds < end || utc_seconds >= start
            }
            Summer::NewZealand => {
                let end = at(4, nth_weekday(year, 4, 0, 1), 2);
                let start = at(9, last_weekday(year, 9, 0), 2);
                utc_seconds < end || utc_seconds >= start
            }
        };
        standard + if in_summer { 60 } else { 0 }
    }
}

/// How far this computer's clock is from UTC, in minutes, worked out from the time it shows
/// ("HH:MM") and the real UTC time. That is the same for every system and includes summer time.
fn local_offset_minutes(utc_seconds: i64, local_time: &str) -> i64 {
    let Some((hours, minutes)) = local_time.split_once(':') else {
        return 0;
    };
    let (Ok(hours), Ok(minutes)) = (hours.parse::<i64>(), minutes.parse::<i64>()) else {
        return 0;
    };
    let utc_minute_of_day = utc_seconds.rem_euclid(86_400) / 60;
    let mut difference = hours * 60 + minutes - utc_minute_of_day;
    // Offsets go from -12:00 to +14:00.
    while difference > 14 * 60 {
        difference -= 24 * 60;
    }
    while difference < -12 * 60 {
        difference += 24 * 60;
    }
    // Every offset is a multiple of 15 minutes: that also absorbs a minute that changed in between.
    (difference as f64 / 15.0).round() as i64 * 15
}

/// "21:33", the time of day at `offset_minutes` from UTC.
fn clock_text(utc_seconds: i64, offset_minutes: i64) -> String {
    let minute_of_day = (utc_seconds + offset_minutes * 60).rem_euclid(86_400) / 60;
    format!("{:02}:{:02}", minute_of_day / 60, minute_of_day % 60)
}

/// "+5h", "-3h", "+5h30", or "same time".
fn difference_text(minutes: i64) -> String {
    if minutes == 0 {
        return tr("same time");
    }
    let sign = if minutes < 0 { '-' } else { '+' };
    let (hours, rest) = (minutes.abs() / 60, minutes.abs() % 60);
    if rest == 0 {
        format!("{sign}{hours}h")
    } else {
        format!("{sign}{hours}h{rest:02}")
    }
}

// ---------------------------------------------------------------------------------------------
// Stopwatch and Pomodoro
// ---------------------------------------------------------------------------------------------

#[derive(Default)]
struct Stopwatch {
    /// What was counted before the last pause.
    before: Duration,
    /// When it started running, or `None` while paused.
    since: Option<Instant>,
}

impl Stopwatch {
    fn elapsed(&self, now: Instant) -> Duration {
        self.before
            + self
                .since
                .map_or(Duration::ZERO, |since| now.saturating_duration_since(since))
    }

    fn toggle(&mut self, now: Instant) {
        match self.since.take() {
            Some(since) => self.before += now.saturating_duration_since(since),
            None => self.since = Some(now),
        }
    }

    fn reset(&mut self) {
        *self = Self::default();
    }

    fn is_running(&self) -> bool {
        self.since.is_some()
    }
}

/// "0:07", "12:30" or "1:02:03".
fn format_stopwatch(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

const FOCUS_TIME: Duration = Duration::from_secs(25 * 60);
const SHORT_BREAK: Duration = Duration::from_secs(5 * 60);
const LONG_BREAK: Duration = Duration::from_secs(15 * 60);
/// A long break after this many focus times.
const FOCUS_TIMES_PER_ROUND: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Focus,
    ShortBreak,
    LongBreak,
}

impl Phase {
    fn length(self) -> Duration {
        match self {
            Self::Focus => FOCUS_TIME,
            Self::ShortBreak => SHORT_BREAK,
            Self::LongBreak => LONG_BREAK,
        }
    }
}

struct Pomodoro {
    phase: Phase,
    /// What is left of the phase while it is paused.
    remaining: Duration,
    /// When it started running, or `None` while paused.
    since: Option<Instant>,
    /// Focus times finished in this round.
    focus_times_done: u32,
}

impl Default for Pomodoro {
    fn default() -> Self {
        Self {
            phase: Phase::Focus,
            remaining: FOCUS_TIME,
            since: None,
            focus_times_done: 0,
        }
    }
}

impl Pomodoro {
    fn left(&self, now: Instant) -> Duration {
        self.remaining.saturating_sub(
            self.since
                .map_or(Duration::ZERO, |since| now.saturating_duration_since(since)),
        )
    }

    fn toggle(&mut self, now: Instant) {
        if self.since.is_some() {
            self.remaining = self.left(now);
            self.since = None;
        } else {
            self.since = Some(now);
        }
    }

    fn reset(&mut self) {
        *self = Self::default();
    }

    fn is_running(&self) -> bool {
        self.since.is_some()
    }

    /// How much of the phase is done, 0 to 1. Zero too before the first start.
    fn progress(&self, now: Instant) -> f32 {
        let length = self.phase.length().as_secs_f32();
        (1.0 - self.left(now).as_secs_f32() / length).clamp(0.0, 1.0)
    }

    /// When time is up, goes to the next phase, waiting to be started again. Returns true when a
    /// phase has just ended.
    fn advance(&mut self, now: Instant) -> bool {
        if !self.is_running() || !self.left(now).is_zero() {
            return false;
        }
        self.phase = match self.phase {
            Phase::Focus => {
                self.focus_times_done += 1;
                if self.focus_times_done.is_multiple_of(FOCUS_TIMES_PER_ROUND) {
                    Phase::LongBreak
                } else {
                    Phase::ShortBreak
                }
            }
            Phase::ShortBreak | Phase::LongBreak => Phase::Focus,
        };
        self.remaining = self.phase.length();
        self.since = None;
        true
    }
}

/// "24:59": the minutes and seconds left, counting a started second as a whole one.
fn format_countdown(left: Duration) -> String {
    let seconds = left.as_millis().div_ceil(1000) as u64;
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

// ---------------------------------------------------------------------------------------------
// The widgets
// ---------------------------------------------------------------------------------------------

struct State {
    items: Vec<DockItemSettings>,
    stopwatch: Stopwatch,
    pomodoro: Pomodoro,
    /// The widgets flash until then, after a Pomodoro phase ended.
    alert_until: Option<Instant>,
    /// When `note.txt` was last changed, to read it again only then.
    note_changed: Option<SystemTime>,
    note_preview: String,
    refreshes: u32,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State {
        items: Vec::new(),
        stopwatch: Stopwatch::default(),
        pomodoro: Pomodoro::default(),
        alert_until: None,
        note_changed: None,
        note_preview: String::new(),
        refreshes: 0,
    });
    static TIMER: slint::Timer = slint::Timer::default();
    static CONNECTED: Cell<bool> = const { Cell::new(false) };
}

/// Called by the dock when its items change (and at the start). The first call connects the
/// widgets' buttons and starts the timer that keeps their numbers current.
pub fn configure(window: &DockWindow, items: &[DockItemSettings]) {
    STATE.with(|state| state.borrow_mut().items = items.to_vec());
    if !CONNECTED.with(|connected| connected.replace(true)) {
        connect(window);
    }
    refresh(window);
}

fn connect(window: &DockWindow) {
    let widgets = window.global::<TimeWidgets>();
    let weak = window.as_weak();

    // Runs `change` on the state, then shows the result without waiting for the timer.
    let act = move |weak: &Weak<DockWindow>, change: fn(&mut State, Instant)| {
        STATE.with(|state| change(&mut state.borrow_mut(), Instant::now()));
        if let Some(window) = weak.upgrade() {
            refresh(&window);
        }
    };

    let for_stopwatch = weak.clone();
    widgets.on_stopwatch_toggle(move || act(&for_stopwatch, |state, now| state.stopwatch.toggle(now)));
    let for_stopwatch = weak.clone();
    widgets.on_stopwatch_reset(move || act(&for_stopwatch, |state, _| state.stopwatch.reset()));
    let for_pomodoro = weak.clone();
    widgets.on_pomodoro_toggle(move || {
        act(&for_pomodoro, |state, now| {
            state.pomodoro.toggle(now);
            // Starting again is the answer to the flashing.
            state.alert_until = None;
        })
    });
    let for_pomodoro = weak.clone();
    widgets.on_pomodoro_reset(move || {
        act(&for_pomodoro, |state, _| {
            state.pomodoro.reset();
            state.alert_until = None;
        })
    });
    widgets.on_open_note(open_note);

    TIMER.with(|timer| {
        timer.start(slint::TimerMode::Repeated, REFRESH_EVERY, move || {
            if let Some(window) = weak.upgrade() {
                refresh(&window);
            }
        });
    });
}

/// Puts the current numbers of every widget in the user interface.
fn refresh(window: &DockWindow) {
    let widgets = window.global::<TimeWidgets>();
    let now = Instant::now();
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        state.refreshes = state.refreshes.wrapping_add(1);

        if state.pomodoro.advance(now) {
            state.alert_until = Some(now + ALERT_FOR);
        }
        if state.alert_until.is_some_and(|until| now >= until) {
            state.alert_until = None;
        }

        widgets.set_stopwatch_text(format_stopwatch(state.stopwatch.elapsed(now)).into());
        widgets.set_stopwatch_running(state.stopwatch.is_running());

        widgets.set_pomodoro_text(format_countdown(state.pomodoro.left(now)).into());
        widgets.set_pomodoro_phase(
            match state.pomodoro.phase {
                Phase::Focus => tr("Focus"),
                Phase::ShortBreak => tr("Break"),
                Phase::LongBreak => tr("Long break"),
            }
            .into(),
        );
        widgets.set_pomodoro_running(state.pomodoro.is_running());
        widgets.set_pomodoro_alert(state.alert_until.is_some());
        widgets.set_pomodoro_progress(state.pomodoro.progress(now));

        // The note is a file: look at it about once a second.
        if state.refreshes % 4 == 1 {
            let note_changed = fs::metadata(note_path()).and_then(|metadata| metadata.modified()).ok();
            if note_changed != state.note_changed || state.refreshes == 1 {
                state.note_changed = note_changed;
                state.note_preview = note_preview();
            }
        }
        widgets.set_note_text(state.note_preview.as_str().into());

        show_tiles(&widgets, &state.items);
    });
}

/// The countdowns and world clocks, one tile each, found by their position in the settings.
fn show_tiles(widgets: &TimeWidgets<'_>, items: &[DockItemSettings]) {
    let utc_seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64);
    let language = language::current().code;
    let mut local = None;

    let tiles: Vec<TimeTile> = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let key = index.to_string();
            match item {
                DockItemSettings::Countdown { label, date } => {
                    let (_, today) = *local.get_or_insert_with(|| local_time(utc_seconds, language));
                    let (value, detail) = countdown_text(parse_date(date), today);
                    let title = if label.trim().is_empty() {
                        tr("Countdown")
                    } else {
                        label.trim().to_owned()
                    };
                    Some(TimeTile {
                        key: key.into(),
                        title: title.into(),
                        value: value.into(),
                        detail: detail.into(),
                    })
                }
                DockItemSettings::WorldClock { city } => {
                    let (local_offset, today) = *local.get_or_insert_with(|| local_time(utc_seconds, language));
                    let title = if city.trim().is_empty() { "UTC" } else { city.trim() };
                    let (value, detail) = match find_zone(city) {
                        Some(zone) => {
                            let offset = zone.offset_minutes(utc_seconds);
                            let there = (utc_seconds + offset * 60).div_euclid(86_400);
                            let day = match there - today {
                                ..=-1 => tr("Yesterday"),
                                0 => tr("Today"),
                                _ => tr("Tomorrow"),
                            };
                            (
                                clock_text(utc_seconds, offset),
                                format!("{day} · {}", difference_text(offset - local_offset)),
                            )
                        }
                        None => ("--:--".to_owned(), tr("Unknown city")),
                    };
                    Some(TimeTile {
                        key: key.into(),
                        title: title.into(),
                        value: value.into(),
                        detail: detail.into(),
                    })
                }
                _ => None,
            }
        })
        .collect();
    widgets.set_tiles(ModelRc::new(VecModel::from(tiles)));
}

/// This computer's offset from UTC and its date (as days since 1970), both with summer time.
fn local_time(utc_seconds: i64, language: &str) -> (i64, i64) {
    let offset = local_offset_minutes(utc_seconds, &clock::today(language).time);
    (offset, (utc_seconds + offset * 60).div_euclid(86_400))
}

/// The big number and the small text of a countdown to `target` (days since 1970), on `today`.
fn countdown_text(target: Option<i64>, today: i64) -> (String, String) {
    let Some(target) = target else {
        return ("--".to_owned(), tr("Set a date"));
    };
    let days = target - today;
    match days {
        0 => ("0".to_owned(), tr("Today")),
        1 => ("1".to_owned(), tr("day left")),
        2.. => (days.to_string(), tr("days left")),
        -1 => ("1".to_owned(), tr("day ago")),
        _ => ((-days).to_string(), tr("days ago")),
    }
}

// ---------------------------------------------------------------------------------------------
// The note
// ---------------------------------------------------------------------------------------------

fn note_path() -> PathBuf {
    settings::settings_folder().unwrap_or_default().join(NOTE_FILE)
}

/// The start of the note for the tile: its first lines, on one line.
fn note_preview() -> String {
    let text = fs::read_to_string(note_path()).unwrap_or_default();
    preview_of(&text)
}

fn preview_of(text: &str) -> String {
    let joined = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    if joined.chars().count() <= NOTE_PREVIEW_CHARACTERS {
        return joined;
    }
    let cut: String = joined.chars().take(NOTE_PREVIEW_CHARACTERS).collect();
    format!("{}…", cut.trim_end())
}

/// Opens `note.txt` in the program that edits text files, creating it when it is not there yet.
fn open_note() {
    let path = note_path();
    if !path.exists() {
        if let Some(folder) = path.parent() {
            let _ = fs::create_dir_all(folder);
        }
        if let Err(error) = fs::write(&path, "") {
            eprintln!("Could not create the note: {error}");
            return;
        }
    }
    if let Err(error) = shell::open(&path.to_string_lossy()) {
        eprintln!("Could not open the note: {error:#}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(year: i64, month: i64, day: i64, hour: i64, minute: i64) -> i64 {
        days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60
    }

    #[test]
    fn dates_round_trip() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        for days in [-800_000, -1, 1, 11_000, 20_000, 24_000, 3_000_000] {
            let (year, month, day) = civil_from_days(days);
            assert_eq!(days_from_civil(year, month, day), days);
        }
        // 11 December 2026 is a Friday.
        assert_eq!(weekday(days_from_civil(2026, 12, 11)), 5);
        assert_eq!(days_in_month(2028, 2), 29);
        assert_eq!(days_in_month(2027, 2), 28);
    }

    #[test]
    fn finds_weekdays_of_a_month() {
        // March 2026: Sundays are the 1st, 8th, 15th, 22nd and 29th.
        assert_eq!(nth_weekday(2026, 3, 0, 2), 8);
        assert_eq!(last_weekday(2026, 3, 0), 29);
        // November 2026: the first Sunday is the 1st.
        assert_eq!(nth_weekday(2026, 11, 0, 1), 1);
        assert_eq!(last_weekday(2026, 10, 0), 25);
    }

    #[test]
    fn reads_dates() {
        assert_eq!(parse_date("1970-01-02"), Some(1));
        assert_eq!(parse_date(" 2027-1-5 "), parse_date("2027-01-05"));
        assert_eq!(parse_date("2027-02-29"), None);
        assert_eq!(parse_date("2027-13-01"), None);
        assert_eq!(parse_date("tomorrow"), None);
        assert_eq!(parse_date(""), None);
        assert_eq!(parse_date("2027-01-01-01"), None);
    }

    #[test]
    fn counts_days_left() {
        let today = parse_date("2026-12-11").unwrap();
        assert_eq!(countdown_text(parse_date("2027-01-01"), today).0, "21");
        assert_eq!(countdown_text(parse_date("2026-12-11"), today).0, "0");
        assert_eq!(countdown_text(parse_date("2026-12-10"), today).0, "1");
        assert_eq!(countdown_text(parse_date("2026-12-01"), today).0, "10");
        assert_eq!(countdown_text(None, today).0, "--");
    }

    #[test]
    fn reads_offsets() {
        assert_eq!(parse_offset("UTC+5:30"), Some(330));
        assert_eq!(parse_offset("GMT-3"), Some(-180));
        assert_eq!(parse_offset("+05:30"), Some(330));
        assert_eq!(parse_offset("-3"), Some(-180));
        assert_eq!(parse_offset("UTC+15"), None);
        assert_eq!(parse_offset("tokyo"), None);
    }

    #[test]
    fn finds_zones_by_name() {
        assert_eq!(find_zone("Tokyo").unwrap().standard_minutes, 540);
        assert_eq!(find_zone("São Paulo").unwrap().standard_minutes, -180);
        assert_eq!(find_zone("  new york ").unwrap().summer, Summer::UnitedStates);
        assert_eq!(find_zone("").unwrap().standard_minutes, 0);
        assert_eq!(find_zone("UTC-3").unwrap().standard_minutes, -180);
        assert!(find_zone("Atlantis").is_none());
    }

    #[test]
    fn follows_summer_time() {
        let new_york = find_zone("New York").unwrap();
        // United States: 8 March 2026 (7:00 UTC is 2:00 standard time) to 1 November 2026.
        assert_eq!(new_york.offset_minutes(seconds(2026, 3, 8, 6, 59)), -300);
        assert_eq!(new_york.offset_minutes(seconds(2026, 3, 8, 7, 0)), -240);
        assert_eq!(new_york.offset_minutes(seconds(2026, 7, 1, 12, 0)), -240);
        assert_eq!(new_york.offset_minutes(seconds(2026, 11, 1, 5, 59)), -240);
        assert_eq!(new_york.offset_minutes(seconds(2026, 11, 1, 6, 0)), -300);
        assert_eq!(new_york.offset_minutes(seconds(2026, 12, 11, 12, 0)), -300);

        let paris = find_zone("Paris").unwrap();
        // Europe: 29 March 2026 at 1:00 UTC to 25 October 2026 at 1:00 UTC.
        assert_eq!(paris.offset_minutes(seconds(2026, 3, 29, 0, 59)), 60);
        assert_eq!(paris.offset_minutes(seconds(2026, 3, 29, 1, 0)), 120);
        assert_eq!(paris.offset_minutes(seconds(2026, 10, 25, 0, 59)), 120);
        assert_eq!(paris.offset_minutes(seconds(2026, 10, 25, 1, 0)), 60);

        let sydney = find_zone("Sydney").unwrap();
        // Australia: summer in December and January, winter in July.
        assert_eq!(sydney.offset_minutes(seconds(2026, 12, 11, 0, 0)), 660);
        assert_eq!(sydney.offset_minutes(seconds(2027, 1, 20, 0, 0)), 660);
        assert_eq!(sydney.offset_minutes(seconds(2026, 7, 1, 0, 0)), 600);

        let tokyo = find_zone("Tokyo").unwrap();
        assert_eq!(tokyo.offset_minutes(seconds(2026, 7, 1, 0, 0)), 540);
    }

    #[test]
    fn works_out_this_computers_offset() {
        // 21:33 here when it is 00:33 UTC the next day: three hours behind.
        let utc = seconds(2026, 12, 12, 0, 33);
        assert_eq!(local_offset_minutes(utc, "21:33"), -180);
        // A minute that changed between the two readings does not matter.
        assert_eq!(local_offset_minutes(utc, "21:34"), -180);
        assert_eq!(local_offset_minutes(seconds(2026, 12, 11, 12, 0), "17:30"), 330);
        assert_eq!(local_offset_minutes(seconds(2026, 12, 11, 23, 0), "08:00"), 540);
        assert_eq!(local_offset_minutes(utc, "nonsense"), 0);
    }

    #[test]
    fn writes_clocks() {
        let utc = seconds(2026, 12, 11, 15, 5);
        assert_eq!(clock_text(utc, 0), "15:05");
        assert_eq!(clock_text(utc, 540), "00:05");
        assert_eq!(clock_text(utc, -180), "12:05");
        assert_eq!(difference_text(-180), "-3h");
        assert_eq!(difference_text(330), "+5h30");
    }

    #[test]
    fn the_stopwatch_counts_only_while_running() {
        let start = Instant::now();
        let mut stopwatch = Stopwatch::default();
        assert_eq!(stopwatch.elapsed(start), Duration::ZERO);
        stopwatch.toggle(start);
        assert!(stopwatch.is_running());
        assert_eq!(
            stopwatch.elapsed(start + Duration::from_secs(5)),
            Duration::from_secs(5)
        );
        stopwatch.toggle(start + Duration::from_secs(5));
        // Paused: time passing is not counted.
        assert_eq!(
            stopwatch.elapsed(start + Duration::from_secs(60)),
            Duration::from_secs(5)
        );
        stopwatch.toggle(start + Duration::from_secs(60));
        assert_eq!(
            stopwatch.elapsed(start + Duration::from_secs(62)),
            Duration::from_secs(7)
        );
        stopwatch.reset();
        assert_eq!(stopwatch.elapsed(start + Duration::from_secs(70)), Duration::ZERO);
        assert!(!stopwatch.is_running());
    }

    #[test]
    fn writes_the_stopwatch() {
        assert_eq!(format_stopwatch(Duration::from_secs(7)), "0:07");
        assert_eq!(format_stopwatch(Duration::from_secs(754)), "12:34");
        assert_eq!(format_stopwatch(Duration::from_secs(3723)), "1:02:03");
    }

    #[test]
    fn the_pomodoro_goes_from_focus_to_break_and_back() {
        let start = Instant::now();
        let mut pomodoro = Pomodoro::default();
        assert_eq!(format_countdown(pomodoro.left(start)), "25:00");
        // Not started: time does not pass, and nothing ends.
        assert!(!pomodoro.advance(start + Duration::from_secs(3600)));

        pomodoro.toggle(start);
        assert_eq!(
            format_countdown(pomodoro.left(start + Duration::from_secs(61))),
            "23:59"
        );
        assert!(!pomodoro.advance(start + Duration::from_secs(60)));

        let focus_ends = start + FOCUS_TIME;
        assert!(pomodoro.advance(focus_ends));
        assert_eq!(pomodoro.phase, Phase::ShortBreak);
        // The break waits for a click.
        assert!(!pomodoro.is_running());
        assert_eq!(format_countdown(pomodoro.left(focus_ends)), "05:00");

        pomodoro.toggle(focus_ends);
        assert!(pomodoro.advance(focus_ends + SHORT_BREAK));
        assert_eq!(pomodoro.phase, Phase::Focus);
    }

    #[test]
    fn every_fourth_focus_time_is_followed_by_a_long_break() {
        let mut now = Instant::now();
        let mut pomodoro = Pomodoro::default();
        for round in 1..=FOCUS_TIMES_PER_ROUND {
            pomodoro.toggle(now);
            now += FOCUS_TIME;
            assert!(pomodoro.advance(now));
            if round < FOCUS_TIMES_PER_ROUND {
                assert_eq!(pomodoro.phase, Phase::ShortBreak);
                pomodoro.toggle(now);
                now += SHORT_BREAK;
                assert!(pomodoro.advance(now));
            }
        }
        assert_eq!(pomodoro.phase, Phase::LongBreak);
    }

    #[test]
    fn pausing_keeps_what_is_left() {
        let start = Instant::now();
        let mut pomodoro = Pomodoro::default();
        pomodoro.toggle(start);
        pomodoro.toggle(start + Duration::from_secs(300));
        assert_eq!(
            format_countdown(pomodoro.left(start + Duration::from_secs(900))),
            "20:00"
        );
        // 5 of the 25 minutes are done, and they stay done while it is paused.
        assert!((pomodoro.progress(start) - 0.2).abs() < 0.001);
        assert!((pomodoro.progress(start + Duration::from_secs(900)) - 0.2).abs() < 0.001);
        pomodoro.reset();
        assert_eq!(pomodoro.phase, Phase::Focus);
        assert_eq!(format_countdown(pomodoro.left(start)), "25:00");
    }

    #[test]
    fn the_note_preview_is_short_and_on_one_line() {
        assert_eq!(preview_of(""), "");
        assert_eq!(preview_of("  \n\n"), "");
        assert_eq!(preview_of("Buy milk\n\n  Call Ana \n"), "Buy milk · Call Ana");
        let long = "x".repeat(200);
        let preview = preview_of(&long);
        assert_eq!(preview.chars().count(), NOTE_PREVIEW_CHARACTERS + 1);
        assert!(preview.ends_with('…'));
    }
}
