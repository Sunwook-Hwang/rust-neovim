//! The screen grids: the cells that a window, the messages, the popup menu or the whole screen shows.
//!
//! A [`ScreenGrid`] owns its cells. The object itself is never freed: a window gives its grid back
//! with [`ScreenGrid::release`] and the next window takes it with [`ScreenGrid::acquire`]. So a view,
//! a layer of the compositor and a line that is being drawn can keep a plain reference.
use crate::typed_refs::{LiveWindow, win};
use core::cell::{Cell, Ref, RefCell, RefMut};
use core::sync::atomic::{AtomicBool, Ordering};

/// The cells of a grid. Every row has `cols` cells; `line_offset` has the first cell of each row,
/// so a scroll of whole rows moves only offsets.
#[derive(Default)]
pub struct GridCells {
    pub chars: Vec<u32>,
    pub attrs: Vec<i32>,
    pub vcols: Vec<i32>,
    pub line_offset: Vec<usize>,
}

impl GridCells {
    pub fn new(rows: usize, cols: usize) -> Self {
        let cells = rows * cols;
        Self {
            chars: vec![0; cells],
            attrs: vec![0; cells],
            vcols: vec![0; cells],
            line_offset: (0..rows).map(|row| row * cols).collect(),
        }
    }
}

pub struct ScreenGrid {
    pub handle: Cell<i32>,
    cells: RefCell<GridCells>,
    /// Without cells a grid is not shown. One of no rows or columns still has its (empty) cells.
    allocated: Cell<bool>,
    rows: Cell<i32>,
    cols: Cell<i32>,
    /// For each row of a throttled grid the end of what changed since the last flush; else empty.
    pub dirty_col: RefCell<Vec<i32>>,
    /// Whether the cells show the state of the editor. False asks for a full redraw.
    pub valid: Cell<bool>,
    /// Changes are not sent to the UIs: the owner sends them at the next flush.
    throttled: Cell<bool>,
    /// The compositor blends the grid with the ones below it.
    pub blending: Cell<bool>,
    pub mouse_enabled: Cell<bool>,
    pub zindex: Cell<i32>,
    /// Place on the screen, for the compositor.
    pub comp_row: Cell<i32>,
    pub comp_col: Cell<i32>,
    /// Size the compositor shows; the grid can be larger.
    pub comp_width: Cell<i32>,
    pub comp_height: Cell<i32>,
    /// Index in the layers of the compositor, 0 when it is not one of them (or the default grid).
    pub comp_index: Cell<usize>,
    /// The compositor leaves the grid out, while it moves.
    pub comp_disabled: Cell<bool>,
    /// `comp_index` or `zindex` changed since the UIs heard of it.
    pub pending_comp_index_update: Cell<bool>,
}

impl ScreenGrid {
    const fn new() -> Self {
        Self {
            handle: Cell::new(0),
            cells: RefCell::new(GridCells {
                chars: Vec::new(),
                attrs: Vec::new(),
                vcols: Vec::new(),
                line_offset: Vec::new(),
            }),
            allocated: Cell::new(false),
            rows: Cell::new(0),
            cols: Cell::new(0),
            dirty_col: RefCell::new(Vec::new()),
            valid: Cell::new(false),
            throttled: Cell::new(false),
            blending: Cell::new(false),
            mouse_enabled: Cell::new(true),
            zindex: Cell::new(0),
            comp_row: Cell::new(0),
            comp_col: Cell::new(0),
            comp_width: Cell::new(0),
            comp_height: Cell::new(0),
            comp_index: Cell::new(0),
            comp_disabled: Cell::new(false),
            pending_comp_index_update: Cell::new(true),
        }
    }

