//! Every widget the dock can show, for the widget gallery (`widget_gallery.rs`): its name,
//! a short description, its category and its symbol, plus the small changes the gallery makes
//! to the dock's items (add, remove, move).
//!
//! To offer a new widget: add its variant to `DockItemSettings`, then one line to [`catalog`].
//! The "Open apps" group and separators are not here: they are not something the user
//! switches on and off.
//!
//! Some widgets carry settings (`Countdown { label, date }`, `WorldClock { city }`). Here two
//! items are "the same widget" when they are the same kind, whatever their settings; the entry
//! in the catalog has empty settings, which is what a widget added from the gallery starts with.

use std::mem::discriminant;

use crate::dock::widget_name;
use crate::language::tr;
use crate::settings::DockItemSettings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    System,
    Time,
    Shortcuts,
    Info,
}

impl Category {
    /// The order the gallery lists the categories in.
    pub const ALL: [Category; 4] = [Category::System, Category::Time, Category::Shortcuts, Category::Info];

    pub fn title(self) -> String {
        match self {
            Category::System => tr("System"),
            Category::Time => tr("Time & productivity"),
            Category::Shortcuts => tr("Shortcuts"),
            Category::Info => tr("Info"),
        }
    }
}

pub struct WidgetInfo {
    pub kind: DockItemSettings,
    pub name: String,
    pub description: String,
    pub category: Category,
    /// A character of Vision's icon font (see `FluentIcon` in `ui/components.slint`), or empty
    /// when the font has none that fits: the gallery then shows the first letter of the name.
    pub glyph: &'static str,
}

fn entry(kind: DockItemSettings, description: String, category: Category, glyph: &'static str) -> WidgetInfo {
    WidgetInfo {
        name: tr(widget_name(&kind)),
        kind,
        description,
        category,
        glyph,
    }
}

/// Every widget, in the order the gallery lists them inside each category.
pub fn catalog() -> Vec<WidgetInfo> {
    use Category::{Info, Shortcuts, System, Time};
    use DockItemSettings as Item;
    vec![
        // System
        entry(Item::System, tr("Processor and memory use"), System, "\u{E7F4}"),
        entry(Item::Network, tr("Download and upload speed"), System, "\u{E839}"),
        entry(
            Item::Tray,
            tr("Battery, network, volume and hidden icons"),
            System,
            "\u{E70E}",
        ),
        entry(
            Item::Battery,
            tr("Battery charge, with a bolt while charging"),
            System,
            "",
        ),
        entry(
            Item::Volume,
            tr("Click to mute, scroll to change the volume"),
            System,
            "\u{E767}",
        ),
        entry(Item::Disk, tr("How full the system drive is"), System, ""),
        entry(Item::Uptime, tr("How long the computer has been on"), System, ""),
        entry(
            Item::RecycleBin,
            tr("Open or empty the recycle bin"),
            System,
            "\u{E74D}",
        ),
        // Time and productivity
        entry(
            Item::Clock,
            tr("The time on a sky that follows the hour"),
            Time,
            "\u{E916}",
        ),
        entry(Item::Calendar, tr("Today's date, opens the calendar"), Time, "\u{E8A9}"),
        entry(
            Item::WorldClock { city: String::new() },
            tr("The time in another city"),
            Time,
            "",
        ),
        entry(Item::Stopwatch, tr("Count time up, with laps"), Time, "\u{E916}"),
        entry(
            Item::Countdown {
                label: String::new(),
                date: String::new(),
            },
            tr("Days left until a date"),
            Time,
            "\u{E916}",
        ),
        entry(Item::Pomodoro, tr("Focus and break cycles"), Time, ""),
        entry(Item::Note, tr("A quick note, always at hand"), Time, "\u{E70F}"),
        // Shortcuts
        entry(Item::StartButton, tr("Opens the Start menu"), Shortcuts, "\u{E80F}"),
        entry(
            Item::Downloads,
            tr("Opens your Downloads folder"),
            Shortcuts,
            "\u{E896}",
        ),
        entry(Item::Screenshot, tr("Takes a screenshot"), Shortcuts, "\u{E740}"),
        entry(Item::LockScreen, tr("Locks the computer"), Shortcuts, "\u{E72E}"),
        entry(Item::Calculator, tr("Opens the calculator"), Shortcuts, ""),
        entry(
            Item::SystemSettings,
            tr("Opens the system settings"),
            Shortcuts,
            "\u{E713}",
        ),
        entry(
            Item::ShowDesktop,
            tr("Minimizes every window, click again to bring them back"),
            Shortcuts,
            "\u{E7C4}",
        ),
        // Info
        entry(Item::Music, tr("What is playing, with controls"), Info, "\u{EC4F}"),
        entry(Item::Weather, tr("Temperature and sky where you are"), Info, ""),
        entry(
            Item::Claude,
            tr("How much of your Claude limits is used"),
            Info,
            "\u{E99A}",
        ),
        entry(
            Item::YearProgress,
            tr("The day of the year and how much has gone"),
            Info,
            "",
        ),
        entry(Item::MoonPhase, tr("The phase of the moon tonight"), Info, "\u{E708}"),
        entry(Item::DayProgress, tr("How much of today has gone"), Time, ""),
        entry(Item::Sun, tr("Today's sunrise and sunset"), Info, "\u{E706}"),
    ]
}

