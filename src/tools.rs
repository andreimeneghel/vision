//! The island's tools that keep their own state: the timer and the clipboard history.
//!
//! Both live on the user interface thread. [`Tools::refresh`] is called a few times per
//! second to move the timer forward and to notice new copies; the buttons in the island
//! change the state and show the result right away.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::clipboard_history::ClipboardHistory;
use crate::countdown::Countdown;
use crate::live_data::{LiveDataWriter, TimerDisplay};
use crate::platform::sound;
use crate::ui::LiveData;

pub struct Tools {
    countdown: RefCell<Countdown>,
    clipboard_history: RefCell<ClipboardHistory>,
    live_data: LiveDataWriter,
}

impl Tools {
    pub fn new(live_data: LiveDataWriter) -> Rc<Self> {
        let tools = Rc::new(Self {
            countdown: RefCell::default(),
            clipboard_history: RefCell::new(ClipboardHistory::load()),
            live_data,
        });
        tools.show_timer();
        // The history saved before Vision last closed.
        tools.live_data.show_clipboard(tools.clipboard_history.borrow().clips());
        tools
    }

    /// Connects the timer and clipboard buttons of one window.
    pub fn connect(self: &Rc<Self>, live_data: &LiveData) {
        let tools = Rc::clone(self);
        live_data.on_timer_start_or_pause(move || {
            tools.countdown.borrow_mut().start_or_pause(Instant::now());
            tools.show_timer();
        });
        let tools = Rc::clone(self);
        live_data.on_timer_reset(move || {
            tools.countdown.borrow_mut().reset();
            tools.show_timer();
        });
        let tools = Rc::clone(self);
        live_data.on_timer_set_minutes(move |minutes| {
            let minutes = u64::try_from(minutes.max(1)).unwrap_or(1);
            tools
                .countdown
                .borrow_mut()
                .set_duration(Duration::from_secs(minutes * 60));
            tools.show_timer();
        });

        let tools = Rc::clone(self);
        live_data.on_clipboard_copy(move |index| {
            if let Ok(index) = usize::try_from(index) {
                tools.clipboard_history.borrow().copy_again(index);
            }
        });
        let tools = Rc::clone(self);
        live_data.on_clipboard_clear(move || {
            tools.clipboard_history.borrow_mut().clear();
            tools.live_data.show_clipboard(&[]);
        });
    }

    /// Moves the timer forward and records new copies. Plays a sound when the timer ends.
    pub fn refresh(&self) {
        if self.countdown.borrow_mut().update(Instant::now()) {
            sound::play_alert();
        }
        self.show_timer();

        let mut history = self.clipboard_history.borrow_mut();
        if history.check_clipboard() {
            self.live_data.show_clipboard(history.clips());
        }
    }

    fn show_timer(&self) {
        let countdown = self.countdown.borrow();
        let now = Instant::now();
        self.live_data.show_timer(TimerDisplay {
            state: countdown.state(),
            remaining: countdown.remaining(now),
            progress: countdown.progress(now),
            minutes: countdown.duration_minutes(),
        });
    }
}
