//! What a window that showed a buffer remembers of it: C `WinInfo`.

use crate::folds::FoldList;
use crate::typed_refs::{Link, WindowTag};
use crate::window_options::WindowOptions;
use crate::{MarkView, Position};

/// One window's memory of a buffer. A buffer lists them, the last used one first.
#[derive(Default)]
pub struct WinInfo {
    /// The window, none when it was closed or there never was one.
    pub window: Link<WindowTag>,
    /// Where the cursor was, and the view around it.
    pub position: Position,
    pub view: MarkView,
    /// The options that are local to the window, `None` until they were saved.
    pub options: Option<Box<WindowOptions>>,
    /// Whether the folds were made or changed by hand.
    pub fold_manual: bool,
    pub folds: FoldList,
    /// The place in the change list.
    pub change_index: i32,
}
