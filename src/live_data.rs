//! Fills `LiveData` (see `ui/live_data.slint`), the information shared by the island and
//! the dock, and connects its buttons (play/pause, open Start menu...) to real actions.
//!
//! Each window has its own copy of `LiveData`, so every update is applied to all of them
//! (the island, the dock and the menu).
//! [`LiveDataWriter`] can be used from any thread: updates are queued on the user interface
//! thread, which is the only one allowed to touch the windows.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::Sender;

use slint::{ComponentHandle, ModelRc, VecModel};

use crate::claude::{self, ClaudeActivity, LimitWindow, SessionStatus, UsageLimits};
use crate::claude_account::{AccountState, ButtonClicked};
use crate::claude_usage_stats::{self, Refresh, Totals, UsageStats};
use crate::clipboard_history::{self, Clip};
use crate::countdown::{CountdownState, format_remaining};
use crate::language::{self, tr};
use crate::media::{MediaCommand, MediaUpdate};
use crate::platform::clock::{self, Today};
use crate::platform::system::Connection;
use crate::platform::{audio, keyboard, session, shell, shell_flyouts};
use crate::system_monitor::{SystemReading, format_speed};
use crate::ui::{self, DockWindow, FlyoutWindow, IslandWindow, LiveData, MenuWindow};
use crate::weather::{Condition, WeatherReport, format_temperature};
use crate::widgets_system::Extras;

#[derive(Clone)]
pub struct LiveDataWriter {
    island: slint::Weak<IslandWindow>,
    dock: slint::Weak<DockWindow>,
    menu: slint::Weak<MenuWindow>,
    flyout: slint::Weak<FlyoutWindow>,
}

/// What the timer shows, already worked out (see `src/countdown.rs`).
pub struct TimerDisplay {
    pub state: CountdownState,
    pub remaining: std::time::Duration,
    pub progress: f32,
    pub minutes: u32,
}

impl LiveDataWriter {
    pub fn new(island: &IslandWindow, dock: &DockWindow, menu: &MenuWindow, flyout: &FlyoutWindow) -> Self {
        Self {
            island: island.as_weak(),
            dock: dock.as_weak(),
            menu: menu.as_weak(),
            flyout: flyout.as_weak(),
        }
    }

    pub fn show_date(&self, today: Today) {
        self.update(move |live_data| {
            live_data.set_date(ui::DateInfo {
                time: today.time.as_str().into(),
                weekday: today.weekday.as_str().into(),
                day: i32::from(today.day),
                minute_of_day: i32::from(today.minute_of_day),
            });
        });
    }

    pub fn show_media(&self, media: MediaUpdate) {
        self.update(move |live_data| live_data.set_media(to_ui_media(&media)));
    }

    pub fn show_weather(&self, report: Option<WeatherReport>) {
        self.update(move |live_data| live_data.set_weather(to_ui_weather(report.as_ref())));
    }

    pub fn show_system(&self, reading: SystemReading) {
        self.update(move |live_data| live_data.set_system(to_ui_system(&reading)));
    }

    pub fn show_extras(&self, extras: Extras) {
        self.update(move |live_data| {
            live_data.set_extras(ui::ExtraInfo {
                has_disk: extras.has_disk,
                disk_used: extras.disk_used,
                disk_free: extras.disk_free.as_str().into(),
                uptime: extras.uptime.as_str().into(),
                year_day: i32::try_from(extras.year_day).unwrap_or(0),
                year_days: i32::try_from(extras.year_days).unwrap_or(365),
                year_progress: extras.year_progress,
                moon_name: extras.moon_name.as_str().into(),
                moon_path: extras.moon_path.as_str().into(),
                moon_light: extras.moon_light,
            });
        });
    }

    pub fn show_claude(&self, sessions: Vec<SessionStatus>, usage: UsageLimits) {
        self.update(move |live_data| {
            live_data.set_claude_usage(ui::ClaudeUsage {
                five_hour: to_ui_limit(usage.five_hour.as_ref()),
                week: to_ui_limit(usage.seven_day.as_ref()),
            });
            let headline = claude::headline_activity(&sessions);
            live_data.set_has_claude_headline(headline.is_some());
            if let Some(activity) = headline {
                live_data.set_claude_headline(to_ui_activity(activity));
            }
            let ui_sessions: Vec<ui::ClaudeSession> = sessions.iter().map(to_ui_session).collect();
            live_data.set_claude_sessions(ModelRc::new(VecModel::from(ui_sessions)));
        });
    }

