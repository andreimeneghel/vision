//! Receives files dragged from File Explorer onto the dock or the island.
//!
//! Vision only remembers where a dropped file is, so it answers File Explorer with "link"
//! (the cursor shows the shortcut arrow) and the file stays where it was. Vision does this
//! itself instead of using the window library's own handling, which leaves the answer unset:
//! File Explorer then reads it as "moved" and the file disappears from its folder.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{HWND, POINTL};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl,
    OleInitialize, RegisterDragDrop, ReleaseStgMedium,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::core::{Ref, Result, implement};

/// What happens while files are dragged over a window.
pub enum FileDrop {
    /// Files are being dragged over the window.
    Hovered,
    /// They left the window without being dropped.
    Cancelled,
    Dropped(Vec<PathBuf>),
}

/// What a window does with dragged files.
type Receiver = Rc<dyn Fn(FileDrop)>;

thread_local! {
    /// What to do with dropped files, for each window that receives them. Windows calls the
    /// drop target on the thread of the window, which is this one.
    static RECEIVERS: RefCell<HashMap<isize, Receiver>> = RefCell::default();
}

/// Calls the function of `window` (see [`RECEIVERS`]).
fn tell(window: isize, drop: FileDrop) {
    let receiver = RECEIVERS.with_borrow(|receivers| receivers.get(&window).cloned());
    if let Some(receiver) = receiver {
        receiver(drop);
    }
}

/// Lets `window` receive dragged files, calling `on_drop` for each step. The window must be
/// shown; calling this again for the same window only replaces `on_drop`.
pub fn receive_files(window: &slint::Window, on_drop: impl Fn(FileDrop) + 'static) {
    let Some(handle) = native_handle(window) else {
        return;
    };
    let window = handle.0 as isize;
    let already_receiving = RECEIVERS.with_borrow_mut(|receivers| receivers.insert(window, Rc::new(on_drop)).is_some());
    if already_receiving {
        return;
    }
    let target: IDropTarget = DropTarget {
        window,
        has_files: AtomicBool::new(false),
    }
    .into();
    // SAFETY: OLE is started on this thread (the one running the windows) before registering;
    // starting it again only adds a count. `handle` is a window of this thread.
    unsafe {
        let _ = OleInitialize(None);
        if let Err(error) = RegisterDragDrop(handle, &target) {
            eprintln!("Files cannot be dropped on this window: {error}");
        }
    }
}

#[implement(IDropTarget)]
struct DropTarget {
    /// The window, as a number (see [`RECEIVERS`]).
    window: isize,
    /// Whether what is being dragged has files (and not, say, text).
    has_files: AtomicBool,
}

impl IDropTarget_Impl for DropTarget_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        _point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let has_files = data.as_ref().is_some_and(|data| !dropped_files(data).is_empty());
        self.has_files.store(has_files, Ordering::Relaxed);
        answer(effect, has_files);
        if has_files {
            tell(self.window, FileDrop::Hovered);
        }
        Ok(())
    }

    fn DragOver(&self, _keys: MODIFIERKEYS_FLAGS, _point: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        answer(effect, self.has_files.load(Ordering::Relaxed));
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        if self.has_files.swap(false, Ordering::Relaxed) {
            tell(self.window, FileDrop::Cancelled);
        }
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        _point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let files = data.as_ref().map(dropped_files).unwrap_or_default();
        self.has_files.store(false, Ordering::Relaxed);
        answer(effect, !files.is_empty());
        if !files.is_empty() {
            tell(self.window, FileDrop::Dropped(files));
        }
        Ok(())
    }
}

/// Tells File Explorer what Vision does with the files: "link" when it allows it (it always
/// does), else "copy". Never "move", which would make File Explorer delete them.
fn answer(effect: *mut DROPEFFECT, accept: bool) {
    if effect.is_null() {
        return;
    }
    // SAFETY: Windows passes a valid pointer holding the effects the source allows.
    unsafe {
        let allowed = *effect;
        *effect = if !accept {
            DROPEFFECT_NONE
        } else if allowed.0 & DROPEFFECT_LINK.0 != 0 {
            DROPEFFECT_LINK
        } else if allowed.0 & DROPEFFECT_COPY.0 != 0 {
            DROPEFFECT_COPY
        } else {
            DROPEFFECT_NONE
        };
    }
}

/// The paths of the files in what is being dragged (empty when it has none).
fn dropped_files(data: &IDataObject) -> Vec<PathBuf> {
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    // SAFETY: the file list is read from the memory Windows hands over, which is released
    // right after; each name is copied into a buffer of the size Windows reports.
    unsafe {
        let Ok(mut medium) = data.GetData(&format) else {
            return Vec::new();
        };
        let list = HDROP(medium.u.hGlobal.0);
        let count = DragQueryFileW(list, u32::MAX, None);
        let files = (0..count)
            .filter_map(|index| {
                let length = DragQueryFileW(list, index, None) as usize;
                let mut name = vec![0u16; length + 1];
                let written = DragQueryFileW(list, index, Some(&mut name)) as usize;
                (written > 0).then(|| PathBuf::from(String::from_utf16_lossy(&name[..written])))
            })
            .collect();
        ReleaseStgMedium(&mut medium);
        files
    }
}

fn native_handle(window: &slint::Window) -> Option<HWND> {
    window
        .with_winit_window(|native_window| match native_window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut _)),
            _ => None,
        })
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Ole::DROPEFFECT_MOVE;

    fn answer_to(allowed: DROPEFFECT, accept: bool) -> DROPEFFECT {
        let mut effect = allowed;
        answer(&mut effect, accept);
        effect
    }

    #[test]
    fn never_answers_move() {
        let everything = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);
        assert_eq!(answer_to(everything, true), DROPEFFECT_LINK);
        assert_eq!(
            answer_to(DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0), true),
            DROPEFFECT_COPY
        );
        assert_eq!(answer_to(DROPEFFECT_MOVE, true), DROPEFFECT_NONE);
        assert_eq!(answer_to(everything, false), DROPEFFECT_NONE);
    }
}
