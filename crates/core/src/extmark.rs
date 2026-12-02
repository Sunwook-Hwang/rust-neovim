//! Shared `#[repr(C)]` extmark undo data types; implementation lives in `reovim-display::extmark`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Splice {
    pub start_row: i32,
    pub start_col: i32,
    pub old_row: i32,
    pub old_col: i32,
    pub new_row: i32,
    pub new_col: i32,
    pub start_byte: isize,
    pub old_byte: isize,
    pub new_byte: isize,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Move {
    pub start_row: i32,
    pub start_col: i32,
    pub extent_row: i32,
    pub extent_col: i32,
    pub new_row: i32,
    pub new_col: i32,
    pub start_byte: isize,
    pub extent_byte: isize,
    pub new_byte: isize,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SavePos {
    pub mark: u64,
    pub old_row: i32,
    pub old_col: i32,
    pub invalidated: bool,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union UndoData {
    pub splice: Splice,
    pub movement: Move,
    pub savepos: SavePos,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct UndoObject {
    pub kind: i32,
    pub data: UndoData,
}
/// `offsetof(buf_T, b_extmark_ns)`
pub const NAMESPACE: usize = 12600;