    pub fn show_claude_stats(&self, stats: UsageStats) {
        self.update(move |live_data| live_data.set_claude_stats(to_ui_stats(&stats)));
    }

    pub fn show_claude_account(&self, account: AccountState) {
        self.update(move |live_data| {
            let (state, plan) = match &account {
                AccountState::NotInstalled => (ui::ClaudeAccountState::NotInstalled, ""),
                AccountState::SignedOut => (ui::ClaudeAccountState::SignedOut, ""),
                AccountState::SignedIn { plan } => (ui::ClaudeAccountState::SignedIn, plan.as_str()),
            };
            live_data.set_claude_account(state);
            live_data.set_claude_plan(plan.into());
        });
    }

    /// Shows the number of notifications waiting on the dock's bell (Windows only).
    pub fn show_notification_count(&self, total: u32) {
        self.update(move |live_data| {
            live_data.set_has_notification_center(cfg!(windows));
            live_data.set_notification_count(i32::try_from(total).unwrap_or(i32::MAX));
        });
    }

    pub fn show_timer(&self, timer: TimerDisplay) {
        self.update(move |live_data| {
            live_data.set_timer(ui::TimerInfo {
                state: match timer.state {
                    CountdownState::Ready => ui::TimerState::Ready,
                    CountdownState::Running => ui::TimerState::Running,
                    CountdownState::Paused => ui::TimerState::Paused,
                    CountdownState::Finished => ui::TimerState::Finished,
                },
                remaining: format_remaining(timer.remaining).into(),
                progress: timer.progress,
                minutes: i32::try_from(timer.minutes).unwrap_or(i32::MAX),
            });
        });
    }

    /// Shows the clipboard history, most recent first. Only the island shows it, and pictures
    /// are kept as small thumbnails: a full screenshot would take 15 MB of memory each.
    pub fn show_clipboard(&self, clips: &[Clip]) {
        let rows: Vec<(String, Option<Thumbnail>)> = clips
            .iter()
            .map(|clip| match clip {
                Clip::Text(text) => (clipboard_history::preview(text), None),
                Clip::Picture(file) => (String::new(), clipboard_history::picture_path(file).and_then(thumbnail)),
            })
            .collect();
        let island = self.island.clone();
        // Ignoring the error is fine: it only fails when the app is closing.
        let _ = slint::invoke_from_event_loop(move || {
            let Some(island) = island.upgrade() else {
                return;
            };
            let items: Vec<ui::ClipboardItem> = rows
                .into_iter()
                .map(|(text, picture)| ui::ClipboardItem {
                    text: text.as_str().into(),
                    is_picture: picture.is_some(),
                    picture: picture.map(slint::Image::from_rgba8).unwrap_or_default(),
                })
                .collect();
            island
                .global::<LiveData>()
                .set_clipboard_items(ModelRc::new(VecModel::from(items)));
        });
    }

    /// Applies `change` to the `LiveData` of every window, on the user interface thread.
    fn update(&self, change: impl Fn(&LiveData) + Send + 'static) {
        let island = self.island.clone();
        let dock = self.dock.clone();
        let menu = self.menu.clone();
        let flyout = self.flyout.clone();
        // Ignoring the error is fine: it only fails when the app is closing.
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(island) = island.upgrade() {
                change(&island.global::<LiveData>());
            }
            if let Some(dock) = dock.upgrade() {
                change(&dock.global::<LiveData>());
            }
            if let Some(menu) = menu.upgrade() {
                change(&menu.global::<LiveData>());
            }
            if let Some(flyout) = flyout.upgrade() {
                change(&flyout.global::<LiveData>());
            }
        });
    }
}

