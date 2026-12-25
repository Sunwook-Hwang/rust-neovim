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
use core::cell::Cell;
use core::ffi::{CStr, c_void};
use core::ptr;

// HIST_COUNT
const HIST_COUNT: usize = 5;

use crate::startup::globals_retired::{Columns, IObuff};

/// Thread-local runtime state for command-line history tables (0 `SyncCell`s in `cmdhist_retired.rs`).
struct CmdhistRuntimeState {
    tables: [Cell<*mut HistoryEntry>; HIST_COUNT],
    indices: [Cell<i32>; HIST_COUNT],
    numbers: [Cell<i32>; HIST_COUNT],
    length: Cell<i32>,
    last_maptick: Cell<i32>,
}

impl CmdhistRuntimeState {
    const fn new() -> Self {
        Self {
            tables: [const { Cell::new(ptr::null_mut()) }; HIST_COUNT],
            indices: [const { Cell::new(-1) }; HIST_COUNT],
            numbers: [const { Cell::new(0) }; HIST_COUNT],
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

#[cfg(test)]
mod cmdhist_retired_safe_tests {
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

        let state = super::CmdhistRuntimeState::new();
        assert!(state.tables.iter().all(|p| p.get().is_null()));
        assert!(state.indices.iter().all(|i| i.get() == -1));
        assert!(state.numbers.iter().all(|n| n.get() == 0));
        assert_eq!(state.length.get(), 0);
        assert_eq!(state.last_maptick.get(), -1);
        assert!(!super::input_hf::index_ptr(0).is_null());
        assert!(!super::input_hf::number_ptr(0).is_null());
    }
}

#[allow(unused_unsafe, dead_code)]
pub mod input_hf {
    use super::*;
    #[inline(always)]
    pub(crate) fn table(index: usize) -> *mut HistoryEntry {
        CMDHIST_STATE.with(|s| s.tables[index].get())
    }
    #[inline(always)]
    pub(crate) fn set_table(index: usize, entry: *mut HistoryEntry) {
        CMDHIST_STATE.with(|s| s.tables[index].set(entry));
    }
    #[inline(always)]
    pub(crate) fn index(index: usize) -> i32 {
        CMDHIST_STATE.with(|s| s.indices[index].get())
    }
    #[inline(always)]
    pub(crate) fn set_index(index: usize, value: i32) {
        CMDHIST_STATE.with(|s| s.indices[index].set(value));
    }
    #[inline(always)]
    pub(crate) fn index_ptr(index: usize) -> *mut i32 {
        CMDHIST_STATE.with(|s| s.indices[index].as_ptr())
    }
    #[inline(always)]
    pub(crate) fn number_ptr(index: usize) -> *mut i32 {
        CMDHIST_STATE.with(|s| s.numbers[index].as_ptr())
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
    pub(crate) fn last_mapping_tick() -> i32 {
        CMDHIST_STATE.with(|s| s.last_maptick.get())
    }
    #[inline(always)]
    pub(crate) fn set_last_mapping_tick(tick: i32) {
        CMDHIST_STATE.with(|s| s.last_maptick.set(tick));
    }
    #[inline(always)]
    pub(crate) fn history_name(index: usize) -> Option<&'static CStr> {
        HISTORY_NAMES.get(index).copied()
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
    pub(crate) fn trailing_error() -> &'static CStr {
        reovim_base::errors::E_TRAILING_ARG
    }
    #[inline(always)]
    pub(crate) fn large_value_error() -> &'static CStr {
        reovim_base::errors::E_VAL_TOO_LARGE
    }
}

macro_rules! entry {
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, safe $body:expr) => {
        entry!(@emit [] $c, $name, ($($arg: $ty),*) -> $ret, $body);
    };
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        entry!(@emit [unsafe] $c, $name, ($($arg: $ty),*) -> $ret, {
            // SAFETY: Caller upholds the C entry-point contract of the retired `cmdhist.c`.
            unsafe { $body }
        });
    };
    (@emit [$($uns:tt)*] $c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `cmdhist.c`; same contract as the C function.
        #[unsafe(export_name = $c)]
        pub $($uns)* extern "C-unwind" fn $name($($arg: $ty),*) -> $ret {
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
entry!("get_history_arg", entry_get_history_arg, (xp: &reovim_base::expand::Expand, idx: i32) -> *mut u8,
    safe reovim_get_history_arg(xp, idx));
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
entry!("ex_history", entry_ex_history, (eap: *mut crate::value::abi_types::Exarg) -> (), reovim_ex_history(eap.cast()));
entry!("hist_iter", entry_hist_iter,
    (iter: *const c_void, kind: u8, zero: bool, hist: *mut HistoryEntry) -> *const c_void,
    reovim_hist_iter(iter, kind, zero, hist));
entry!("hist_get_array", entry_hist_get_array,
    (kind: u8, new_hisidx: *mut *mut i32, new_hisnum: *mut *mut i32) -> *mut HistoryEntry,
    reovim_hist_get_array(kind, new_hisidx, new_hisnum));