/// True when both are the same kind of widget, whatever their settings.
pub fn same_widget(first: &DockItemSettings, second: &DockItemSettings) -> bool {
    discriminant(first) == discriminant(second)
}

/// True when the dock has this widget.
pub fn is_on_dock(items: &[DockItemSettings], widget: &DockItemSettings) -> bool {
    items.iter().any(|item| same_widget(item, widget))
}

/// Puts `widget` in the dock, just before the tray icons when the dock has them, otherwise at
/// the end. A widget that is already there stays where it is.
pub fn add_widget(items: &mut Vec<DockItemSettings>, widget: DockItemSettings) {
    if is_on_dock(items, &widget) {
        return;
    }
    let position = items
        .iter()
        .position(|item| *item == DockItemSettings::Tray)
        .unwrap_or(items.len());
    items.insert(position, widget);
}

/// Takes `widget` out of the dock. The open apps group stays: it is where open apps appear.
pub fn remove_widget(items: &mut Vec<DockItemSettings>, widget: &DockItemSettings) {
    if *widget != DockItemSettings::RunningApps {
        items.retain(|item| !same_widget(item, widget));
    }
}

/// Takes `widget` out of the dock when it is there, puts it in when it is not.
pub fn toggle_widget(items: &mut Vec<DockItemSettings>, widget: &DockItemSettings) {
    if is_on_dock(items, widget) {
        remove_widget(items, widget);
    } else {
        add_widget(items, widget.clone());
    }
}

/// The index of the closest item from `visible` (the widgets the gallery lists) to the left or
/// right of the item at `index`.
fn neighbor(
    items: &[DockItemSettings],
    index: usize,
    to_the_right: bool,
    visible: &[DockItemSettings],
) -> Option<usize> {
    let is_visible = |position: &usize| is_on_dock(visible, &items[*position]);
    if to_the_right {
        (index + 1..items.len()).find(is_visible)
    } else {
        (0..index).rev().find(is_visible)
    }
}

/// True when the widget has another widget of the gallery next to it, on that side, to swap with.
pub fn can_move(
    items: &[DockItemSettings],
    widget: &DockItemSettings,
    to_the_right: bool,
    visible: &[DockItemSettings],
) -> bool {
    items
        .iter()
        .position(|item| same_widget(item, widget))
        .and_then(|index| neighbor(items, index, to_the_right, visible))
        .is_some()
}

