//! The timer in the island: pick a duration, start, pause, reset.
//!
//! Every method takes the current time as a parameter instead of reading the clock itself,
//! so the tests can check exact situations without waiting.

use std::time::{Duration, Instant};

/// How long the island keeps saying "Time's up" after the timer ends.
const FINISHED_MESSAGE_DURATION: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountdownState {
    /// Not started, showing the full duration.
    Ready,
    Running,
    Paused,
    /// Just ended; shown for a few seconds, then back to `Ready`.
    Finished,
}

#[derive(Debug)]
pub struct Countdown {
    duration: Duration,
    phase: Phase,
}

#[derive(Clone, Copy, Debug)]
enum Phase {
    Ready,
    Running { ends_at: Instant },
    Paused { remaining: Duration },
    Finished { at: Instant },
}

impl Default for Countdown {
    /// 25 minutes: one "pomodoro" of focused work.
    fn default() -> Self {
        Self {
            duration: Duration::from_secs(25 * 60),
            phase: Phase::Ready,
        }
    }
}

impl Countdown {
    /// Chooses a new duration and stops the timer.
    pub fn set_duration(&mut self, duration: Duration) {
        self.duration = duration;
        self.phase = Phase::Ready;
    }

    /// Starts, pauses or resumes, like the single button in the island.
    pub fn start_or_pause(&mut self, now: Instant) {
        self.phase = match self.phase {
            Phase::Ready | Phase::Finished { .. } => Phase::Running {
                ends_at: now + self.duration,
            },
            Phase::Running { ends_at } => Phase::Paused {
                remaining: ends_at.saturating_duration_since(now),
            },
            Phase::Paused { remaining } => Phase::Running {
                ends_at: now + remaining,
            },
        };
    }

    pub fn reset(&mut self) {
        self.phase = Phase::Ready;
    }

    /// Moves the timer forward to `now`. Returns `true` exactly once, when the time runs out.
    pub fn update(&mut self, now: Instant) -> bool {
        match self.phase {
            Phase::Running { ends_at } if now >= ends_at => {
                self.phase = Phase::Finished { at: now };
                true
            }
            Phase::Finished { at } if now.saturating_duration_since(at) >= FINISHED_MESSAGE_DURATION => {
                self.phase = Phase::Ready;
                false
            }
            _ => false,
        }
    }

    /// The chosen duration, in whole minutes.
    pub fn duration_minutes(&self) -> u32 {
        u32::try_from(self.duration.as_secs() / 60).unwrap_or(u32::MAX)
    }

    pub fn state(&self) -> CountdownState {
        match self.phase {
            Phase::Ready => CountdownState::Ready,
            Phase::Running { .. } => CountdownState::Running,
            Phase::Paused { .. } => CountdownState::Paused,
            Phase::Finished { .. } => CountdownState::Finished,
        }
    }

    pub fn remaining(&self, now: Instant) -> Duration {
        match self.phase {
            Phase::Ready => self.duration,
            Phase::Running { ends_at } => ends_at.saturating_duration_since(now),
            Phase::Paused { remaining } => remaining,
            Phase::Finished { .. } => Duration::ZERO,
        }
    }

    /// How much of the time has passed: 0 at the start, 1 at the end.
    pub fn progress(&self, now: Instant) -> f32 {
        if self.duration.is_zero() {
            return 1.0;
        }
        1.0 - self.remaining(now).as_secs_f32() / self.duration.as_secs_f32()
    }
}

/// "25:00", "4:05" or "1:02:03". Seconds are rounded up, so the timer shows "0:01" until the very end.
pub fn format_remaining(remaining: Duration) -> String {
    let total_seconds = remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0);
    let hours = total_seconds / 3600;
    let minutes = total_seconds % 3600 / 60;
    let seconds = total_seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minutes(count: u64) -> Duration {
        Duration::from_secs(count * 60)
    }

    #[test]
    fn runs_pauses_resumes_and_finishes_once() {
        let start = Instant::now();
        let mut countdown = Countdown::default();
        countdown.set_duration(minutes(5));
        assert_eq!(countdown.state(), CountdownState::Ready);

        countdown.start_or_pause(start);
        assert_eq!(countdown.remaining(start + minutes(2)), minutes(3));

        countdown.start_or_pause(start + minutes(2));
        assert_eq!(countdown.state(), CountdownState::Paused);
        // Paused time does not count.
        assert_eq!(countdown.remaining(start + minutes(10)), minutes(3));

        countdown.start_or_pause(start + minutes(10));
        assert!(!countdown.update(start + minutes(12)));
        assert!(countdown.update(start + minutes(13)));
        assert_eq!(countdown.state(), CountdownState::Finished);
        assert!(!countdown.update(start + minutes(13)));

        countdown.update(start + minutes(14));
        assert_eq!(countdown.state(), CountdownState::Ready);
        assert_eq!(countdown.remaining(start + minutes(14)), minutes(5));
    }

    #[test]
    fn progress_goes_from_zero_to_one() {
        let start = Instant::now();
        let mut countdown = Countdown::default();
        countdown.set_duration(minutes(4));
        assert_eq!(countdown.progress(start), 0.0);
        countdown.start_or_pause(start);
        assert_eq!(countdown.progress(start + minutes(1)), 0.25);
    }

    #[test]
    fn remaining_time_is_formatted_and_rounded_up() {
        assert_eq!(format_remaining(minutes(25)), "25:00");
        assert_eq!(format_remaining(Duration::from_millis(245_100)), "4:06");
        assert_eq!(format_remaining(Duration::from_millis(1)), "0:01");
        assert_eq!(format_remaining(Duration::ZERO), "0:00");
        assert_eq!(format_remaining(Duration::from_secs(3723)), "1:02:03");
    }
}
