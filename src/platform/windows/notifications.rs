//! How many notifications wait in Windows' notification center, for the dock's bell. Only the
//! number is read, never the text of a notification.

use std::thread;
use std::time::Duration;

use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
use windows::UI::Notifications::NotificationKinds;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

/// How often the notification center is read. Windows only tells packaged apps when it changes.
const CHECK_EVERY: Duration = Duration::from_secs(2);

/// Reads the notification center now and then on a background thread; `on_change` is called
/// from that thread with the new total whenever it changes. Does nothing if Windows does not
/// let Vision read notifications (Settings > Privacy > Notifications).
pub fn start_watching(on_change: impl Fn(u32) + Send + 'static) {
    thread::spawn(move || {
        // WinRT uses COM, which must be started on this thread.
        // SAFETY: no reserved pointer is passed, as documented.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let Ok(listener) = UserNotificationListener::Current() else {
            return;
        };
        let mut last = 0;
        loop {
            if listener.GetAccessStatus().ok() != Some(UserNotificationListenerAccessStatus::Allowed) {
                return;
            }
            let total = listener
                .GetNotificationsAsync(NotificationKinds::Toast)
                .and_then(|request| request.join())
                .and_then(|notifications| notifications.Size());
            if let Ok(total) = total
                && total != last
            {
                on_change(total);
                last = total;
            }
            thread::sleep(CHECK_EVERY);
        }
    });
}
