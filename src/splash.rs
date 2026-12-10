//! The opening: a card with the Vision logo in the middle of the screen while Vision starts.
//! When it is done it drops down and fades out, and then the dock and the island slide in.
//! The look is in `ui/splash.slint`.

use std::rc::Rc;
use std::time::Duration;

use anyhow::Result;
use slint::{ComponentHandle, PhysicalPosition, Timer};

use crate::ui::SplashWindow;
use crate::windows_api::screen;

/// How long the card shows its loading bar.
const LOADING_TIME: Duration = Duration::from_millis(1300);
/// How long the drop-and-fade animation takes (the same as in `ui/splash.slint`).
const LEAVING_TIME: Duration = Duration::from_millis(380);

/// Shows the card, then calls `finished` once it is gone.
pub fn play(finished: impl FnOnce() + 'static) -> Result<()> {
    let window = SplashWindow::new()?;
    window.show()?;
    // The size is only known once the window is shown; the card is still invisible here.
    place_in_middle_of_screen(window.window());
    window.set_appeared(true);

    let window = Rc::new(window);
    let window_for_leaving = Rc::clone(&window);
    Timer::single_shot(LOADING_TIME, move || {
        window_for_leaving.set_leaving(true);
        let window_for_closing = Rc::clone(&window_for_leaving);
        Timer::single_shot(LEAVING_TIME, move || {
            // Ignoring the error is fine: a window that cannot hide is already gone.
            let _ = window_for_closing.hide();
            finished();
        });
    });
    Ok(())
}

fn place_in_middle_of_screen(window: &slint::Window) {
    let Some(work_area) = screen::main_screen_work_area() else {
        return;
    };
    let size = window.size();
    window.set_position(PhysicalPosition::new(
        work_area.left + (work_area.width() - size.width as i32) / 2,
        work_area.top + (work_area.bottom - work_area.top - size.height as i32) / 2,
    ));
}