    fn leaked() -> &'static Self {
        Box::leak(Box::new(Self::new()))
    }

    /// A grid without cells and handle for a new window.
    pub fn acquire() -> &'static Self {
        let grid = FREE.with_borrow_mut(Vec::pop).unwrap_or_else(Self::leaked);
        grid.pending_comp_index_update.set(false);
        grid
    }

    /// Frees the cells and lets another window take the grid.
    pub fn release(&'static self) {
        self.reset();
        FREE.with_borrow_mut(|free| {
            if !free.iter().any(|grid| core::ptr::eq(*grid, self)) {
                free.push(self);
            }
        });
    }

    /// Makes the grid that of a new window again: no cells, no handle, no place.
    pub fn reset(&self) {
        let Self {
            handle,
            cells: _,
            allocated: _,
            rows,
            cols,
            dirty_col,
            valid,
            throttled,
            blending,
            mouse_enabled,
            zindex,
            comp_row,
            comp_col,
            comp_width,
            comp_height,
            comp_index,
            comp_disabled,
            pending_comp_index_update,
        } = self;
        self.free_cells();
        for number in [
            handle,
            rows,
            cols,
            zindex,
            comp_row,
            comp_col,
            comp_width,
            comp_height,
        ] {
            number.set(0);
        }
        for flag in [
            valid,
            throttled,
            blending,
            mouse_enabled,
            comp_disabled,
            pending_comp_index_update,
        ] {
            flag.set(false);
        }
        comp_index.set(0);
        dirty_col.take();
    }

    /// Gives the grid the next free handle when it has none.
    pub fn assign_handle(&self) {
        if self.handle.get() == 0 {
            let next = LAST_HANDLE.get() + 1;
            LAST_HANDLE.set(next);
            self.handle.set(next);
        }
    }

    #[inline]
    pub fn rows(&self) -> i32 {
        self.rows.get()
    }

    #[inline]
    pub fn cols(&self) -> i32 {
        self.cols.get()
    }

    #[inline]
    pub fn has_cells(&self) -> bool {
        self.allocated.get()
    }

    #[inline]
    pub fn cells(&self) -> Ref<'_, GridCells> {
        self.cells.borrow()
    }

    #[inline]
    pub fn cells_mut(&self) -> RefMut<'_, GridCells> {
        self.cells.borrow_mut()
    }

    /// Replaces the cells by `cells`, which has `rows` rows of `cols` cells.
    pub fn set_cells(&self, cells: GridCells, rows: i32, cols: i32) {
        self.cells.replace(cells);
        self.set_allocated(true);
        self.rows.set(rows);
        self.cols.set(cols);
    }

    /// Frees the cells. The size stays that of the last ones.
    pub fn free_cells(&self) {
        self.cells.take();
        self.set_allocated(false);
    }

    /// Whether the UIs get what changes in the grid later, all at once: messages that scroll.
    #[inline]
    pub fn throttled(&self) -> bool {
        self.throttled.get()
    }

    pub fn set_throttled(&self, throttled: bool) {
        self.throttled.set(throttled);
        if core::ptr::eq(self, message_grid()) {
            MESSAGES_THROTTLED.store(throttled, Ordering::Relaxed);
        }
    }

    fn set_allocated(&self, allocated: bool) {
        self.allocated.set(allocated);
        if core::ptr::eq(self, default_grid()) {
            SCREEN_ALLOCATED.store(allocated, Ordering::Relaxed);
        }
    }

    /// The character and the attribute of a cell, none outside the grid.
    #[inline]
    pub fn cell(&self, row: i32, col: i32) -> Option<(u32, i32)> {
        if !(0..self.cols()).contains(&col) {
            return None;
        }
        let cells = self.cells();
        // Every row has an offset, and no negative number is one of them.
        let at = cells.line_offset.get(row as usize)? + col as usize;
        Some((*cells.chars.get(at)?, *cells.attrs.get(at)?))
    }
}

/// The part of a grid row that a UI gets: the cells `start..end`, and that `end..clear` is empty.
#[derive(Clone, Copy)]
pub struct LineSpan {
    pub start: i32,
    pub end: i32,
    pub clear: i32,
}

/// A part of a grid that a window or the messages draw on: the grid and where their first cell is.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct GridView {
    /// None before the first draw of a window.
    pub target: Option<&'static ScreenGrid>,
    pub row: i32,
    pub col: i32,
}