/// Connects the `LiveData` buttons of one window to their actions.
///
/// The timer and clipboard buttons are connected by `src/tools.rs`, which owns their state.
pub fn connect_actions(
    live_data: &LiveData,
    media_commands: Sender<MediaCommand>,
    claude_account_clicks: Sender<ButtonClicked>,
    claude_stats_refreshes: Sender<Refresh>,
) {
    // If the media thread stopped, the buttons simply do nothing: ignoring send errors is fine.
    let commands = media_commands.clone();
    live_data.on_media_play_pause(move || {
        let _ = commands.send(MediaCommand::TogglePlayPause);
    });
    let commands = media_commands.clone();
    live_data.on_media_next(move || {
        let _ = commands.send(MediaCommand::SkipToNext);
    });
    let commands = media_commands;
    live_data.on_media_previous(move || {
        let _ = commands.send(MediaCommand::SkipToPrevious);
    });

    live_data.on_open_quick_settings(shell_flyouts::open_quick_settings_above_cursor);
    live_data.on_open_calendar(keyboard::open_calendar);
    live_data.on_open_hidden_tray_icons(shell_flyouts::open_hidden_icons_above_cursor);
    live_data.on_open_task_manager(|| {
        if let Err(error) = shell::open("taskmgr.exe") {
            eprintln!("Could not open the Task Manager: {error:#}");
        }
    });
    live_data.on_lock_computer(session::lock_computer);
    // If the account thread stopped, the button simply does nothing.
    live_data.on_claude_account_button(move || {
        let _ = claude_account_clicks.send(ButtonClicked);
    });
    // Same for the tokens read from the conversations.
    live_data.on_claude_stats_refresh(move || {
        let _ = claude_stats_refreshes.send(Refresh);
    });

    live_data.on_set_volume(|percent| audio::set_speaker_volume(u8::try_from(percent.clamp(0, 100)).unwrap_or(0)));
    live_data.on_toggle_mute(audio::toggle_speaker_mute);
    live_data.on_toggle_microphone(audio::toggle_microphone_mute);
}

fn to_ui_media(update: &MediaUpdate) -> ui::MediaInfo {
    let Some(now_playing) = &update.now_playing else {
        return ui::MediaInfo::default();
    };
    ui::MediaInfo {
        available: true,
        title: now_playing.title.as_str().into(),
        artist: now_playing.artist.as_str().into(),
        playing: now_playing.is_playing,
        has_artwork: update.artwork.is_some(),
        artwork: update.artwork.as_ref().map(ui::image_from_pixels).unwrap_or_default(),
    }
}

fn to_ui_weather(report: Option<&WeatherReport>) -> ui::WeatherInfo {
    let Some(report) = report else {
        return ui::WeatherInfo::default();
    };
    ui::WeatherInfo {
        available: true,
        city: report.city.as_str().into(),
        temperature: format_temperature(report.temperature).into(),
        feels_like: format_temperature(report.feels_like).into(),
        high: format_temperature(report.today_high).into(),
        low: format_temperature(report.today_low).into(),
        is_day: report.is_day,
        sunrise: report.sunrise.as_str().into(),
        sunset: report.sunset.as_str().into(),
        condition: to_ui_condition(report.condition),
        hours: ModelRc::new(VecModel::from(
            report
                .hours
                .iter()
                .enumerate()
                .map(|(index, hour)| ui::WeatherHour {
                    time: if index == 0 {
                        tr("Now")
                    } else {
                        format!("{:02}:00", hour.hour)
                    }
                    .into(),
                    temperature: format_temperature(hour.temperature).into(),
                    condition: to_ui_condition(hour.condition),
                })
                .collect::<Vec<_>>(),
        )),
        days: ModelRc::new(VecModel::from(
            report
                .days
                .iter()
                .enumerate()
                .map(|(index, day)| ui::WeatherDay {
                    name: if index == 0 {
                        tr("Today")
                    } else {
                        clock::weekday_of(day.year, day.month, day.day, language::current().code)
                    }
                    .into(),
                    high: format_temperature(day.high).into(),
                    low: format_temperature(day.low).into(),
                    condition: to_ui_condition(day.condition),
                })
                .collect::<Vec<_>>(),
        )),
    }
}

fn to_ui_condition(condition: Condition) -> ui::WeatherCondition {
    match condition {
        Condition::Clear => ui::WeatherCondition::Clear,
        Condition::PartlyCloudy => ui::WeatherCondition::PartlyCloudy,
        Condition::Cloudy => ui::WeatherCondition::Cloudy,
        Condition::Fog => ui::WeatherCondition::Fog,
        Condition::Drizzle => ui::WeatherCondition::Drizzle,
        Condition::Rain => ui::WeatherCondition::Rain,
        Condition::Snow => ui::WeatherCondition::Snow,
        Condition::Storm => ui::WeatherCondition::Storm,
    }
}

