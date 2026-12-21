//! The widget gallery that opens above the dock, from "Widgets…" in the dock's right-click menu
//! and from the Vision menu. It is how widgets are added to the dock, taken out and put in
//! order without editing `config.toml`.
//!
//! The look is in `ui/widget_gallery.slint` and the list of widgets in `widget_catalog.rs`.
//! The gallery does not change the dock itself: it tells the dock which widget to toggle or
//! move (`on_toggle`, `on_move`), and the dock calls [`WidgetGallery::set_items`] after every
//! change, so the gallery always shows what the dock has.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use anyhow::Result;
use slint::{ComponentHandle, ModelRc, PhysicalPosition, PhysicalSize, VecModel};

use crate::platform::{cursor, screen};
use crate::popup::{self, PopupState};
use crate::settings::DockItemSettings;
use crate::ui::{GallerySection, GalleryWidget, Theme, ThemeData, WidgetGalleryWindow};
use crate::widget_catalog::{self, Category, WidgetInfo};

/// Space between the gallery and the top of the dock, in logical pixels.
const SPACE_ABOVE_DOCK: f32 = 4.0;

/// What the dock does with a widget the user chose: put it in the dock or take it out, or
/// move it one place to the right (true) or to the left (false).
type Toggle = Box<dyn Fn(&DockItemSettings)>;
type Move = Box<dyn Fn(&DockItemSettings, bool)>;

pub struct WidgetGallery {
    window: WidgetGalleryWindow,
    popup: PopupState,
    /// Made again on every change, so the texts follow the language (set after this starts).
    catalog: RefCell<Vec<WidgetInfo>>,
    dock_widgets: Rc<VecModel<GalleryWidget>>,
    sections: Rc<VecModel<GallerySection>>,
    on_toggle: RefCell<Option<Toggle>>,
    on_move: RefCell<Option<Move>>,
    /// Where it was opened: the middle x and the top of the dock, in physical pixels.
    anchor: Cell<(i32, i32)>,
}

impl WidgetGallery {
    pub fn new() -> Result<Rc<Self>> {
        let window = WidgetGalleryWindow::new()?;
        let dock_widgets: Rc<VecModel<GalleryWidget>> = Rc::default();
        let sections: Rc<VecModel<GallerySection>> = Rc::default();
        window.set_dock_widgets(dock_widgets.clone().into());
        window.set_sections(sections.clone().into());
        let gallery = Rc::new(Self {
            window,
            popup: PopupState::default(),
            catalog: RefCell::new(widget_catalog::catalog()),
            dock_widgets,
            sections,
            on_toggle: RefCell::default(),
            on_move: RefCell::default(),
            anchor: Cell::new((0, 0)),
        });

        let weak = Rc::downgrade(&gallery);
        popup::close_when_focus_is_lost(gallery.window.window(), move || {
            if let Some(gallery) = weak.upgrade() {
                gallery.close();
            }
        });
        let weak = Rc::downgrade(&gallery);
        gallery.window.on_escape_pressed(move || {
            if let Some(gallery) = weak.upgrade() {
                gallery.close();
            }
        });
        let weak = Rc::downgrade(&gallery);
        gallery.window.on_toggle_widget(move |index| {
            // The kind is copied: toggling changes the dock, which makes the catalog again.
            if let Some(gallery) = weak.upgrade()
                && let Some(kind) = gallery.kind_at(index)
                && let Some(toggle) = gallery.on_toggle.borrow().as_ref()
            {
                toggle(&kind);
            }
        });
        let weak = Rc::downgrade(&gallery);
        gallery.window.on_move_widget(move |index, to_the_right| {
            if let Some(gallery) = weak.upgrade()
                && let Some(kind) = gallery.kind_at(index)
                && let Some(move_widget) = gallery.on_move.borrow().as_ref()
            {
                move_widget(&kind, to_the_right);
            }
        });
        Ok(gallery)
    }

    fn kind_at(&self, index: i32) -> Option<DockItemSettings> {
        let index = usize::try_from(index).ok()?;
        self.catalog.borrow().get(index).map(|info| info.kind.clone())
    }

    pub fn apply_theme(&self, theme: &ThemeData) {
        self.window.global::<Theme>().set_data(theme.clone());
    }

    /// What to do when a widget's add / remove button is pressed (the dock changes its items).
    pub fn on_toggle(&self, toggle: impl Fn(&DockItemSettings) + 'static) {
        *self.on_toggle.borrow_mut() = Some(Box::new(toggle));
    }