impl GridView {
    /// The grid, and `row` and `col` of the view as a place in it.
    #[inline]
    pub fn adjust(self, row: i32, col: i32) -> (&'static ScreenGrid, i32, i32) {
        let grid = self.target.unwrap_or_else(default_grid);
        (grid, row + self.row, col + self.col)
    }
}

static SCREEN_ALLOCATED: AtomicBool = AtomicBool::new(false);
static MESSAGES_THROTTLED: AtomicBool = AtomicBool::new(false);

std::thread_local! {
    /// 1 is the handle of the default grid.
    static LAST_HANDLE: Cell<i32> = const { Cell::new(1) };
    static FREE: RefCell<Vec<&'static ScreenGrid>> = const { RefCell::new(Vec::new()) };
    static DEFAULT: &'static ScreenGrid = ScreenGrid::leaked();
    static MESSAGES: &'static ScreenGrid = ScreenGrid::leaked();
    static POPUP: &'static ScreenGrid = ScreenGrid::leaked();
    static MESSAGE_VIEW: Cell<GridView> = const {
        Cell::new(GridView { target: None, row: 0, col: 0 })
    };
}

/// The grid of the whole screen: everything that has no grid of its own.
#[inline]
pub fn default_grid() -> &'static ScreenGrid {
    DEFAULT.with(|grid| *grid)
}

/// Whether the default grid has cells: there is a screen. Every command asks, so it is one load.
#[inline]
pub fn has_screen() -> bool {
    SCREEN_ALLOCATED.load(Ordering::Relaxed)
}

/// The grid of the messages, which has no cells while they are drawn on the default grid.
#[inline]
pub fn message_grid() -> &'static ScreenGrid {
    MESSAGES.with(|grid| *grid)
}

/// Whether the message grid is throttled, with one load.
#[inline]
pub fn messages_throttled() -> bool {
    MESSAGES_THROTTLED.load(Ordering::Relaxed)
}

/// The grid of the popup menu.
#[inline]
pub fn popup_grid() -> &'static ScreenGrid {
    POPUP.with(|grid| *grid)
}

/// The view of the whole default grid.
#[inline]
pub fn default_view() -> GridView {
    GridView {
        target: Some(default_grid()),
        row: 0,
        col: 0,
    }
}

/// Where the messages are drawn.
#[inline]
pub fn message_view() -> GridView {
    MESSAGE_VIEW.get()
}

#[inline]
pub fn set_message_view(view: GridView) {
    MESSAGE_VIEW.set(view);
}

impl LiveWindow<'_> {
    /// The grid of the window, with or without cells.
    #[inline]
    pub fn grid(self) -> &'static ScreenGrid {
        self.read(win::GRID).expect("a window has a grid")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_released_grid_is_taken_again_without_its_old_state() {
        let grid = ScreenGrid::acquire();
        grid.handle.set(7);
        grid.set_cells(GridCells::new(2, 3), 2, 3);
        assert_eq!(grid.cell(1, 2), Some((0, 0)));
        assert_eq!(
            (grid.cell(2, 0), grid.cell(0, 3), grid.cell(-1, 0)),
            (None, None, None)
        );
        grid.release();
        grid.release();
        let again = ScreenGrid::acquire();
        assert!(core::ptr::eq(grid, again));
        assert!(!core::ptr::eq(again, ScreenGrid::acquire()));
        assert_eq!(
            (again.handle.get(), again.rows(), again.has_cells()),
            (0, 0, false)
        );
    }

    #[test]
    fn a_view_moves_places_to_its_grid() {
        let grid = ScreenGrid::acquire();
        let view = GridView {
            target: Some(grid),
            row: 2,
            col: 1,
        };
        let (target, row, col) = view.adjust(3, 4);
        assert!(core::ptr::eq(target, grid));
        assert_eq!((row, col), (5, 5));
        assert!(core::ptr::eq(default_view().adjust(0, 0).0, default_grid()));
    }
}