/// Swaps `widget` with the next widget of the gallery on that side (pinned apps and separators
/// in between do not count, they are not in the gallery).
pub fn move_widget(
    items: &mut [DockItemSettings],
    widget: &DockItemSettings,
    to_the_right: bool,
    visible: &[DockItemSettings],
) {
    let Some(index) = items.iter().position(|item| same_widget(item, widget)) else {
        return;
    };
    if let Some(other) = neighbor(items, index, to_the_right, visible) {
        items.swap(index, other);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use DockItemSettings as Item;

    fn app(name: &str) -> Item {
        Item::App {
            label: name.to_owned(),
            target: name.to_owned(),
        }
    }

    #[test]
    fn a_widget_is_added_before_the_tray() {
        let mut items = vec![Item::Music, app("a"), Item::Tray];
        add_widget(&mut items, Item::Clock);
        assert_eq!(items, [Item::Music, app("a"), Item::Clock, Item::Tray]);
    }

    #[test]
    fn a_widget_is_added_at_the_end_without_a_tray() {
        let mut items = vec![Item::Music];
        add_widget(&mut items, Item::Clock);
        assert_eq!(items, [Item::Music, Item::Clock]);
    }

    #[test]
    fn adding_twice_changes_nothing() {
        let mut items = vec![Item::Clock, Item::Music];
        add_widget(&mut items, Item::Clock);
        assert_eq!(items, [Item::Clock, Item::Music]);
    }

    #[test]
    fn removing_keeps_the_open_apps_group() {
        let mut items = vec![Item::Clock, Item::RunningApps];
        remove_widget(&mut items, &Item::Clock);
        remove_widget(&mut items, &Item::RunningApps);
        assert_eq!(items, [Item::RunningApps]);
    }

    #[test]
    fn moving_swaps_with_the_next_widget_of_the_gallery() {
        let visible = [Item::Clock, Item::Music, Item::Weather];
        let mut items = vec![Item::Clock, app("a"), Item::Separator, Item::Music, Item::Weather];
        assert!(can_move(&items, &Item::Clock, true, &visible));
        assert!(!can_move(&items, &Item::Clock, false, &visible));
        move_widget(&mut items, &Item::Clock, true, &visible);
        assert_eq!(
            items,
            [Item::Music, app("a"), Item::Separator, Item::Clock, Item::Weather]
        );
        move_widget(&mut items, &Item::Weather, false, &visible);
        assert_eq!(
            items,
            [Item::Music, app("a"), Item::Separator, Item::Weather, Item::Clock]
        );
    }

    #[test]
    fn the_last_widget_cannot_move_right() {
        let visible = [Item::Clock];
        let mut items = vec![Item::Clock, app("a")];
        assert!(!can_move(&items, &Item::Clock, true, &visible));
        move_widget(&mut items, &Item::Clock, true, &visible);
        assert_eq!(items, [Item::Clock, app("a")]);
    }

    #[test]
    fn widgets_with_settings_are_the_same_widget() {
        let mine = Item::Countdown {
            label: "New Year".to_owned(),
            date: "2027-01-01".to_owned(),
        };
        let from_the_catalog = Item::Countdown {
            label: String::new(),
            date: String::new(),
        };
        let mut items = vec![mine.clone(), Item::Music];
        assert!(is_on_dock(&items, &from_the_catalog));
        // Toggling takes it out, and its settings go with it.
        toggle_widget(&mut items, &from_the_catalog);
        assert_eq!(items, [Item::Music]);
        toggle_widget(&mut items, &from_the_catalog);
        assert_eq!(items, [Item::Music, from_the_catalog]);
    }

    #[test]
    fn every_widget_is_listed_once() {
        let catalog = catalog();
        for (index, info) in catalog.iter().enumerate() {
            assert!(
                catalog[index + 1..]
                    .iter()
                    .all(|other| !same_widget(&other.kind, &info.kind)),
                "{:?} is listed twice",
                info.kind
            );
        }
    }
}