fn to_ui_system(reading: &SystemReading) -> ui::SystemInfo {
    ui::SystemInfo {
        processor_usage: reading.processor_usage,
        memory_usage: reading.memory_usage,
        download_speed: format_speed(reading.download_bytes_per_second).into(),
        upload_speed: format_speed(reading.upload_bytes_per_second).into(),
        connection: match reading.connection {
            Connection::Offline => ui::NetworkConnection::Offline,
            Connection::Ethernet => ui::NetworkConnection::Ethernet,
            Connection::Wifi => ui::NetworkConnection::Wifi,
        },
        has_battery: reading.battery.is_some(),
        battery_percent: reading.battery.map(|battery| i32::from(battery.percent)).unwrap_or(0),
        battery_charging: reading.battery.is_some_and(|battery| battery.is_charging),
        has_speakers: reading.volume.is_some(),
        volume_percent: reading.volume.map(|volume| i32::from(volume.percent)).unwrap_or(0),
        muted: reading.volume.is_some_and(|volume| volume.is_muted),
        has_microphone: reading.microphone.is_some(),
        microphone_muted: reading.microphone.is_some_and(|microphone| microphone.is_muted),
    }
}

fn to_ui_session(session: &SessionStatus) -> ui::ClaudeSession {
    ui::ClaudeSession {
        project: session.project.as_str().into(),
        activity: to_ui_activity(session.activity),
        context_percent: session.context_percent.map(i32::from).unwrap_or(-1),
    }
}

fn to_ui_limit(window: Option<&LimitWindow>) -> ui::ClaudeLimit {
    let Some(window) = window else {
        return ui::ClaudeLimit::default();
    };
    ui::ClaudeLimit {
        available: true,
        used: (window.used_percentage / 100.0).clamp(0.0, 1.0),
        resets_in: claude::time_until(window.resets_at).into(),
    }
}

fn to_ui_stats(stats: &UsageStats) -> ui::ClaudeStats {
    let busiest = stats
        .models
        .iter()
        .map(|(_, totals)| totals.tokens())
        .max()
        .unwrap_or(0)
        .max(1);
    ui::ClaudeStats {
        available: true,
        day: to_ui_totals(&stats.day),
        week: to_ui_totals(&stats.week),
        models: ModelRc::new(VecModel::from(
            stats
                .models
                .iter()
                .map(|(name, totals)| ui::ClaudeModelUsage {
                    name: name.as_str().into(),
                    tokens: claude_usage_stats::format_count(totals.tokens()).into(),
                    messages: claude_usage_stats::format_count(totals.messages).into(),
                    share: totals.tokens() as f32 / busiest as f32,
                })
                .collect::<Vec<_>>(),
        )),
    }
}

fn to_ui_totals(totals: &Totals) -> ui::ClaudeTotals {
    ui::ClaudeTotals {
        messages: claude_usage_stats::format_count(totals.messages).into(),
        tokens: claude_usage_stats::format_count(totals.tokens()).into(),
        input: claude_usage_stats::format_count(totals.input).into(),
        output: claude_usage_stats::format_count(totals.output).into(),
        cache: claude_usage_stats::format_count(totals.cache).into(),
    }
}

fn to_ui_activity(activity: ClaudeActivity) -> ui::ClaudeActivity {
    match activity {
        ClaudeActivity::Working => ui::ClaudeActivity::Working,
        ClaudeActivity::WaitingForYou => ui::ClaudeActivity::WaitingForYou,
        ClaudeActivity::Finished => ui::ClaudeActivity::Finished,
    }
}

/// A small picture that can be handed to the user interface thread.
type Thumbnail = slint::SharedPixelBuffer<slint::Rgba8Pixel>;

/// The largest thumbnail of a copied picture, in pixels: the island shows it 52 points high,
/// up to 240 wide, and screens with a scale of 2 need twice that.
const THUMBNAIL_MAX_WIDTH: u32 = 480;
const THUMBNAIL_MAX_HEIGHT: u32 = 104;

/// The thumbnail of the picture at `path`, made once and remembered while the picture is in
/// the history.
fn thumbnail(path: PathBuf) -> Option<Thumbnail> {
    static MADE: Mutex<Option<HashMap<PathBuf, Thumbnail>>> = Mutex::new(None);
    let mut made = MADE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let made = made.get_or_insert_with(HashMap::new);
    // Pictures that left the history are forgotten.
    made.retain(|known, _| known.exists());
    if let Some(known) = made.get(&path) {
        return Some(known.clone());
    }
    let new = make_thumbnail(&path)?;
    made.insert(path, new.clone());
    Some(new)
}

fn make_thumbnail(path: &Path) -> Option<Thumbnail> {
    let picture = image::open(path)
        .ok()?
        .thumbnail(THUMBNAIL_MAX_WIDTH, THUMBNAIL_MAX_HEIGHT)
        .to_rgba8();
    Some(Thumbnail::clone_from_slice(
        picture.as_raw(),
        picture.width(),
        picture.height(),
    ))
}