    /// What to do when a widget's arrow is pressed (the dock changes its items).
    pub fn on_move(&self, move_widget: impl Fn(&DockItemSettings, bool) + 'static) {
        *self.on_move.borrow_mut() = Some(Box::new(move_widget));
    }

    /// Shows what the dock has now. Called at start and after every change of the dock.
    pub fn set_items(&self, items: &[DockItemSettings]) {
        *self.catalog.borrow_mut() = widget_catalog::catalog();
        let visible: Vec<DockItemSettings> = self.catalog.borrow().iter().map(|info| info.kind.clone()).collect();

        // The widgets in the dock, in the dock's order.
        let on_dock: Vec<GalleryWidget> = items
            .iter()
            .filter_map(|item| {
                let index = self
                    .catalog
                    .borrow()
                    .iter()
                    .position(|info| widget_catalog::same_widget(&info.kind, item))?;
                Some(self.row_for(index, items, &visible))
            })
            .collect();
        self.dock_widgets.set_vec(on_dock);

        // Every widget, by category.
        let sections: Vec<GallerySection> = Category::ALL
            .iter()
            .filter_map(|category| {
                let indexes: Vec<usize> = self
                    .catalog
                    .borrow()
                    .iter()
                    .enumerate()
                    .filter(|(_, info)| info.category == *category)
                    .map(|(index, _)| index)
                    .collect();
                let widgets: Vec<GalleryWidget> = indexes
                    .into_iter()
                    .map(|index| self.row_for(index, items, &visible))
                    .collect();
                (!widgets.is_empty()).then(|| GallerySection {
                    title: category.title().into(),
                    widgets: ModelRc::new(VecModel::from(widgets)),
                })
            })
            .collect();
        self.sections.set_vec(sections);
    }

    fn row_for(&self, index: usize, items: &[DockItemSettings], visible: &[DockItemSettings]) -> GalleryWidget {
        let catalog = self.catalog.borrow();
        let info = &catalog[index];
        GalleryWidget {
            catalog_index: index as i32,
            name: info.name.as_str().into(),
            description: info.description.as_str().into(),
            glyph: info.glyph.into(),
            letter: info
                .name
                .chars()
                .next()
                .map(|letter| letter.to_uppercase().to_string())
                .unwrap_or_default()
                .into(),
            on_dock: widget_catalog::is_on_dock(items, &info.kind),
            can_move_left: widget_catalog::can_move(items, &info.kind, false, visible),
            can_move_right: widget_catalog::can_move(items, &info.kind, true, visible),
        }
    }

    /// Opens the gallery above the dock, or closes it if it is open. `dock_top` is the top of
    /// the dock in physical pixels; `centered` puts it in the middle of the screen (when it
    /// was asked for from the tray menu), otherwise it opens at the mouse.
    pub fn toggle(&self, dock_top: i32, centered: bool) {
        if self.popup.is_open() || self.popup.just_closed() {
            self.close();
            return;
        }
        let work_area = screen::active_screen_work_area();
        let anchor_x = match (centered, cursor::cursor_position(), work_area) {
            (false, Some(cursor), _) => cursor.x,
            (_, _, Some(work_area)) => work_area.left + work_area.width() / 2,
            (_, Some(cursor), None) => cursor.x,
            (_, None, None) => 0,
        };
        self.anchor.set((anchor_x, dock_top));
        self.popup.open(self.window.window(), |size| self.place(size));
    }

    pub fn is_open(&self) -> bool {
        self.popup.is_open()
    }

    pub fn close(&self) {
        self.popup.close(self.window.window());
    }

    /// Above the dock, centered on where it was opened, kept inside the screen.
    fn place(&self, size: PhysicalSize) -> PhysicalPosition {
        let (anchor_x, dock_top) = self.anchor.get();
        let gap = (SPACE_ABOVE_DOCK * self.window.window().scale_factor()) as i32;
        let mut x = anchor_x - size.width as i32 / 2;
        let mut y = dock_top - size.height as i32 - gap;
        if let Some(work_area) = screen::active_screen_work_area() {
            x = x.clamp(
                work_area.left,
                (work_area.right - size.width as i32).max(work_area.left),
            );
            y = y.max(work_area.top);
        }
        PhysicalPosition::new(x, y)
    }
}
