//! How many tokens Claude Code used on this computer, for the island's detailed Claude panel.
//!
//! Claude Code keeps every conversation as a `.jsonl` file (one JSON object per line) in
//! `~/.claude/projects`. Each answer carries the tokens it used and the model that wrote it, so
//! adding them up gives the last 24 hours, the last 7 days and a breakdown by model. Nothing
//! leaves the computer: the files are only read.
//!
//! The work is done on a background thread, and only when the panel is opened (then again every
//! few minutes while Vision runs), because it reads every conversation touched in the last week.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Deserialize;

/// How often the numbers are read again, once the panel has been opened.
const REFRESH_EVERY: Duration = Duration::from_secs(5 * 60);
/// Opening the panel again right away does not read everything again.
const SKIP_REFRESH_WITHIN: Duration = Duration::from_secs(30);
const DAY_SECONDS: u64 = 24 * 60 * 60;
const WEEK_SECONDS: u64 = 7 * DAY_SECONDS;
/// Folders inside `projects` go this deep at most (project / session / subagents / file).
const MAX_FOLDER_DEPTH: usize = 4;
/// Models shown in the breakdown.
const MAX_MODELS: usize = 3;

/// The tokens and answers added up for one period (or one model).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    /// Answers Claude wrote.
    pub messages: u64,
    /// Tokens sent that were not already in the cache.
    pub input: u64,
    pub output: u64,
    /// Tokens read from or written to the prompt cache.
    pub cache: u64,
}

impl Totals {
    /// What the model read (new) and wrote, without the cache, which is much larger and cheap.
    pub fn tokens(&self) -> u64 {
        self.input + self.output
    }

    fn add(&mut self, entry: &Entry) {
        self.messages += 1;
        self.input += entry.input;
        self.output += entry.output;
        self.cache += entry.cache;
    }
}

/// The result of reading the conversations.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UsageStats {
    /// The last 24 hours.
    pub day: Totals,
    /// The last 7 days.
    pub week: Totals,
    /// The models used in the last 7 days, the busiest first, with a readable name.
    pub models: Vec<(String, Totals)>,
}

/// The panel was opened: read the numbers again.
pub struct Refresh;

/// Waits for the first [`Refresh`], then reads the conversations and reports the result,
/// and again every few minutes. `report` is called on this background thread.
pub fn start_watching(report: impl Fn(UsageStats) + Send + 'static) -> Sender<Refresh> {
    let (refreshes, received) = mpsc::channel();
    thread::spawn(move || watch(&received, &report));
    refreshes
}

