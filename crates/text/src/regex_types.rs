//! Shared regex ABI types (`Prog`) for L3 `reovim-text` (`R1a`).

use core::ffi::c_void;
pub use reovim_base::Position;

#[repr(C)]
pub struct Prog {
    pub engine: *mut c_void,
    pub flags: u32,
    pub engine_number: u32,
    pub re_flags: u32,
    pub in_use: bool,
}

#[repr(C)]
pub struct Match {
    pub prog: *mut Prog,
    pub start: [*mut u8; 10],
    pub end: [*mut u8; 10],
    pub col: i32,
    pub ic: bool,
}

impl Match {
    #[inline]
    pub const fn for_prog(prog: *mut Prog, ic: bool) -> Self {
        Self {
            prog,
            start: [core::ptr::null_mut(); 10],
            end: [core::ptr::null_mut(); 10],
            col: 0,
            ic,
        }
    }

    /// Length of the text of capture group `n`, which begins at `start[n]`, or `None` when the
    /// group did not take part in the match. `rest` measures from a group's start to its line end.
    pub fn group_len(&self, n: usize, rest: impl FnOnce(*const u8) -> usize) -> Option<usize> {
        let (start, end) = (self.start[n], self.end[n]);
        (!start.is_null() && !end.is_null())
            .then(|| group_len(start.addr(), end.addr(), || rest(start)))
    }
}

/// Length of the capture group `start..end`, both offsets in one line.
///
/// A group inside a look-around can end before it starts (`\(\w\@<!\)\@=`). Its text then runs
/// from its start to the end of the line, as in nvim; `rest` gives that length.
pub fn group_len(start: usize, end: usize, rest: impl FnOnce() -> usize) -> usize {
    end.checked_sub(start).unwrap_or_else(rest)
}

impl Default for Match {
    #[inline]
    fn default() -> Self {
        Self::for_prog(core::ptr::null_mut(), false)
    }
}
