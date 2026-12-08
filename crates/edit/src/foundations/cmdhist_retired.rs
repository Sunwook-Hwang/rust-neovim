//! Retired `cmdhist.c` (REOVIM_RUST_CORE): its C entry points, the file-scope history
//! tables and the `reovim_input_host` table now live here. Every scalar is the value of
//! the original C initializer and every pointer names the same object or function
//! (checked by `tests/core_retired_state_cmdhist_debugger_verify.py`).
#![allow(non_upper_case_globals)]
use crate::input::{
    HistoryEntry, HistoryFunctionData, reovim_add_to_history, reovim_clr_history,
    reovim_ex_history, reovim_f_histadd, reovim_f_histdel, reovim_f_histget, reovim_f_histnr,
    reovim_get_history_arg, reovim_hist_char2type, reovim_hist_get_array, reovim_hist_iter,
    reovim_history_index_pointer, reovim_history_length, reovim_history_number_pointer,
    reovim_history_set_table, reovim_history_table, reovim_init_history,
};
use crate::value::Value;
use core::cell::{Cell, UnsafeCell};
use core::ffi::{CStr, c_void};
use core::ptr;

// IOSIZE
const IOSIZE: usize = 1024 + 1;
// HIST_COUNT
const HIST_COUNT: usize = 5;

use crate::startup::globals_retired::{
    Columns, IObuff, cmdmod, e_trailing_arg, e_val_too_large, got_int, p_hi,
};

/// Thread-local runtime state for command-line history tables (0 `SyncCell`s in `cmdhist_retired.rs`).
struct CmdhistRuntimeState {
    tables: UnsafeCell<[*mut HistoryEntry; HIST_COUNT]>,
    indices: UnsafeCell<[i32; HIST_COUNT]>,
    numbers: UnsafeCell<[i32; HIST_COUNT]>,
    length: Cell<i32>,
    last_maptick: Cell<i32>,
}

impl CmdhistRuntimeState {
    const fn new() -> Self {
        Self {
            tables: UnsafeCell::new([ptr::null_mut(); HIST_COUNT]),
            indices: UnsafeCell::new([-1; HIST_COUNT]),
            numbers: UnsafeCell::new([0; HIST_COUNT]),
            length: Cell::new(0),
            last_maptick: Cell::new(-1),
        }
    }
}

thread_local! {
    static CMDHIST_STATE: CmdhistRuntimeState = const { CmdhistRuntimeState::new() };
}

/// Immutable history kind names used by `:history` and `hist*()` builtins.
const HISTORY_NAMES: [&CStr; HIST_COUNT] = [c"cmd", c"search", c"expr", c"input", c"debug"];

/// Pure Safe Rust formatter for `reovim_input_history_row` (`"%c%6d  "`).
fn format_history_row_into(out: &mut [u8], marker: u8, number: i32) -> usize {
    if out.is_empty() {
        return 0;
    }
    let mut pos = 0usize;
    let limit = out.len() - 1;
    if pos < limit {
        out[pos] = marker;
        pos += 1;
    }
    let mut num_buf = [0u8; 32];
    let n = crate::message::format_into_stack_buf(&mut num_buf, format_args!("{number:>6}  "));
    let copy_len = n.min(limit.saturating_sub(pos));
    out[pos..pos + copy_len].copy_from_slice(&num_buf[..copy_len]);
    pos += copy_len;
    out[pos] = 0;
    pos
}

/// `reovim_input_history_row`: zero-alloc Safe Rust equivalent of `snprintf(IObuff, IOSIZE, "%c%6d  ", marker, number)`.
pub unsafe extern "C" fn reovim_input_native_history_row(marker: i32, number: i32) -> i32 {
    // SAFETY: `IObuff` has `IOSIZE` writable bytes on the main editor thread.
    unsafe {
        let out = core::slice::from_raw_parts_mut(IObuff.get().cast::<u8>(), IOSIZE);
        format_history_row_into(out, marker as u8, number) as i32
    }
}

#[cfg(test)]
mod cmdhist_retired_safe_tests {
    use super::format_history_row_into;

    #[test]
    fn formats_history_row_matching_c_field_width() {
        let mut buf = [0xAAu8; 32];
        let n = format_history_row_into(&mut buf, b'>', 42);
        assert_eq!(&buf[..n], b">    42  ");
        assert_eq!(buf[n], 0);

        let n2 = format_history_row_into(&mut buf, b' ', 1_234_567);
        assert_eq!(&buf[..n2], b" 1234567  ");
        assert_eq!(buf[n2], 0);

        let mut tiny = [0xAAu8; 5];
        let n3 = format_history_row_into(&mut tiny, b'>', 7);
        assert_eq!(n3, 4);
        assert_eq!(&tiny[..5], b">   \0");
    }

    #[test]
    fn safe_history_state_accessors_roundtrip() {
        let prev_len = super::input_hf::length();
        let prev_tick = super::input_hf::last_mapping_tick();
        super::input_hf::set_length(42);
        super::input_hf::set_last_mapping_tick(99);
        assert_eq!(super::input_hf::length(), 42);
        assert_eq!(super::input_hf::last_mapping_tick(), 99);
        super::input_hf::set_length(prev_len);
        super::input_hf::set_last_mapping_tick(prev_tick);

        assert_eq!(super::input_hf::history_name(0), Some(c"cmd"));
        assert_eq!(super::input_hf::history_name(4), Some(c"debug"));
        assert_eq!(super::input_hf::history_name(5), None);

        let mut state = super::CmdhistRuntimeState::new();
        assert!(state.tables.get_mut().iter().all(|p| p.is_null()));
        assert_eq!(*state.indices.get_mut(), [-1; super::HIST_COUNT]);
        assert_eq!(*state.numbers.get_mut(), [0; super::HIST_COUNT]);
        assert_eq!(state.length.get(), 0);
        assert_eq!(state.last_maptick.get(), -1);
    }
}