fn watch(refreshes: &Receiver<Refresh>, report: &dyn Fn(UsageStats)) {
    // Nothing is read until somebody looks.
    if refreshes.recv().is_err() {
        return;
    }
    loop {
        let started = Instant::now();
        report(read_stats(unix_now()));
        // Clicks that arrived while reading are answered by that same reading.
        while refreshes.try_recv().is_ok() {}
        let mut wait = REFRESH_EVERY;
        loop {
            match refreshes.recv_timeout(wait) {
                Ok(Refresh) if started.elapsed() < SKIP_REFRESH_WITHIN => {
                    wait = REFRESH_EVERY.saturating_sub(started.elapsed());
                }
                Ok(Refresh) | Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

/// Reads `~/.claude/projects` and adds up the last week. Folders and lines that cannot be read
/// are skipped.
fn read_stats(now: u64) -> UsageStats {
    let mut counter = Counter::new(now);
    if let Some(home) = crate::platform::folders::home() {
        read_folder(&home.join(".claude").join("projects"), now, 0, &mut counter);
    }
    counter.finish()
}

fn read_folder(folder: &Path, now: u64, depth: usize, counter: &mut Counter) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if depth < MAX_FOLDER_DEPTH {
                read_folder(&path, now, depth + 1, counter);
            }
        } else if path.extension().is_some_and(|extension| extension == "jsonl") {
            // A conversation not touched for a week has nothing in the period.
            let touched_recently = entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .ok()
                .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
                .is_none_or(|modified| modified.as_secs() + WEEK_SECONDS >= now);
            if touched_recently && let Ok(file) = File::open(&path) {
                for line in BufReader::new(file).lines().map_while(Result::ok) {
                    counter.add_line(&line);
                }
            }
        }
    }
}

/// Adds up the answers, one line of a conversation at a time.
struct Counter {
    now: u64,
    day: Totals,
    week: Totals,
    models: HashMap<String, Totals>,
    /// Resumed conversations repeat answers in more than one file: each is counted once.
    seen: HashSet<String>,
}

impl Counter {
    fn new(now: u64) -> Self {
        Self {
            now,
            day: Totals::default(),
            week: Totals::default(),
            models: HashMap::new(),
            seen: HashSet::new(),
        }
    }

    fn add_line(&mut self, line: &str) {
        // Most lines are not answers; skipping them early keeps big conversations cheap.
        if !line.contains("\"usage\"") {
            return;
        }
        let Some(entry) = parse_line(line) else {
            return;
        };
        let age = self.now.saturating_sub(entry.time);
        if age > WEEK_SECONDS || entry.time > self.now + DAY_SECONDS {
            return;
        }
        if let Some(id) = &entry.id
            && !self.seen.insert(id.clone())
        {
            return;
        }
        self.week.add(&entry);
        if age <= DAY_SECONDS {
            self.day.add(&entry);
        }
        self.models.entry(entry.model.clone()).or_default().add(&entry);
    }

    fn finish(self) -> UsageStats {
        // "claude-sonnet-5" and "claude-sonnet-5-20261001" are the same model to the user.
        let mut by_name: HashMap<String, Totals> = HashMap::new();
        for (model, totals) in self.models {
            let name = readable_model_name(&model);
            let sum = by_name.entry(name).or_default();
            sum.messages += totals.messages;
            sum.input += totals.input;
            sum.output += totals.output;
            sum.cache += totals.cache;
        }
        let mut models: Vec<(String, Totals)> = by_name.into_iter().collect();
        models.sort_by(|(name_a, a), (name_b, b)| {
            b.tokens()
                .cmp(&a.tokens())
                .then(b.messages.cmp(&a.messages))
                .then(name_a.cmp(name_b))
        });
        models.truncate(MAX_MODELS);
        UsageStats {
            day: self.day,
            week: self.week,
            models,
        }
    }
}

/// One answer from a conversation file.
#[derive(Debug, PartialEq, Eq)]
struct Entry {
    id: Option<String>,
    /// Seconds since 1970 (Unix time).
    time: u64,
    model: String,
    input: u64,
    output: u64,
    cache: u64,
}

/// The fields of a conversation line that are used. Other fields are ignored.
#[derive(Deserialize)]
struct Line {
    #[serde(default)]
    timestamp: String,
    message: Option<Message>,
}

#[derive(Deserialize)]
struct Message {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    role: String,
    #[serde(default)]
    model: String,
    usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Usage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    cache_creation_input_tokens: u64,
    #[serde(default)]
    cache_read_input_tokens: u64,
}

/// The answer on this line, or `None` for anything else (questions, tool results, damaged
/// lines, answers made up by Claude Code itself without a model).
fn parse_line(line: &str) -> Option<Entry> {
    let line: Line = serde_json::from_str(line).ok()?;
    let message = line.message?;
    let usage = message.usage?;
    if message.role != "assistant" || message.model.is_empty() || message.model.starts_with('<') {
        return None;
    }
    Some(Entry {
        id: message.id.filter(|id| !id.is_empty()),
        time: parse_timestamp(&line.timestamp)?,
        model: message.model,
        input: usage.input_tokens,
        output: usage.output_tokens,
        cache: usage.cache_creation_input_tokens + usage.cache_read_input_tokens,
    })
}

/// "2026-12-11T20:48:05.123Z" -> seconds since 1970. Claude Code writes the time in UTC.
fn parse_timestamp(text: &str) -> Option<u64> {
    let number = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    let separators = [(4, b'-'), (7, b'-'), (10, b'T'), (13, b':'), (16, b':')];
    if separators
        .iter()
        .any(|&(at, expected)| text.as_bytes().get(at) != Some(&expected))
    {
        return None;
    }
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let seconds = days_since_1970(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second;
    u64::try_from(seconds).ok()
}

/// Days from 1970-01-01 to the given day of the (proleptic Gregorian) calendar.
fn days_since_1970(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// "claude-opus-4-1-20250805" -> "Opus 4.1", "claude-3-5-sonnet-20241022" -> "Sonnet 3.5".
/// Names that do not look like that are shown as they are.
fn readable_model_name(model: &str) -> String {
    let mut words = Vec::new();
    let mut version = Vec::new();
    for part in model.strip_prefix("claude-").unwrap_or(model).split('-') {
        let is_date = part.len() == 8 && part.bytes().all(|byte| byte.is_ascii_digit());
        if is_date || part == "latest" {
            continue;
        }
        if part.bytes().all(|byte| byte.is_ascii_digit()) && !part.is_empty() {
            version.push(part);
        } else {
            words.push(capitalized(part));
        }
    }
    if words.is_empty() {
        return model.to_owned();
    }
    let mut name = words.join(" ");
    if !version.is_empty() {
        name.push(' ');
        name.push_str(&version.join("."));
    }
    name
}

fn capitalized(word: &str) -> String {
    let mut letters = word.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

/// 950 -> "950", 12_345 -> "12.3K", 4_200_000 -> "4.2M".
pub fn format_count(count: u64) -> String {
    let (divisor, suffix) = match count {
        0..1_000 => return count.to_string(),
        1_000..1_000_000 => (1_000.0, "K"),
        1_000_000..1_000_000_000 => (1_000_000.0, "M"),
        _ => (1_000_000_000.0, "B"),
    };
    let value = count as f64 / divisor;
    if value >= 100.0 {
        format!("{value:.0}{suffix}")
    } else {
        format!("{value:.1}{suffix}")
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-11 12:00:00 UTC.
    const NOW: u64 = 1_796_990_400;

    fn answer(id: &str, time: &str, model: &str, input: u64, output: u64, cache: u64) -> String {
        format!(
            r#"{{"type":"assistant","timestamp":"{time}","message":{{"id":"{id}","role":"assistant","model":"{model}","usage":{{"input_tokens":{input},"output_tokens":{output},"cache_creation_input_tokens":{cache},"cache_read_input_tokens":0}}}}}}"#
        )
    }

    #[test]
    fn reads_timestamps() {
        assert_eq!(parse_timestamp("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_timestamp("2026-12-11T12:00:00.123Z"), Some(NOW));
        // A leap day.
        assert_eq!(parse_timestamp("2024-03-01T00:00:00Z"), Some(1_709_251_200));
        assert_eq!(parse_timestamp("yesterday"), None);
        assert_eq!(parse_timestamp("2026-13-11T12:00:00Z"), None);
        assert_eq!(parse_timestamp(""), None);
    }

    #[test]
    fn reads_an_answer() {
        let entry = parse_line(&answer(
            "msg_1",
            "2026-12-11T12:00:00Z",
            "claude-sonnet-5",
            2,
            13,
            63187,
        ))
        .unwrap();
        assert_eq!(
            entry,
            Entry {
                id: Some("msg_1".to_owned()),
                time: NOW,
                model: "claude-sonnet-5".to_owned(),
                input: 2,
                output: 13,
                cache: 63187,
            }
        );
    }

    #[test]
    fn ignores_what_is_not_an_answer() {
        assert_eq!(parse_line("not json"), None);
        assert_eq!(
            parse_line(r#"{"type":"user","message":{"role":"user","content":"hi"}}"#),
            None
        );
        let made_up = answer("msg_2", "2026-12-11T12:00:00Z", "<synthetic>", 0, 0, 0);
        assert_eq!(parse_line(&made_up), None);
        let no_time = r#"{"message":{"role":"assistant","model":"claude-sonnet-5","usage":{"input_tokens":1}}}"#;
        assert_eq!(parse_line(no_time), None);
    }

    #[test]
    fn adds_up_the_periods_and_models() {
        let mut counter = Counter::new(NOW);
        counter.add_line(&answer("a", "2026-12-11T11:00:00Z", "claude-sonnet-5", 10, 100, 1000));
        counter.add_line(&answer(
            "b",
            "2026-12-09T11:00:00Z",
            "claude-sonnet-5-20261001",
            20,
            200,
            0,
        ));
        counter.add_line(&answer("c", "2026-12-08T11:00:00Z", "claude-opus-5-5", 5, 50, 0));
        // More than a week ago, and a line that is not an answer.
        counter.add_line(&answer("d", "2026-12-01T11:00:00Z", "claude-opus-5-5", 999, 999, 999));
        counter.add_line(r#"{"type":"user"}"#);
        counter.add_line("{broken");
        let stats = counter.finish();

        assert_eq!(
            stats.day,
            Totals {
                messages: 1,
                input: 10,
                output: 100,
                cache: 1000
            }
        );
        assert_eq!(stats.week.messages, 3);
        assert_eq!(stats.week.tokens(), 10 + 100 + 20 + 200 + 5 + 50);
        let names: Vec<&str> = stats.models.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["Sonnet 5", "Opus 5.5"]);
        assert_eq!(stats.models[0].1.messages, 2);
    }

    #[test]
    fn counts_an_answer_repeated_in_two_files_once() {
        let mut counter = Counter::new(NOW);
        let line = answer("same", "2026-12-11T11:00:00Z", "claude-sonnet-5", 1, 2, 3);
        counter.add_line(&line);
        counter.add_line(&line);
        assert_eq!(counter.finish().week.messages, 1);
    }

    #[test]
    fn names_models_for_people() {
        assert_eq!(readable_model_name("claude-sonnet-5"), "Sonnet 5");
        assert_eq!(readable_model_name("claude-opus-4-1-20250805"), "Opus 4.1");
        assert_eq!(readable_model_name("claude-3-5-sonnet-20241022"), "Sonnet 3.5");
        assert_eq!(readable_model_name("claude-haiku-5-5"), "Haiku 5.5");
        assert_eq!(readable_model_name("gpt-x"), "Gpt X");
        assert_eq!(readable_model_name("123"), "123");
    }

    #[test]
    fn shortens_big_numbers() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(950), "950");
        assert_eq!(format_count(12_345), "12.3K");
        assert_eq!(format_count(123_456), "123K");
        assert_eq!(format_count(4_200_000), "4.2M");
        assert_eq!(format_count(7_000_000_000), "7.0B");
    }
}
