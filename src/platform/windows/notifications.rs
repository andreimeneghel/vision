//! The notifications waiting in Windows' notification center, counted by app, so the dock can
//! show a red badge on each app and a bell with the total. Only counts are read, never the
//! text of a notification.

use std::collections::HashMap;
use std::thread;
use std::time::Duration;

use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
use windows::UI::Notifications::NotificationKinds;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

use super::apps;
use super::running_apps::{PinnedProgram, RunningApp};

/// How often the notification center is read. Windows only tells packaged apps when it changes.
const CHECK_EVERY: Duration = Duration::from_secs(2);

/// An app with notifications waiting.
#[derive(Clone, Debug, PartialEq, Eq)]
struct NotifyingApp {
    /// Lowercase, like "com.tinyspeck.slackdesktop_8yrtsj140pw4g!slack".
    app_id: String,
    /// The lowercase program its Start menu shortcut starts, for a desktop app pinned by its
    /// program file.
    program: Option<String>,
    count: u32,
}

/// The notifications waiting, by app.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WaitingNotifications {
    apps: Vec<NotifyingApp>,
}

impl WaitingNotifications {
    pub fn total(&self) -> u32 {
        self.apps.iter().map(|app| app.count).sum()
    }

    /// The notifications of the dock item that starts `pinned`, or of the open app `running`.
    pub fn count_for(&self, pinned: Option<&PinnedProgram>, running: Option<&RunningApp>) -> u32 {
        let running_app_id = running
            .and_then(|app| app.app_id.as_ref())
            .map(|app_id| app_id.to_lowercase());
        self.apps
            .iter()
            .filter(|app| {
                let pinned_matches = match pinned {
                    Some(PinnedProgram::PackagedApp(app_id)) => *app_id == app.app_id,
                    Some(PinnedProgram::File(path)) => app.program.as_ref() == Some(path),
                    None => false,
                };
                pinned_matches || running_app_id.as_ref() == Some(&app.app_id)
            })
            .map(|app| app.count)
            .sum()
    }
}

/// Reads the notification center now and then on a background thread; `on_change` is called
/// from that thread with the new counts whenever they change. Does nothing if Windows does not
/// let Vision read notifications (Settings > Privacy > Notifications).
pub fn start_watching(on_change: impl Fn(WaitingNotifications) + Send + 'static) {
    thread::spawn(move || {
        // WinRT and the Apps folder use COM, which must be started on this thread.
        // SAFETY: no reserved pointer is passed, as documented.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let Ok(listener) = UserNotificationListener::Current() else {
            return;
        };
        let mut programs: HashMap<String, Option<String>> = HashMap::new();
        let mut last = WaitingNotifications::default();
        loop {
            if listener.GetAccessStatus().ok() != Some(UserNotificationListenerAccessStatus::Allowed) {
                return;
            }
            if let Some(counts) = counts_by_app(&listener) {
                let mut apps: Vec<NotifyingApp> = counts
                    .into_iter()
                    .map(|(app_id, count)| NotifyingApp {
                        program: programs
                            .entry(app_id.clone())
                            .or_insert_with(|| apps::program_of(&app_id).map(|path| path.to_lowercase()))
                            .clone(),
                        app_id,
                        count,
                    })
                    .collect();
                apps.sort_by(|first, second| first.app_id.cmp(&second.app_id));
                let now = WaitingNotifications { apps };
                if now != last {
                    on_change(now.clone());
                    last = now;
                }
            }
            thread::sleep(CHECK_EVERY);
        }
    });
}

/// Lowercase app id -> number of notifications.
fn counts_by_app(listener: &UserNotificationListener) -> Option<HashMap<String, u32>> {
    let notifications = listener
        .GetNotificationsAsync(NotificationKinds::Toast)
        .ok()?
        .join()
        .ok()?;
    let mut counts = HashMap::new();
    for notification in notifications {
        let Some(app_id) = notification
            .AppInfo()
            .and_then(|app| app.AppUserModelId())
            .ok()
            .map(|app_id| String::from_utf16_lossy(&app_id).to_lowercase())
        else {
            continue;
        };
        *counts.entry(app_id).or_insert(0) += 1;
    }
    Some(counts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn waiting(app_id: &str, program: Option<&str>, count: u32) -> WaitingNotifications {
        WaitingNotifications {
            apps: vec![NotifyingApp {
                app_id: app_id.into(),
                program: program.map(Into::into),
                count,
            }],
        }
    }

    #[test]
    fn a_packaged_app_pinned_through_the_apps_folder_gets_its_notifications() {
        let notifications = waiting("com.tinyspeck.slackdesktop_8yrtsj140pw4g!slack", None, 3);
        let pinned = PinnedProgram::PackagedApp("com.tinyspeck.slackdesktop_8yrtsj140pw4g!slack".into());
        assert_eq!(notifications.count_for(Some(&pinned), None), 3);
        assert_eq!(notifications.total(), 3);
    }

    #[test]
    fn a_desktop_app_pinned_by_its_program_gets_its_notifications() {
        let notifications = waiting("company.notify", Some("c:\\apps\\notify.exe"), 2);
        let pinned = PinnedProgram::File("c:\\apps\\notify.exe".into());
        assert_eq!(notifications.count_for(Some(&pinned), None), 2);
        let other = PinnedProgram::File("c:\\apps\\other.exe".into());
        assert_eq!(notifications.count_for(Some(&other), None), 0);
    }
}