#[allow(unused_unsafe, dead_code)]
pub mod input_hf {
    use super::*;
    #[inline(always)]
    pub(crate) fn history() -> *mut *mut HistoryEntry {
        CMDHIST_STATE.with(|s| s.tables.get().cast())
    }
    #[inline(always)]
    pub(crate) fn indices() -> *mut i32 {
        CMDHIST_STATE.with(|s| s.indices.get().cast())
    }
    #[inline(always)]
    pub(crate) fn numbers() -> *mut i32 {
        CMDHIST_STATE.with(|s| s.numbers.get().cast())
    }
    #[inline(always)]
    pub(crate) fn length() -> i32 {
        CMDHIST_STATE.with(|s| s.length.get())
    }
    #[inline(always)]
    pub(crate) fn set_length(len: i32) {
        CMDHIST_STATE.with(|s| s.length.set(len));
    }
    #[inline(always)]
    pub(crate) fn option_length() -> *const i64 {
        p_hi.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn last_mapping_tick() -> i32 {
        CMDHIST_STATE.with(|s| s.last_maptick.get())
    }
    #[inline(always)]
    pub(crate) fn set_last_mapping_tick(tick: i32) {
        CMDHIST_STATE.with(|s| s.last_maptick.set(tick));
    }
    #[inline(always)]
    pub(crate) fn command_flags() -> *const i32 {
        cmdmod.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn history_name(index: usize) -> Option<&'static CStr> {
        HISTORY_NAMES.get(index).copied()
    }
    #[inline(always)]
    pub(crate) fn interrupted() -> *const bool {
        got_int.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn columns() -> *const i32 {
        Columns.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn io_buffer() -> *mut u8 {
        IObuff.get().cast()
    }
    #[inline(always)]
    pub(crate) fn zero_history_message() -> *const u8 {
        c"'history' option is zero".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn trailing_error() -> *const u8 {
        (&raw const e_trailing_arg).cast()
    }
    #[inline(always)]
    pub(crate) fn large_value_error() -> *const u8 {
        (&raw const e_val_too_large).cast()
    }
}

macro_rules! entry {
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, safe $body:expr) => {
        entry!(@emit $c, $name, ($($arg: $ty),*) -> $ret, $body);
    };
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        entry!(@emit $c, $name, ($($arg: $ty),*) -> $ret, {
            // SAFETY: Caller upholds the C entry-point contract of the retired `cmdhist.c`.
            unsafe { $body }
        });
    };
    (@emit $c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `cmdhist.c`; same contract as the C function.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            $body
        }
    };
}
entry!("get_hislen", entry_get_hislen, () -> i32, safe reovim_history_length());
entry!("get_histentry", entry_get_histentry, (kind: i32) -> *mut HistoryEntry, safe reovim_history_table(kind));
entry!("set_histentry", entry_set_histentry, (kind: i32, entry: *mut HistoryEntry) -> (),
    reovim_history_set_table(kind, entry));
entry!("get_hisidx", entry_get_hisidx, (kind: i32) -> *mut i32, safe reovim_history_index_pointer(kind));
entry!("get_hisnum", entry_get_hisnum, (kind: i32) -> *mut i32, safe reovim_history_number_pointer(kind));
entry!("hist_char2type", entry_hist_char2type, (c: i32) -> i32, safe reovim_hist_char2type(c));
entry!("get_history_arg", entry_get_history_arg, (xp: *mut c_void, idx: i32) -> *mut u8,
    reovim_get_history_arg(xp, idx));
entry!("init_history", entry_init_history, () -> (), safe reovim_init_history());
entry!("add_to_history", entry_add_to_history,
    (kind: i32, text: *const u8, length: usize, in_map: bool, sep: i32) -> (),
    reovim_add_to_history(kind, text, length, in_map, sep));
entry!("clr_history", entry_clr_history, (kind: i32) -> i32, safe reovim_clr_history(kind));
entry!("f_histadd", entry_f_histadd, (argvars: *mut Value, rettv: *mut Value, fptr: HistoryFunctionData) -> (),
    reovim_f_histadd(argvars, rettv, fptr));
entry!("f_histdel", entry_f_histdel, (argvars: *mut Value, rettv: *mut Value, fptr: HistoryFunctionData) -> (),
    reovim_f_histdel(argvars, rettv, fptr));
entry!("f_histget", entry_f_histget, (argvars: *mut Value, rettv: *mut Value, fptr: HistoryFunctionData) -> (),
    reovim_f_histget(argvars, rettv, fptr));
entry!("f_histnr", entry_f_histnr, (argvars: *mut Value, rettv: *mut Value, fptr: HistoryFunctionData) -> (),
    reovim_f_histnr(argvars, rettv, fptr));
entry!("ex_history", entry_ex_history, (eap: *mut c_void) -> (), reovim_ex_history(eap));
entry!("hist_iter", entry_hist_iter,
    (iter: *const c_void, kind: u8, zero: bool, hist: *mut HistoryEntry) -> *const c_void,
    reovim_hist_iter(iter, kind, zero, hist));
entry!("hist_get_array", entry_hist_get_array,
    (kind: u8, new_hisidx: *mut *mut i32, new_hisnum: *mut *mut i32) -> *mut HistoryEntry,
    reovim_hist_get_array(kind, new_hisidx, new_hisnum));
