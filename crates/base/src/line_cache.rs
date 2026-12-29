//! `b_ml` of a buffer: the state of its lines (`memline_T`).

use core::cell::Cell;
use core::mem::{offset_of, size_of};

use crate::records::Blank;

/// What a buffer record holds for the storage crate, which gives these bytes their types.
#[repr(C)]
pub struct Lines {
    /// `ml_line_count`
    count: Cell<i32>,
    /// `ml_mfp`: null while the buffer is not loaded.
    file: Cell<usize>,
    stack: Cell<[usize; 2]>,
    flags: Cell<i32>,
    text_length: Cell<i32>,
    /// `ml_line_lnum`
    number: Cell<i32>,
    rest: Cell<[usize; 8]>,
}

const _: () = assert!(
    size_of::<Lines>() == 112 && offset_of!(Lines, count) == 0 && offset_of!(Lines, number) == 40
);

/// `ML_EMPTY`
const NO_LINES: i32 = 1;
/// `ML_LINE_DIRTY`
const LINE_DIRTY: i32 = 2;

impl Blank for Lines {
    fn new_blank() -> Self {
        Self {
            count: Cell::new(0),
            file: Cell::new(0),
            stack: Cell::new([0; 2]),
            flags: Cell::new(0),
            text_length: Cell::new(0),
            number: Cell::new(0),
            rest: Cell::new([0; 8]),
        }
    }

    fn blank(&self) {
        self.count.set(0);
        self.file.set(0);
        self.stack.set([0; 2]);
        self.flags.set(0);
        self.text_length.set(0);
        self.number.set(0);
        self.rest.set([0; 8]);
    }
}

impl Lines {
    /// `ml_line_count`: 1 also for a buffer without lines, 0 for one that is not loaded.
    #[inline(always)]
    pub fn count(&self) -> i32 {
        self.count.get()
    }

    /// The line whose text is cached, 0 without one.
    #[inline(always)]
    pub fn number(&self) -> i32 {
        self.number.get()
    }

    #[inline(always)]
    pub fn is_loaded(&self) -> bool {
        self.file.get() != 0
    }

    #[inline(always)]
    pub fn has_no_lines(&self) -> bool {
        self.flags.get() & NO_LINES != 0
    }

    /// Whether the cached line was changed and is not in its block yet.
    #[inline(always)]
    pub fn cached_line_changed(&self) -> bool {
        self.flags.get() & LINE_DIRTY != 0
    }
}
