//! Syntax state uses native storage and preserves state transitions across callbacks.
use crate::garray::{self, GArray};
use crate::hashtab::HashTable;
use crate::regex::{ExtMatch, Pos};
use core::cell::{Cell, UnsafeCell};
use core::ffi::c_void;
use core::mem;
use core::ptr;
/// `offsetof(buf_T, b_mod_xlines)`.
pub const BUF_MOD_XLINES: usize = 284;
/// `offsetof(expand_T, xp_buf)`.
pub(crate) const XP_BUF: usize = 120;
/// `sizeof(((expand_T *)0)->xp_buf)`.
pub(crate) const XP_BUF_LEN: usize = 256;

#[allow(unused)]
pub(crate) mod syn_hf {
    use super::*;

    #[inline(always)]
    pub(crate) fn syn_tm() -> *mut u64 {
        SYN_TM.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_syn_tm(value: *mut u64) {
        SYN_TM.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn current_syn_inc_tag() -> i32 {
        CURRENT_SYN_INC_TAG.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_current_syn_inc_tag(value: i32) {
        CURRENT_SYN_INC_TAG.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn running_syn_inc_tag() -> i32 {
        RUNNING_SYN_INC_TAG.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_running_syn_inc_tag(value: i32) {
        RUNNING_SYN_INC_TAG.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn syn_time_on() -> bool {
        SYN_TIME_ON.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_syn_time_on(value: bool) {
        SYN_TIME_ON.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn did_syntax_onoff() -> bool {
        DID_SYNTAX_ONOFF.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_did_syntax_onoff(value: bool) {
        DID_SYNTAX_ONOFF.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn display_tick() -> *const u64 {
        globals_retired::display_tick.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn rows() -> *const i32 {
        globals_retired::Rows.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn empty_option() -> *mut u8 {
        ptr::null_mut()
    }
    #[inline(always)]
    pub(crate) fn changedtick() -> i64 {
        REOVIM_SYNTAX_CHANGEDTICK.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_changedtick(value: i64) {
        REOVIM_SYNTAX_CHANGEDTICK.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn curwin() -> *mut *mut c_void {
        globals_retired::curwin.get().cast()
    }
    #[inline(always)]
    pub(crate) fn curbuf() -> *mut *mut c_void {
        globals_retired::curbuf.get().cast()
    }
    #[inline(always)]
    pub(crate) fn first_win() -> *mut *mut c_void {
        globals_retired::firstwin.get().cast()
    }
    #[inline(always)]
    pub(crate) fn got_int() -> *const bool {
        globals_retired::got_int.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn depth() -> i32 {
        REOVIM_SYNTAX_DEPTH.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_depth(value: i32) {
        REOVIM_SYNTAX_DEPTH.with(|c| c.set(value));
    }
    #[inline(always)]
    pub fn hash_removed() -> *const u8 {
        &raw const super::hash_removed
    }
    #[inline(always)]
    pub(crate) fn last_matchgroup() -> i32 {
        LAST_MATCHGROUP.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_last_matchgroup(value: i32) {
        LAST_MATCHGROUP.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn columns() -> *const i32 {
        globals_retired::Columns.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn syntax_fname() -> *const u8 {
        c"$VIMRUNTIME/syntax/%s.vim".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn syn_cmdlinep() -> *mut *mut u8 {
        SYN_CMDLINEP.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_syn_cmdlinep(value: *mut *mut u8) {
        SYN_CMDLINEP.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn expand_what() -> i32 {
        EXPAND_WHAT.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_expand_what(value: i32) {
        EXPAND_WHAT.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn include_default() -> *mut i32 {
        ptr::null_mut()
    }
    #[inline(always)]
    pub(crate) fn cpo() -> *mut *mut u8 {
        globals_retired::p_cpo.get().cast()
    }
    #[inline(always)]
    pub(crate) fn try_next_column() -> bool {
        REOVIM_SYNTAX_TRY_NEXT_COLUMN.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_try_next_column(value: bool) {
        REOVIM_SYNTAX_TRY_NEXT_COLUMN.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) const fn buf_mod_xlines() -> usize {
        BUF_MOD_XLINES
    }
    #[inline(always)]
    pub(crate) const fn xp_buf() -> usize {
        XP_BUF
    }
    #[inline(always)]
    pub(crate) const fn xp_buf_len() -> usize {
        XP_BUF_LEN
    }
    #[inline(always)]
    pub(crate) fn runtime_state() -> *mut SynRuntime {
        REOVIM_SYNTAX_STATE.with(UnsafeCell::get)
    }

    #[inline(always)]
    pub(crate) const fn block_isk() -> usize {
        1160
    }
    #[inline(always)]
    pub(crate) const fn block_chartab() -> usize {
        1128
    }
    #[inline(always)]
    pub(crate) const fn win_s() -> usize {
        16
    }
    #[inline(always)]
    pub(crate) const fn win_buffer() -> usize {
        8
    }
    #[inline(always)]
    pub(crate) const fn win_next() -> usize {
        112
    }
    #[inline(always)]
    pub(crate) const fn win_fdn() -> usize {
        912
    }
    #[inline(always)]
    pub(crate) const fn buf_chartab() -> usize {
        5592
    }
    #[inline(always)]
    pub(crate) const fn buf_lines() -> usize {
        8
    }
    #[inline(always)]
    pub(crate) const fn buf_smc() -> usize {
        10680
    }
    #[inline(always)]
    pub(crate) const fn buf_mod_top() -> usize {
        276
    }
    #[inline(always)]
    pub(crate) const fn buf_mod_bot() -> usize {
        280
    }
    #[inline(always)]
    pub(crate) const fn buf_s() -> usize {
        11264
    }
    #[inline(always)]
    pub(crate) const fn buf_changedtick() -> usize {
        224
    }
    #[inline(always)]
    pub(crate) const fn win_cursor() -> usize {
        136
    }
    #[inline(always)]
    pub(crate) const fn ex_arg() -> usize {
        0
    }
    #[inline(always)]
    pub(crate) const fn ex_skip() -> usize {
        72
    }
    #[inline(always)]
    pub(crate) const fn ex_nextcmd() -> usize {
        32
    }
    #[inline(always)]
    pub(crate) const fn buf_isk() -> usize {
        10448
    }
    #[inline(always)]
    pub(crate) const fn directory_highlight() -> i32 {
        5
    }
    #[inline(always)]
    pub(crate) const fn ex_cmdlinep() -> usize {
        48
    }
    #[inline(always)]
    pub(crate) const fn block_size() -> usize {
        1168
    }
    #[inline(always)]
    pub(crate) const fn win_spell() -> usize {
        1036
    }
    #[inline(always)]
    pub(crate) const fn block_spc() -> usize {
        1080
    }
    #[inline(always)]
    pub(crate) const fn block_spf() -> usize {
        1096
    }
    #[inline(always)]
    pub(crate) const fn block_spl() -> usize {
        1104
    }
    #[inline(always)]
    pub(crate) const fn block_spo() -> usize {
        1112
    }
    #[inline(always)]
    pub(crate) const fn xp_context() -> usize {
        8
    }
    #[inline(always)]
    pub(crate) const fn xp_pattern() -> usize {
        0
    }
    #[inline(always)]
    pub(crate) const fn expand_syntax() -> i32 {
        12
    }
    #[inline(always)]
    pub(crate) const fn expand_highlight() -> i32 {
        13
    }
    #[inline(always)]
    pub(crate) const fn expand_nothing() -> i32 {
        0
    }
    #[inline(always)]
    pub(crate) const fn ex_argt() -> usize {
        68
    }
    pub(crate) use crate::fold::reovim_fold_method_syntax as fold_syntax;
    pub(crate) use crate::fold::reovim_fold_update_all as fold_update;
    pub(crate) use crate::os_time::reovim_os_hrtime as clock;
    pub(crate) use crate::storage::memline::reovim_ml_get_buf as line;
    pub(crate) use crate::storage::memline::reovim_ml_get_length as line_len;
    pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck as poll;
    #[inline]
    pub(crate) unsafe fn advance(p: *const u8) -> i32 {
        // SAFETY: `advance` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            if *p == 0 {
                return 0;
            }
            if *p < 0x80 && *p.add(1) < 0x80 && !(*p == b'\r' && *p.add(1) == b'\n') {
                return 1;
            }
            crate::grapheme::reovim_cluster_len(
                p,
                0,
                false,
                utf8proc_grapheme_break_stateful,
                crate::value::mbyte::arabic_shaping(),
            )
        }
    }
    pub(crate) use crate::allocation::reovim_xstrnsave as strndup;
    pub(crate) use crate::hashtab::reovim_hash_add_item_full as hash_add;
    pub(crate) use crate::hashtab::reovim_hash_clear as hash_clear;
    pub(crate) use crate::hashtab::reovim_hash_remove_full as hash_remove;
    pub(crate) use crate::hashtab::reovim_hash_unlock_full as hash_unlock;
    pub(crate) use crate::message::reovim_msg_advance as advance_col;
    pub(crate) use crate::message::reovim_msg_outnum as outnum;
    pub(crate) use crate::message::reovim_msg_outtrans as msg_outtrans;
    pub(crate) use crate::message::reovim_msg_outtrans_len as msg_outtrans_len;
    pub(crate) use crate::message::reovim_msg_putchar as putchar;
    pub(crate) use crate::message::reovim_msg_puts as puts;
    pub(crate) use crate::message::reovim_msg_puts_hl as puts_hl;
    pub(crate) use crate::message::reovim_msg_puts_title as title;
    pub(crate) use crate::options::reovim_clear_string_option as clear_option;
    pub(crate) use crate::regex::boundaries::reovim_regex_free_program as regfree;
    pub(crate) use crate::text::reovim_save_upper as save_upper;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_t_vim_iswordp_buf as word;
    pub(crate) use crate::value::mbyte::reovim_utf_head_off as head_off;
    pub(crate) use crate::value::typval_retired::reovim_value_translate as translate;
    pub(crate) use reovim_expr::value::expression::text::reovim_str_foldcase as foldcase;
    #[inline]
    pub(crate) unsafe fn error(kind: i32, s: *const u8) {
        // SAFETY: `error` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            match kind {
                0 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E390: Illegal argument: %s".as_ptr().cast(),
                    s,
                ),
                1 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E391: No such syntax cluster: %s".as_ptr().cast(),
                    s,
                ),
                2 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E392: No such syntax cluster: %s".as_ptr().cast(),
                    s,
                ),
                3 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E28: No such highlight group name: %s".as_ptr().cast(),
                    s,
                ),
                4 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E410: Invalid :syntax subcommand: %s".as_ptr().cast(),
                    s,
                ),
                5 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E475: Invalid argument: %s".as_ptr().cast(),
                    s,
                ),
                6 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E484: Can't open file %s".as_ptr().cast(),
                    s,
                ),
                7 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E401: Pattern delimiter not found: %s".as_ptr().cast(),
                    s,
                ),
                8 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E402: Garbage after pattern: %s".as_ptr().cast(),
                    s,
                ),
                9 => (crate::value::typval_retired::reovim_value_message)(
                    c"E395: Contains argument not accepted here".as_ptr().cast(),
                ),
                10 => (crate::value::typval_retired::reovim_value_message)(
                    c"E844: Invalid cchar value".as_ptr().cast(),
                ),
                11 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E394: Didn't find region item for %s".as_ptr().cast(),
                    s,
                ),
                12 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E405: Missing equal sign: %s".as_ptr().cast(),
                    s,
                ),
                13 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E406: Empty argument: %s".as_ptr().cast(),
                    s,
                ),
                14 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E407: %s not allowed here".as_ptr().cast(),
                    s,
                ),
                15 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E408: %s must be first in contains list".as_ptr().cast(),
                    s,
                ),
                16 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E409: Unknown group name: %s".as_ptr().cast(),
                    s,
                ),
                17 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E789: Missing ']': %s".as_ptr().cast(),
                    s,
                ),
                18 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E398: Missing '=': %s".as_ptr().cast(),
                    s,
                ),
                19 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E399: Not enough arguments: syntax region %s"
                        .as_ptr()
                        .cast(),
                    s,
                ),
                20 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E404: Illegal arguments: %s".as_ptr().cast(),
                    s,
                ),
                21 => {
                    crate::message::reovim_msg(s, 0);
                }
                _ => {}
            }
        }
    }
    pub(crate) use crate::allocation::xstrdup as duplicate;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_check_nextcmd as check_nextcmd;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_find_nextcmd as find_nextcmd;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd as command;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_p_do_unlet as unlet;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_t_buf_init_chartab as init_chartab;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_var_value as get_var;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_v_internal_str as set_var;
    pub(crate) use reovim_features::profile::reovim_profile_divide as profile_divide;
    #[inline]
    pub(crate) unsafe fn digits(pp: *mut *mut u8, strict: bool, def: i32) -> i32 {
        // SAFETY: Caller passes a valid NUL-terminated cursor pointer.
        unsafe {
            let slice = core::ffi::CStr::from_ptr((*pp).cast()).to_bytes();
            let (val, consumed) = reovim_base::text::getdigits_i32_bytes(slice, strict, def);
            *pp = (*pp).add(consumed);
            val
        }
    }
    pub(crate) use crate::value::typval_retired::reovim_value_message as plain_error;
    pub(crate) use reovim_state::paths::native::is_absolute as path_absolute;
    #[inline]
    pub(crate) fn printable(c: i32) -> bool {
        // SAFETY: `printable` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            if c < 0x100 {
                c > 0
                    && (*crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab().add(c as usize)
                        & 0x10)
                        != 0
            } else {
                crate::unicode::reovim_isprint(
                    c,
                    crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab(),
                )
            }
        }
    }
    pub(crate) use digits as digits32;
}

macro_rules! export {
 (safe_entry $c_name:literal, $entry:ident, $symbol:ident, $kernel:ident, ($($n:ident:$ty:ty),*)->$ret:ty) => {
 pub fn $symbol($($n:$ty),*)->$ret {
  $kernel($($n),*)
 }
 /// # Safety
 /// Retains Neovim's C syntax.c entry point contract.
 #[unsafe(export_name = $c_name)]
 pub unsafe extern "C" fn $entry($($n:$ty),*)->$ret {
  $kernel($($n),*)
 }
 };
 (entry $c_name:literal, $entry:ident, $symbol:ident, $kernel:ident, ($($n:ident:$ty:ty),*)->$ret:ty) => {
 /// # Safety
 /// The caller supplies native layouts and live pointers following the original C contract.
 pub unsafe extern "C" fn $symbol($($n:$ty),*)->$ret {
  // SAFETY: Caller satisfies the syntax ABI contract for pointer arguments.
  unsafe { $kernel($($n),*) }
 }
 /// # Safety
 /// Retains Neovim's C syntax.c entry point contract.
 #[unsafe(export_name = $c_name)]
 pub unsafe extern "C" fn $entry($($n:$ty),*)->$ret {
  // SAFETY: Caller satisfies Neovim's C `syntax.c` entry point contract.
  unsafe { $kernel($($n),*) }
 }
 };
 (entry_body $c_name:literal, $entry:ident, $symbol:ident, ($($n:ident:$ty:ty),*)->$ret:ty, $body:expr) => {
 /// # Safety
 /// The caller supplies native layouts and live pointers following the original C contract.
 pub unsafe extern "C" fn $symbol($($n:$ty),*)->$ret {
  // SAFETY: Caller satisfies the syntax ABI contract for pointer arguments.
  unsafe { $body }
 }
 /// # Safety
 /// Retains Neovim's C syntax.c entry point contract.
 #[unsafe(export_name = $c_name)]
 pub unsafe extern "C" fn $entry($($n:$ty),*)->$ret {
  // SAFETY: Caller satisfies Neovim's C `syntax.c` entry point contract.
  unsafe { $body }
 }
 };
 (entry_keep_body $c_name:literal, $entry:ident, $symbol:ident, ($($n:ident:$ty:ty),*)->$ret:ty, $body:expr) => {
 /// # Safety
 /// The caller supplies native layouts and live pointers following the original C contract.
 #[unsafe(no_mangle)]
 pub unsafe extern "C" fn $symbol($($n:$ty),*)->$ret {
  // SAFETY: Caller satisfies the syntax ABI contract for pointer arguments.
  unsafe { $body }
 }
 /// # Safety
 /// Retains Neovim's C syntax.c entry point contract.
 #[unsafe(export_name = $c_name)]
 pub unsafe extern "C" fn $entry($($n:$ty),*)->$ret {
  // SAFETY: Caller satisfies Neovim's C `syntax.c` entry point contract.
  unsafe { $body }
 }
 };
}

#[inline]
fn empty_option() -> *mut u8 {
    if syn_hf::empty_option().is_null() {
        crate::options::host::empty()
    } else {
        syn_hf::empty_option()
    }
}
#[inline]
fn include_default_ptr() -> *mut i32 {
    if syn_hf::include_default().is_null() {
        crate::highlight_group::include_default().cast_mut()
    } else {
        syn_hf::include_default()
    }
}
use crate::screen::field;
use crate::screen::load;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SpSyn {
    inc_tag: i32,
    id: i16,
    cont_in_list: *mut i16,
}
impl Default for SpSyn {
    #[inline]
    fn default() -> Self {
        Self {
            inc_tag: 0,
            id: 0,
            cont_in_list: ptr::null_mut(),
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SynTime {
    total: u64,
    slowest: u64,
    count: i32,
    matched: i32,
}
impl SynTime {
    fn clear(&mut self) {
        *self = Self::default();
    }
}

#[inline]
fn empty_regex_match() -> crate::regex::Match {
    crate::regex::Match {
        prog: ptr::null_mut(),
        start: [ptr::null_mut(); 10],
        end: [ptr::null_mut(); 10],
        col: 0,
        ic: false,
    }
}

#[inline]
fn empty_multi_match() -> crate::regex::MultiMatch {
    const ZERO_POS: Pos = Pos { line: 0, col: 0 };
    crate::regex::MultiMatch {
        prog: ptr::null_mut(),
        start: [ZERO_POS; 10],
        end: [ZERO_POS; 10],
        col: 0,
        ic: 0,
        maxcol: 0,
    }
}

#[inline]
fn ascii_alpha_prefix(bytes: &[u8]) -> &[u8] {
    let end = bytes
        .iter()
        .position(|b| !b.is_ascii_alphabetic())
        .unwrap_or(bytes.len());
    &bytes[..end]
}
/// View a `GArray`'s initialized prefix as a shared Rust slice.
/// # Safety
/// `ga.data` must be null (when `ga.len <= 0`) or point to at least `ga.len` initialized `T`s.
unsafe fn ga_slice<T>(ga: &GArray) -> &[T] {
    if ga.data.is_null() || ga.len <= 0 {
        return &[];
    }
    // SAFETY: Caller guarantees `ga.data` holds `ga.len` initialized `T` values.
    unsafe { core::slice::from_raw_parts(ga.data.cast::<T>(), ga.len as usize) }
}
/// View a `GArray`'s initialized prefix as a mutable Rust slice.
/// # Safety
/// `ga.data` must be null (when `ga.len <= 0`) or point to at least `ga.len` initialized `T`s
/// with exclusive access.
unsafe fn ga_slice_mut<T>(ga: &mut GArray) -> &mut [T] {
    if ga.data.is_null() || ga.len <= 0 {
        return &mut [];
    }
    // SAFETY: Caller guarantees exclusive access to `ga.len` initialized `T` values.
    unsafe { core::slice::from_raw_parts_mut(ga.data.cast::<T>(), ga.len as usize) }
}
/// Grow a `GArray` by `add` zero-initialized elements, advance `ga.len`, and return the
/// starting index of the newly initialized tail.
///
/// Enforces the invariant that `ga.data[0..ga.len]` is always initialized and in-bounds
/// before any `ga_slice` / `ga_slice_mut` view is formed.
///
/// # Safety
/// `ga` must be a valid `GArray` whose element type is `T` (all-zeros valid for `T`) with
/// `ga.itemsize as usize == core::mem::size_of::<T>()`, and `add >= 0`.
unsafe fn ga_extend_zeroed<T>(ga: &mut GArray, add: i32) -> usize {
    let old_len = ga.len.max(0) as usize;
    if add <= 0 {
        return old_len;
    }
    // SAFETY: Caller guarantees `ga` is a valid `GArray` for zero-initializable `T`.
    unsafe {
        garray::grow(ga, add);
        ptr::write_bytes(ga.data.cast::<T>().add(old_len), 0, add as usize);
        ga.len = old_len as i32 + add;
    }
    old_len
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SynPattern {
    kind: u8,
    syncing: bool,
    match_id: i16,
    off_flags: i16,
    offsets: [i32; 7],
    flags: i32,
    cchar: i32,
    ic: i32,
    sync_idx: i32,
    line_id: i32,
    start_col: i32,
    cont_list: *mut i16,
    next_list: *mut i16,
    syn: SpSyn,
    pattern: *mut u8,
    prog: *mut c_void,
    time: SynTime,
}
impl Default for SynPattern {
    #[inline]
    fn default() -> Self {
        Self {
            kind: 0,
            syncing: false,
            match_id: 0,
            off_flags: 0,
            offsets: [0; 7],
            flags: 0,
            cchar: 0,
            ic: 0,
            sync_idx: 0,
            line_id: 0,
            start_col: 0,
            cont_list: ptr::null_mut(),
            next_list: ptr::null_mut(),
            syn: SpSyn::default(),
            pattern: ptr::null_mut(),
            prog: ptr::null_mut(),
            time: SynTime::default(),
        }
    }
}
#[repr(C)]
pub struct SynBlock {
    keywords: HashTable,
    keywords_ic: HashTable,
    error: bool,
    slow: bool,
    ic: i32,
    foldlevel: i32,
    spell: i32,
    patterns: GArray,
    clusters: GArray,
    spell_cluster: i32,
    nospell_cluster: i32,
    containedin: i32,
    sync_flags: i32,
    sync_id: i16,
    sync_minlines: i32,
    sync_maxlines: i32,
    sync_linebreaks: i32,
    linecont_pattern: *mut u8,
    linecont_prog: *mut c_void,
    linecont_time: SynTime,
    linecont_ic: i32,
    topgroup: i32,
    conceal: i32,
    folditems: i32,
    state_array: *mut SynState,
    state_len: i32,
    first: *mut SynState,
    firstfree: *mut SynState,
    free_count: i32,
    check_lnum: i32,
    last_tick: u64,
}
impl SynBlock {
    fn is_present(&self) -> bool {
        self.patterns.len != 0
            || self.clusters.len != 0
            || self.keywords.used > 0
            || self.keywords_ic.used > 0
    }
}
#[repr(C)]
pub struct StateItem {
    idx: i32,
    id: i32,
    trans_id: i32,
    match_lnum: i32,
    start_col: i32,
    match_end: Pos,
    highlight_start: Pos,
    highlight_end: Pos,
    end_of_end: Pos,
    end_idx: i32,
    ends: i32,
    attr: i32,
    flags: i32,
    seqnr: i32,
    cchar: i32,
    cont_list: *mut i16,
    next_list: *mut i16,
    extmatch: *mut ExtMatch,
}
impl Default for StateItem {
    fn default() -> Self {
        Self {
            idx: 0,
            id: 0,
            trans_id: 0,
            match_lnum: 0,
            start_col: 0,
            match_end: Pos { line: 0, col: 0 },
            highlight_start: Pos { line: 0, col: 0 },
            highlight_end: Pos { line: 0, col: 0 },
            end_of_end: Pos { line: 0, col: 0 },
            end_idx: 0,
            ends: 0,
            attr: 0,
            flags: 0,
            seqnr: 0,
            cchar: 0,
            cont_list: ptr::null_mut(),
            next_list: ptr::null_mut(),
            extmatch: ptr::null_mut(),
        }
    }
}
#[derive(Clone, Copy)]
struct BufState {
    idx: i32,
    flags: i32,
    seqnr: i32,
    cchar: i32,
    extmatch: *mut ExtMatch,
}
impl Default for BufState {
    fn default() -> Self {
        Self {
            idx: 0,
            flags: 0,
            seqnr: 0,
            cchar: 0,
            extmatch: ptr::null_mut(),
        }
    }
}
const FIXED_SAVED_STATE_CAP: usize = 7;

#[derive(Clone)]
enum StateStorage {
    Inline {
        buf: [BufState; FIXED_SAVED_STATE_CAP],
        len: u8,
    },
    Heap(Vec<BufState>),
}

impl Default for StateStorage {
    fn default() -> Self {
        Self::Inline {
            buf: [BufState::default(); FIXED_SAVED_STATE_CAP],
            len: 0,
        }
    }
}

impl StateStorage {
    fn as_slice(&self) -> &[BufState] {
        match self {
            Self::Inline { buf, len } => &buf[..usize::from(*len)],
            Self::Heap(vec) => vec.as_slice(),
        }
    }

    fn clear(&mut self) {
        *self = Self::default();
    }

    fn replace_from<F>(&mut self, items: &[StateItem], mut ref_extmatch: F)
    where
        F: FnMut(*mut ExtMatch) -> *mut ExtMatch,
    {
        if items.len() <= FIXED_SAVED_STATE_CAP {
            let mut buf = [BufState::default(); FIXED_SAVED_STATE_CAP];
            for (dst, si) in buf.iter_mut().zip(items.iter()) {
                *dst = BufState {
                    idx: si.idx,
                    flags: si.flags,
                    seqnr: si.seqnr,
                    cchar: si.cchar,
                    extmatch: ref_extmatch(si.extmatch),
                };
            }
            *self = Self::Inline {
                buf,
                len: items.len() as u8,
            };
        } else {
            let vec = items
                .iter()
                .map(|si| BufState {
                    idx: si.idx,
                    flags: si.flags,
                    seqnr: si.seqnr,
                    cchar: si.cchar,
                    extmatch: ref_extmatch(si.extmatch),
                })
                .collect();
            *self = Self::Heap(vec);
        }
    }
}

pub struct SynState {
    next: *mut SynState,
    lnum: i32,
    storage: StateStorage,
    next_flags: i32,
    next_list: *mut i16,
    tick: u64,
    change_lnum: i32,
}

impl Default for SynState {
    fn default() -> Self {
        Self {
            next: ptr::null_mut(),
            lnum: 0,
            storage: StateStorage::default(),
            next_flags: 0,
            next_list: ptr::null_mut(),
            tick: 0,
            change_lnum: 0,
        }
    }
}

impl SynState {
    fn saved_slice(&self) -> &[BufState] {
        self.storage.as_slice()
    }
}
const HL_TRANSP: i32 = 0x02;
const HL_ONELINE: i32 = 0x04;
const HL_SYNC: i32 = 0x30;
const HL_MATCH: i32 = 0x40;
const HL_KEEPEND: i32 = 0x400;
const HL_FOLD: i32 = 0x2000;
const HL_EXTEND: i32 = 0x4000;
const HL_MATCHCONT: i32 = 0x8000;
const HL_TRANS_CONT: i32 = 0x10000;
const HL_CONCEAL: i32 = 0x20000;
fn syn_set_timeout(tm: *mut u64) {
    syn_hf::set_syn_tm(tm);
}
export!(safe_entry "syn_set_timeout", entry_syn_set_timeout, reovim_syn_set_timeout, syn_set_timeout,(tm:*mut u64)->());
fn clear_syn_state(p: &mut SynState) {
    // SAFETY: `clear_syn_state` upholds native syntax pointer and host lifetime invariants.
    unsafe {
        for item in p.storage.as_slice() {
            crate::regex::reovim_unref_extmatch(item.extmatch);
        }
        p.storage.clear();
    }
}
fn clear_current_state() {
    // SAFETY: `clear_current_state` upholds native syntax pointer and host lifetime invariants.
    unsafe {
        let rt = &mut *syn_hf::runtime_state();
        for item in &rt.current_state {
            crate::regex::reovim_unref_extmatch(item.extmatch);
        }
        rt.current_state.clear();
    }
}
impl SynRuntime {
    fn invalidate_fields(&mut self) {
        self.current_state_valid = false;
        self.current_next_list = ptr::null_mut();
        self.keepend_level = -1;
        self.next_match_idx = -1;
        self.next_match_end_idx = 0;
        self.current_state_stored = false;
    }

    fn pop_state_bookkeeping(&mut self) {
        self.current_state.pop();
        self.next_match_idx = -1;
        if self.keepend_level >= self.current_state.len() as i32 {
            self.keepend_level = -1;
        }
    }
}
fn invalidate_current_state() {
    // SAFETY: `invalidate_current_state` upholds native syntax pointer and host lifetime invariants.
    unsafe {
        clear_current_state();
        (*syn_hf::runtime_state()).invalidate_fields();
    }
}
fn validate_current_state() {
    // SAFETY: `validate_current_state` upholds native syntax pointer and host lifetime invariants.
    unsafe {
        (*syn_hf::runtime_state()).current_state_valid = true;
    }
}
const CHARTAB_LEN: usize = 32;

/// Pure Safe Rust helper that saves the current 32-byte buffer chartab and installs the
/// syntax block's chartab in its place.
fn swap_chartab(
    buf_chartab: &mut [u8; CHARTAB_LEN],
    block_chartab: &[u8; CHARTAB_LEN],
) -> [u8; CHARTAB_LEN] {
    let saved = *buf_chartab;
    *buf_chartab = *block_chartab;
    saved
}

/// Pure Safe Rust target pool length calculation for `syn_stack_alloc`.
fn syn_stack_target_len(buf_lines: i32, screen_rows: i32) -> i32 {
    ((buf_lines + buf_lines / 2) / 16 + screen_rows * 2).clamp(150, 1000)
}

/// Pure Safe Rust slice shift removing `patterns[index]` and adjusting `HL_SYNC` indices.
/// Returns the new slice length (`patterns.len() - 1`).
/// Pure Safe Rust helper computing the next search column after a syntax `skip` match.
fn advance_skip_column(column: i32, pos_col: i32, match_end_col: i32, line_len: i32) -> i32 {
    if pos_col <= column {
        column + 1
    } else if pos_col <= match_end_col {
        pos_col
    } else {
        match_end_col.max(pos_col.min(line_len))
    }
}

fn remove_pattern_at_slice(patterns: &mut [SynPattern], index: usize) -> usize {
    debug_assert!(index < patterns.len());
    patterns[index..].rotate_left(1);
    let new_len = patterns.len() - 1;
    adjust_sync_indices_on_remove(&mut patterns[..new_len], index as i32);
    new_len
}

/// Pure Safe Rust match-offset base selection for `syn_apply_match_offset`.
/// Returns `(line, col, char_offset)` before line clamping and character stepping.
fn resolve_match_offset_base(
    m: &crate::regex::MultiMatch,
    pat: &SynPattern,
    index: i32,
    extra: i32,
    is_start: bool,
) -> (i32, i32, i32) {
    let bit = if is_start { index + 7 } else { index };
    let use_alt = i32::from(pat.off_flags) & (1 << bit) != 0;
    let offset = pat.offsets[index as usize] + if use_alt { extra } else { 0 };
    if is_start == use_alt {
        (m.end[0].line, m.end[0].col, offset)
    } else {
        (m.start[0].line, m.start[0].col, offset)
    }
}

/// Pure Safe Rust character-offset stepper over a line byte slice for `syn_apply_match_offset`.
fn step_line_by_chars(
    line_len: usize,
    start_col: usize,
    char_offset: i32,
    mut advance_at: impl FnMut(usize) -> usize,
    mut prev_step_at: impl FnMut(usize) -> usize,
) -> usize {
    let mut col = start_col.min(line_len);
    if char_offset > 0 {
        let mut remaining = char_offset;
        while remaining > 0 && col < line_len {
            remaining -= 1;
            let step = advance_at(col).max(1);
            col = (col + step).min(line_len);
        }
    } else if char_offset < 0 {
        let mut remaining = char_offset;
        while remaining < 0 && col > 0 {
            remaining += 1;
            let step = prev_step_at(col).max(1);
            col = col.saturating_sub(step);
        }
    }
    col
}

/// RAII guard that installs the active window's syntax `b_chartab` onto `syn_buf` and restores
/// the previous 32-byte buffer chartab on drop (replacing manual `MaybeUninit<[u8; 32]>` +
/// `save_chartab`/`restore_chartab` raw `ptr::copy` pairs).
struct ChartabGuard {
    saved: Option<[u8; CHARTAB_LEN]>,
}

impl ChartabGuard {
    fn install() -> Self {
        // SAFETY: `syn_block`, `syn_win`, and `syn_buf` are live during active syntax matching.
        unsafe {
            if load::<*mut u8>(
                ((*syn_hf::runtime_state()).syn_block).cast(),
                syn_hf::block_isk(),
            ) == empty_option()
            {
                return Self { saved: None };
            }
            let buf_tab = &mut *field::<[u8; CHARTAB_LEN]>(
                (*syn_hf::runtime_state()).syn_buf,
                syn_hf::buf_chartab(),
            );
            let block = load::<*mut SynBlock>((*syn_hf::runtime_state()).syn_win, syn_hf::win_s());
            let block_tab = &*field::<[u8; CHARTAB_LEN]>(block.cast(), syn_hf::block_chartab());
            Self {
                saved: Some(swap_chartab(buf_tab, block_tab)),
            }
        }
    }
}

impl Drop for ChartabGuard {
    fn drop(&mut self) {
        if let Some(saved) = self.saved {
            // SAFETY: `syn_win` and `syn_buf` remain live until `ChartabGuard` drops.
            unsafe {
                let block =
                    load::<*mut SynBlock>((*syn_hf::runtime_state()).syn_win, syn_hf::win_s());
                if load::<*mut u8>(block.cast(), syn_hf::block_isk()) != empty_option() {
                    let buf_tab = &mut *field::<[u8; CHARTAB_LEN]>(
                        (*syn_hf::runtime_state()).syn_buf,
                        syn_hf::buf_chartab(),
                    );
                    *buf_tab = saved;
                }
            }
        }
    }
}
fn syn_stack_free_block(block: &mut SynBlock) {
    let block: *mut SynBlock = block;
    // SAFETY: `syn_stack_free_block` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        // Always invalidate cached runtime state for `block` (even if `state_array` was not yet
        // allocated) so stale `StateItem.idx` or dangling `syn_block` pointers never survive
        // `:syntax clear`, `:syntax match/region/cluster/sync`, or `reset_synblock`.
        if (*syn_hf::runtime_state()).syn_block == block {
            invalidate_current_state();
            (*syn_hf::runtime_state()).syn_block = ptr::null_mut();
        }
        if (*block).state_array.is_null() {
            return;
        }
        let mut p = (*block).first;
        while !p.is_null() {
            clear_syn_state(&mut *p);
            p = (*p).next;
        }
        drop(Box::from_raw(ptr::slice_from_raw_parts_mut(
            (*block).state_array,
            (*block).state_len as usize,
        )));
        (*block).state_array = ptr::null_mut();
        (*block).first = ptr::null_mut();
        (*block).state_len = 0;
    }
}
fn syn_stack_free_all(block: &mut SynBlock) {
    let block: *mut SynBlock = block;
    // SAFETY: `syn_stack_free_all` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        syn_stack_free_block(&mut *block);
        let mut window = *syn_hf::first_win();
        while !window.is_null() {
            if load::<*mut SynBlock>(window, syn_hf::win_s()) == block
                && syn_hf::fold_syntax(window)
            {
                syn_hf::fold_update(window);
            }
            window = load(window, syn_hf::win_next());
        }
    }
}
export!(entry_body "syn_stack_free_all", entry_syn_stack_free_all, reovim_syn_stack_free_all, (block:*mut SynBlock)->(), syn_stack_free_all(&mut *block));
fn syn_stack_free_entry(block: &mut SynBlock, p: &mut SynState) {
    let block: *mut SynBlock = block;
    let p: *mut SynState = p;
    // SAFETY: `syn_stack_free_entry` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        clear_syn_state(&mut *p);
        (*p).next = (*block).firstfree;
        (*block).firstfree = p;
        (*block).free_count += 1;
    }
}
fn syn_stack_find_entry(lnum: i32) -> *mut SynState {
    // SAFETY: `syn_stack_find_entry` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut previous = ptr::null_mut();
        let mut p = (*(*syn_hf::runtime_state()).syn_block).first;
        while !p.is_null() {
            if (*p).lnum == lnum {
                return p;
            }
            if (*p).lnum > lnum {
                break;
            }
            previous = p;
            p = (*p).next;
        }
        previous
    }
}
/// Pure Safe Rust line-shift calculation for a single `SynState` entry after buffer edits.
/// Returns `None` if the entry falls within the invalidated region and should be freed,
/// or `Some((new_lnum, new_change_lnum))` if it survives.
fn syn_stack_apply_changes_entry(
    lnum: i32,
    mut change_lnum: i32,
    sync_linebreaks: i32,
    mod_top: i32,
    mod_bot: i32,
    mod_xlines: i32,
) -> Option<(i32, i32)> {
    if lnum + sync_linebreaks <= mod_top {
        return Some((lnum, change_lnum));
    }
    let n = lnum + mod_xlines;
    if n <= mod_bot {
        return None;
    }
    if change_lnum != 0 && change_lnum > mod_top {
        if change_lnum + mod_xlines > mod_top {
            change_lnum += mod_xlines;
        } else {
            change_lnum = mod_top;
        }
    }
    if change_lnum == 0 || change_lnum < mod_bot {
        change_lnum = mod_bot;
    }
    Some((n, change_lnum))
}
fn syn_stack_apply_changes_block(
    block: &mut SynBlock,
    buffer: reovim_state::typed_refs::BufferRef,
) {
    let block: *mut SynBlock = block;
    let buffer = buffer.as_ptr();
    // SAFETY: `syn_stack_apply_changes_block` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mod_top = load::<i32>(buffer, syn_hf::buf_mod_top());
        let mod_bot = load::<i32>(buffer, syn_hf::buf_mod_bot());
        let mod_xlines = load::<i32>(buffer, syn_hf::buf_mod_xlines());
        let sync_linebreaks = (*block).sync_linebreaks;
        let mut previous: *mut SynState = ptr::null_mut();
        let mut p = (*block).first;
        while !p.is_null() {
            match syn_stack_apply_changes_entry(
                (*p).lnum,
                (*p).change_lnum,
                sync_linebreaks,
                mod_top,
                mod_bot,
                mod_xlines,
            ) {
                None => {
                    let next = (*p).next;
                    if previous.is_null() {
                        (*block).first = next;
                    } else {
                        (*previous).next = next;
                    }
                    syn_stack_free_entry(&mut *block, &mut *p);
                    p = next;
                    continue;
                }
                Some((new_lnum, new_change_lnum)) => {
                    (*p).lnum = new_lnum;
                    (*p).change_lnum = new_change_lnum;
                }
            }
            previous = p;
            p = (*p).next;
        }
    }
}
fn syn_stack_apply_changes(buffer_ref: reovim_state::typed_refs::BufferRef) {
    let buffer = buffer_ref.as_ptr();
    // SAFETY: `syn_stack_apply_changes` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let block = field::<SynBlock>(buffer, syn_hf::buf_s());
        syn_stack_apply_changes_block(&mut *block, buffer_ref);
        let mut window = *syn_hf::first_win();
        while !window.is_null() {
            if load::<*mut c_void>(window, syn_hf::win_buffer()) == buffer
                && load::<*mut SynBlock>(window, syn_hf::win_s()) != block
            {
                syn_stack_apply_changes_block(
                    &mut *load::<*mut SynBlock>(window, syn_hf::win_s()),
                    buffer_ref,
                );
            }
            window = load(window, syn_hf::win_next());
        }
    }
}
export!(entry_body "syn_stack_apply_changes", entry_syn_stack_apply_changes, reovim_syn_stack_apply_changes, (buffer:*mut c_void)->(), syn_stack_apply_changes(reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)));
fn syn_stack_cleanup() -> bool {
    // SAFETY: `syn_stack_cleanup` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if (*(*syn_hf::runtime_state()).syn_block).first.is_null() {
            return false;
        }
        let distance = if (*(*syn_hf::runtime_state()).syn_block).state_len <= *syn_hf::rows() {
            999999
        } else {
            load::<i32>((*syn_hf::runtime_state()).syn_buf, syn_hf::buf_lines())
                / ((*(*syn_hf::runtime_state()).syn_block).state_len - *syn_hf::rows())
                + 1
        };
        let mut tick = (*(*syn_hf::runtime_state()).syn_block).last_tick;
        let mut above = false;
        let mut previous = (*(*syn_hf::runtime_state()).syn_block).first;
        let mut p = (*previous).next;
        while !p.is_null() {
            if (*previous).lnum + distance > (*p).lnum {
                if (*p).tick > (*(*syn_hf::runtime_state()).syn_block).last_tick {
                    if !above || (*p).tick < tick {
                        tick = (*p).tick;
                    }
                    above = true;
                } else if !above && (*p).tick < tick {
                    tick = (*p).tick;
                }
            }
            previous = p;
            p = (*p).next;
        }
        let mut removed = false;
        previous = (*(*syn_hf::runtime_state()).syn_block).first;
        p = (*previous).next;
        while !p.is_null() {
            if (*p).tick == tick && (*previous).lnum + distance > (*p).lnum {
                (*previous).next = (*p).next;
                syn_stack_free_entry(&mut *(*syn_hf::runtime_state()).syn_block, &mut *p);
                p = previous;
                removed = true;
            }
            previous = p;
            p = (*p).next;
        }
        removed
    }
}
/// Pure Safe Rust intrusive singly-linked chain builder over a `SynState` slice.
fn link_syn_state_chain(mut chain: &mut [SynState]) {
    while let Some((head, tail)) = chain.split_first_mut() {
        head.next = tail.first_mut().map_or(ptr::null_mut(), ptr::from_mut);
        chain = tail;
    }
}

fn syn_stack_alloc() {
    // SAFETY: `syn_stack_alloc` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut len = (load::<i32>((*syn_hf::runtime_state()).syn_buf, syn_hf::buf_lines()) / 16
            + *syn_hf::rows() * 2)
            .clamp(150, 1000);
        if (*(*syn_hf::runtime_state()).syn_block).state_len <= len * 2
            && (*(*syn_hf::runtime_state()).syn_block).state_len >= len
        {
            return;
        }
        len = load::<i32>((*syn_hf::runtime_state()).syn_buf, syn_hf::buf_lines());
        len = syn_stack_target_len(len, *syn_hf::rows());
        if !(*(*syn_hf::runtime_state()).syn_block)
            .state_array
            .is_null()
        {
            while (*(*syn_hf::runtime_state()).syn_block).state_len
                - (*(*syn_hf::runtime_state()).syn_block).free_count
                + 2
                > len
                && syn_stack_cleanup()
            {}
            len = len.max(
                (*(*syn_hf::runtime_state()).syn_block).state_len
                    - (*(*syn_hf::runtime_state()).syn_block).free_count
                    + 2,
            );
        }
        let mut pool = Vec::with_capacity(len as usize);
        pool.resize_with(len as usize, SynState::default);
        let raw_slice = Box::into_raw(pool.into_boxed_slice());
        let slice = &mut *raw_slice;
        let mut count = 0usize;
        let mut source = (*(*syn_hf::runtime_state()).syn_block).first;
        if !(*(*syn_hf::runtime_state()).syn_block)
            .state_array
            .is_null()
        {
            while !source.is_null() {
                let next_source = (*source).next;
                slice[count] = mem::take(&mut *source);
                count += 1;
                source = next_source;
            }
        }
        let (active, free) = slice.split_at_mut(count);
        link_syn_state_chain(active);
        link_syn_state_chain(free);
        let first = active.first_mut().map_or(ptr::null_mut(), ptr::from_mut);
        let firstfree = free.first_mut().map_or(ptr::null_mut(), ptr::from_mut);
        let array = raw_slice.cast::<SynState>();
        let block = (*syn_hf::runtime_state()).syn_block;
        (*block).first = first;
        (*block).free_count = len - count as i32;
        (*block).firstfree = firstfree;
        let old_array = (*block).state_array;
        let old_len = (*block).state_len as usize;
        if !old_array.is_null() {
            drop(Box::from_raw(ptr::slice_from_raw_parts_mut(
                old_array, old_len,
            )));
        }
        (*block).state_array = array;
        (*block).state_len = len;
    }
}
fn store_current_state() -> *mut SynState {
    // SAFETY: `store_current_state` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut state = syn_stack_find_entry((*syn_hf::runtime_state()).current_lnum);
        let mut i = (*syn_hf::runtime_state()).current_state.len() as i32 - 1;
        while i >= 0 {
            let si = &(&*syn_hf::runtime_state()).current_state[i as usize];
            if si.highlight_start.line >= (*syn_hf::runtime_state()).current_lnum
                || si.match_end.line >= (*syn_hf::runtime_state()).current_lnum
                || si.highlight_end.line >= (*syn_hf::runtime_state()).current_lnum
                || (si.end_idx != 0
                    && si.end_of_end.line >= (*syn_hf::runtime_state()).current_lnum)
            {
                break;
            }
            i -= 1;
        }
        if i >= 0 {
            if !state.is_null() {
                if (*(*syn_hf::runtime_state()).syn_block).first == state {
                    (*(*syn_hf::runtime_state()).syn_block).first = (*state).next;
                } else {
                    let mut previous = (*(*syn_hf::runtime_state()).syn_block).first;
                    while !previous.is_null() && (*previous).next != state {
                        previous = (*previous).next;
                    }
                    if !previous.is_null() {
                        (*previous).next = (*state).next;
                    }
                }
                syn_stack_free_entry(&mut *(*syn_hf::runtime_state()).syn_block, &mut *state);
                state = ptr::null_mut();
            }
        } else if state.is_null() || (*state).lnum != (*syn_hf::runtime_state()).current_lnum {
            if (*(*syn_hf::runtime_state()).syn_block).free_count == 0 {
                syn_stack_cleanup();
                state = syn_stack_find_entry((*syn_hf::runtime_state()).current_lnum);
            }
            if (*(*syn_hf::runtime_state()).syn_block).free_count == 0 {
                state = ptr::null_mut();
            } else {
                let entry = (*(*syn_hf::runtime_state()).syn_block).firstfree;
                (*(*syn_hf::runtime_state()).syn_block).firstfree = (*entry).next;
                (*(*syn_hf::runtime_state()).syn_block).free_count -= 1;
                if state.is_null() {
                    (*entry).next = (*(*syn_hf::runtime_state()).syn_block).first;
                    (*(*syn_hf::runtime_state()).syn_block).first = entry;
                } else {
                    (*entry).next = (*state).next;
                    (*state).next = entry;
                }
                state = entry;
                (*state).storage.clear();
                (*state).lnum = (*syn_hf::runtime_state()).current_lnum;
            }
        }
        if !state.is_null() {
            clear_syn_state(&mut *state);
            let rt = &*syn_hf::runtime_state();
            (*state).storage.replace_from(&rt.current_state, |em| {
                crate::regex::reovim_ref_extmatch(em)
            });
            (*state).next_flags = rt.current_next_flags;
            (*state).next_list = rt.current_next_list;
            (*state).tick = *syn_hf::display_tick();
            (*state).change_lnum = 0;
        }
        (*syn_hf::runtime_state()).current_state_stored = true;
        state
    }
}
fn load_current_state(from: &SynState) {
    let from: *mut SynState = (from as *const SynState).cast_mut();
    // SAFETY: `load_current_state` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        clear_current_state();
        validate_current_state();
        (*syn_hf::runtime_state()).keepend_level = -1;
        let saved_items = (*from).saved_slice();
        if !saved_items.is_empty() {
            let rt = &mut *syn_hf::runtime_state();
            rt.current_state
                .resize_with(saved_items.len(), StateItem::default);
            for (i, source) in saved_items.iter().enumerate() {
                let si = &mut rt.current_state[i];
                si.idx = source.idx;
                si.flags = source.flags;
                si.seqnr = source.seqnr;
                si.cchar = source.cchar;
                si.extmatch = crate::regex::reovim_ref_extmatch(source.extmatch);
                if rt.keepend_level < 0 && si.flags & HL_KEEPEND != 0 {
                    rt.keepend_level = i as i32;
                }
                si.ends = 0;
                si.match_lnum = 0;
                let patterns = ga_slice::<SynPattern>(&(*rt.syn_block).patterns);
                si.next_list = if si.idx >= 0 {
                    patterns[si.idx as usize].next_list
                } else {
                    ptr::null_mut()
                };
                update_si_attr_in(&mut rt.current_state, patterns, i, |id| {
                    reovim_syntax_id_attr(id)
                });
            }
        }
        (*syn_hf::runtime_state()).current_next_list = (*from).next_list;
        (*syn_hf::runtime_state()).current_next_flags = (*from).next_flags;
        (*syn_hf::runtime_state()).current_lnum = (*from).lnum;
    }
}
fn syn_stack_equal_slices(
    saved_items: &[BufState],
    current_items: &[StateItem],
    saved_next: *mut i16,
    current_next: *mut i16,
    mut extmatch_eq: impl FnMut(i32, *mut ExtMatch, *mut ExtMatch) -> bool,
) -> bool {
    if saved_items.len() != current_items.len() || saved_next != current_next {
        return false;
    }
    for (source, si) in saved_items.iter().zip(current_items.iter()).rev() {
        if source.idx != si.idx {
            return false;
        }
        if source.extmatch != si.extmatch && !extmatch_eq(si.idx, source.extmatch, si.extmatch) {
            return false;
        }
    }
    true
}
fn syntax_end_parsing(window: reovim_state::typed_refs::WindowRef, lnum: i32) {
    let window = window.as_ptr();
    // SAFETY: `syntax_end_parsing` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if (*syn_hf::runtime_state()).syn_block != load::<*mut SynBlock>(window, syn_hf::win_s()) {
            return;
        }
        let mut state = syn_stack_find_entry(lnum);
        if !state.is_null() && (*state).lnum < lnum {
            state = (*state).next;
        }
        if !state.is_null() && (*state).change_lnum != 0 {
            (*state).change_lnum = lnum;
        }
    }
}
export!(entry_body "syntax_end_parsing", entry_syntax_end_parsing, reovim_syntax_end_parsing, (window:*mut c_void,lnum:i32)->(), syntax_end_parsing(reovim_state::typed_refs::WindowRef::from_raw_unchecked(window), lnum));
fn syntax_check_changed(lnum: i32) -> bool {
    // SAFETY: `syntax_check_changed` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut changed = true;
        if (*syn_hf::runtime_state()).current_state_valid
            && lnum == (*syn_hf::runtime_state()).current_lnum + 1
        {
            let state = syn_stack_find_entry(lnum);
            if !state.is_null() && (*state).lnum == lnum {
                syn_finish_line(false);
                let rt = &*syn_hf::runtime_state();
                let saved_slice = (*state).saved_slice();
                let cur_slice = rt.current_state.as_slice();
                let patterns = ga_slice::<SynPattern>(&(*rt.syn_block).patterns);
                let equal = syn_stack_equal_slices(
                    saved_slice,
                    cur_slice,
                    (*state).next_list,
                    rt.current_next_list,
                    |idx, left, right| {
                        if left.is_null() || right.is_null() {
                            return false;
                        }
                        let ic = patterns[idx as usize].ic != 0;
                        for j in 0..10 {
                            let a = (*left).matches[j];
                            let b = (*right).matches[j];
                            if a != b
                                && (a.is_null()
                                    || b.is_null()
                                    || crate::value::mbyte::reovim_mb_strcmp_ic(
                                        ic,
                                        a,
                                        b,
                                        1 << 10,
                                        utf8proc_decompose_char,
                                        strcmp,
                                    ) != 0)
                            {
                                return false;
                            }
                        }
                        true
                    },
                );
                if equal {
                    changed = false;
                }
                (*syn_hf::runtime_state()).current_lnum += 1;
                store_current_state();
            }
        }
        changed
    }
}
export!(safe_entry "syntax_check_changed", entry_syntax_check_changed, reovim_syntax_check_changed, syntax_check_changed,(lnum:i32)->bool);
fn update_si_attr_in(
    items: &mut [StateItem],
    patterns: &[SynPattern],
    index: usize,
    id_to_attr: impl FnOnce(i32) -> i32,
) {
    let idx = items[index].idx;
    if idx < 0 {
        return;
    }
    let pat = &patterns[idx as usize];
    let is_match = items[index].flags & HL_MATCH != 0;
    let id = if is_match {
        i32::from(pat.match_id)
    } else {
        i32::from(pat.syn.id)
    };
    let attr = id_to_attr(id);
    let cont_list = if is_match {
        ptr::null_mut()
    } else {
        pat.cont_list
    };
    items[index].id = id;
    items[index].attr = attr;
    items[index].trans_id = id;
    items[index].cont_list = cont_list;
    if pat.flags & HL_TRANSP != 0 && !is_match {
        if index == 0 {
            items[index].attr = 0;
            items[index].trans_id = 0;
            if items[index].cont_list.is_null() {
                items[index].cont_list = usize::MAX as *mut i16;
            }
        } else {
            let (outer_attr, outer_trans_id, outer_cont_list) = {
                let outer = &items[index - 1];
                (outer.attr, outer.trans_id, outer.cont_list)
            };
            items[index].attr = outer_attr;
            items[index].trans_id = outer_trans_id;
            if items[index].cont_list.is_null() {
                items[index].flags |= HL_TRANS_CONT;
                items[index].cont_list = outer_cont_list;
            }
        }
    }
}
fn clamp_pos(pos: &mut Pos, limit: Pos) {
    if pos.line > limit.line {
        *pos = limit;
    } else if pos.line == limit.line && pos.col > limit.col {
        pos.col = limit.col;
    }
}
fn clamp_pos_zero(pos: &mut Pos, limit: Pos) {
    if pos.line == 0 {
        *pos = limit;
    } else {
        clamp_pos(pos, limit);
    }
}
fn check_keepend_slice(items: &mut [StateItem], keepend_level: i32) {
    if keepend_level < 0 || items.is_empty() {
        return;
    }
    let level = keepend_level as usize;
    let mut i = items.len() - 1;
    while i > level {
        if items[i].flags & HL_EXTEND != 0 {
            break;
        }
        i -= 1;
    }
    let mut max = Pos { line: 0, col: 0 };
    let mut highlight = Pos { line: 0, col: 0 };
    for si in &mut items[i..] {
        if max.line != 0 {
            clamp_pos_zero(&mut si.match_end, max);
            clamp_pos_zero(&mut si.highlight_end, highlight);
            clamp_pos_zero(&mut si.end_of_end, max);
            si.ends = 1;
        }
        if si.ends != 0 && si.flags & HL_KEEPEND != 0 {
            if max.line == 0 || (max.line, max.col) > (si.match_end.line, si.match_end.col) {
                max = si.match_end;
            }
            if highlight.line == 0
                || (highlight.line, highlight.col) > (si.highlight_end.line, si.highlight_end.col)
            {
                highlight = si.highlight_end;
            }
        }
    }
}
fn update_si_end(si: &mut StateItem, startcol: i32, force: bool) {
    let si: *mut StateItem = si;
    // SAFETY: `update_si_end` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if (*si).idx < 0
            || (!force && (*si).match_end.line >= (*syn_hf::runtime_state()).current_lnum)
        {
            return;
        }
        let mut highlight = Pos { line: 0, col: 0 };
        let mut end_end = Pos { line: 0, col: 0 };
        let mut end_index = 0;
        let mut start = Pos {
            line: (*syn_hf::runtime_state()).current_lnum,
            col: startcol,
        };
        let mut end = Pos { line: 0, col: 0 };
        find_endpos(
            (*si).idx,
            &mut start,
            &mut end,
            &mut highlight,
            ptr::addr_of_mut!((*si).flags),
            &mut end_end,
            &mut end_index,
            (*si).extmatch,
        );
        if end.line == 0 {
            if (*ptr::addr_of_mut!(
                ga_slice_mut::<SynPattern>(&mut (*(*syn_hf::runtime_state()).syn_block).patterns)
                    [(*si).idx as usize]
            ))
            .flags
                & HL_ONELINE
                != 0
            {
                (*si).ends = 1;
                (*si).match_end.line = (*syn_hf::runtime_state()).current_lnum;
                (*si).match_end.col = syn_hf::line_len(
                    (*syn_hf::runtime_state()).syn_buf,
                    (*syn_hf::runtime_state()).current_lnum,
                );
            } else {
                (*si).ends = 0;
                (*si).match_end.line = 0;
            }
            (*si).highlight_end = (*si).match_end;
        } else {
            (*si).match_end = end;
            (*si).highlight_end = highlight;
            (*si).end_of_end = end_end;
            (*si).ends = 1;
            (*si).end_idx = end_index;
        }
    }
}
fn push_current_state(index: i32) {
    // SAFETY: `push_current_state` upholds native syntax pointer and host lifetime invariants.
    unsafe {
        (*syn_hf::runtime_state()).current_state.push(StateItem {
            idx: index,
            ..StateItem::default()
        });
    }
}
fn pop_current_state() {
    // SAFETY: `pop_current_state` upholds native syntax pointer and host lifetime invariants.
    unsafe {
        let rt = &mut *syn_hf::runtime_state();
        if let Some(last) = rt.current_state.pop() {
            crate::regex::reovim_unref_extmatch(last.extmatch);
        }
        rt.next_match_idx = -1;
        if rt.keepend_level >= rt.current_state.len() as i32 {
            rt.keepend_level = -1;
        }
    }
}
fn syn_update_ends(start_of_line: bool) {
    // SAFETY: `syn_update_ends` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if start_of_line {
            let rt = &mut *syn_hf::runtime_state();
            let patterns = ga_slice::<SynPattern>(&(*rt.syn_block).patterns);
            let current_lnum = rt.current_lnum;
            for si in &mut rt.current_state {
                if si.idx >= 0
                    && patterns[si.idx as usize].kind == 1
                    && si.match_end.line < current_lnum
                {
                    si.flags |= HL_MATCHCONT;
                    si.match_end = Pos { line: 0, col: 0 };
                    si.highlight_end = si.match_end;
                    si.ends = 1;
                }
            }
        }
        let mut i = (*syn_hf::runtime_state()).current_state.len() as i32 - 1;
        if (*syn_hf::runtime_state()).keepend_level >= 0 {
            while i > (*syn_hf::runtime_state()).keepend_level {
                if (&*syn_hf::runtime_state()).current_state[i as usize].flags & HL_EXTEND != 0 {
                    break;
                }
                i -= 1;
            }
        }
        let mut seen_keepend = false;
        while i >= 0 && (i as usize) < (*syn_hf::runtime_state()).current_state.len() {
            let len = (*syn_hf::runtime_state()).current_state.len() as i32;
            let si = ptr::addr_of_mut!((&mut *syn_hf::runtime_state()).current_state[i as usize]);
            if (*si).flags & HL_KEEPEND != 0
                || (seen_keepend && !start_of_line)
                || (i == len - 1 && start_of_line)
            {
                (*si).highlight_start = Pos {
                    line: (*syn_hf::runtime_state()).current_lnum,
                    col: 0,
                };
                if (*si).flags & HL_MATCHCONT == 0 {
                    update_si_end(
                        &mut *si,
                        (*syn_hf::runtime_state()).current_col,
                        !start_of_line,
                    );
                }
                if !start_of_line && (*si).flags & HL_KEEPEND != 0 {
                    seen_keepend = true;
                }
            }
            i += 1;
        }
        let rt = &mut *syn_hf::runtime_state();
        check_keepend_slice(&mut rt.current_state, rt.keepend_level);
    }
}
fn syn_start_line() {
    // SAFETY: `syn_start_line` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        (*syn_hf::runtime_state()).current_finished = false;
        (*syn_hf::runtime_state()).current_col = 0;
        if !(*syn_hf::runtime_state()).current_state.is_empty() {
            syn_update_ends(true);
            check_state_ends();
        }
        (*syn_hf::runtime_state()).next_match_idx = -1;
        (*syn_hf::runtime_state()).current_line_id =
            ((*syn_hf::runtime_state()).current_line_id).wrapping_add(1);
        (*syn_hf::runtime_state()).next_seqnr = 1;
    }
}
fn syn_finish_line(syncing: bool) -> bool {
    // SAFETY: `syn_finish_line` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        while !(*syn_hf::runtime_state()).current_finished {
            syn_current_attr(syncing, false, None, false);
            if syncing && !(*syn_hf::runtime_state()).current_state.is_empty() {
                let si_idx = (*syn_hf::runtime_state())
                    .current_state
                    .last()
                    .map_or(-1, |si| si.idx);
                if si_idx >= 0
                    && ga_slice::<SynPattern>(&(*(*syn_hf::runtime_state()).syn_block).patterns)
                        [si_idx as usize]
                        .flags
                        & HL_SYNC
                        != 0
                {
                    return true;
                }
                let old = (*syn_hf::runtime_state()).current_col;
                if *syn_hf::line(
                    (*syn_hf::runtime_state()).syn_buf,
                    (*syn_hf::runtime_state()).current_lnum,
                )
                .add((*syn_hf::runtime_state()).current_col as usize)
                    != 0
                {
                    (*syn_hf::runtime_state()).current_col += 1;
                }
                check_state_ends();
                (*syn_hf::runtime_state()).current_col = old;
            }
            (*syn_hf::runtime_state()).current_col += 1;
        }
        false
    }
}
fn get_syntax_attr(column: i32, can_spell: Option<&mut bool>, keep_state: bool) -> i32 {
    let can_spell: *mut bool = can_spell.map_or(ptr::null_mut(), |b| b as *mut bool);
    // SAFETY: `get_syntax_attr` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut attr = 0;
        if !can_spell.is_null() {
            *can_spell = if (*(*syn_hf::runtime_state()).syn_block).spell == 0 {
                (*(*syn_hf::runtime_state()).syn_block).spell_cluster == 0
            } else {
                (*(*syn_hf::runtime_state()).syn_block).spell == 1
            };
        }
        if (*(*syn_hf::runtime_state()).syn_block)
            .state_array
            .is_null()
        {
            return 0;
        }
        let maximum = load::<i64>((*syn_hf::runtime_state()).syn_buf, syn_hf::buf_smc());
        if maximum > 0 && column >= maximum as i32 {
            clear_current_state();
            (*syn_hf::runtime_state()).current_id = 0;
            (*syn_hf::runtime_state()).current_trans_id = 0;
            (*syn_hf::runtime_state()).current_flags = 0;
            (*syn_hf::runtime_state()).current_seqnr = 0;
            return 0;
        }
        if !(*syn_hf::runtime_state()).current_state_valid {
            validate_current_state();
        }
        while (*syn_hf::runtime_state()).current_col <= column {
            attr = syn_current_attr(
                false,
                true,
                can_spell.as_mut(),
                (*syn_hf::runtime_state()).current_col == column && keep_state,
            );
            (*syn_hf::runtime_state()).current_col += 1;
        }
        attr
    }
}
export!(entry_keep_body "get_syntax_attr", entry_get_syntax_attr, reovim_get_syntax_attr, (column:i32,can_spell:*mut bool,keep_state:bool)->i32, get_syntax_attr(column, can_spell.as_mut(), keep_state));
fn did_match_already_in(
    items: &[StateItem],
    current_lnum: i32,
    current_col: i32,
    matched_ids: &[i32],
    index: i32,
) -> bool {
    items
        .iter()
        .rev()
        .any(|si| si.start_col == current_col && si.match_lnum == current_lnum && si.idx == index)
        || matched_ids.iter().rev().any(|&id| id == index)
}
fn syn_get_id(
    window_ref: reovim_state::typed_refs::WindowRef,
    line: i32,
    column: i32,
    trans: i32,
    spell: Option<&mut bool>,
    keep: i32,
) -> i32 {
    let window = window_ref.as_ptr();
    // SAFETY: `syn_get_id` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if window != (*syn_hf::runtime_state()).syn_win
            || load::<*mut c_void>(window, syn_hf::win_buffer())
                != (*syn_hf::runtime_state()).syn_buf
            || line != (*syn_hf::runtime_state()).current_lnum
            || column < (*syn_hf::runtime_state()).current_col
        {
            syntax_start(window_ref, line);
        } else if column > (*syn_hf::runtime_state()).current_col {
            (*syn_hf::runtime_state()).next_match_idx = -1;
        }
        get_syntax_attr(column, spell, keep != 0);
        if trans != 0 {
            (*syn_hf::runtime_state()).current_trans_id
        } else {
            (*syn_hf::runtime_state()).current_id
        }
    }
}
export!(entry_body "syn_get_id", entry_syn_get_id, reovim_syn_get_id, (window:*mut c_void,line:i32,column:i32,trans:i32,spell:*mut bool,keep:i32)->i32, syn_get_id(reovim_state::typed_refs::WindowRef::from_raw_unchecked(window), line, column, trans, spell.as_mut(), keep));
fn get_syntax_info(sequence: &mut i32) -> i32 {
    // SAFETY: `get_syntax_info` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        *sequence = (*syn_hf::runtime_state()).current_seqnr;
        (*syn_hf::runtime_state()).current_flags
    }
}
export!(entry_keep_body "get_syntax_info", entry_get_syntax_info, reovim_get_syntax_info, (sequence:*mut i32)->i32, get_syntax_info(&mut *sequence));
fn syn_get_concealed_id(
    window_ref: reovim_state::typed_refs::WindowRef,
    line: i32,
    column: i32,
) -> i32 {
    syn_get_id(window_ref, line, column, 0, None, 0);
    let mut sequence = 0;
    if get_syntax_info(&mut sequence) & HL_CONCEAL != 0 {
        sequence
    } else {
        0
    }
}
export!(entry_body "syn_get_concealed_id", entry_syn_get_concealed_id, reovim_syn_get_concealed_id, (window:*mut c_void,line:i32,column:i32)->i32, syn_get_concealed_id(reovim_state::typed_refs::WindowRef::from_raw_unchecked(window), line, column));
fn syn_get_stack_item(index: i32) -> i32 {
    // SAFETY: `syn_get_stack_item` upholds native syntax pointer and host lifetime invariants.
    unsafe {
        let rt = &*syn_hf::runtime_state();
        if index < 0 || index as usize >= rt.current_state.len() {
            invalidate_current_state();
            (*syn_hf::runtime_state()).current_col = i32::MAX;
            return -1;
        }
        rt.current_state[index as usize].id
    }
}
export!(safe_entry "syn_get_stack_item", entry_syn_get_stack_item, reovim_syn_get_stack_item, syn_get_stack_item,(index:i32)->i32);
fn cur_foldlevel(items: &[StateItem]) -> i32 {
    items.iter().filter(|si| si.flags & HL_FOLD != 0).count() as i32
}
fn syn_get_foldlevel(window_ref: reovim_state::typed_refs::WindowRef, line: i32) -> i32 {
    let window = window_ref.as_ptr();
    // SAFETY: `syn_get_foldlevel` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let block = load::<*mut SynBlock>(window, syn_hf::win_s());
        let mut level = 0;
        if (*block).folditems != 0 && !(*block).error && !(*block).slow {
            syntax_start(window_ref, line);
            level = cur_foldlevel(&(*syn_hf::runtime_state()).current_state);
            if (*load::<*mut SynBlock>(window, syn_hf::win_s())).foldlevel == 1 {
                let mut low = level;
                while !(*syn_hf::runtime_state()).current_finished {
                    syn_current_attr(false, false, None, false);
                    let current = cur_foldlevel(&(*syn_hf::runtime_state()).current_state);
                    if current < low {
                        low = current;
                    } else if current > low {
                        level = low;
                    }
                    (*syn_hf::runtime_state()).current_col += 1;
                }
            }
        }
        let maximum = load::<i64>(window, syn_hf::win_fdn());
        if i64::from(level) > maximum {
            level = (maximum as i32).max(0);
        }
        level
    }
}
export!(entry_body "syn_get_foldlevel", entry_syn_get_foldlevel, reovim_syn_get_foldlevel, (window:*mut c_void,line:i32)->i32, syn_get_foldlevel(reovim_state::typed_refs::WindowRef::from_raw_unchecked(window), line));
fn syntax_present(window: reovim_state::typed_refs::WindowRef) -> bool {
    let window = window.as_ptr();
    // SAFETY: `syntax_present` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { (*load::<*mut SynBlock>(window, syn_hf::win_s())).is_present() }
}
export!(entry_body "syntax_present", entry_syntax_present, reovim_syntax_present, (window:*mut c_void)->bool, syntax_present(reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)));
fn check_state_ends() {
    // SAFETY: `check_state_ends` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let last_idx = (*syn_hf::runtime_state()).current_state.len() - 1;
        let mut si = ptr::addr_of_mut!((&mut *syn_hf::runtime_state()).current_state[last_idx]);
        loop {
            if (*si).ends == 0
                || ((*si).match_end.line, (*si).match_end.col)
                    > (
                        (*syn_hf::runtime_state()).current_lnum,
                        (*syn_hf::runtime_state()).current_col,
                    )
            {
                break;
            }
            if (*si).end_idx != 0
                && ((*si).end_of_end.line, (*si).end_of_end.col)
                    > (
                        (*syn_hf::runtime_state()).current_lnum,
                        (*syn_hf::runtime_state()).current_col,
                    )
            {
                (*si).idx = (*si).end_idx;
                (*si).end_idx = 0;
                (*si).match_end = (*si).end_of_end;
                (*si).highlight_end = (*si).end_of_end;
                (*si).flags |= HL_MATCH;
                (*si).seqnr = (*syn_hf::runtime_state()).next_seqnr;
                (*syn_hf::runtime_state()).next_seqnr += 1;
                if (*si).flags & 0x40000 != 0 {
                    (*si).flags |= HL_CONCEAL;
                }
                let rt = &mut *syn_hf::runtime_state();
                let last = rt.current_state.len() - 1;
                let patterns = ga_slice(&(*rt.syn_block).patterns);
                update_si_attr_in(&mut rt.current_state, patterns, last, |id| {
                    reovim_syntax_id_attr(id)
                });
                (*syn_hf::runtime_state()).current_next_list = ptr::null_mut();
                (*syn_hf::runtime_state()).next_match_idx = 0;
                (*syn_hf::runtime_state()).next_match_col = i32::MAX;
                break;
            }
            (*syn_hf::runtime_state()).current_next_list = (*si).next_list;
            (*syn_hf::runtime_state()).current_next_flags = (*si).flags;
            if (*syn_hf::runtime_state()).current_next_flags & (0x80 | 0x200) == 0
                && *syn_hf::line(
                    (*syn_hf::runtime_state()).syn_buf,
                    (*syn_hf::runtime_state()).current_lnum,
                )
                .add((*syn_hf::runtime_state()).current_col as usize)
                    == 0
            {
                (*syn_hf::runtime_state()).current_next_list = ptr::null_mut();
            }
            let extend = (*si).flags & HL_EXTEND != 0;
            pop_current_state();
            if (*syn_hf::runtime_state()).current_state.is_empty() {
                break;
            }
            if extend && (*syn_hf::runtime_state()).keepend_level >= 0 {
                syn_update_ends(false);
                if (*syn_hf::runtime_state()).current_state.is_empty() {
                    break;
                }
            }
            let last_idx = (*syn_hf::runtime_state()).current_state.len() - 1;
            si = ptr::addr_of_mut!((&mut *syn_hf::runtime_state()).current_state[last_idx]);
            if (*si).idx >= 0
                && (*ptr::addr_of_mut!(
                    ga_slice_mut::<SynPattern>(
                        &mut (*(*syn_hf::runtime_state()).syn_block).patterns
                    )[(*si).idx as usize]
                ))
                .kind
                    == 2
                && (*si).flags & (HL_MATCH | HL_KEEPEND) == 0
            {
                update_si_end(&mut *si, (*syn_hf::runtime_state()).current_col, true);
                let rt = &mut *syn_hf::runtime_state();
                check_keepend_slice(&mut rt.current_state, rt.keepend_level);
                if (*syn_hf::runtime_state()).current_next_flags & 0x08 != 0
                    && (*syn_hf::runtime_state()).keepend_level < 0
                    && *syn_hf::line(
                        (*syn_hf::runtime_state()).syn_buf,
                        (*syn_hf::runtime_state()).current_lnum,
                    )
                    .add((*syn_hf::runtime_state()).current_col as usize)
                        == 0
                {
                    break;
                }
            }
        }
    }
}
fn push_next_match() -> *mut StateItem {
    // SAFETY: `push_next_match` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let pat = ptr::addr_of_mut!(
            ga_slice_mut::<SynPattern>(&mut (*(*syn_hf::runtime_state()).syn_block).patterns)
                [(*syn_hf::runtime_state()).next_match_idx as usize]
        );
        push_current_state((*syn_hf::runtime_state()).next_match_idx);
        let last_idx = (*syn_hf::runtime_state()).current_state.len() - 1;
        let mut si = ptr::addr_of_mut!((&mut *syn_hf::runtime_state()).current_state[last_idx]);
        (*si).highlight_start = (*syn_hf::runtime_state()).next_match_h_startpos;
        (*si).start_col = (*syn_hf::runtime_state()).current_col;
        (*si).match_lnum = (*syn_hf::runtime_state()).current_lnum;
        (*si).flags = (*pat).flags;
        (*si).seqnr = (*syn_hf::runtime_state()).next_seqnr;
        (*syn_hf::runtime_state()).next_seqnr += 1;
        (*si).cchar = (*pat).cchar;
        if (*syn_hf::runtime_state()).current_state.len() > 1 {
            let prev_idx = (*syn_hf::runtime_state()).current_state.len() - 2;
            (*si).flags |= (&*syn_hf::runtime_state()).current_state[prev_idx].flags & HL_CONCEAL;
        }
        (*si).next_list = (*pat).next_list;
        (*si).extmatch =
            crate::regex::reovim_ref_extmatch((*syn_hf::runtime_state()).next_match_extmatch);
        if (*pat).kind == 2 && (*pat).flags & HL_ONELINE == 0 {
            update_si_end(
                &mut *si,
                ((*syn_hf::runtime_state()).next_match_m_endpos).col,
                true,
            );
            let rt = &mut *syn_hf::runtime_state();
            check_keepend_slice(&mut rt.current_state, rt.keepend_level);
        } else {
            (*si).match_end = (*syn_hf::runtime_state()).next_match_m_endpos;
            (*si).highlight_end = (*syn_hf::runtime_state()).next_match_h_endpos;
            (*si).ends = 1;
            (*si).flags |= (*syn_hf::runtime_state()).next_match_flags;
            (*si).end_of_end = (*syn_hf::runtime_state()).next_match_eoe_pos;
            (*si).end_idx = (*syn_hf::runtime_state()).next_match_end_idx;
        }
        if (*syn_hf::runtime_state()).keepend_level < 0 && (*si).flags & HL_KEEPEND != 0 {
            (*syn_hf::runtime_state()).keepend_level =
                (*syn_hf::runtime_state()).current_state.len() as i32 - 1;
        }
        let rt = &mut *syn_hf::runtime_state();
        check_keepend_slice(&mut rt.current_state, rt.keepend_level);
        let rt = &mut *syn_hf::runtime_state();
        let last = rt.current_state.len() - 1;
        let patterns = ga_slice(&(*rt.syn_block).patterns);
        update_si_attr_in(&mut rt.current_state, patterns, last, |id| {
            reovim_syntax_id_attr(id)
        });
        let saved_flags = (*si).flags & (HL_CONCEAL | 0x40000);
        if (*pat).kind == 2 && (*pat).match_id != 0 {
            push_current_state((*syn_hf::runtime_state()).next_match_idx);
            let last_idx = (*syn_hf::runtime_state()).current_state.len() - 1;
            si = ptr::addr_of_mut!((&mut *syn_hf::runtime_state()).current_state[last_idx]);
            (*si).highlight_start = (*syn_hf::runtime_state()).next_match_h_startpos;
            (*si).start_col = (*syn_hf::runtime_state()).current_col;
            (*si).match_lnum = (*syn_hf::runtime_state()).current_lnum;
            (*si).match_end = (*syn_hf::runtime_state()).next_match_eos_pos;
            (*si).highlight_end = (*syn_hf::runtime_state()).next_match_eos_pos;
            (*si).ends = 1;
            (*si).end_idx = 0;
            (*si).flags = HL_MATCH;
            (*si).seqnr = (*syn_hf::runtime_state()).next_seqnr;
            (*syn_hf::runtime_state()).next_seqnr += 1;
            (*si).flags |= saved_flags;
            if (*si).flags & 0x40000 != 0 {
                (*si).flags |= HL_CONCEAL;
            }
            (*si).next_list = ptr::null_mut();
            let rt = &mut *syn_hf::runtime_state();
            check_keepend_slice(&mut rt.current_state, rt.keepend_level);
            let rt = &mut *syn_hf::runtime_state();
            let last = rt.current_state.len() - 1;
            let patterns = ga_slice(&(*rt.syn_block).patterns);
            update_si_attr_in(&mut rt.current_state, patterns, last, |id| {
                reovim_syntax_id_attr(id)
            });
        }
        (*syn_hf::runtime_state()).next_match_idx = -1;
        si
    }
}
fn syn_regexec(
    m: &mut crate::regex::MultiMatch,
    line: i32,
    column: i32,
    time: &mut SynTime,
) -> bool {
    let m: *mut crate::regex::MultiMatch = m;
    let time: *mut SynTime = time;
    // SAFETY: `syn_regexec` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut timed_out = 0;
        let enabled = syn_hf::syn_time_on();
        let started = if enabled { syn_hf::clock() } else { 0 };
        if (*m).prog.is_null() {
            return false;
        }
        (*m).maxcol = load::<i64>((*syn_hf::runtime_state()).syn_buf, syn_hf::buf_smc()) as i32;
        let matched = crate::regex::reovim_vim_regexec_multi(
            m,
            (*syn_hf::runtime_state()).syn_win,
            (*syn_hf::runtime_state()).syn_buf,
            line,
            column,
            syn_hf::syn_tm(),
            &mut timed_out,
        );
        if enabled {
            let elapsed = syn_hf::clock().wrapping_sub(started);
            (*time).total = (*time).total.wrapping_add(elapsed);
            if ((*time).slowest.wrapping_sub(elapsed) as i64) < 0 {
                (*time).slowest = elapsed;
            }
            (*time).count += 1;
            if matched > 0 {
                (*time).matched += 1;
            }
        }
        let block = load::<*mut SynBlock>((*syn_hf::runtime_state()).syn_win, syn_hf::win_s());
        if timed_out != 0 && !(*block).slow {
            (*block).slow = true;
            let text = syn_hf::translate(
                c"'redrawtime' exceeded, syntax highlighting disabled"
                    .as_ptr()
                    .cast(),
            );
            crate::message::reovim_msg(text, 0);
        }
        if matched > 0 {
            (*m).start[0].line += line;
            (*m).end[0].line += line;
            true
        } else {
            false
        }
    }
}
fn syn_match_linecont(line: i32) -> i32 {
    // SAFETY: `syn_match_linecont` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if (*(*syn_hf::runtime_state()).syn_block)
            .linecont_prog
            .is_null()
        {
            return 0;
        }
        let mut m = empty_multi_match();
        let chartab_guard = ChartabGuard::install();
        m.ic = (*(*syn_hf::runtime_state()).syn_block).linecont_ic;
        m.prog = (*(*syn_hf::runtime_state()).syn_block).linecont_prog.cast();
        let result = syn_regexec(
            &mut m,
            line,
            0,
            &mut (*(*syn_hf::runtime_state()).syn_block).linecont_time,
        );
        (*(*syn_hf::runtime_state()).syn_block).linecont_prog = m.prog.cast();
        drop(chartab_guard);
        i32::from(result)
    }
}
fn syn_apply_match_offset(
    result: &mut Pos,
    m: &crate::regex::MultiMatch,
    pat: &SynPattern,
    index: i32,
    extra: i32,
    is_start: bool,
) {
    // SAFETY: `syn_apply_match_offset` upholds native syntax pointer and host line lifetime invariants.
    unsafe {
        let (line, mut column, offset) = resolve_match_offset_base(m, pat, index, extra, is_start);
        result.line = line;
        let buf = (*syn_hf::runtime_state()).syn_buf;
        let max_lines = load::<i32>(buf, syn_hf::buf_lines());
        if result.line > max_lines {
            if is_start {
                result.line = max_lines;
                column = syn_hf::line_len(buf, result.line);
            } else {
                result.col = 0;
                return;
            }
        }
        if offset != 0 {
            let base = syn_hf::line(buf, result.line);
            let line_len = syn_hf::line_len(buf, result.line).max(0) as usize;
            column = step_line_by_chars(
                line_len,
                column.max(0) as usize,
                offset,
                |col| syn_hf::advance(base.add(col)) as usize,
                |col| syn_hf::head_off(base, base.add(col - 1)) as usize + 1,
            ) as i32;
        }
        result.col = column;
    }
}
fn syntax_start(window_ref: reovim_state::typed_refs::WindowRef, line: i32) {
    let window = window_ref.as_ptr();
    // SAFETY: `syntax_start` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut last_valid = ptr::null_mut();
        let mut last_min_valid = ptr::null_mut();
        let mut previous: *mut SynState = ptr::null_mut();
        (*syn_hf::runtime_state()).current_sub_char = 0;
        if (*syn_hf::runtime_state()).syn_block != load::<*mut SynBlock>(window, syn_hf::win_s())
            || (*syn_hf::runtime_state()).syn_buf
                != load::<*mut c_void>(window, syn_hf::win_buffer())
            || syn_hf::changedtick()
                != load::<i64>(
                    (*syn_hf::runtime_state()).syn_buf,
                    syn_hf::buf_changedtick(),
                )
        {
            invalidate_current_state();
            (*syn_hf::runtime_state()).syn_buf = load(window, syn_hf::win_buffer());
            (*syn_hf::runtime_state()).syn_block = load(window, syn_hf::win_s());
        }
        syn_hf::set_changedtick(load(
            (*syn_hf::runtime_state()).syn_buf,
            syn_hf::buf_changedtick(),
        ));
        (*syn_hf::runtime_state()).syn_win = window;
        syn_stack_alloc();
        if (*(*syn_hf::runtime_state()).syn_block)
            .state_array
            .is_null()
        {
            return;
        }
        (*(*syn_hf::runtime_state()).syn_block).last_tick = *syn_hf::display_tick();
        if (*syn_hf::runtime_state()).current_state_valid
            && (*syn_hf::runtime_state()).current_lnum < line
            && (*syn_hf::runtime_state()).current_lnum
                < load::<i32>((*syn_hf::runtime_state()).syn_buf, syn_hf::buf_lines())
        {
            syn_finish_line(false);
            if !(*syn_hf::runtime_state()).current_state_stored {
                (*syn_hf::runtime_state()).current_lnum += 1;
                store_current_state();
            }
            if (*syn_hf::runtime_state()).current_lnum != line {
                invalidate_current_state();
            }
        } else {
            invalidate_current_state();
        }
        if !(*syn_hf::runtime_state()).current_state_valid
            && !(*(*syn_hf::runtime_state()).syn_block)
                .state_array
                .is_null()
        {
            let mut p = (*(*syn_hf::runtime_state()).syn_block).first;
            while !p.is_null() {
                if (*p).lnum > line {
                    break;
                }
                if (*p).change_lnum == 0 {
                    last_valid = p;
                    if (*p).lnum >= line - (*(*syn_hf::runtime_state()).syn_block).sync_minlines {
                        last_min_valid = p;
                    }
                }
                p = (*p).next;
            }
            if !last_min_valid.is_null() {
                load_current_state(&*last_min_valid);
            }
        }
        let first_stored = if !(*syn_hf::runtime_state()).current_state_valid {
            syn_sync(window_ref, line, last_valid.as_ref());
            if (*syn_hf::runtime_state()).current_lnum == 1 {
                1
            } else {
                (*syn_hf::runtime_state()).current_lnum
                    + (*(*syn_hf::runtime_state()).syn_block).sync_minlines
            }
        } else {
            (*syn_hf::runtime_state()).current_lnum
        };
        let distance = if (*(*syn_hf::runtime_state()).syn_block).state_len <= *syn_hf::rows() {
            999999
        } else {
            load::<i32>((*syn_hf::runtime_state()).syn_buf, syn_hf::buf_lines())
                / ((*(*syn_hf::runtime_state()).syn_block).state_len - *syn_hf::rows())
                + 1
        };
        while (*syn_hf::runtime_state()).current_lnum < line {
            syn_start_line();
            syn_finish_line(false);
            (*syn_hf::runtime_state()).current_lnum += 1;
            if (*syn_hf::runtime_state()).current_lnum >= first_stored {
                if previous.is_null() {
                    previous = syn_stack_find_entry((*syn_hf::runtime_state()).current_lnum - 1);
                }
                let mut state = if previous.is_null() {
                    (*(*syn_hf::runtime_state()).syn_block).first
                } else {
                    previous
                };
                while !state.is_null() && (*state).lnum < (*syn_hf::runtime_state()).current_lnum {
                    state = (*state).next;
                }
                if !state.is_null() && (*state).lnum == (*syn_hf::runtime_state()).current_lnum && {
                    let rt = &*syn_hf::runtime_state();
                    let saved_slice = (*state).saved_slice();
                    let cur_slice = rt.current_state.as_slice();
                    let patterns = ga_slice::<SynPattern>(&(*rt.syn_block).patterns);
                    syn_stack_equal_slices(
                        saved_slice,
                        cur_slice,
                        (*state).next_list,
                        rt.current_next_list,
                        |idx, left, right| {
                            if left.is_null() || right.is_null() {
                                return false;
                            }
                            let ic = patterns[idx as usize].ic != 0;
                            for j in 0..10 {
                                let a = (*left).matches[j];
                                let b = (*right).matches[j];
                                if a != b
                                    && (a.is_null()
                                        || b.is_null()
                                        || crate::value::mbyte::reovim_mb_strcmp_ic(
                                            ic,
                                            a,
                                            b,
                                            1 << 10,
                                            utf8proc_decompose_char,
                                            strcmp,
                                        ) != 0)
                                {
                                    return false;
                                }
                            }
                            true
                        },
                    )
                } {
                    let parsed = (*syn_hf::runtime_state()).current_lnum;
                    previous = state;
                    while !state.is_null() && (*state).change_lnum <= parsed {
                        if (*state).lnum <= line {
                            previous = state;
                        } else if (*state).change_lnum == 0 {
                            break;
                        }
                        (*state).change_lnum = 0;
                        state = (*state).next;
                    }
                    load_current_state(&*previous);
                } else if previous.is_null()
                    || (*syn_hf::runtime_state()).current_lnum == line
                    || (*syn_hf::runtime_state()).current_lnum >= (*previous).lnum + distance
                {
                    previous = store_current_state();
                }
            }
            syn_hf::poll();
            if *syn_hf::got_int() {
                (*syn_hf::runtime_state()).current_lnum = line;
                break;
            }
        }
        syn_start_line();
    }
}
export!(entry_keep_body "syntax_start", entry_syntax_start, reovim_syntax_start, (window:*mut c_void,line:i32)->(), syntax_start(reovim_state::typed_refs::WindowRef::from_raw_unchecked(window), line));
fn syn_sync(
    window: reovim_state::typed_refs::WindowRef,
    mut start_line: i32,
    last_valid: Option<&SynState>,
) {
    let window = window.as_ptr();
    let last_valid: *mut SynState =
        last_valid.map_or(ptr::null_mut(), |s| (s as *const SynState).cast_mut());
    // SAFETY: `syn_sync` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut found_flags = 0;
        let mut found_index = 0;
        let mut found_line = 0;
        let mut found_column = 0;
        invalidate_current_state();
        if (*(*syn_hf::runtime_state()).syn_block).sync_minlines > start_line {
            start_line = 1;
        } else {
            let mut count = if (*(*syn_hf::runtime_state()).syn_block).sync_minlines == 1 {
                1
            } else if (*(*syn_hf::runtime_state()).syn_block).sync_minlines < 10 {
                (*(*syn_hf::runtime_state()).syn_block).sync_minlines * 2
            } else {
                (*(*syn_hf::runtime_state()).syn_block).sync_minlines * 3 / 2
            };
            if (*(*syn_hf::runtime_state()).syn_block).sync_maxlines != 0
                && count > (*(*syn_hf::runtime_state()).syn_block).sync_maxlines
            {
                count = (*(*syn_hf::runtime_state()).syn_block).sync_maxlines;
            }
            if count >= start_line {
                start_line = 1;
            } else {
                start_line -= count;
            }
        }
        (*syn_hf::runtime_state()).current_lnum = start_line;
        if (*(*syn_hf::runtime_state()).syn_block).sync_flags & 1 != 0 {
            let saved_window = *syn_hf::curwin();
            *syn_hf::curwin() = window;
            let saved_buffer = *syn_hf::curbuf();
            *syn_hf::curbuf() = (*syn_hf::runtime_state()).syn_buf;
            while start_line > 1 {
                let text = syn_hf::line(*syn_hf::curbuf(), start_line - 1);
                if *text == 0
                    || *text.add(syn_hf::line_len(*syn_hf::curbuf(), start_line - 1) as usize - 1)
                        != b'\\'
                {
                    break;
                }
                start_line -= 1;
            }
            (*syn_hf::runtime_state()).current_lnum = start_line;
            let cursor = load::<[i32; 3]>(window, syn_hf::win_cursor());
            let position = field::<[i32; 3]>(window, syn_hf::win_cursor());
            (*position)[0] = start_line;
            (*position)[1] = 0;
            if !reovim_edit::value::cindent::retired::native_find_start_comment(
                (*(*syn_hf::runtime_state()).syn_block).sync_maxlines,
            )
            .is_null()
            {
                for index in (0..(*(*syn_hf::runtime_state()).syn_block).patterns.len).rev() {
                    let pat = ptr::addr_of_mut!(
                        ga_slice_mut::<SynPattern>(
                            &mut (*(*syn_hf::runtime_state()).syn_block).patterns
                        )[index as usize]
                    );
                    if (*pat).syn.id == (*(*syn_hf::runtime_state()).syn_block).sync_id
                        && (*pat).kind == 2
                    {
                        validate_current_state();
                        push_current_state(index);
                        let rt = &mut *syn_hf::runtime_state();
                        let last = rt.current_state.len() - 1;
                        let patterns = ga_slice(&(*rt.syn_block).patterns);
                        update_si_attr_in(&mut rt.current_state, patterns, last, |id| {
                            reovim_syntax_id_attr(id)
                        });
                        break;
                    }
                }
            }
            *field::<[i32; 3]>(window, syn_hf::win_cursor()) = cursor;
            *syn_hf::curwin() = saved_window;
            *syn_hf::curbuf() = saved_buffer;
        } else if (*(*syn_hf::runtime_state()).syn_block).sync_flags & 2 != 0 {
            let break_line = if (*(*syn_hf::runtime_state()).syn_block).sync_maxlines != 0
                && start_line > (*(*syn_hf::runtime_state()).syn_block).sync_maxlines
            {
                start_line - (*(*syn_hf::runtime_state()).syn_block).sync_maxlines
            } else {
                0
            };
            let mut found_end = Pos { line: 0, col: 0 };
            let mut end_line = start_line;
            let mut line = start_line;
            loop {
                line -= 1;
                if line <= break_line {
                    break;
                }
                syn_hf::poll();
                if *syn_hf::got_int() {
                    invalidate_current_state();
                    (*syn_hf::runtime_state()).current_lnum = start_line;
                    break;
                }
                if !last_valid.is_null() && line == (*last_valid).lnum {
                    load_current_state(&*last_valid);
                    break;
                }
                if line > 1 && syn_match_linecont(line - 1) != 0 {
                    continue;
                }
                validate_current_state();
                (*syn_hf::runtime_state()).current_lnum = line;
                while (*syn_hf::runtime_state()).current_lnum < end_line {
                    syn_start_line();
                    loop {
                        if !syn_finish_line(true)
                            || (*syn_hf::runtime_state()).current_state.is_empty()
                        {
                            break;
                        }
                        let last_idx = (*syn_hf::runtime_state()).current_state.len() - 1;
                        let si = ptr::addr_of_mut!(
                            (&mut *syn_hf::runtime_state()).current_state[last_idx]
                        );
                        if (*si).match_end.line > start_line {
                            (*syn_hf::runtime_state()).current_lnum = end_line;
                            break;
                        }
                        if (*si).idx < 0 {
                            found_flags = 0;
                            found_index = -1;
                        } else {
                            let pat = ptr::addr_of_mut!(
                                ga_slice_mut::<SynPattern>(
                                    &mut (*(*syn_hf::runtime_state()).syn_block).patterns
                                )[(*si).idx as usize]
                            );
                            found_flags = (*pat).flags;
                            found_index = (*pat).sync_idx;
                        }
                        found_line = (*syn_hf::runtime_state()).current_lnum;
                        found_column = (*syn_hf::runtime_state()).current_col;
                        found_end = (*si).match_end;
                        if found_end.line > (*syn_hf::runtime_state()).current_lnum {
                            (*syn_hf::runtime_state()).current_lnum = found_end.line;
                            (*syn_hf::runtime_state()).current_col = found_end.col;
                            if (*syn_hf::runtime_state()).current_lnum >= end_line {
                                break;
                            }
                        } else if found_end.col > (*syn_hf::runtime_state()).current_col {
                            (*syn_hf::runtime_state()).current_col = found_end.col;
                        } else {
                            (*syn_hf::runtime_state()).current_col += 1;
                        }
                        let old = (*syn_hf::runtime_state()).current_col;
                        if *syn_hf::line(
                            (*syn_hf::runtime_state()).syn_buf,
                            (*syn_hf::runtime_state()).current_lnum,
                        )
                        .add((*syn_hf::runtime_state()).current_col as usize)
                            != 0
                        {
                            (*syn_hf::runtime_state()).current_col += 1;
                        }
                        check_state_ends();
                        (*syn_hf::runtime_state()).current_col = old;
                    }
                    (*syn_hf::runtime_state()).current_lnum += 1;
                }
                if found_flags != 0 {
                    clear_current_state();
                    if found_index >= 0 {
                        push_current_state(found_index);
                        let rt = &mut *syn_hf::runtime_state();
                        let last = rt.current_state.len() - 1;
                        let patterns = ga_slice(&(*rt.syn_block).patterns);
                        update_si_attr_in(&mut rt.current_state, patterns, last, |id| {
                            reovim_syntax_id_attr(id)
                        });
                    }
                    if found_flags & 0x10 != 0 {
                        (*syn_hf::runtime_state()).current_lnum = found_end.line;
                        (*syn_hf::runtime_state()).current_col = found_end.col;
                        if !(*syn_hf::runtime_state()).current_state.is_empty() {
                            let last_idx = (*syn_hf::runtime_state()).current_state.len() - 1;
                            let si = ptr::addr_of_mut!(
                                (&mut *syn_hf::runtime_state()).current_state[last_idx]
                            );
                            (*si).highlight_start = Pos {
                                line: found_line,
                                col: found_column,
                            };
                            update_si_end(&mut *si, (*syn_hf::runtime_state()).current_col, true);
                            let rt = &mut *syn_hf::runtime_state();
                            check_keepend_slice(&mut rt.current_state, rt.keepend_level);
                        }
                        syn_finish_line(false);
                        (*syn_hf::runtime_state()).current_lnum += 1;
                    } else {
                        (*syn_hf::runtime_state()).current_lnum = start_line;
                    }
                    break;
                }
                end_line = line;
                invalidate_current_state();
            }
            if line <= break_line {
                invalidate_current_state();
                (*syn_hf::runtime_state()).current_lnum = break_line + 1;
            }
        }
        validate_current_state();
    }
}
#[repr(C)]
pub struct SynCluster {
    name: *mut u8,
    upper: *mut u8,
    list: *mut i16,
}
#[repr(C)]
pub struct Keyword {
    next: *mut Keyword,
    syn: SpSyn,
    next_list: *mut i16,
    flags: i32,
    cchar: i32,
    name: [u8; 0],
}
fn window_block() -> *mut SynBlock {
    // SAFETY: `window_block` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { load(*syn_hf::curwin(), syn_hf::win_s()) }
}
fn is_empty_hash_item(item: &crate::hashtab::HashItem) -> bool {
    item.key.is_null() || item.key == syn_hf::hash_removed()
}
fn syn_clear_pattern(block: &SynBlock, index: i32) {
    // SAFETY: `syn_clear_pattern` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let pats = ga_slice::<SynPattern>(&block.patterns);
        let pat = &pats[index as usize];
        crate::allocation::xfree(pat.pattern.cast());
        syn_hf::regfree(pat.prog.cast());
        if index == 0 || pats[(index - 1) as usize].kind != 2 {
            crate::allocation::xfree(pat.cont_list.cast());
            crate::allocation::xfree(pat.next_list.cast());
            crate::allocation::xfree(pat.syn.cont_in_list.cast());
        }
    }
}
/// Sentinel `SynPattern.sync_idx` value meaning `grouphere NONE` / `groupthere NONE` (no target).
const NONE_IDX: i32 = -2;

/// Maintain `SynPattern.sync_idx` invariants after removing `patterns[removed_index]` and shifting
/// subsequent entries down by 1.
/// Any sync pattern (`HL_SYNC`) targeting `removed_index` is reset to `NONE_IDX`; any target at a
/// higher index is decremented by 1 so it keeps referencing the shifted pattern.
fn adjust_sync_indices_on_remove(patterns: &mut [SynPattern], removed_index: i32) {
    for pat in patterns {
        if pat.flags & HL_SYNC != 0 && pat.sync_idx >= 0 {
            if pat.sync_idx == removed_index {
                pat.sync_idx = NONE_IDX;
            } else if pat.sync_idx > removed_index {
                pat.sync_idx -= 1;
            }
        }
    }
}

fn syn_remove_pattern(block: &mut SynBlock, index: i32) {
    // SAFETY: `syn_remove_pattern` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if ga_slice::<SynPattern>(&block.patterns)[index as usize].flags & HL_FOLD != 0 {
            block.folditems -= 1;
        }
        syn_clear_pattern(block, index);
        let new_len = remove_pattern_at_slice(
            ga_slice_mut::<SynPattern>(&mut block.patterns),
            index as usize,
        );
        block.patterns.len = new_len as i32;
    }
}
fn syn_clear_keyword(id: i32, table: &mut HashTable) {
    // SAFETY: `syn_clear_keyword` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        crate::hashtab::reovim_hash_lock(table);
        let mut remaining = table.used;
        if remaining > 0 {
            let slots = core::slice::from_raw_parts_mut(table.array, table.mask + 1);
            for slot in slots {
                if remaining == 0 {
                    break;
                }
                if is_empty_hash_item(slot) {
                    continue;
                }
                remaining -= 1;
                let mut previous: *mut Keyword = ptr::null_mut();
                let mut entry = slot
                    .key
                    .sub(mem::offset_of!(Keyword, name))
                    .cast_mut()
                    .cast::<Keyword>();
                while !entry.is_null() {
                    if i32::from((*entry).syn.id) == id {
                        let next = (*entry).next;
                        if previous.is_null() {
                            if next.is_null() {
                                syn_hf::hash_remove(table, slot as *mut _);
                            } else {
                                slot.key = ptr::addr_of!((*next).name).cast();
                            }
                        } else {
                            (*previous).next = next;
                        }
                        crate::allocation::xfree((*entry).next_list.cast());
                        crate::allocation::xfree((*entry).syn.cont_in_list.cast());
                        crate::allocation::xfree(entry.cast());
                        entry = next;
                    } else {
                        previous = entry;
                        entry = (*entry).next;
                    }
                }
            }
        }
        syn_hf::hash_unlock(table);
    }
}
fn clear_keywtab(table: &mut HashTable) {
    // SAFETY: `clear_keywtab` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut remaining = table.used;
        if remaining > 0 {
            let slots = core::slice::from_raw_parts(table.array, table.mask + 1);
            for slot in slots {
                if remaining == 0 {
                    break;
                }
                if is_empty_hash_item(slot) {
                    continue;
                }
                remaining -= 1;
                let mut entry = slot
                    .key
                    .sub(mem::offset_of!(Keyword, name))
                    .cast_mut()
                    .cast::<Keyword>();
                while !entry.is_null() {
                    let next = (*entry).next;
                    crate::allocation::xfree((*entry).next_list.cast());
                    crate::allocation::xfree((*entry).syn.cont_in_list.cast());
                    crate::allocation::xfree(entry.cast());
                    entry = next;
                }
            }
        }
        syn_hf::hash_clear(table);
        crate::hashtab::reovim_hash_init(table);
    }
}
fn syntax_clear(block: &mut SynBlock) {
    let block: *mut SynBlock = block;
    // SAFETY: `syntax_clear` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        (*block).error = false;
        (*block).slow = false;
        (*block).ic = 0;
        (*block).foldlevel = 0;
        (*block).spell = 0;
        (*block).containedin = 0;
        (*block).conceal = 0;
        clear_keywtab(&mut (*block).keywords);
        clear_keywtab(&mut (*block).keywords_ic);
        for index in (0..(*block).patterns.len).rev() {
            syn_clear_pattern(&*block, index);
        }
        garray::clear(ptr::addr_of_mut!((*block).patterns));
        for entry in ga_slice_mut::<SynCluster>(&mut (*block).clusters)
            .iter_mut()
            .rev()
        {
            crate::allocation::xfree(entry.name.cast());
            crate::allocation::xfree(entry.upper.cast());
            crate::allocation::xfree(entry.list.cast());
        }
        garray::clear(ptr::addr_of_mut!((*block).clusters));
        (*block).spell_cluster = 0;
        (*block).nospell_cluster = 0;
        (*block).sync_flags = 0;
        (*block).sync_minlines = 0;
        (*block).sync_maxlines = 0;
        (*block).sync_linebreaks = 0;
        syn_hf::regfree((*block).linecont_prog.cast());
        (*block).linecont_prog = ptr::null_mut();
        crate::allocation::xfree((*block).linecont_pattern.cast());
        (*block).linecont_pattern = ptr::null_mut();
        (*block).folditems = 0;
        syn_hf::clear_option(field(block.cast(), syn_hf::block_isk()));
        syn_stack_free_all(&mut *block);
        invalidate_current_state();
        syn_hf::set_running_syn_inc_tag(0);
    }
}
export!(entry_body "syntax_clear", entry_syntax_clear, reovim_syntax_clear, (block:*mut SynBlock)->(), syntax_clear(&mut *block));
fn syntax_sync_clear() {
    // SAFETY: `syntax_sync_clear` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        for i in (0..(*window_block()).patterns.len).rev() {
            if ga_slice::<SynPattern>(&(*window_block()).patterns)[i as usize].syncing {
                syn_remove_pattern(&mut *window_block(), i);
            }
        }
        (*window_block()).sync_flags = 0;
        (*window_block()).sync_minlines = 0;
        (*window_block()).sync_maxlines = 0;
        (*window_block()).sync_linebreaks = 0;
        syn_hf::regfree((*window_block()).linecont_prog.cast());
        (*window_block()).linecont_prog = ptr::null_mut();
        crate::allocation::xfree((*window_block()).linecont_pattern.cast());
        (*window_block()).linecont_pattern = ptr::null_mut();
        syn_hf::clear_option(field(window_block().cast(), syn_hf::block_isk()));
        syn_stack_free_all(&mut *window_block());
    }
}
fn syn_clear_one(id: i32, syncing: bool) {
    // SAFETY: `syn_clear_one` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if !syncing {
            syn_clear_keyword(id, &mut (*window_block()).keywords);
            syn_clear_keyword(id, &mut (*window_block()).keywords_ic);
        }
        for index in (0..(*window_block()).patterns.len).rev() {
            let pat = ptr::addr_of_mut!(
                ga_slice_mut::<SynPattern>(&mut (*window_block()).patterns)[index as usize]
            );
            if i32::from((*pat).syn.id) != id || (*pat).syncing != syncing {
                continue;
            }
            syn_remove_pattern(&mut *window_block(), index);
        }
    }
}
fn reset_synblock(window: reovim_state::typed_refs::WindowRef) {
    let window = window.as_ptr();
    // SAFETY: `reset_synblock` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if load::<*mut SynBlock>(window, syn_hf::win_s())
            != field::<SynBlock>(load(window, syn_hf::win_buffer()), syn_hf::buf_s())
        {
            syntax_clear(&mut *load::<*mut SynBlock>(window, syn_hf::win_s()));
            crate::allocation::xfree(load::<*mut c_void>(window, syn_hf::win_s()));
            *field::<*mut SynBlock>(window, syn_hf::win_s()) =
                field(load(window, syn_hf::win_buffer()), syn_hf::buf_s());
        }
    }
}
export!(entry_body "reset_synblock", entry_reset_synblock, reovim_reset_synblock, (window:*mut c_void)->(), reset_synblock(reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)));
#[allow(clippy::too_many_arguments)]
unsafe fn add_keyword(
    name: *mut u8,
    length: usize,
    id: i32,
    flags: i32,
    contained: *mut i16,
    next: *mut i16,
    cchar: i32,
) {
    // SAFETY: `add_keyword` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut folded = [0u8; 81];
        let (text, text_len) = if (*window_block()).ic != 0 {
            let p = syn_hf::foldcase(name, length as i32, folded.as_mut_ptr(), 81);
            (p, std::ffi::CStr::from_ptr(p.cast()).count_bytes())
        } else {
            (name, length)
        };
        let entry = crate::allocation::xmalloc(mem::offset_of!(Keyword, name) + text_len + 1)
            .cast::<Keyword>();
        let key = ptr::addr_of_mut!((*entry).name).cast::<u8>();
        let copy_len = std::ffi::CStr::from_ptr(text.cast()).count_bytes() + 1;
        let src = core::slice::from_raw_parts(text, copy_len);
        let dst = core::slice::from_raw_parts_mut(key, copy_len);
        dst.copy_from_slice(src);
        (*entry).syn.id = id as i16;
        (*entry).syn.inc_tag = syn_hf::current_syn_inc_tag();
        (*entry).flags = flags;
        (*entry).cchar = cchar;
        (*entry).syn.cont_in_list = if contained.is_null() {
            ptr::null_mut()
        } else {
            alloc_id_list(id_list_slice(contained), true)
        };
        if !contained.is_null() {
            (*window_block()).containedin = 1;
        }
        (*entry).next_list = if next.is_null() {
            ptr::null_mut()
        } else {
            alloc_id_list(id_list_slice(next), true)
        };
        let hash = reovim_state::reovim_hash_hash(key.cast());
        let block = window_block();
        let table = if (*block).ic != 0 {
            ptr::addr_of_mut!((*block).keywords_ic)
        } else {
            ptr::addr_of_mut!((*block).keywords)
        };
        let slot = crate::hashtab::reovim_hash_lookup(
            (*table).array,
            (*table).mask,
            key,
            std::ffi::CStr::from_ptr(key.cast()).count_bytes(),
            hash,
            syn_hf::hash_removed(),
        );
        if is_empty_hash_item(&*slot) {
            (*entry).next = ptr::null_mut();
            syn_hf::hash_add(table, slot, key, hash);
        } else {
            (*entry).next = (*slot)
                .key
                .sub(mem::offset_of!(Keyword, name))
                .cast_mut()
                .cast::<Keyword>();
            (*slot).key = key;
        }
    }
}
fn decode_id_list_prefix(first: i16, inc_tag: i32, flags: i32) -> Option<bool> {
    if !(20000..23000).contains(&first) {
        return Some(true);
    }
    let top = flags & 1 == 0 || flags & 0x80000 != 0;
    let matches = if first < 21000 {
        i32::from(first) - 20000 == inc_tag
    } else if first < 22000 {
        i32::from(first) - 21000 == inc_tag && top
    } else {
        i32::from(first) - 22000 == inc_tag && !top
    };
    matches.then_some(false)
}
unsafe fn in_id_list(mut si: *mut StateItem, list: *mut i16, syn: *mut SpSyn, flags: i32) -> i32 {
    // SAFETY: `in_id_list` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let id = (*syn).id;
        if !si.is_null() && !(*syn).cont_in_list.is_null() && (*si).flags & HL_MATCH == 0 {
            while (*si).flags & HL_TRANS_CONT != 0
                && si > (*syn_hf::runtime_state()).current_state.as_mut_ptr()
            {
                si = si.sub(1);
            }
            if (*si).idx >= 0 {
                let pat = ptr::addr_of_mut!(
                    ga_slice_mut::<SynPattern>(
                        &mut (*(*syn_hf::runtime_state()).syn_block).patterns
                    )[(*si).idx as usize]
                );
                if in_id_list(
                    ptr::null_mut(),
                    (*syn).cont_in_list,
                    ptr::addr_of_mut!((*pat).syn),
                    (*pat).flags,
                ) != 0
                {
                    return 1;
                }
            }
        }
        if list.is_null() {
            return 0;
        }
        if list == usize::MAX as *mut i16 {
            return i32::from(flags & 1 == 0);
        }
        let ids = id_list_slice(list);
        let Some((&first, rest)) = ids.split_first() else {
            return 0;
        };
        let Some(positive) = decode_id_list_prefix(first, (*syn).inc_tag, flags) else {
            return 0;
        };
        let search = if positive { ids } else { rest };
        for &value in search {
            if value == id {
                return i32::from(positive);
            }
            if value >= 23000 {
                let nested =
                    ga_slice::<SynCluster>(&(*(*syn_hf::runtime_state()).syn_block).clusters)
                        [(i32::from(value) - 23000) as usize]
                        .list;
                if !nested.is_null() && syn_hf::depth() < 30 {
                    syn_hf::set_depth(syn_hf::depth() + 1);
                    let found = in_id_list(ptr::null_mut(), nested, syn, flags);
                    syn_hf::set_depth(syn_hf::depth() - 1);
                    if found != 0 {
                        return i32::from(positive);
                    }
                }
            }
        }
        i32::from(!positive)
    }
}

unsafe fn keyword_from_slot(
    slot: *mut crate::hashtab::HashItem,
    si: *mut StateItem,
) -> *mut Keyword {
    // SAFETY: `keyword_from_slot` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if !is_empty_hash_item(&*slot) {
            let mut entry = (*slot)
                .key
                .sub(mem::offset_of!(Keyword, name))
                .cast_mut()
                .cast::<Keyword>();
            while !entry.is_null() {
                let found = if !((*syn_hf::runtime_state()).current_next_list).is_null() {
                    in_id_list(
                        ptr::null_mut(),
                        (*syn_hf::runtime_state()).current_next_list,
                        ptr::addr_of_mut!((*entry).syn),
                        0,
                    ) != 0
                } else if si.is_null() {
                    (*entry).flags & 1 == 0
                } else {
                    in_id_list(
                        si,
                        (*si).cont_list,
                        ptr::addr_of_mut!((*entry).syn),
                        (*entry).flags,
                    ) != 0
                };
                if found {
                    return entry;
                }
                entry = (*entry).next;
            }
        }
        ptr::null_mut()
    }
}
#[inline]
fn syn_chartab_is_ascii_word(chartab: &[u64; 4], byte: u8) -> bool {
    byte != 0 && byte < 128 && (chartab[usize::from(byte) >> 6] & (1u64 << (byte & 63))) != 0
}
// ASCII keyword classification reads the live buffer table installed by save_chartab.
// Unicode and invalid multibyte input retain the existing host owner.
#[inline]
unsafe fn syntax_word(text: *const u8, buffer: *mut c_void) -> bool {
    // SAFETY: `syntax_word` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let byte = *text;
        if byte < 128 {
            let chartab = &*field::<[u64; 4]>(buffer, syn_hf::buf_chartab());
            syn_chartab_is_ascii_word(chartab, byte)
        } else {
            syn_hf::word(text.cast_mut(), buffer)
        }
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn check_keyword_id(
    line: *mut u8,
    start: i32,
    end: *mut i32,
    flags: *mut i32,
    next: *mut *mut i16,
    si: *mut StateItem,
    cchar: *mut i32,
) -> i32 {
    // SAFETY: `check_keyword_id` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let text = line.add(start as usize);
        let mut len = 0;
        loop {
            let at = text.add(len as usize);
            // An ASCII base can still own following combining characters.
            len += if *at != 0 && (*at).is_ascii() && (*at.add(1)).is_ascii() {
                1
            } else {
                syn_hf::advance(at)
            };
            // No syntax keyword can exceed the existing 80-byte key limit.
            if len > 80 {
                return 0;
            }
            if !syntax_word(text.add(len as usize), (*syn_hf::runtime_state()).syn_buf) {
                break;
            }
        }
        let block = (*syn_hf::runtime_state()).syn_block;
        let mut entry = ptr::null_mut();
        if (*block).keywords.used != 0 {
            let table = &(*block).keywords;
            let slot = crate::hashtab::reovim_hash_find_len(
                table.array,
                table.mask,
                text,
                len as usize,
                syn_hf::hash_removed(),
            );
            entry = keyword_from_slot(slot, si);
        }
        if entry.is_null() && (*(*syn_hf::runtime_state()).syn_block).keywords_ic.used != 0 {
            let mut storage = [0u8; 81];
            let key = storage.as_mut_ptr();
            syn_hf::foldcase(text, len, key, 81);
            let table = ptr::addr_of_mut!((*(*syn_hf::runtime_state()).syn_block).keywords_ic);
            let slot = crate::hashtab::reovim_hash_find(
                (*table).array,
                (*table).mask,
                key,
                syn_hf::hash_removed(),
            );
            entry = keyword_from_slot(slot, si);
        }
        if !entry.is_null() {
            *end = start + len;
            *flags = (*entry).flags;
            *next = (*entry).next_list;
            *cchar = (*entry).cchar;
            i32::from((*entry).syn.id)
        } else {
            0
        }
    }
}
use crate::ffi::libc_ext::strcmp;

/// Pure Safe Rust formatter for a single-`%s` C format template (preserving raw non-UTF-8 bytes).
fn format_single_str_template_into(out: &mut [u8], template: &[u8], arg: &[u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    let limit = out.len() - 1;
    let mut pos = 0usize;
    let mut i = 0usize;
    let mut substituted = false;
    while i < template.len() && pos < limit {
        if template[i] == b'%' && i + 1 < template.len() {
            match template[i + 1] {
                b'%' => {
                    out[pos] = b'%';
                    pos += 1;
                    i += 2;
                    continue;
                }
                b's' if !substituted => {
                    substituted = true;
                    let take = arg.len().min(limit - pos);
                    out[pos..pos + take].copy_from_slice(&arg[..take]);
                    pos += take;
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        out[pos] = template[i];
        pos += 1;
        i += 1;
    }
    out[pos] = 0;
    pos
}
use crate::grapheme::utf8proc_grapheme_break_stateful;
use crate::text_unicode::reovim_utf8proc_decompose_casefold as utf8proc_decompose_char;

use crate::startup::globals_retired;
use reovim_base::hashtab_retired::HASH_REMOVED as hash_removed;

thread_local! {
    static SYN_TM: Cell<*mut u64> = const { Cell::new(ptr::null_mut()) };
    static CURRENT_SYN_INC_TAG: Cell<i32> = const { Cell::new(0) };
    static RUNNING_SYN_INC_TAG: Cell<i32> = const { Cell::new(0) };
    static SYN_TIME_ON: Cell<bool> = const { Cell::new(false) };
    static DID_SYNTAX_ONOFF: Cell<bool> = const { Cell::new(false) };
    static REOVIM_SYNTAX_CHANGEDTICK: Cell<i64> = const { Cell::new(0) };
    static REOVIM_SYNTAX_DEPTH: Cell<i32> = const { Cell::new(0) };
    static LAST_MATCHGROUP: Cell<i32> = const { Cell::new(0) };
    static SYN_CMDLINEP: Cell<*mut *mut u8> = const { Cell::new(ptr::null_mut()) };
    static EXPAND_WHAT: Cell<i32> = const { Cell::new(0) };
    static REOVIM_SYNTAX_TRY_NEXT_COLUMN: Cell<bool> = const { Cell::new(false) };
    static REOVIM_SYNTAX_STATE: UnsafeCell<SynRuntime> = const {
        UnsafeCell::new(SynRuntime {
            current_attr: 0,
            current_id: 0,
            current_trans_id: 0,
            current_flags: 0,
            current_seqnr: 0,
            current_sub_char: 0,
            keepend_level: -1,
            next_seqnr: 1,
            next_match_col: 0,
            next_match_m_endpos: Pos { line: 0, col: 0 },
            next_match_h_startpos: Pos { line: 0, col: 0 },
            next_match_h_endpos: Pos { line: 0, col: 0 },
            next_match_idx: 0,
            next_match_flags: 0,
            next_match_eos_pos: Pos { line: 0, col: 0 },
            next_match_eoe_pos: Pos { line: 0, col: 0 },
            next_match_end_idx: 0,
            next_match_extmatch: ptr::null_mut(),
            current_lnum: 0,
            current_col: 0,
            current_state_stored: false,
            current_finished: false,
            current_state: Vec::new(),
            current_state_valid: false,
            current_next_list: ptr::null_mut(),
            current_next_flags: 0,
            current_line_id: 0,
            syn_win: ptr::null_mut(),
            syn_buf: ptr::null_mut(),
            syn_block: ptr::null_mut(),
        })
    };
}

static SYNTAX_SUBCOMMAND_NAMES: [&core::ffi::CStr; 19] = [
    c"case",
    c"clear",
    c"cluster",
    c"conceal",
    c"enable",
    c"foldlevel",
    c"include",
    c"iskeyword",
    c"keyword",
    c"list",
    c"manual",
    c"match",
    c"on",
    c"off",
    c"region",
    c"reset",
    c"spell",
    c"sync",
    c"",
];

fn reovim_syntax_subcommand_count() -> usize {
    SYNTAX_SUBCOMMAND_NAMES.len()
}
fn reovim_syntax_subcommand_name(i: usize) -> *mut u8 {
    SYNTAX_SUBCOMMAND_NAMES[i].as_ptr().cast_mut().cast()
}
unsafe extern "C" fn reovim_syntax_subcommand_call(i: usize, args: *mut c_void, syncing: i32) {
    // SAFETY: `reovim_syntax_subcommand_call` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        match i {
            0 => syn_cmd_toggle(args, SynToggleCmd::Case),
            1 => syn_cmd_clear(args, syncing),
            2 => syn_cmd_cluster(args, syncing),
            3 => syn_cmd_toggle(args, SynToggleCmd::Conceal),
            4 => syn_cmd_onoff(args, c"syntax".as_ptr().cast_mut().cast()),
            5 => syn_cmd_toggle(args, SynToggleCmd::Foldlevel),
            6 => syn_cmd_include(args, syncing),
            7 => syn_cmd_iskeyword(args, syncing),
            8 => syn_cmd_keyword(args, syncing),
            9 => syn_cmd_list(args, syncing),
            10 => syn_cmd_onoff(args, c"manual".as_ptr().cast_mut().cast()),
            11 => syn_cmd_match(args, syncing),
            12 => syn_cmd_onoff(args, c"syntax".as_ptr().cast_mut().cast()),
            13 => syn_cmd_onoff(args, c"nosyntax".as_ptr().cast_mut().cast()),
            14 => syn_cmd_region(args, syncing),
            15 => {
                command_next(args, syn_hf::check_nextcmd(command_argument(args)));
                if !command_skipped(args) {
                    reovim_syntax_init_highlight(true, true);
                }
            }
            16 => syn_cmd_toggle(args, SynToggleCmd::Spell),
            17 => syn_cmd_sync(args, syncing),
            _ => syn_cmd_list(args, syncing),
        }
    }
}
use crate::highlight_group::boundary::reovim_group_highlight_group_name as reovim_syntax_group_name;
use crate::highlight_group::boundary::reovim_group_highlight_link_id as reovim_syntax_group_link;
use crate::highlight_group::boundary::reovim_group_highlight_num_groups as reovim_syntax_group_count;
use crate::highlight_group::boundary::syn_id2attr as reovim_syntax_id_attr;
use crate::highlight_group::init_highlight as reovim_syntax_init_highlight;
use crate::highlight_group::reovim_syn_list_header as reovim_syntax_list_header;
use crate::highlight_group::reovim_syn_name2id_len as reovim_syntax_group_id;
use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later as reovim_syntax_redraw_buffer;
use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later as reovim_syntax_redraw;
unsafe extern "C" fn reovim_syntax_source_cb(
    num_fnames: i32,
    fnames: *mut *mut u8,
    all: bool,
    _cookie: *mut c_void,
) -> bool {
    // SAFETY: `reovim_syntax_source_cb` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if num_fnames <= 0 {
            return false;
        }
        let count = if all { num_fnames } else { 1 };
        for i in 0..count {
            let _ = reovim_state::upcalls_runtime::reovim_upcall_rt_do_source(
                *fnames.add(i as usize),
                false,
                0,
                ptr::null_mut(),
            );
        }
        true
    }
}
use crate::highlight_group::reovim_syn_check_group as reovim_syntax_check_group;
/// Pure Safe Rust formatter for `"E890: Trailing char after ']': <kw>]<tail>\0"`.
/// Preserves arbitrary raw bytes without lossy UTF-8 conversion.
fn format_keyword_trailing_error_into(out: &mut [u8], kw: &[u8], tail: &[u8]) -> usize {
    const PREFIX: &[u8] = b"E890: Trailing char after ']': ";
    if out.is_empty() {
        return 0;
    }
    let limit = out.len() - 1;
    let mut pos = 0usize;
    for chunk in [PREFIX, kw, b"]", tail] {
        let take = chunk.len().min(limit.saturating_sub(pos));
        out[pos..pos + take].copy_from_slice(&chunk[..take]);
        pos += take;
    }
    out[pos] = 0;
    pos
}

fn report_keyword_trailing_error(kw_bytes: &[u8], tail_bytes: &[u8]) {
    // SAFETY: `error_buffer()` has `io_capacity()` writable bytes on the main editor thread.
    unsafe {
        let out = core::slice::from_raw_parts_mut(
            crate::message::host::error_buffer(),
            crate::message::host::io_capacity(),
        );
        let _ = format_keyword_trailing_error_into(out, kw_bytes, tail_bytes);
        crate::message::reovim_semsg();
    }
}

#[derive(Debug, PartialEq, Eq)]
enum SynKeywordError {
    MissingCloseBracket(Vec<u8>),
    TrailingChars { prefix: Vec<u8>, trailing: Vec<u8> },
}

/// Pure Safe Rust expander for `:syntax keyword` optional-tail syntax (`wh[ile]` -> `wh`, `whi`,
/// `whil`, `while`), replacing raw pointer `ptr::copy` mutation in `syn_cmd_keyword`.
fn expand_syn_keyword_optional(
    raw_kw: &[u8],
    mut advance: impl FnMut(&[u8]) -> usize,
    mut emit: impl FnMut(&[u8]),
) -> Result<(), SynKeywordError> {
    let Some(open_idx) = raw_kw.iter().position(|&b| b == b'[') else {
        emit(raw_kw);
        return Ok(());
    };
    let mut expanded = Vec::with_capacity(raw_kw.len());
    expanded.extend_from_slice(&raw_kw[..open_idx]);
    let mut tail = &raw_kw[open_idx + 1..];
    loop {
        emit(&expanded);
        match tail.first().copied() {
            None => return Err(SynKeywordError::MissingCloseBracket(expanded)),
            Some(b']') => {
                if tail.len() > 1 {
                    return Err(SynKeywordError::TrailingChars {
                        prefix: expanded,
                        trailing: tail[1..].to_vec(),
                    });
                }
                return Ok(());
            }
            Some(_) => {
                let step = advance(tail).max(1).min(tail.len());
                expanded.extend_from_slice(&tail[..step]);
                tail = &tail[step..];
            }
        }
    }
}

/// Pure Safe Rust formatter for `@cluster` completion entries into `xp_buf`.
fn format_cluster_completion_name(name: &[u8], out: &mut [u8]) -> usize {
    if out.len() < 2 {
        if let Some(first) = out.first_mut() {
            *first = 0;
        }
        return 0;
    }
    let copy_len = name.len().min(out.len() - 2);
    out[0] = b'@';
    out[1..1 + copy_len].copy_from_slice(&name[..copy_len]);
    out[1 + copy_len] = 0;
    1 + copy_len
}

#[cfg(test)]
mod syntax_safe_tests {
    use super::format_keyword_trailing_error_into;

    #[test]
    fn formats_e890_preserving_raw_non_utf8_bytes_and_truncating_safely() {
        let mut buf = [0xAAu8; 64];
        let n = format_keyword_trailing_error_into(&mut buf, b"foo\xff", b"bar");
        assert_eq!(&buf[..n], b"E890: Trailing char after ']': foo\xff]bar");
        assert_eq!(buf[n], 0);

        let mut tiny = [0xAAu8; 10];
        let n2 = format_keyword_trailing_error_into(&mut tiny, b"kw", b"tail");
        assert_eq!(n2, 9);
        assert_eq!(&tiny[..10], b"E890: Tra\0");
    }
}

/// Slice up to the first `0` sentinel (or full slice if none).
fn id_list_until_zero(slice: &[i16]) -> &[i16] {
    let end = slice.iter().position(|&v| v == 0).unwrap_or(slice.len());
    &slice[..end]
}

// SAFETY: immutable host table pointing to process-lifetime Native/Rust globals.
/// Read a NUL-terminated (`0`-terminated) native `i16` ID list as a safe slice.
/// # Safety
/// `list` must be null or point to a valid `0`-terminated `i16` array.
unsafe fn id_list_slice<'a>(list: *const i16) -> &'a [i16] {
    if list.is_null() {
        return &[];
    }
    let mut len = 0usize;
    // SAFETY: Caller guarantees `list` is `0`-terminated.
    unsafe {
        while *list.add(len) != 0 {
            len += 1;
        }
        core::slice::from_raw_parts(list, len)
    }
}

/// Allocate a `0`-terminated native `i16` ID list from a Rust slice.
/// Returns null if `ids` is empty and `allow_empty` is false.
fn alloc_id_list(ids: &[i16], allow_empty: bool) -> *mut i16 {
    if ids.is_empty() && !allow_empty {
        return ptr::null_mut();
    }
    // SAFETY: Native allocator returns a valid allocation of `(ids.len() + 1) * 2` bytes.
    unsafe {
        let output =
            crate::allocation::xmalloc((ids.len() + 1) * mem::size_of::<i16>()).cast::<i16>();
        let dst = core::slice::from_raw_parts_mut(output, ids.len() + 1);
        dst[..ids.len()].copy_from_slice(ids);
        dst[ids.len()] = 0;
        output
    }
}

/// Pure safe Rust sorted set union (`add == true`) or difference (`add == false`) of two ID lists.
fn merge_id_lists(first: &[i16], second: &[i16], add: bool) -> Vec<i16> {
    let mut a = first.to_vec();
    let mut b = second.to_vec();
    a.sort_unstable();
    b.sort_unstable();
    let mut out = Vec::with_capacity(if add { a.len() + b.len() } else { a.len() });
    let (mut i, mut j) = (0usize, 0usize);
    while i < a.len() && j < b.len() {
        if a[i] < b[j] {
            out.push(a[i]);
            i += 1;
        } else {
            if add {
                out.push(b[j]);
            }
            if a[i] == b[j] {
                i += 1;
            }
            j += 1;
        }
    }
    out.extend_from_slice(&a[i..]);
    if add {
        out.extend_from_slice(&b[j..]);
    }
    out
}

/// Compare raw bytes against an already ASCII-uppercased candidate slice without allocating.
fn slice_eq_ascii_upper(raw: &[u8], upper: &[u8]) -> bool {
    raw.len() == upper.len()
        && raw
            .iter()
            .zip(upper.iter())
            .all(|(&a, &b)| a.to_ascii_uppercase() == b)
}

fn find_cluster_id_slice(block: &SynBlock, name: &[u8]) -> i32 {
    // SAFETY: `block` is a live `SynBlock` whose `clusters` GArray holds `SynCluster` entries.
    unsafe {
        for (index, entry) in ga_slice::<SynCluster>(&block.clusters)
            .iter()
            .enumerate()
            .rev()
        {
            if !entry.upper.is_null() {
                let candidate_bytes = std::ffi::CStr::from_ptr(entry.upper.cast()).to_bytes();
                if slice_eq_ascii_upper(name, candidate_bytes) {
                    return index as i32 + 23000;
                }
            }
        }
        0
    }
}

fn syn_combine_list_slice(first: &mut *mut i16, second: &[i16], operation: ClusterOp) {
    // SAFETY: `first` holds a nullable `0`-terminated native `i16` list owned by syntax state.
    unsafe {
        if (*first).is_null() || operation == ClusterOp::Contains {
            if operation == ClusterOp::Contains {
                crate::allocation::xfree((*first).cast());
            }
            if matches!(operation, ClusterOp::Contains | ClusterOp::Add) {
                *first = alloc_id_list(second, false);
            }
            return;
        }
        let merged = merge_id_lists(id_list_slice(*first), second, operation == ClusterOp::Add);
        let output = alloc_id_list(&merged, false);
        crate::allocation::xfree((*first).cast());
        *first = output;
    }
}

fn syn_incl_toplevel(id: i32, flags: &mut i32) {
    // SAFETY: `window_block()` is live on the main editor thread.
    unsafe {
        if *flags & 1 != 0 || (*window_block()).topgroup == 0 {
            return;
        }
        *flags |= 1 | 0x80000;
        if (*window_block()).topgroup >= 23000 {
            let index = (*window_block()).topgroup - 23000;
            let list_ref = &mut ga_slice_mut::<SynCluster>(&mut (*window_block()).clusters)
                [index as usize]
                .list;
            syn_combine_list_slice(list_ref, &[id as i16], ClusterOp::Add);
        }
    }
}
unsafe fn syn_check_cluster(name: *mut u8, length: i32) -> i32 {
    // SAFETY: `name` has at least `length` readable bytes and `window_block()` is live.
    unsafe {
        let len = length.max(0) as usize;
        let bytes = core::slice::from_raw_parts(name, len);
        let id = find_cluster_id_slice(&*window_block(), bytes);
        if id == 0 {
            let owned = syn_hf::strndup(name, len);
            syn_add_cluster(owned)
        } else {
            id
        }
    }
}
unsafe fn syn_add_cluster(name: *mut u8) -> i32 {
    // SAFETY: `syn_add_cluster` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if (*window_block()).clusters.data.is_null() {
            (*window_block()).clusters.itemsize = mem::size_of::<SynCluster>() as i32;
            garray::reovim_ga_set_growsize(ptr::addr_of_mut!((*window_block()).clusters), 10);
        }
        let length = (*window_block()).clusters.len;
        if length >= 32767 - 23000 {
            (crate::value::typval_retired::reovim_value_message)(
                c"E848: Too many syntax clusters".as_ptr().cast(),
            );
            crate::allocation::xfree(name.cast());
            return 0;
        }
        let idx = ga_extend_zeroed::<SynCluster>(&mut (*window_block()).clusters, 1);
        let entry =
            ptr::addr_of_mut!(ga_slice_mut::<SynCluster>(&mut (*window_block()).clusters)[idx]);
        (*entry).name = name;
        (*entry).upper = syn_hf::save_upper(name, 0, false);
        (*entry).list = ptr::null_mut();
        // STRICMP in C: ASCII case only, not the UTF-8 folding of strcmp_ic.
        let bytes = std::ffi::CStr::from_ptr(name.cast()).to_bytes();
        if bytes.eq_ignore_ascii_case(b"Spell") {
            (*window_block()).spell_cluster = length + 23000;
        }
        if bytes.eq_ignore_ascii_case(b"NoSpell") {
            (*window_block()).nospell_cluster = length + 23000;
        }
        length + 23000
    }
}
fn get_group_name_bytes(arg: &[u8]) -> (usize, Option<usize>) {
    let end = skiptowhite_offset(arg);
    let next = end + skipwhite_offset(&arg[end..]);
    let first = arg.first().copied().unwrap_or(0);
    if matches!(first, 0 | b'\n' | b'|' | b'"') || next >= arg.len() {
        (end, None)
    } else {
        (end, Some(next))
    }
}

fn syntime_clear() {
    // SAFETY: `syntime_clear` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if !syntax_present(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *syn_hf::curwin(),
        )) {
            let text =
                syn_hf::translate(c"No Syntax items defined for this buffer".as_ptr().cast());
            crate::message::reovim_msg(text, 0);
            return;
        }
        for pat in ga_slice_mut::<SynPattern>(&mut (*window_block()).patterns) {
            pat.time.clear();
        }
    }
}
#[repr(C)]
pub struct TimeEntry {
    total: u64,
    count: i32,
    matched: i32,
    slowest: u64,
    average: u64,
    id: i32,
    pattern: *mut u8,
}
fn compare_syntime_totals(a: u64, b: u64) -> i32 {
    if a == b {
        0
    } else if (b.wrapping_sub(a) as i64) < 0 {
        -1
    } else {
        1
    }
}
fn syntime_arg_name(index: i32) -> Option<&'static core::ffi::CStr> {
    match index {
        0 => Some(c"on"),
        1 => Some(c"off"),
        2 => Some(c"clear"),
        3 => Some(c"report"),
        _ => None,
    }
}
fn get_syntime_arg(_xp: *mut c_void, index: i32) -> *mut u8 {
    syntime_arg_name(index).map_or(ptr::null_mut(), |name| name.as_ptr().cast_mut().cast())
}
export!(safe_entry "get_syntime_arg", entry_get_syntime_arg, reovim_get_syntime_arg, get_syntime_arg,(_xp:*mut c_void,index:i32)->*mut u8);
fn syn_get_sub_char() -> i32 {
    // SAFETY: `syn_get_sub_char` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { (*syn_hf::runtime_state()).current_sub_char }
}
export!(safe_entry "syn_get_sub_char", entry_syn_get_sub_char, reovim_syn_get_sub_char, syn_get_sub_char,()->i32);
fn skipwhite_offset(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|&byte| byte != b' ' && byte != b'\t')
        .unwrap_or(bytes.len())
}
fn skiptowhite_offset(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|&byte| byte == b' ' || byte == b'\t')
        .unwrap_or(bytes.len())
}
use crate::menu::registry::skipwhite;
fn ends_command(byte: u8) -> bool {
    matches!(byte, 0 | b'|' | b'"' | b'\n')
}
unsafe fn command_argument(args: *mut c_void) -> *mut u8 {
    // SAFETY: `command_argument` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { load(args, syn_hf::ex_arg()) }
}
unsafe fn command_skipped(args: *mut c_void) -> bool {
    // SAFETY: `command_skipped` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { load::<i32>(args, syn_hf::ex_skip()) != 0 }
}
unsafe fn command_next(args: *mut c_void, p: *mut u8) {
    // SAFETY: `command_next` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        *field::<*mut u8>(args, syn_hf::ex_nextcmd()) = p;
    }
}
fn parse_syn_conceal_arg(arg: &[u8]) -> Option<Option<i32>> {
    if arg.is_empty() {
        return Some(None);
    }
    let word = &arg[..skiptowhite_offset(arg)];
    if word.eq_ignore_ascii_case(b"on") {
        Some(Some(1))
    } else if word.eq_ignore_ascii_case(b"off") {
        Some(Some(0))
    } else {
        None
    }
}

fn parse_syn_case_arg(arg: &[u8]) -> Option<Option<i32>> {
    if arg.is_empty() {
        return Some(None);
    }
    let word = &arg[..skiptowhite_offset(arg)];
    if word.eq_ignore_ascii_case(b"match") {
        Some(Some(0))
    } else if word.eq_ignore_ascii_case(b"ignore") {
        Some(Some(1))
    } else {
        None
    }
}

/// Parses `:syntax foldlevel` arguments.
/// Returns `Ok(None)` for empty query, `Ok(Some(0|1))` for `start`/`minimum`,
/// or `Err(offset)` pointing to the invalid or trailing argument.
fn parse_syn_foldlevel_arg(arg: &[u8]) -> Result<Option<i32>, usize> {
    if arg.is_empty() {
        return Ok(None);
    }
    let end = skiptowhite_offset(arg);
    let word = &arg[..end];
    let val = if word.eq_ignore_ascii_case(b"start") {
        0
    } else if word.eq_ignore_ascii_case(b"minimum") {
        1
    } else {
        return Err(0);
    };
    let rest = end + skipwhite_offset(&arg[end..]);
    if rest < arg.len() {
        return Err(rest);
    }
    Ok(Some(val))
}

fn parse_syn_spell_arg(arg: &[u8]) -> Option<Option<i32>> {
    if arg.is_empty() {
        return Some(None);
    }
    let word = &arg[..skiptowhite_offset(arg)];
    if word.eq_ignore_ascii_case(b"toplevel") {
        Some(Some(1))
    } else if word.eq_ignore_ascii_case(b"notoplevel") {
        Some(Some(2))
    } else if word.eq_ignore_ascii_case(b"default") {
        Some(Some(0))
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SynToggleCmd {
    Conceal,
    Case,
    Foldlevel,
    Spell,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SynToggleOutcome {
    Done { redraw: bool },
    Message(&'static core::ffi::CStr, bool),
    IllegalArg(usize),
}

fn apply_syn_toggle_cmd(
    cmd: SynToggleCmd,
    block: &mut SynBlock,
    arg_bytes: &[u8],
) -> SynToggleOutcome {
    match cmd {
        SynToggleCmd::Conceal => match parse_syn_conceal_arg(arg_bytes) {
            Some(None) => SynToggleOutcome::Message(
                if block.conceal != 0 {
                    c"syntax conceal on"
                } else {
                    c"syntax conceal off"
                },
                false,
            ),
            Some(Some(val)) => {
                block.conceal = val;
                SynToggleOutcome::Done { redraw: false }
            }
            None => SynToggleOutcome::IllegalArg(0),
        },
        SynToggleCmd::Case => match parse_syn_case_arg(arg_bytes) {
            Some(None) => SynToggleOutcome::Message(
                if block.ic != 0 {
                    c"syntax case ignore"
                } else {
                    c"syntax case match"
                },
                false,
            ),
            Some(Some(val)) => {
                block.ic = val;
                SynToggleOutcome::Done { redraw: false }
            }
            None => SynToggleOutcome::IllegalArg(0),
        },
        SynToggleCmd::Foldlevel => match parse_syn_foldlevel_arg(arg_bytes) {
            Ok(None) => match block.foldlevel {
                0 => SynToggleOutcome::Message(c"syntax foldlevel start", false),
                1 => SynToggleOutcome::Message(c"syntax foldlevel minimum", false),
                _ => SynToggleOutcome::Done { redraw: false },
            },
            Ok(Some(val)) => {
                block.foldlevel = val;
                SynToggleOutcome::Done { redraw: false }
            }
            Err(0) => SynToggleOutcome::IllegalArg(0),
            Err(rest_off) => {
                let word = &arg_bytes[..skiptowhite_offset(arg_bytes)];
                block.foldlevel = i32::from(word.eq_ignore_ascii_case(b"minimum"));
                SynToggleOutcome::IllegalArg(rest_off)
            }
        },
        SynToggleCmd::Spell => match parse_syn_spell_arg(arg_bytes) {
            Some(None) => SynToggleOutcome::Message(
                match block.spell {
                    1 => c"syntax spell toplevel",
                    2 => c"syntax spell notoplevel",
                    _ => c"syntax spell default",
                },
                true,
            ),
            Some(Some(val)) => {
                block.spell = val;
                SynToggleOutcome::Done { redraw: true }
            }
            None => SynToggleOutcome::IllegalArg(0),
        },
    }
}

unsafe fn syn_cmd_toggle(args: *mut c_void, cmd: SynToggleCmd) {
    // SAFETY: `syn_cmd_toggle` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let arg = command_argument(args);
        command_next(args, syn_hf::find_nextcmd(arg));
        if command_skipped(args) {
            return;
        }
        let arg_bytes = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
        match apply_syn_toggle_cmd(cmd, &mut *window_block(), arg_bytes) {
            SynToggleOutcome::Done { redraw } => {
                if redraw {
                    reovim_syntax_redraw(*syn_hf::curwin(), 40);
                }
            }
            SynToggleOutcome::Message(msg, redraw) => {
                syn_hf::error(21, msg.as_ptr().cast());
                if redraw {
                    reovim_syntax_redraw(*syn_hf::curwin(), 40);
                }
            }
            SynToggleOutcome::IllegalArg(off) => syn_hf::error(0, arg.add(off)),
        }
    }
}
unsafe fn syn_cmd_iskeyword(args: *mut c_void, _syncing: i32) {
    // SAFETY: `syn_cmd_iskeyword` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if command_skipped(args) {
            return;
        }
        let arg = skipwhite(command_argument(args));
        if *arg == 0 {
            syn_hf::puts(c"\n".as_ptr().cast());
            let option = load::<*mut u8>(window_block().cast(), syn_hf::block_isk());
            if option != empty_option() {
                syn_hf::puts(c"syntax iskeyword ".as_ptr().cast());
                syn_hf::msg_outtrans(option, 0, false);
            } else {
                let text = syn_hf::translate(c"syntax iskeyword not set".as_ptr().cast());
                syn_hf::msg_outtrans(text, 0, false);
            }
        } else {
            // Original prefix match accepts any argument beginning with 'clear'.
            let arg_bytes = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
            if arg_bytes.len() >= 5 && arg_bytes[..5].eq_ignore_ascii_case(b"clear") {
                let buf_tab = *field::<[u8; CHARTAB_LEN]>(*syn_hf::curbuf(), syn_hf::buf_chartab());
                *field::<[u8; CHARTAB_LEN]>(window_block().cast(), syn_hf::block_chartab()) =
                    buf_tab;
                syn_hf::clear_option(field(window_block().cast(), syn_hf::block_isk()));
            } else {
                let saved = *field::<[u8; CHARTAB_LEN]>(*syn_hf::curbuf(), syn_hf::buf_chartab());
                let option = load::<*mut u8>(*syn_hf::curbuf(), syn_hf::buf_isk());
                *field::<*mut u8>(*syn_hf::curbuf(), syn_hf::buf_isk()) = syn_hf::duplicate(arg);
                let _ = syn_hf::init_chartab(*syn_hf::curbuf(), false);
                let updated = *field::<[u8; CHARTAB_LEN]>(*syn_hf::curbuf(), syn_hf::buf_chartab());
                *field::<[u8; CHARTAB_LEN]>(window_block().cast(), syn_hf::block_chartab()) =
                    updated;
                *field::<[u8; CHARTAB_LEN]>(*syn_hf::curbuf(), syn_hf::buf_chartab()) = saved;
                syn_hf::clear_option(field(window_block().cast(), syn_hf::block_isk()));
                *field::<*mut u8>(window_block().cast(), syn_hf::block_isk()) =
                    load(*syn_hf::curbuf(), syn_hf::buf_isk());
                *field::<*mut u8>(*syn_hf::curbuf(), syn_hf::buf_isk()) = option;
            }
        }
        reovim_syntax_redraw(*syn_hf::curwin(), 40);
    }
}
unsafe fn syn_cmd_clear(args: *mut c_void, syncing: i32) {
    // SAFETY: `syn_cmd_clear` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut arg = command_argument(args);
        command_next(args, syn_hf::find_nextcmd(arg));
        if command_skipped(args) || (*window_block()).topgroup != 0 {
            return;
        }
        if ends_command(*arg) {
            if syncing != 0 {
                syntax_sync_clear();
            } else {
                syntax_clear(&mut *window_block());
                if window_block()
                    == field::<SynBlock>(
                        load(*syn_hf::curwin(), syn_hf::win_buffer()),
                        syn_hf::buf_s(),
                    )
                {
                    syn_hf::unlet(c"b:current_syntax".as_ptr().cast(), 16, true);
                }
                syn_hf::unlet(c"w:current_syntax".as_ptr().cast(), 16, true);
            }
        } else {
            while !ends_command(*arg) {
                let end = arg.add(skiptowhite_offset(
                    core::ffi::CStr::from_ptr(arg.cast()).to_bytes(),
                ));
                if *arg == b'@' {
                    let len = (end.offset_from(arg) as i32 - 1).max(0) as usize;
                    let id = find_cluster_id_slice(
                        &*window_block(),
                        core::slice::from_raw_parts(arg.add(1), len),
                    );
                    if id == 0 {
                        syn_hf::error(1, arg);
                        break;
                    }
                    let entry = &mut ga_slice_mut::<SynCluster>(&mut (*window_block()).clusters)
                        [(id - 23000) as usize];
                    crate::allocation::xfree(entry.list.cast());
                    entry.list = ptr::null_mut();
                } else {
                    let id = reovim_syntax_group_id(arg, end.offset_from(arg) as usize);
                    if id == 0 {
                        syn_hf::error(3, arg);
                        break;
                    }
                    syn_clear_one(id, syncing != 0);
                }
                arg = skipwhite(end);
            }
        }
        reovim_syntax_redraw_buffer(35);
        syn_stack_free_all(&mut *window_block());
    }
}
fn syn_print_sync_info(block: &SynBlock, include_lines: bool) {
    // SAFETY: `syn_print_sync_info` upholds native syntax message host invariants.
    unsafe {
        if include_lines && (block.sync_maxlines > 0 || block.sync_minlines > 0) {
            syn_hf::puts(c"; ".as_ptr().cast());
            if block.sync_minlines == i32::MAX {
                syn_hf::puts(syn_hf::translate(c"from the first line".as_ptr().cast()));
            } else {
                if block.sync_minlines > 0 {
                    syn_hf::puts(syn_hf::translate(c"minimal ".as_ptr().cast()));
                    syn_hf::outnum(block.sync_minlines);
                    if block.sync_maxlines != 0 {
                        syn_hf::puts(c", ".as_ptr().cast());
                    }
                }
                if block.sync_maxlines > 0 {
                    syn_hf::puts(syn_hf::translate(c"maximal ".as_ptr().cast()));
                    syn_hf::outnum(block.sync_maxlines);
                }
                syn_hf::puts(syn_hf::translate(c" lines before top line".as_ptr().cast()));
            }
        }
        if block.sync_linebreaks > 0 {
            syn_hf::puts(syn_hf::translate(c"; match ".as_ptr().cast()));
            syn_hf::outnum(block.sync_linebreaks);
            syn_hf::puts(syn_hf::translate(c" line breaks".as_ptr().cast()));
        }
    }
}
#[repr(C)]
pub struct KeyValue {
    key: i32,
    value: *mut u8,
    length: usize,
}
/// Decoded entry from a `0`-terminated syntax group/cluster ID list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SyntaxIdEntry {
    All,
    AllBut,
    Top,
    Contained,
    Cluster(i32),
    Group(i32),
}

/// Classify a single non-zero syntax ID list entry into a typed `SyntaxIdEntry`.
pub(crate) fn classify_syntax_id(raw_id: i16, has_next: bool) -> SyntaxIdEntry {
    let id = i32::from(raw_id);
    if (20000..21000).contains(&id) {
        if has_next {
            SyntaxIdEntry::AllBut
        } else {
            SyntaxIdEntry::All
        }
    } else if (21000..22000).contains(&id) {
        SyntaxIdEntry::Top
    } else if (22000..23000).contains(&id) {
        SyntaxIdEntry::Contained
    } else if id >= 23000 {
        SyntaxIdEntry::Cluster(id - 23000)
    } else {
        SyntaxIdEntry::Group(id - 1)
    }
}

unsafe fn put_id_list(name: *const u8, list: *const i16, hl_id: i32) {
    // SAFETY: `put_id_list` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        syn_hf::puts_hl(name, hl_id, false);
        syn_hf::putchar(i32::from(b'='));
        let ids = id_list_slice(list);
        for (idx, &raw_id) in ids.iter().enumerate() {
            let has_next = idx + 1 < ids.len();
            match classify_syntax_id(raw_id, has_next) {
                SyntaxIdEntry::AllBut => syn_hf::puts(c"ALLBUT".as_ptr().cast()),
                SyntaxIdEntry::All => syn_hf::puts(c"ALL".as_ptr().cast()),
                SyntaxIdEntry::Top => syn_hf::puts(c"TOP".as_ptr().cast()),
                SyntaxIdEntry::Contained => syn_hf::puts(c"CONTAINED".as_ptr().cast()),
                SyntaxIdEntry::Cluster(cluster_idx) => {
                    syn_hf::putchar(i32::from(b'@'));
                    syn_hf::msg_outtrans(
                        ga_slice::<SynCluster>(&(*window_block()).clusters)[cluster_idx as usize]
                            .name,
                        0,
                        false,
                    );
                }
                SyntaxIdEntry::Group(group_idx) => {
                    syn_hf::msg_outtrans(reovim_syntax_group_name(group_idx), 0, false);
                }
            }
            if has_next {
                syn_hf::putchar(i32::from(b','));
            }
        }
        syn_hf::putchar(i32::from(b' '));
    }
}
fn syn_list_cluster(index: i32) {
    // SAFETY: `syn_list_cluster` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut end_column = 15;
        syn_hf::putchar(i32::from(b'\n'));
        let entry = &ga_slice::<SynCluster>(&(*window_block()).clusters)[index as usize];
        syn_hf::msg_outtrans(entry.name, 0, false);
        if reovim_base::editor_globals::msg_col() >= end_column {
            end_column = reovim_base::editor_globals::msg_col() + 1;
        }
        if *syn_hf::columns() <= end_column {
            end_column = *syn_hf::columns() - 1;
        }
        syn_hf::advance_col(end_column);
        let list = ga_slice::<SynCluster>(&(*window_block()).clusters)[index as usize].list;
        if !list.is_null() {
            put_id_list(
                c"cluster".as_ptr().cast(),
                list,
                syn_hf::directory_highlight(),
            );
        } else {
            syn_hf::puts_hl(
                c"cluster".as_ptr().cast(),
                syn_hf::directory_highlight(),
                false,
            );
            syn_hf::puts(c"=NONE".as_ptr().cast());
        }
    }
}
unsafe fn put_pattern(name: *const u8, delimiter: i32, pat: *const SynPattern, hl_id: i32) {
    // SAFETY: `put_pattern` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if syn_hf::last_matchgroup() != i32::from((*pat).match_id) {
            syn_hf::set_last_matchgroup(i32::from((*pat).match_id));
            syn_hf::puts_hl(c"matchgroup".as_ptr().cast(), hl_id, false);
            syn_hf::putchar(i32::from(b'='));
            syn_hf::msg_outtrans(
                if syn_hf::last_matchgroup() == 0 {
                    c"NONE".as_ptr().cast_mut().cast()
                } else {
                    reovim_syntax_group_name(syn_hf::last_matchgroup() - 1)
                },
                0,
                false,
            );
            syn_hf::putchar(i32::from(b' '));
        }
        syn_hf::puts_hl(name, hl_id, false);
        syn_hf::putchar(delimiter);
        let separators = b"/+=-#@\"|'^&";
        let mut index = 0;
        while std::ffi::CStr::from_ptr((*pat).pattern.cast())
            .to_bytes()
            .contains(&separators[index])
        {
            index += 1;
            if index == separators.len() {
                index = 0;
                break;
            }
        }
        syn_hf::putchar(i32::from(separators[index]));
        syn_hf::msg_outtrans((*pat).pattern, 0, false);
        syn_hf::putchar(i32::from(separators[index]));
        let names = [c"ms=", c"me=", c"hs=", c"he=", c"rs=", c"re=", c"lc="];
        let mut first = true;
        for (i, name) in names.iter().enumerate() {
            let mask = 1 << i;
            if i32::from((*pat).off_flags) & (mask + (mask << 7)) == 0 {
                continue;
            }
            if !first {
                syn_hf::putchar(i32::from(b','));
            }
            syn_hf::puts(name.as_ptr().cast());
            let n = (*pat).offsets[i];
            if i != 6 {
                syn_hf::putchar(i32::from(if i32::from((*pat).off_flags) & mask != 0 {
                    b's'
                } else {
                    b'e'
                }));
                if n > 0 {
                    syn_hf::putchar(i32::from(b'+'));
                }
            }
            if n != 0 || i == 6 {
                syn_hf::outnum(n);
            }
            first = false;
        }
        syn_hf::putchar(i32::from(b' '));
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn find_endpos(
    mut index: i32,
    start: *mut Pos,
    match_end: *mut Pos,
    highlight_end: *mut Pos,
    flags: *mut i32,
    end_end: *mut Pos,
    end_index: *mut i32,
    start_ext: *mut ExtMatch,
) {
    // SAFETY: `find_endpos` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if index < 0 {
            return;
        }
        if (*ptr::addr_of_mut!(
            ga_slice_mut::<SynPattern>(&mut (*(*syn_hf::runtime_state()).syn_block).patterns)
                [index as usize]
        ))
        .kind
            != 2
        {
            *highlight_end = *start;
            return;
        }
        while (*ptr::addr_of_mut!(
            ga_slice_mut::<SynPattern>(&mut (*(*syn_hf::runtime_state()).syn_block).patterns)
                [index as usize]
        ))
        .kind
            == 2
        {
            index += 1;
        }
        let skip = if (*ptr::addr_of_mut!(
            ga_slice_mut::<SynPattern>(&mut (*(*syn_hf::runtime_state()).syn_block).patterns)
                [index as usize]
        ))
        .kind
            == 4
        {
            let p = ptr::addr_of_mut!(
                ga_slice_mut::<SynPattern>(&mut (*(*syn_hf::runtime_state()).syn_block).patterns)
                    [index as usize]
            );
            index += 1;
            p
        } else {
            ptr::null_mut()
        };
        crate::regex::reovim_unref_extmatch(*crate::regex::ext_in());
        *crate::regex::ext_in() = crate::regex::reovim_ref_extmatch(start_ext);
        let mut column = (*start).col;
        let first_end = index;
        let mut best_storage = empty_multi_match();
        let best = &mut best_storage as *mut crate::regex::MultiMatch;
        let mut m_storage = empty_multi_match();
        let m = &mut m_storage as *mut crate::regex::MultiMatch;
        let chartab_guard = ChartabGuard::install();
        let mut had_match = false;
        loop {
            let mut best_index = -1;
            index = first_end;
            while index < (*(*syn_hf::runtime_state()).syn_block).patterns.len {
                let pat = ptr::addr_of_mut!(
                    ga_slice_mut::<SynPattern>(
                        &mut (*(*syn_hf::runtime_state()).syn_block).patterns
                    )[index as usize]
                );
                if (*pat).kind != 3 {
                    break;
                }
                let leading = (column - (*pat).offsets[6]).max(0);
                (*m).ic = (*pat).ic;
                (*m).prog = (*pat).prog.cast();
                let matched = syn_regexec(&mut *m, (*start).line, leading, &mut (*pat).time);
                (*pat).prog = (*m).prog.cast();
                if matched && (best_index == -1 || (*m).start[0].col < (*best).start[0].col) {
                    best_index = index;
                    (*best).start[0] = (*m).start[0];
                    (*best).end[0] = (*m).end[0];
                }
                index += 1;
            }
            if best_index == -1 {
                break;
            }
            if !skip.is_null() {
                let leading = (column - (*skip).offsets[6]).max(0);
                (*m).ic = (*skip).ic;
                (*m).prog = (*skip).prog.cast();
                let matched = syn_regexec(&mut *m, (*start).line, leading, &mut (*skip).time);
                (*skip).prog = (*m).prog.cast();
                if matched && (*m).start[0].col <= (*best).start[0].col {
                    let mut pos = Pos { line: 0, col: 0 };
                    syn_apply_match_offset(&mut pos, &*m, &*skip, 1, 1, false);
                    if pos.line > (*start).line {
                        break;
                    }
                    let len = syn_hf::line_len((*syn_hf::runtime_state()).syn_buf, (*start).line);
                    column = advance_skip_column(column, pos.col, (*m).end[0].col, len);
                    if column >= len {
                        break;
                    }
                    continue;
                }
            }
            let pat = ptr::addr_of_mut!(
                ga_slice_mut::<SynPattern>(&mut (*(*syn_hf::runtime_state()).syn_block).patterns)
                    [best_index as usize]
            );
            syn_apply_match_offset(&mut *match_end, &*best, &*pat, 1, 1, false);
            if (*match_end).line == (*start).line && (*match_end).col < (*start).col {
                (*match_end).col = (*start).col;
            }
            syn_apply_match_offset(&mut *end_end, &*best, &*pat, 3, 1, false);
            if (*end_end).line == (*start).line && (*end_end).col < (*start).col {
                (*end_end).col = (*start).col;
            }
            clamp_pos(&mut *end_end, *match_end);
            if (*pat).match_id != (*pat).syn.id && (*pat).match_id != 0 {
                *end_index = best_index;
                *highlight_end = if i32::from((*pat).off_flags) & (1 << (5 + 7)) != 0 {
                    (*best).end[0]
                } else {
                    (*best).start[0]
                };
                (*highlight_end).col += (*pat).offsets[5];
                if (*highlight_end).line == (*start).line && (*highlight_end).col < (*start).col {
                    (*highlight_end).col = (*start).col;
                }
                clamp_pos(&mut *highlight_end, *match_end);
                *match_end = *highlight_end;
            } else {
                *end_index = 0;
                *highlight_end = *end_end;
            }
            *flags = (*pat).flags;
            had_match = true;
            break;
        }
        if !had_match {
            (*match_end).line = 0;
        }
        drop(chartab_guard);
        crate::regex::reovim_unref_extmatch(*crate::regex::ext_in());
        *crate::regex::ext_in() = ptr::null_mut();
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct KeywordListState {
    contained: i32,
    next: *const i16,
    containedin: *const i16,
    skipnl: i32,
    skipwhite: i32,
    skipempty: i32,
}

impl Default for KeywordListState {
    fn default() -> Self {
        Self {
            contained: 0,
            next: ptr::null(),
            containedin: ptr::null(),
            skipnl: 0,
            skipwhite: 0,
            skipempty: 0,
        }
    }
}

impl KeywordListState {
    fn needs_newline(&self, flags: i32, cont_in: *const i16, next: *const i16) -> bool {
        self.contained != flags & 1
            || self.skipnl != flags & 0x80
            || self.skipwhite != flags & 0x100
            || self.skipempty != flags & 0x200
            || self.containedin != cont_in
            || self.next != next
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

fn syn_list_keywords(id: i32, table: &HashTable, mut did_header: bool, hl_id: i32) -> bool {
    // SAFETY: `syn_list_keywords` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if table.used == 0 || table.array.is_null() {
            return did_header;
        }
        let mut prev = KeywordListState::default();
        let mut remaining = table.used;
        let buckets = core::slice::from_raw_parts(table.array, table.mask + 1);
        for slot in buckets {
            if remaining == 0 || *syn_hf::got_int() {
                break;
            }
            if is_empty_hash_item(slot) {
                continue;
            }
            remaining -= 1;
            let mut entry = slot
                .key
                .sub(mem::offset_of!(Keyword, name))
                .cast_mut()
                .cast::<Keyword>();
            while !entry.is_null() && !*syn_hf::got_int() {
                if i32::from((*entry).syn.id) == id {
                    let force_newline = prev.needs_newline(
                        (*entry).flags,
                        (*entry).syn.cont_in_list,
                        (*entry).next_list,
                    );
                    let outlen = if force_newline {
                        0
                    } else {
                        std::ffi::CStr::from_ptr(ptr::addr_of!((*entry).name).cast()).count_bytes()
                            as i32
                    };
                    if reovim_syntax_list_header(did_header, outlen, id, force_newline) {
                        prev.reset();
                    }
                    did_header = true;
                    if prev.contained != (*entry).flags & 1 {
                        syn_hf::puts_hl(c"contained".as_ptr().cast(), hl_id, false);
                        syn_hf::putchar(32);
                        prev.contained = (*entry).flags & 1;
                    }
                    if (*entry).syn.cont_in_list != prev.containedin.cast_mut() {
                        put_id_list(
                            c"containedin".as_ptr().cast(),
                            (*entry).syn.cont_in_list,
                            hl_id,
                        );
                        syn_hf::putchar(32);
                        prev.containedin = (*entry).syn.cont_in_list;
                    }
                    if (*entry).next_list != prev.next.cast_mut() {
                        put_id_list(c"nextgroup".as_ptr().cast(), (*entry).next_list, hl_id);
                        syn_hf::putchar(32);
                        prev.next = (*entry).next_list;
                        if (*entry).flags & 0x80 != 0 {
                            syn_hf::puts_hl(c"skipnl".as_ptr().cast(), hl_id, false);
                            syn_hf::putchar(32);
                            prev.skipnl = (*entry).flags & 0x80;
                        }
                        if (*entry).flags & 0x100 != 0 {
                            syn_hf::puts_hl(c"skipwhite".as_ptr().cast(), hl_id, false);
                            syn_hf::putchar(32);
                            prev.skipwhite = (*entry).flags & 0x100;
                        }
                        if (*entry).flags & 0x200 != 0 {
                            syn_hf::puts_hl(c"skipempty".as_ptr().cast(), hl_id, false);
                            syn_hf::putchar(32);
                            prev.skipempty = (*entry).flags & 0x200;
                        }
                    }
                    syn_hf::msg_outtrans(ptr::addr_of!((*entry).name).cast(), 0, false);
                }
                entry = (*entry).next;
            }
        }
        did_header
    }
}
fn syn_list_one(id: i32, syncing: bool, link_only: bool) {
    // SAFETY: `syn_list_one` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut did_header = false;
        let hl_id = syn_hf::directory_highlight();
        if !syncing {
            did_header = syn_list_keywords(id, &(*window_block()).keywords, false, hl_id);
            did_header = syn_list_keywords(id, &(*window_block()).keywords_ic, did_header, hl_id);
        }
        let mut index = 0;
        while index < (*window_block()).patterns.len && !*syn_hf::got_int() {
            let pat = ptr::addr_of_mut!(
                ga_slice_mut::<SynPattern>(&mut (*window_block()).patterns)[index as usize]
            );
            if i32::from((*pat).syn.id) != id || (*pat).syncing != syncing {
                index += 1;
                continue;
            }
            reovim_syntax_list_header(did_header, 0, id, true);
            did_header = true;
            syn_hf::set_last_matchgroup(0);
            if (*pat).kind == 1 {
                put_pattern(c"match".as_ptr().cast(), 32, pat, hl_id);
                syn_hf::putchar(32);
            } else if (*pat).kind == 2 {
                while ga_slice::<SynPattern>(&(*window_block()).patterns)[index as usize].kind == 2
                {
                    put_pattern(
                        c"start".as_ptr().cast(),
                        61,
                        ptr::addr_of_mut!(
                            ga_slice_mut::<SynPattern>(&mut (*window_block()).patterns)
                                [index as usize]
                        ),
                        hl_id,
                    );
                    index += 1;
                }
                if ga_slice::<SynPattern>(&(*window_block()).patterns)[index as usize].kind == 4 {
                    put_pattern(
                        c"skip".as_ptr().cast(),
                        61,
                        ptr::addr_of_mut!(
                            ga_slice_mut::<SynPattern>(&mut (*window_block()).patterns)
                                [index as usize]
                        ),
                        hl_id,
                    );
                    index += 1;
                }
                while index < (*window_block()).patterns.len
                    && ga_slice::<SynPattern>(&(*window_block()).patterns)[index as usize].kind == 3
                {
                    put_pattern(
                        c"end".as_ptr().cast(),
                        61,
                        ptr::addr_of_mut!(
                            ga_slice_mut::<SynPattern>(&mut (*window_block()).patterns)
                                [index as usize]
                        ),
                        hl_id,
                    );
                    index += 1;
                }
                index -= 1;
                syn_hf::putchar(32);
            }
            let names = [
                (0x1000, c"display"),
                (1, c"contained"),
                (4, c"oneline"),
                (HL_KEEPEND, c"keepend"),
                (HL_EXTEND, c"extend"),
                (0x800, c"excludenl"),
                (HL_TRANSP, c"transparent"),
                (HL_FOLD, c"fold"),
                (HL_CONCEAL, c"conceal"),
                (0x40000, c"concealends"),
            ];
            for (flag, name) in names {
                if (*pat).flags & flag != 0 {
                    syn_hf::puts_hl(name.as_ptr().cast(), hl_id, false);
                    syn_hf::putchar(32);
                }
            }
            if !(*pat).cont_list.is_null() {
                put_id_list(c"contains".as_ptr().cast(), (*pat).cont_list, hl_id);
            }
            if !(*pat).syn.cont_in_list.is_null() {
                put_id_list(
                    c"containedin".as_ptr().cast(),
                    (*pat).syn.cont_in_list,
                    hl_id,
                );
            }
            if !(*pat).next_list.is_null() {
                put_id_list(c"nextgroup".as_ptr().cast(), (*pat).next_list, hl_id);
                for (flag, name) in [
                    (0x100, c"skipwhite"),
                    (0x80, c"skipnl"),
                    (0x200, c"skipempty"),
                ] {
                    if (*pat).flags & flag != 0 {
                        syn_hf::puts_hl(name.as_ptr().cast(), hl_id, false);
                        syn_hf::putchar(32);
                    }
                }
            }
            if (*pat).flags & HL_SYNC != 0 {
                syn_hf::puts_hl(
                    if (*pat).flags & 0x10 != 0 {
                        c"grouphere".as_ptr().cast()
                    } else {
                        c"groupthere".as_ptr().cast()
                    },
                    hl_id,
                    false,
                );
                syn_hf::putchar(32);
                if (*pat).sync_idx >= 0 {
                    syn_hf::msg_outtrans(
                        reovim_syntax_group_name(
                            i32::from(
                                ga_slice::<SynPattern>(&(*window_block()).patterns)
                                    [(*pat).sync_idx as usize]
                                    .syn
                                    .id,
                            ) - 1,
                        ),
                        0,
                        false,
                    );
                } else {
                    syn_hf::puts(c"NONE".as_ptr().cast());
                }
                syn_hf::putchar(32);
            }
            index += 1;
        }
        if reovim_syntax_group_link(id - 1) != 0 && (did_header || link_only) && !*syn_hf::got_int()
        {
            reovim_syntax_list_header(did_header, 0, id, true);
            syn_hf::puts_hl(c"links to".as_ptr().cast(), hl_id, false);
            syn_hf::putchar(32);
            syn_hf::msg_outtrans(
                reovim_syntax_group_name(reovim_syntax_group_link(id - 1) - 1),
                0,
                false,
            );
        }
    }
}
unsafe fn syn_cmd_list(args: *mut c_void, syncing: i32) {
    // SAFETY: `syn_cmd_list` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut arg = command_argument(args);
        command_next(args, syn_hf::find_nextcmd(arg));
        if command_skipped(args) {
            return;
        }
        crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast());
        if !syntax_present(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *syn_hf::curwin(),
        )) {
            let text =
                syn_hf::translate(c"No Syntax items defined for this buffer".as_ptr().cast());
            crate::message::reovim_msg(text, 0);
            return;
        }
        if syncing != 0 {
            if (*window_block()).sync_flags & 1 != 0 {
                syn_hf::puts(syn_hf::translate(
                    c"syncing on C-style comments".as_ptr().cast(),
                ));
                syn_print_sync_info(&*window_block(), true);
            } else if (*window_block()).sync_flags & 2 != 0 {
                syn_hf::title(syn_hf::translate(
                    c"\n--- Syntax sync items ---".as_ptr().cast(),
                ));
                if (*window_block()).sync_minlines > 0
                    || (*window_block()).sync_maxlines > 0
                    || (*window_block()).sync_linebreaks > 0
                {
                    syn_hf::puts(syn_hf::translate(c"\nsyncing on items".as_ptr().cast()));
                    syn_print_sync_info(&*window_block(), true);
                }
                let mut id = 1;
                while id <= reovim_syntax_group_count() && !*syn_hf::got_int() {
                    syn_list_one(id, true, false);
                    id += 1;
                }
            } else if (*window_block()).sync_minlines == 0 {
                syn_hf::puts(syn_hf::translate(c"no syncing".as_ptr().cast()));
            } else {
                if (*window_block()).sync_minlines == i32::MAX {
                    syn_hf::puts(syn_hf::translate(
                        c"syncing starts at the first line".as_ptr().cast(),
                    ));
                } else {
                    syn_hf::puts(syn_hf::translate(c"syncing starts ".as_ptr().cast()));
                    syn_hf::outnum((*window_block()).sync_minlines);
                    syn_hf::puts(syn_hf::translate(c" lines before top line".as_ptr().cast()));
                }
                syn_print_sync_info(&*window_block(), false);
            }
            return;
        }
        syn_hf::title(syn_hf::translate(c"\n--- Syntax items ---".as_ptr().cast()));
        if ends_command(*arg) {
            let mut id = 1;
            while id <= reovim_syntax_group_count() && !*syn_hf::got_int() {
                syn_list_one(id, false, false);
                id += 1;
            }
            id = 0;
            while id < (*window_block()).clusters.len && !*syn_hf::got_int() {
                syn_list_cluster(id);
                id += 1;
            }
        } else {
            while !ends_command(*arg) && !*syn_hf::got_int() {
                let end = arg.add(skiptowhite_offset(
                    core::ffi::CStr::from_ptr(arg.cast()).to_bytes(),
                ));
                if *arg == b'@' {
                    let len = (end.offset_from(arg) as i32 - 1).max(0) as usize;
                    let id = find_cluster_id_slice(
                        &*window_block(),
                        core::slice::from_raw_parts(arg.add(1), len),
                    );
                    if id == 0 {
                        syn_hf::error(2, arg);
                    } else {
                        syn_list_cluster(id - 23000);
                    }
                } else {
                    let id = reovim_syntax_group_id(arg, end.offset_from(arg) as usize);
                    if id == 0 {
                        syn_hf::error(3, arg);
                    } else {
                        syn_list_one(id, false, true);
                    }
                }
                arg = skipwhite(end);
            }
        }
        command_next(args, syn_hf::check_nextcmd(arg));
    }
}
unsafe fn syn_cmd_onoff(args: *mut c_void, name: *mut u8) {
    // SAFETY: `syn_cmd_onoff` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        command_next(args, syn_hf::check_nextcmd(command_argument(args)));
        if !command_skipped(args) {
            syn_hf::set_did_syntax_onoff(true);
            let mut command = [0u8; 100];
            command[..3].copy_from_slice(b"so ");
            let tmpl = core::ffi::CStr::from_ptr(syn_hf::syntax_fname().cast()).to_bytes();
            let arg = if name.is_null() {
                &[][..]
            } else {
                core::ffi::CStr::from_ptr(name.cast()).to_bytes()
            };
            let _ = format_single_str_template_into(&mut command[3..], tmpl, arg);
            syn_hf::command(command.as_mut_ptr());
        }
    }
}
fn syn_maybe_enable() {
    // SAFETY: `syn_maybe_enable` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if !syn_hf::did_syntax_onoff() {
            let mut storage = [0usize; 128];
            let args = storage.as_mut_ptr().cast::<c_void>();
            *field::<*mut u8>(args, syn_hf::ex_arg()) = c"".as_ptr().cast_mut().cast();
            *field::<i32>(args, syn_hf::ex_skip()) = 0;
            syn_cmd_onoff(args, c"syntax".as_ptr().cast_mut().cast());
        }
    }
}
export!(safe_entry "syn_maybe_enable", entry_syn_maybe_enable, reovim_syn_maybe_enable, syn_maybe_enable,()->());
unsafe fn ex_syntax(args: *mut c_void) {
    // SAFETY: `ex_syntax` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let arg = command_argument(args);
        syn_hf::set_syn_cmdlinep(load(args, syn_hf::ex_cmdlinep()));
        let arg_bytes = std::ffi::CStr::from_ptr(arg.cast()).to_bytes();
        let name = ascii_alpha_prefix(arg_bytes);
        let end = arg.add(name.len());
        if command_skipped(args) {
            reovim_base::editor_globals::add_emsg_skip(1);
        }
        let mut i = 0;
        while i < reovim_syntax_subcommand_count() {
            if name == std::ffi::CStr::from_ptr(reovim_syntax_subcommand_name(i).cast()).to_bytes()
            {
                *field::<*mut u8>(args, syn_hf::ex_arg()) = skipwhite(end);
                reovim_syntax_subcommand_call(i, args, 0);
                break;
            }
            i += 1;
        }
        if i == reovim_syntax_subcommand_count() {
            let mut err_name = Vec::with_capacity(name.len() + 1);
            err_name.extend_from_slice(name);
            err_name.push(0);
            syn_hf::error(4, err_name.as_ptr());
        }
        if command_skipped(args) {
            reovim_base::editor_globals::add_emsg_skip(-1);
        }
    }
}
export!(entry "ex_syntax", entry_ex_syntax, reovim_ex_syntax, ex_syntax,(args:*mut c_void)->());
unsafe fn ex_ownsyntax(args: *mut c_void) {
    // SAFETY: `ex_ownsyntax` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if window_block()
            == field::<SynBlock>(
                load(*syn_hf::curwin(), syn_hf::win_buffer()),
                syn_hf::buf_s(),
            )
        {
            *field::<*mut SynBlock>(*syn_hf::curwin(), syn_hf::win_s()) =
                crate::allocation::xcalloc(1, syn_hf::block_size()).cast();
            crate::hashtab::reovim_hash_init(ptr::addr_of_mut!((*window_block()).keywords));
            crate::hashtab::reovim_hash_init(ptr::addr_of_mut!((*window_block()).keywords_ic));
            *field::<i32>(*syn_hf::curwin(), syn_hf::win_spell()) = 0;
            for offset in [
                syn_hf::block_spc(),
                syn_hf::block_spf(),
                syn_hf::block_spl(),
                syn_hf::block_spo(),
                syn_hf::block_isk(),
            ] {
                syn_hf::clear_option(field(window_block().cast(), offset));
            }
        }
        let mut old = syn_hf::get_var(c"b:current_syntax".as_ptr().cast());
        if !old.is_null() {
            old = syn_hf::duplicate(old);
        }
        let buf = *syn_hf::curbuf();
        let fname = *buf
            .cast::<u8>()
            .add(crate::value::window::BUF_FNAME)
            .cast::<*mut u8>();
        crate::autocmd::dispatch::reovim_autocmd_apply(
            110,
            command_argument(args),
            fname,
            true,
            buf,
        );
        let new = syn_hf::get_var(c"b:current_syntax".as_ptr().cast());
        if !new.is_null() {
            syn_hf::set_var(c"w:current_syntax".as_ptr().cast(), new);
        }
        if old.is_null() {
            syn_hf::unlet(c"b:current_syntax".as_ptr().cast(), 16, true);
        } else {
            syn_hf::set_var(c"b:current_syntax".as_ptr().cast(), old);
            crate::allocation::xfree(old.cast());
        }
    }
}
export!(entry "ex_ownsyntax", entry_ex_ownsyntax, reovim_ex_ownsyntax, ex_ownsyntax,(args:*mut c_void)->());
unsafe fn ex_syntime(args: *mut c_void) {
    // SAFETY: `ex_syntime` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let arg = command_argument(args);
        match std::ffi::CStr::from_ptr(arg.cast()).to_bytes() {
            b"on" => syn_hf::set_syn_time_on(true),
            b"off" => syn_hf::set_syn_time_on(false),
            b"clear" => syntime_clear(),
            b"report" => syntime_report(),
            _ => syn_hf::error(5, arg),
        }
    }
}
export!(entry "ex_syntime", entry_ex_syntime, reovim_ex_syntime, ex_syntime,(args:*mut c_void)->());
fn cmp_syntime_desc(a: u64, b: u64) -> core::cmp::Ordering {
    if a == b {
        core::cmp::Ordering::Equal
    } else if (b.wrapping_sub(a) as i64) < 0 {
        core::cmp::Ordering::Less
    } else {
        core::cmp::Ordering::Greater
    }
}
fn build_syntime_entries(
    patterns: &[SynPattern],
    mut divide: impl FnMut(u64, i32) -> u64,
) -> (Vec<TimeEntry>, u64, i32) {
    let mut entries = Vec::new();
    let mut total = 0u64;
    let mut total_count = 0i32;
    for pat in patterns {
        if pat.time.count > 0 {
            total = total.wrapping_add(pat.time.total);
            total_count += pat.time.count;
            entries.push(TimeEntry {
                total: pat.time.total,
                count: pat.time.count,
                matched: pat.time.matched,
                slowest: pat.time.slowest,
                average: divide(pat.time.total, pat.time.count),
                id: i32::from(pat.syn.id),
                pattern: pat.pattern,
            });
        }
    }
    entries.sort_by(|a, b| cmp_syntime_desc(a.total, b.total));
    (entries, total, total_count)
}

fn syntime_report() {
    // SAFETY: `syntime_report` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if !syntax_present(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *syn_hf::curwin(),
        )) {
            let text =
                syn_hf::translate(c"No Syntax items defined for this buffer".as_ptr().cast());
            crate::message::reovim_msg(text, 0);
            return;
        }
        let patterns = ga_slice::<SynPattern>(&(*window_block()).patterns);
        let (entries, total, total_count) =
            build_syntime_entries(patterns, |t, c| syn_hf::profile_divide(t, c));
        let mut profile_buf = [0u8; 32];
        syn_hf::title(syn_hf::translate(
            c"  TOTAL      COUNT  MATCH   SLOWEST     AVERAGE   NAME               PATTERN"
                .as_ptr()
                .cast(),
        ));
        syn_hf::puts(c"\n".as_ptr().cast());
        for entry in &entries {
            if *syn_hf::got_int() {
                break;
            }
            syn_hf::puts(reovim_features::profile::reovim_profile_msg(
                entry.total,
                profile_buf.as_mut_ptr(),
                profile_buf.len(),
            ));
            syn_hf::puts(c" ".as_ptr().cast());
            syn_hf::advance_col(13);
            syn_hf::outnum(entry.count);
            syn_hf::puts(c" ".as_ptr().cast());
            syn_hf::advance_col(20);
            syn_hf::outnum(entry.matched);
            syn_hf::puts(c" ".as_ptr().cast());
            syn_hf::advance_col(26);
            syn_hf::puts(reovim_features::profile::reovim_profile_msg(
                entry.slowest,
                profile_buf.as_mut_ptr(),
                profile_buf.len(),
            ));
            syn_hf::puts(c" ".as_ptr().cast());
            syn_hf::advance_col(38);
            syn_hf::puts(reovim_features::profile::reovim_profile_msg(
                entry.average,
                profile_buf.as_mut_ptr(),
                profile_buf.len(),
            ));
            syn_hf::puts(c" ".as_ptr().cast());
            syn_hf::advance_col(50);
            syn_hf::msg_outtrans(reovim_syntax_group_name(entry.id - 1), 0, false);
            syn_hf::puts(c" ".as_ptr().cast());
            syn_hf::advance_col(69);
            let length = if *syn_hf::columns() < 80 {
                20
            } else {
                *syn_hf::columns() - 70
            };
            let length =
                length.min(std::ffi::CStr::from_ptr(entry.pattern.cast()).count_bytes() as i32);
            syn_hf::msg_outtrans_len(entry.pattern, length, 0, false);
            syn_hf::puts(c"\n".as_ptr().cast());
        }
        if !*syn_hf::got_int() {
            syn_hf::puts(c"\n".as_ptr().cast());
            syn_hf::puts(reovim_features::profile::reovim_profile_msg(
                total,
                profile_buf.as_mut_ptr(),
                profile_buf.len(),
            ));
            syn_hf::advance_col(13);
            syn_hf::outnum(total_count);
            syn_hf::puts(c"\n".as_ptr().cast());
        }
    }
}

fn reset_expand_highlight() {
    // SAFETY: `reset_expand_highlight` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        reovim_base::editor_globals::set_include_link(0);
        *include_default_ptr() = 0;
        reovim_base::editor_globals::set_include_none(0);
    }
}
export!(safe_entry "reset_expand_highlight", entry_reset_expand_highlight, reovim_reset_expand_highlight, reset_expand_highlight,()->());
unsafe fn set_context_in_echohl_cmd(xp: *mut c_void, arg: *const u8) {
    // SAFETY: `set_context_in_echohl_cmd` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        *field::<i32>(xp, syn_hf::xp_context()) = syn_hf::expand_highlight();
        *field::<*mut u8>(xp, syn_hf::xp_pattern()) = arg.cast_mut();
        reovim_base::editor_globals::set_include_none(1);
    }
}
export!(entry "set_context_in_echohl_cmd", entry_set_context_in_echohl_cmd, reovim_set_context_in_echohl_cmd, set_context_in_echohl_cmd,(xp:*mut c_void,arg:*const u8)->());
fn prefix_case_bytes(slice: &[u8], token: &[u8]) -> bool {
    slice.len() <= token.len() && slice.eq_ignore_ascii_case(&token[..slice.len()])
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SyntaxCmdContext {
    Subcommand,
    ExpandWhat { pattern_offset: usize, what: i32 },
    Highlight { pattern_offset: usize },
    Nothing { pattern_offset: usize },
}
fn classify_syntax_cmd_context(arg: &[u8]) -> SyntaxCmdContext {
    if arg.is_empty() {
        return SyntaxCmdContext::Subcommand;
    }
    let word_end = skiptowhite_offset(arg);
    if word_end == arg.len() {
        return SyntaxCmdContext::Subcommand;
    }
    let pattern_offset = word_end + skipwhite_offset(&arg[word_end..]);
    let after_pattern = pattern_offset + skiptowhite_offset(&arg[pattern_offset..]);
    if after_pattern < arg.len() {
        return SyntaxCmdContext::Nothing { pattern_offset };
    }
    let cmd = &arg[..word_end];
    if prefix_case_bytes(cmd, b"case") {
        SyntaxCmdContext::ExpandWhat {
            pattern_offset,
            what: 1,
        }
    } else if prefix_case_bytes(cmd, b"spell") {
        SyntaxCmdContext::ExpandWhat {
            pattern_offset,
            what: 2,
        }
    } else if prefix_case_bytes(cmd, b"sync") {
        SyntaxCmdContext::ExpandWhat {
            pattern_offset,
            what: 3,
        }
    } else if prefix_case_bytes(cmd, b"list") {
        if arg.get(pattern_offset) == Some(&b'@') {
            SyntaxCmdContext::ExpandWhat {
                pattern_offset,
                what: 4,
            }
        } else {
            SyntaxCmdContext::Highlight { pattern_offset }
        }
    } else if prefix_case_bytes(cmd, b"keyword")
        || prefix_case_bytes(cmd, b"region")
        || prefix_case_bytes(cmd, b"match")
    {
        SyntaxCmdContext::Highlight { pattern_offset }
    } else {
        SyntaxCmdContext::Nothing { pattern_offset }
    }
}
unsafe fn set_context_in_syntax_cmd(xp: *mut c_void, arg: *const u8) {
    // SAFETY: `set_context_in_syntax_cmd` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        *field::<i32>(xp, syn_hf::xp_context()) = syn_hf::expand_syntax();
        syn_hf::set_expand_what(0);
        *field::<*mut u8>(xp, syn_hf::xp_pattern()) = arg.cast_mut();
        reovim_base::editor_globals::set_include_link(0);
        *include_default_ptr() = 0;
        let bytes = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
        match classify_syntax_cmd_context(bytes) {
            SyntaxCmdContext::Subcommand => {}
            SyntaxCmdContext::ExpandWhat {
                pattern_offset,
                what,
            } => {
                *field::<*mut u8>(xp, syn_hf::xp_pattern()) = arg.add(pattern_offset).cast_mut();
                syn_hf::set_expand_what(what);
            }
            SyntaxCmdContext::Highlight { pattern_offset } => {
                *field::<*mut u8>(xp, syn_hf::xp_pattern()) = arg.add(pattern_offset).cast_mut();
                *field::<i32>(xp, syn_hf::xp_context()) = syn_hf::expand_highlight();
            }
            SyntaxCmdContext::Nothing { pattern_offset } => {
                *field::<*mut u8>(xp, syn_hf::xp_pattern()) = arg.add(pattern_offset).cast_mut();
                *field::<i32>(xp, syn_hf::xp_context()) = syn_hf::expand_nothing();
            }
        }
    }
}
export!(entry "set_context_in_syntax_cmd", entry_set_context_in_syntax_cmd, reovim_set_context_in_syntax_cmd, set_context_in_syntax_cmd,(xp:*mut c_void,arg:*const u8)->());
unsafe fn get_syntax_name(xp: *mut c_void, index: i32) -> *mut u8 {
    // SAFETY: `get_syntax_name` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        match syn_hf::expand_what() {
            0 => {
                if index < 0 || index >= reovim_syntax_subcommand_count() as i32 {
                    ptr::null_mut()
                } else {
                    reovim_syntax_subcommand_name(index as usize)
                }
            }
            1 => [c"match".as_ptr(), c"ignore".as_ptr(), ptr::null()]
                .get(index as usize)
                .copied()
                .unwrap_or(ptr::null())
                .cast_mut()
                .cast(),
            2 => [
                c"toplevel".as_ptr(),
                c"notoplevel".as_ptr(),
                c"default".as_ptr(),
                ptr::null(),
            ]
            .get(index as usize)
            .copied()
            .unwrap_or(ptr::null())
            .cast_mut()
            .cast(),
            3 => [
                c"ccomment".as_ptr(),
                c"clear".as_ptr(),
                c"fromstart".as_ptr(),
                c"linebreaks=".as_ptr(),
                c"linecont".as_ptr(),
                c"lines=".as_ptr(),
                c"match".as_ptr(),
                c"maxlines=".as_ptr(),
                c"minlines=".as_ptr(),
                c"region".as_ptr(),
                ptr::null(),
            ]
            .get(index as usize)
            .copied()
            .unwrap_or(ptr::null())
            .cast_mut()
            .cast(),
            4 => {
                if index < (*window_block()).clusters.len {
                    let source =
                        ga_slice::<SynCluster>(&(*window_block()).clusters)[index as usize].name;
                    let name = std::ffi::CStr::from_ptr(source.cast()).to_bytes();
                    let output = field::<u8>(xp, syn_hf::xp_buf());
                    let out_slice = core::slice::from_raw_parts_mut(output, syn_hf::xp_buf_len());
                    format_cluster_completion_name(name, out_slice);
                    output
                } else {
                    ptr::null_mut()
                }
            }
            _ => ptr::null_mut(),
        }
    }
}
export!(entry "get_syntax_name", entry_get_syntax_name, reovim_get_syntax_name, get_syntax_name,(xp:*mut c_void,index:i32)->*mut u8);
fn parse_syn_offset_int(bytes: &[u8]) -> (i32, usize) {
    let mut idx = 0;
    while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
        idx += 1;
    }
    let neg = match bytes.get(idx) {
        Some(b'-') => {
            idx += 1;
            true
        }
        Some(b'+') => {
            idx += 1;
            false
        }
        _ => false,
    };
    let digit_start = idx;
    let mut acc: i64 = 0;
    while idx < bytes.len() && bytes[idx].is_ascii_digit() {
        acc = acc
            .saturating_mul(10)
            .saturating_add(i64::from(bytes[idx] - b'0'));
        idx += 1;
    }
    if idx == digit_start {
        return (0, 0);
    }
    let val = if neg { -acc } else { acc };
    (val as i32, idx)
}
fn parse_syn_pattern_offsets(bytes: &[u8], offsets: &mut [i32; 7], off_flags: &mut i16) -> usize {
    const NAMES: [&[u8; 3]; 7] = [b"ms=", b"me=", b"hs=", b"he=", b"rs=", b"re=", b"lc="];
    let mut pos = 0;
    loop {
        let tail = &bytes[pos..];
        let Some(slot) = (0..7).rev().find(|&i| tail.starts_with(NAMES[i])) else {
            break;
        };
        let flag_bit = if slot == 6 {
            6
        } else {
            match tail.get(3) {
                Some(b's' | b'b') => slot,
                Some(b'e') => slot + 7,
                _ => break,
            }
        };
        *off_flags |= (1 << flag_bit) as i16;
        if slot == 6 {
            pos += 3;
            let (val, n) = parse_syn_offset_int(&bytes[pos..]);
            pos += n;
            offsets[6] = val;
            if *off_flags & 1 == 0 {
                *off_flags |= 1;
                offsets[0] = val;
            }
        } else {
            pos += 4;
            if bytes.get(pos) == Some(&b'+') {
                pos += 1;
                let (val, n) = parse_syn_offset_int(&bytes[pos..]);
                pos += n;
                offsets[slot] = val;
            } else if bytes.get(pos) == Some(&b'-') {
                pos += 1;
                let (val, n) = parse_syn_offset_int(&bytes[pos..]);
                pos += n;
                offsets[slot] = -val;
            }
        }
        if bytes.get(pos) != Some(&b',') {
            break;
        }
        pos += 1;
    }
    pos
}
unsafe fn get_syn_pattern(arg: *mut u8, pat: *mut SynPattern) -> *mut u8 {
    // SAFETY: `get_syn_pattern` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if arg.is_null() || core::ffi::CStr::from_ptr(arg.cast()).to_bytes().len() < 3 {
            return ptr::null_mut();
        }
        let mut end = crate::regex::reovim_skip_regexp_ex(
            arg.add(1),
            i32::from(*arg as i8),
            1,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
        );
        if *end != *arg {
            syn_hf::error(7, arg);
            return ptr::null_mut();
        }
        (*pat).pattern = syn_hf::strndup(arg.add(1), end.offset_from(arg) as usize - 1);
        let saved = *syn_hf::cpo();
        *syn_hf::cpo() = empty_option();
        (*pat).prog = crate::regex::reovim_vim_regcomp((*pat).pattern, 1).cast();
        *syn_hf::cpo() = saved;
        if (*pat).prog.is_null() {
            return ptr::null_mut();
        }
        (*pat).ic = (*window_block()).ic;
        (*pat).time.clear();
        end = end.add(1);
        let tail = core::ffi::CStr::from_ptr(end.cast()).to_bytes();
        let consumed = parse_syn_pattern_offsets(tail, &mut (*pat).offsets, &mut (*pat).off_flags);
        end = end.add(consumed);
        if !ends_command(*end) && *end != b' ' && *end != b'\t' {
            syn_hf::error(8, arg);
            return ptr::null_mut();
        }
        skipwhite(end)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClusterOp {
    Contains,
    Add,
    Remove,
}

/// Parses a `:syntax cluster` sub-operation prefix (`add`, `remove`, or `contains`)
/// followed by ASCII whitespace or `'='`.
fn parse_cluster_op(bytes: &[u8]) -> Option<(usize, ClusterOp)> {
    const OPS: [(&[u8], ClusterOp); 3] = [
        (b"add", ClusterOp::Add),
        (b"remove", ClusterOp::Remove),
        (b"contains", ClusterOp::Contains),
    ];
    for (kw, op) in OPS {
        if bytes.len() > kw.len()
            && bytes[..kw.len()].eq_ignore_ascii_case(kw)
            && matches!(bytes[kw.len()], b' ' | b'\t' | b'=')
        {
            return Some((kw.len(), op));
        }
    }
    None
}

unsafe fn syn_cmd_cluster(args: *mut c_void, _syncing: i32) {
    // SAFETY: `syn_cmd_cluster` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let arg = command_argument(args);
        let mut found = false;
        command_next(args, syn_hf::find_nextcmd(arg));
        if command_skipped(args) {
            return;
        }
        let (end_off, next_off) =
            get_group_name_bytes(core::ffi::CStr::from_ptr(arg.cast()).to_bytes());
        let end = arg.add(end_off);
        let mut rest = next_off.map_or(ptr::null_mut(), |off| arg.add(off));
        if !rest.is_null() {
            let mut id = syn_check_cluster(arg, end.offset_from(arg) as i32);
            if id == 0 {
                return;
            }
            id -= 23000;
            loop {
                let bytes = std::ffi::CStr::from_ptr(rest.cast()).to_bytes();
                let Some((len, op)) = parse_cluster_op(bytes) else {
                    break;
                };
                let mut list = ptr::null_mut();
                if get_id_list(&mut rest, len as i32, &mut list, command_skipped(args)) == 0 {
                    syn_hf::error(5, rest);
                    break;
                }
                if id >= 0 && !list.is_null() {
                    syn_combine_list_slice(
                        &mut ga_slice_mut::<SynCluster>(&mut (*window_block()).clusters)
                            [id as usize]
                            .list,
                        id_list_slice(list),
                        op,
                    );
                }
                crate::allocation::xfree(list.cast());
                found = true;
            }
            if found {
                reovim_syntax_redraw_buffer(35);
                syn_stack_free_all(&mut *window_block());
            }
        }
        if !found {
            syn_hf::plain_error(c"E400: No cluster specified".as_ptr().cast());
        }
        if rest.is_null() || !ends_command(*rest) {
            syn_hf::error(5, arg);
        }
    }
}
unsafe fn syn_cmd_include(args: *mut c_void, _syncing: i32) {
    // SAFETY: `syn_cmd_include` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut arg = command_argument(args);
        let mut group = 1;
        command_next(args, syn_hf::find_nextcmd(arg));
        if command_skipped(args) {
            return;
        }
        if *arg == b'@' {
            arg = arg.add(1);
            let (end_off, next_off) =
                get_group_name_bytes(core::ffi::CStr::from_ptr(arg.cast()).to_bytes());
            let end = arg.add(end_off);
            let rest = next_off.map_or(ptr::null_mut(), |off| arg.add(off));
            if rest.is_null() {
                syn_hf::plain_error(c"E397: Filename required".as_ptr().cast());
                return;
            }
            group = syn_check_cluster(arg, end.offset_from(arg) as i32);
            if group == 0 {
                return;
            }
            *field::<*mut u8>(args, syn_hf::ex_arg()) = rest;
        }
        *field::<u32>(args, syn_hf::ex_argt()) |= 0x008 | 0x010;
        reovim_command::command::filename::reovim_separate_nextcmd(args.cast());
        let arg = command_argument(args);
        let source = *arg == b'<' || *arg == b'$' || syn_hf::path_absolute(arg);
        if source {
            let mut error = ptr::null();
            if crate::upcalls_l4_eval::reovim_upcall_l4e_expand_filename(
                args.cast(),
                syn_hf::syn_cmdlinep(),
                &mut error,
            ) == 0
            {
                if !error.is_null() {
                    syn_hf::plain_error(error);
                }
                return;
            }
        }
        if syn_hf::running_syn_inc_tag() >= 999 {
            syn_hf::plain_error(c"E847: Too many syntax includes".as_ptr().cast());
            return;
        }
        let previous_tag = syn_hf::current_syn_inc_tag();
        let next_tag = syn_hf::running_syn_inc_tag() + 1;
        syn_hf::set_running_syn_inc_tag(next_tag);
        syn_hf::set_current_syn_inc_tag(next_tag);
        let previous_group = (*window_block()).topgroup;
        (*window_block()).topgroup = group;
        let status = if source {
            reovim_state::upcalls_runtime::reovim_upcall_rt_do_source(
                command_argument(args),
                false,
                0,
                ptr::null_mut(),
            )
        } else {
            crate::upcalls_l4_eval::reovim_upcall_l4e_do_in_runtimepath(
                command_argument(args),
                1,
                reovim_syntax_source_cb,
                ptr::null_mut(),
            )
        };
        if status == 0 {
            syn_hf::error(6, command_argument(args));
        }
        (*window_block()).topgroup = previous_group;
        syn_hf::set_current_syn_inc_tag(previous_tag);
    }
}

#[repr(C)]
pub struct SynOptions {
    flags: i32,
    keyword: bool,
    sync_idx: *mut i32,
    has_cont_list: bool,
    cont_list: *mut i16,
    cont_in_list: *mut i16,
    next_list: *mut i16,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IdListToken<'a> {
    Special {
        name: &'static core::ffi::CStr,
        base_id: i32,
    },
    Cluster(&'a [u8]),
    Group(&'a [u8]),
    Pattern(&'a [u8]),
}

/// Returns the byte length of the next comma/whitespace-delimited ID list token.
fn next_id_list_token_len(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|&b| matches!(b, b' ' | b'\t' | b','))
        .unwrap_or(bytes.len())
}

/// Classifies a single token in a `:syntax ... contains=...` / `nextgroup=...` list.
fn classify_id_list_token(token: &[u8]) -> IdListToken<'_> {
    match token {
        b"ALLBUT" => IdListToken::Special {
            name: c"ALLBUT",
            base_id: 20000,
        },
        b"ALL" => IdListToken::Special {
            name: c"ALL",
            base_id: 20000,
        },
        b"TOP" => IdListToken::Special {
            name: c"TOP",
            base_id: 21000,
        },
        b"CONTAINED" => IdListToken::Special {
            name: c"CONTAINED",
            base_id: 22000,
        },
        _ if token.first() == Some(&b'@') => IdListToken::Cluster(&token[1..]),
        _ if !token.iter().any(|b| b"\\.*^$~[".contains(b)) => IdListToken::Group(token),
        _ => IdListToken::Pattern(token),
    }
}

unsafe fn get_id_list(arg: *mut *mut u8, keylen: i32, list: *mut *mut i16, skip: bool) -> i32 {
    // SAFETY: Caller passes valid `arg` cursor and `list` output pointer for syntax group ID parsing.
    unsafe {
        let mut p = ptr::null_mut();
        let mut ids: Vec<i16> = Vec::new();
        let mut pattern_buf: Vec<u8> = Vec::new();
        let mut failed = false;
        let mut has_result = false;
        for round in 1..=2 {
            if round == 2 {
                ids.clear();
            }
            p = skipwhite((*arg).add(keylen as usize));
            if *p != b'=' {
                syn_hf::error(12, *arg);
                break;
            }
            p = skipwhite(p.add(1));
            if ends_command(*p) {
                syn_hf::error(13, *arg);
                break;
            }
            let mut count = 0usize;
            loop {
                let tail = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
                let len = next_id_list_token_len(tail);
                let end = p.add(len);
                let bytes = &tail[..len];
                let mut id;
                match classify_id_list_token(bytes) {
                    IdListToken::Special { name, base_id } => {
                        if !(**arg).eq_ignore_ascii_case(&b'C') || count != 0 {
                            syn_hf::error(
                                if !(**arg).eq_ignore_ascii_case(&b'C') {
                                    14
                                } else {
                                    15
                                },
                                name.as_ptr().cast(),
                            );
                            failed = true;
                            break;
                        }
                        id = base_id + syn_hf::current_syn_inc_tag();
                    }
                    IdListToken::Cluster(cluster_name) => {
                        id = if skip {
                            -1
                        } else {
                            syn_check_cluster(
                                cluster_name.as_ptr().cast_mut(),
                                cluster_name.len() as i32,
                            )
                        };
                    }
                    IdListToken::Group(group_name) => {
                        id = reovim_syntax_check_group(
                            group_name.as_ptr().cast_mut(),
                            group_name.len(),
                        );
                    }
                    IdListToken::Pattern(pattern) => {
                        pattern_buf.clear();
                        pattern_buf.reserve(pattern.len() + 3);
                        pattern_buf.push(b'^');
                        pattern_buf.extend_from_slice(pattern);
                        pattern_buf.push(b'$');
                        pattern_buf.push(0);
                        let mut m = empty_regex_match();
                        m.prog = crate::regex::reovim_vim_regcomp(pattern_buf.as_mut_ptr(), 1);
                        if m.prog.is_null() {
                            failed = true;
                            break;
                        }
                        m.ic = true;
                        id = 0;
                        for i in (0..reovim_syntax_group_count()).rev() {
                            if crate::regex::reovim_vim_regexec_string(
                                &mut m,
                                reovim_syntax_group_name(i),
                                0,
                                false,
                            ) {
                                if round == 2 {
                                    ids.push((i + 1) as i16);
                                }
                                count += 1;
                                id = -1;
                            }
                        }
                        syn_hf::regfree(m.prog.cast());
                    }
                }
                if id == 0 {
                    syn_hf::error(16, p);
                    failed = true;
                    break;
                }
                if id > 0 {
                    if round == 2 {
                        ids.push(id as i16);
                    }
                    count += 1;
                }
                p = skipwhite(end);
                if *p != b',' {
                    break;
                }
                p = skipwhite(p.add(1));
                if ends_command(*p) {
                    break;
                }
            }
            if failed {
                break;
            }
            if round == 1 {
                ids.reserve(count);
                has_result = true;
            }
        }
        *arg = p;
        if failed || !has_result {
            return 0;
        }
        if (*list).is_null() {
            *list = alloc_id_list(&ids, true);
        }
        1
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SynOptionMatch {
    len: usize,
    kind: i32,
    flags: i32,
}

fn match_syn_option(arg: &[u8], is_keyword: bool) -> Option<SynOptionMatch> {
    let first = *arg.first()?;
    if !b"cCoOkKeEtTsSgGdDfFnN".contains(&first) {
        return None;
    }
    const OPTIONS: &[(&[u8], i32, i32)] = &[
        (b"contained", 0, 1),
        (b"oneline", 0, 4),
        (b"keepend", 0, 0x400),
        (b"extend", 0, 0x4000),
        (b"excludenl", 0, 0x800),
        (b"transparent", 0, 2),
        (b"skipnl", 0, 0x80),
        (b"skipwhite", 0, 0x100),
        (b"skipempty", 0, 0x200),
        (b"grouphere", 0, 0x10),
        (b"groupthere", 0, 0x20),
        (b"display", 0, 0x1000),
        (b"fold", 0, 0x2000),
        (b"conceal", 0, 0x20000),
        (b"concealends", 0, 0x40000),
        (b"cchar", 11, 0),
        (b"contains", 1, 0),
        (b"containedin", 2, 0),
        (b"nextgroup", 3, 0),
    ];
    for &(name, kind, flags) in OPTIONS.iter().rev() {
        let Some(prefix) = arg.get(..name.len()) else {
            continue;
        };
        if !prefix.eq_ignore_ascii_case(name) {
            continue;
        }
        let next = arg.get(name.len()).copied().unwrap_or(0);
        let boundary_ok = next == b' '
            || next == b'\t'
            || if kind > 0 {
                next == b'='
            } else {
                ends_command(next)
            };
        if boundary_ok {
            if !is_keyword || !matches!(flags, 0x1000 | 0x2000 | 0x4000) {
                return Some(SynOptionMatch {
                    len: name.len(),
                    kind,
                    flags,
                });
            }
            return None;
        }
    }
    None
}

/// Finds the last region-start pattern (`kind == 2`) in `patterns` matching `group_id`
/// for `:syntax sync ... grouphere`/`groupthere`.
pub(crate) fn find_sync_region_pattern_idx(patterns: &[SynPattern], group_id: i32) -> Option<i32> {
    patterns
        .iter()
        .enumerate()
        .rev()
        .find(|(_, pat)| i32::from(pat.syn.id) == group_id && pat.kind == 2)
        .map(|(idx, _)| idx as i32)
}

/// Parses a `matchgroup=<name>` value token, returning `(byte_len, is_none)`.
pub(crate) fn parse_matchgroup_token(input: &[u8]) -> (usize, bool) {
    let len = skiptowhite_offset(input);
    (len, &input[..len] == b"NONE")
}

/// Typed command argument for `:syntax sync`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SynSyncArg {
    CComment,
    MinLines(i32),
    MaxLines(i32),
    LineBreaks(i32),
    FromStart,
    LineCont,
    Match,
    Region,
    Clear,
}

/// Parses leading ASCII decimal digits matching `getdigits_int(..., strict=false, default=0)`.
/// Returns `None` if `bytes` does not start with an ASCII digit, and `Some(0)` on `i32` overflow.
pub(crate) fn parse_syn_sync_digits(bytes: &[u8]) -> Option<i32> {
    let first = *bytes.first()?;
    if !first.is_ascii_digit() {
        return None;
    }
    let mut acc = 0i32;
    for &b in bytes {
        if !b.is_ascii_digit() {
            break;
        }
        let digit = i32::from(b - b'0');
        match acc.checked_mul(10).and_then(|v| v.checked_add(digit)) {
            Some(next) => acc = next,
            None => return Some(0),
        }
    }
    Some(acc)
}

fn strip_ascii_prefix_ignore_case<'a>(input: &'a [u8], prefix: &[u8]) -> Option<&'a [u8]> {
    if input.len() >= prefix.len() && input[..prefix.len()].eq_ignore_ascii_case(prefix) {
        Some(&input[prefix.len()..])
    } else {
        None
    }
}

/// Zero-alloc Safe parser for a single `:syntax sync` keyword or `key=value` token.
pub(crate) fn parse_syn_sync_arg(token: &[u8]) -> Option<SynSyncArg> {
    if token.eq_ignore_ascii_case(b"CCOMMENT") {
        Some(SynSyncArg::CComment)
    } else if token.eq_ignore_ascii_case(b"FROMSTART") {
        Some(SynSyncArg::FromStart)
    } else if token.eq_ignore_ascii_case(b"LINECONT") {
        Some(SynSyncArg::LineCont)
    } else if token.eq_ignore_ascii_case(b"MATCH") {
        Some(SynSyncArg::Match)
    } else if token.eq_ignore_ascii_case(b"REGION") {
        Some(SynSyncArg::Region)
    } else if token.eq_ignore_ascii_case(b"CLEAR") {
        Some(SynSyncArg::Clear)
    } else if let Some(rest) = strip_ascii_prefix_ignore_case(token, b"LINES=")
        .or_else(|| strip_ascii_prefix_ignore_case(token, b"MINLINES="))
    {
        Some(SynSyncArg::MinLines(parse_syn_sync_digits(rest)?))
    } else if let Some(rest) = strip_ascii_prefix_ignore_case(token, b"MAXLINES=") {
        Some(SynSyncArg::MaxLines(parse_syn_sync_digits(rest)?))
    } else if let Some(rest) = strip_ascii_prefix_ignore_case(token, b"LINEBREAKS=") {
        Some(SynSyncArg::LineBreaks(parse_syn_sync_digits(rest)?))
    } else {
        None
    }
}

unsafe fn get_syn_options(
    mut arg: *mut u8,
    opt: *mut SynOptions,
    conceal_char: *mut i32,
    skip: i32,
) -> *mut u8 {
    // SAFETY: `get_syn_options` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if arg.is_null() {
            return arg;
        }
        if (*window_block()).conceal != 0 {
            (*opt).flags |= HL_CONCEAL;
        }
        loop {
            let tail = std::ffi::CStr::from_ptr(arg.cast()).to_bytes();
            let Some(SynOptionMatch { len, kind, flags }) = match_syn_option(tail, (*opt).keyword)
            else {
                break;
            };
            match kind {
                1..=3 => {
                    if kind == 1 && !(*opt).has_cont_list {
                        syn_hf::error(9, ptr::null());
                        return ptr::null_mut();
                    }
                    let (keylen, list) = match kind {
                        1 => (8, ptr::addr_of_mut!((*opt).cont_list)),
                        2 => (11, ptr::addr_of_mut!((*opt).cont_in_list)),
                        _ => (9, ptr::addr_of_mut!((*opt).next_list)),
                    };
                    if get_id_list(&mut arg, keylen, list, skip != 0) == 0 {
                        return ptr::null_mut();
                    }
                }
                11 if *arg.add(5) == b'=' => {
                    *conceal_char = crate::utf8::reovim_utf_ptr2char(arg.add(6));
                    let advance = syn_hf::advance(arg.add(6));
                    if !syn_hf::printable(*conceal_char) {
                        syn_hf::error(10, ptr::null());
                        return ptr::null_mut();
                    }
                    arg = skipwhite(arg.offset((advance + 6) as isize));
                }
                _ => {
                    (*opt).flags |= flags;
                    arg = skipwhite(arg.add(len));
                    if flags == 0x10 || flags == 0x20 {
                        if (*opt).sync_idx.is_null() {
                            syn_hf::plain_error(
                                c"E393: group[t]here not accepted here".as_ptr().cast(),
                            );
                            return ptr::null_mut();
                        }
                        let start = arg;
                        let name_len =
                            skiptowhite_offset(core::ffi::CStr::from_ptr(arg.cast()).to_bytes());
                        if name_len == 0 {
                            return ptr::null_mut();
                        }
                        arg = arg.add(name_len);
                        let name_bytes = core::slice::from_raw_parts(start, name_len);
                        if name_bytes == b"NONE" {
                            *(*opt).sync_idx = NONE_IDX;
                        } else {
                            let id = reovim_syntax_group_id(start, name_len);
                            let patterns = ga_slice::<SynPattern>(&(*window_block()).patterns);
                            if let Some(idx) = find_sync_region_pattern_idx(patterns, id) {
                                *(*opt).sync_idx = idx;
                            } else {
                                let mut err_name = Vec::with_capacity(name_len + 1);
                                err_name.extend_from_slice(name_bytes);
                                err_name.push(0);
                                syn_hf::error(11, err_name.as_ptr());
                                return ptr::null_mut();
                            }
                        }
                        arg = skipwhite(arg);
                    } else if flags == HL_FOLD && syn_hf::fold_syntax(*syn_hf::curwin()) {
                        syn_hf::fold_update(*syn_hf::curwin());
                    }
                }
            }
        }
        arg
    }
}
fn init_syn_patterns() {
    // SAFETY: `init_syn_patterns` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let a = ptr::addr_of_mut!((*window_block()).patterns);
        (*a).itemsize = mem::size_of::<SynPattern>() as i32;
        garray::reovim_ga_set_growsize(a, 10);
    }
}
/// Parse one `:syntax keyword` token up to ASCII whitespace, unescaping `\` + next byte,
/// append the unescaped token followed by a NUL byte into `out`, and return the number
/// of input bytes consumed.
pub(crate) fn push_unescaped_syn_keyword(input: &[u8], out: &mut Vec<u8>) -> usize {
    let mut i = 0usize;
    while i < input.len() && input[i] != b' ' && input[i] != b'\t' {
        if input[i] == b'\\' && i + 1 < input.len() {
            i += 1;
        }
        out.push(input[i]);
        i += 1;
    }
    out.push(0);
    i
}

unsafe fn syn_cmd_keyword(args: *mut c_void, _syncing: i32) {
    // SAFETY: `syn_cmd_keyword` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let arg = command_argument(args);
        let (end_off, next_off) =
            get_group_name_bytes(core::ffi::CStr::from_ptr(arg.cast()).to_bytes());
        let end = arg.add(end_off);
        let mut rest = next_off.map_or(ptr::null_mut(), |off| arg.add(off));
        if !rest.is_null() {
            let id = if command_skipped(args) {
                -1
            } else {
                reovim_syntax_check_group(arg, end.offset_from(arg) as usize)
            };
            if id != 0 {
                let mut buffer =
                    Vec::with_capacity(std::ffi::CStr::from_ptr(rest.cast()).count_bytes() + 1);
                let mut opt = SynOptions {
                    flags: 0,
                    keyword: true,
                    sync_idx: ptr::null_mut(),
                    has_cont_list: false,
                    cont_list: ptr::null_mut(),
                    cont_in_list: ptr::null_mut(),
                    next_list: ptr::null_mut(),
                };
                let mut conceal = 0;
                let mut count = 0;
                while !rest.is_null() && !ends_command(*rest) {
                    rest = get_syn_options(
                        rest,
                        &mut opt,
                        &mut conceal,
                        load(args, syn_hf::ex_skip()),
                    );
                    if rest.is_null() || ends_command(*rest) {
                        break;
                    }
                    let consumed = push_unescaped_syn_keyword(
                        core::ffi::CStr::from_ptr(rest.cast()).to_bytes(),
                        &mut buffer,
                    );
                    rest = rest.add(consumed);
                    count += 1;
                    rest = skipwhite(rest);
                }
                if !command_skipped(args) {
                    syn_incl_toplevel(id, &mut opt.flags);
                    let mut scratch = Vec::new();
                    for raw_kw in buffer.split(|&b| b == 0).take(count) {
                        let res = expand_syn_keyword_optional(
                            raw_kw,
                            |tail| syn_hf::advance(tail.as_ptr()) as usize,
                            |kw| {
                                scratch.clear();
                                scratch.extend_from_slice(kw);
                                scratch.push(0);
                                add_keyword(
                                    scratch.as_mut_ptr(),
                                    kw.len(),
                                    id,
                                    opt.flags,
                                    opt.cont_in_list,
                                    opt.next_list,
                                    conceal,
                                );
                            },
                        );
                        match res {
                            Ok(()) => {}
                            Err(SynKeywordError::MissingCloseBracket(mut kw)) => {
                                kw.push(0);
                                syn_hf::error(17, kw.as_ptr());
                                break;
                            }
                            Err(SynKeywordError::TrailingChars { prefix, trailing }) => {
                                report_keyword_trailing_error(&prefix, &trailing);
                                break;
                            }
                        }
                    }
                }
                reovim_base::array_host::free(opt.cont_in_list.cast());
                reovim_base::array_host::free(opt.next_list.cast());
            }
        }
        if rest.is_null() {
            syn_hf::error(5, arg);
        } else {
            command_next(args, syn_hf::check_nextcmd(rest));
        }
        reovim_syntax_redraw_buffer(35);
        syn_stack_free_all(&mut *window_block());
    }
}
unsafe fn syn_cmd_match(args: *mut c_void, syncing: i32) {
    // SAFETY: `syn_cmd_match` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let arg = command_argument(args);
        let (end_off, next_off) =
            get_group_name_bytes(core::ffi::CStr::from_ptr(arg.cast()).to_bytes());
        let end = arg.add(end_off);
        let mut rest = next_off.map_or(ptr::null_mut(), |off| arg.add(off));
        let mut sync_idx = NONE_IDX;
        let mut conceal = 0;
        let mut opt = SynOptions {
            flags: 0,
            keyword: false,
            sync_idx: if syncing != 0 {
                &mut sync_idx
            } else {
                ptr::null_mut()
            },
            has_cont_list: true,
            cont_list: ptr::null_mut(),
            cont_in_list: ptr::null_mut(),
            next_list: ptr::null_mut(),
        };
        rest = get_syn_options(rest, &mut opt, &mut conceal, load(args, syn_hf::ex_skip()));
        init_syn_patterns();
        let mut value = SynPattern::default();
        rest = get_syn_pattern(rest, &mut value);
        if *crate::regex::had_eol() != 0 && opt.flags & 0x800 == 0 {
            opt.flags |= 8;
        }
        rest = get_syn_options(rest, &mut opt, &mut conceal, load(args, syn_hf::ex_skip()));
        if !rest.is_null() {
            command_next(args, syn_hf::check_nextcmd(rest));
            if !ends_command(*rest) || command_skipped(args) {
                rest = ptr::null_mut();
            } else {
                let id = reovim_syntax_check_group(arg, end.offset_from(arg) as usize);
                if id != 0 {
                    syn_incl_toplevel(id, &mut opt.flags);
                    let patterns = &mut (*window_block()).patterns;
                    let idx = ga_extend_zeroed::<SynPattern>(patterns, 1);
                    let pat = &mut ga_slice_mut::<SynPattern>(patterns)[idx];
                    *pat = value;
                    pat.syncing = syncing != 0;
                    pat.kind = 1;
                    pat.syn.id = id as i16;
                    pat.syn.inc_tag = syn_hf::current_syn_inc_tag();
                    pat.flags = opt.flags;
                    pat.sync_idx = sync_idx;
                    pat.cont_list = opt.cont_list;
                    pat.syn.cont_in_list = opt.cont_in_list;
                    pat.cchar = conceal;
                    pat.next_list = opt.next_list;
                    if !opt.cont_in_list.is_null() {
                        (*window_block()).containedin = 1;
                    }
                    if opt.flags & HL_SYNC != 0 {
                        (*window_block()).sync_flags |= 2;
                    }
                    if opt.flags & HL_FOLD != 0 {
                        (*window_block()).folditems += 1;
                    }
                    reovim_syntax_redraw_buffer(35);
                    syn_stack_free_all(&mut *window_block());
                    return;
                }
            }
        }
        syn_hf::regfree(value.prog.cast());
        reovim_base::array_host::free(value.pattern.cast());
        reovim_base::array_host::free(opt.cont_list.cast());
        reovim_base::array_host::free(opt.cont_in_list.cast());
        reovim_base::array_host::free(opt.next_list.cast());
        if rest.is_null() {
            syn_hf::error(5, arg);
        }
    }
}
/// Typed keyword for `:syntax region` pattern clauses (`start=`, `skip=`, `end=`, `matchgroup=`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SynRegionKey {
    Start,
    Skip,
    End,
    MatchGroup,
}

impl SynRegionKey {
    const fn list_index(self) -> Option<usize> {
        match self {
            Self::Start => Some(0),
            Self::Skip => Some(1),
            Self::End => Some(2),
            Self::MatchGroup => None,
        }
    }
}

/// Zero-alloc Safe parser for a `:syntax region` clause keyword before whitespace or `'='`.
/// Returns the matched `SynRegionKey` and the byte length consumed.
pub(crate) fn parse_syn_region_key(input: &[u8]) -> Option<(SynRegionKey, usize)> {
    let key_len = input
        .iter()
        .position(|&b| b == b' ' || b == b'\t' || b == b'=')
        .unwrap_or(input.len());
    let key = &input[..key_len];
    let kind = if key.eq_ignore_ascii_case(b"MATCHGROUP") {
        SynRegionKey::MatchGroup
    } else if key.eq_ignore_ascii_case(b"START") {
        SynRegionKey::Start
    } else if key.eq_ignore_ascii_case(b"END") {
        SynRegionKey::End
    } else if key.eq_ignore_ascii_case(b"SKIP") {
        SynRegionKey::Skip
    } else {
        return None;
    };
    Some((kind, key_len))
}

unsafe fn syn_cmd_region(args: *mut c_void, syncing: i32) {
    // SAFETY: Caller passes a valid `exarg_T` pointer and live `SyntaxHost`.
    unsafe {
        let arg = command_argument(args);
        let (end_off, next_off) =
            get_group_name_bytes(core::ffi::CStr::from_ptr(arg.cast()).to_bytes());
        let end = arg.add(end_off);
        let mut rest = next_off.map_or(ptr::null_mut(), |off| arg.add(off));
        let mut lists: [Vec<(i32, Box<SynPattern>)>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        let mut count = 0;
        let mut group = 0;
        let mut missing = false;
        let mut illegal = false;
        let mut success = false;
        let mut conceal = 0;
        init_syn_patterns();
        let mut opt = SynOptions {
            flags: 0,
            keyword: false,
            sync_idx: ptr::null_mut(),
            has_cont_list: true,
            cont_list: ptr::null_mut(),
            cont_in_list: ptr::null_mut(),
            next_list: ptr::null_mut(),
        };
        while !rest.is_null() && !ends_command(*rest) {
            rest = get_syn_options(rest, &mut opt, &mut conceal, load(args, syn_hf::ex_skip()));
            if rest.is_null() || ends_command(*rest) {
                break;
            }
            let rest_bytes = core::ffi::CStr::from_ptr(rest.cast()).to_bytes();
            let Some((region_key, key_len)) = parse_syn_region_key(rest_bytes) else {
                break;
            };
            if region_key == SynRegionKey::Skip && !lists[1].is_empty() {
                illegal = true;
                break;
            }
            let key_end = rest.add(key_len);
            rest = skipwhite(key_end);
            if *rest != b'=' {
                rest = ptr::null_mut();
                syn_hf::error(18, arg);
                break;
            }
            rest = skipwhite(rest.add(1));
            if *rest == 0 {
                missing = true;
                break;
            }
            if let Some(list_idx) = region_key.list_index() {
                let mut pattern = Box::new(SynPattern::default());
                *crate::regex::extmatch_flags() = if region_key == SynRegionKey::Start {
                    1
                } else {
                    2
                };
                rest = get_syn_pattern(rest, pattern.as_mut());
                *crate::regex::extmatch_flags() = 0;
                if region_key == SynRegionKey::End
                    && *crate::regex::had_eol() != 0
                    && opt.flags & 0x800 == 0
                {
                    pattern.flags |= 8;
                }
                lists[list_idx].push((group, pattern));
                count += 1;
            } else {
                let (name_len, is_none) =
                    parse_matchgroup_token(core::ffi::CStr::from_ptr(rest.cast()).to_bytes());
                let p = rest.add(name_len);
                let skipped = command_skipped(args);
                group = if is_none || skipped {
                    0
                } else {
                    reovim_syntax_check_group(rest, name_len)
                };
                if group == 0 && !skipped && !is_none {
                    illegal = true;
                    break;
                }
                rest = skipwhite(p);
            }
        }
        if illegal || missing {
            rest = ptr::null_mut();
        }
        if !rest.is_null() && (lists[0].is_empty() || lists[2].is_empty()) {
            missing = true;
            rest = ptr::null_mut();
        }
        if !rest.is_null() {
            command_next(args, syn_hf::check_nextcmd(rest));
            if !ends_command(*rest) || command_skipped(args) {
                rest = ptr::null_mut();
            } else {
                let id = reovim_syntax_check_group(arg, end.offset_from(arg) as usize);
                if id != 0 {
                    syn_incl_toplevel(id, &mut opt.flags);
                    let start_idx =
                        ga_extend_zeroed::<SynPattern>(&mut (*window_block()).patterns, count);
                    let mut idx = start_idx;
                    let mut has_containedin = false;
                    let mut added_folditems = 0i32;
                    {
                        let pats = ga_slice_mut::<SynPattern>(&mut (*window_block()).patterns);
                        // Iterate in reverse to preserve LIFO ordering of the original linked list.
                        for (kind, entries) in lists.iter().enumerate() {
                            for (entry_group, entry_pattern) in entries.iter().rev() {
                                let pat = &mut pats[idx];
                                *pat = **entry_pattern;
                                pat.syncing = syncing != 0;
                                pat.kind = match kind {
                                    0 => 2,
                                    1 => 4,
                                    _ => 3,
                                };
                                pat.flags |= opt.flags;
                                pat.syn.id = id as i16;
                                pat.syn.inc_tag = syn_hf::current_syn_inc_tag();
                                pat.match_id = *entry_group as i16;
                                pat.cchar = conceal;
                                if kind == 0 {
                                    pat.cont_list = opt.cont_list;
                                    pat.syn.cont_in_list = opt.cont_in_list;
                                    if !opt.cont_in_list.is_null() {
                                        has_containedin = true;
                                    }
                                    pat.next_list = opt.next_list;
                                }
                                idx += 1;
                                if opt.flags & HL_FOLD != 0 {
                                    added_folditems += 1;
                                }
                            }
                        }
                    }
                    if has_containedin {
                        (*window_block()).containedin = 1;
                    }
                    if added_folditems != 0 {
                        (*window_block()).folditems += added_folditems;
                    }
                    reovim_syntax_redraw_buffer(35);
                    syn_stack_free_all(&mut *window_block());
                    success = true;
                }
            }
        }
        if !success {
            for entries in &lists {
                for (_, entry_pattern) in entries {
                    syn_hf::regfree(entry_pattern.prog.cast());
                    reovim_base::array_host::free(entry_pattern.pattern.cast());
                }
            }
            reovim_base::array_host::free(opt.cont_list.cast());
            reovim_base::array_host::free(opt.cont_in_list.cast());
            reovim_base::array_host::free(opt.next_list.cast());
            if missing {
                syn_hf::error(19, arg);
            } else if illegal || rest.is_null() {
                syn_hf::error(5, arg);
            }
        }
    }
}
unsafe fn syn_cmd_sync(args: *mut c_void, _syncing: i32) {
    // SAFETY: Caller passes a valid `exarg_T` pointer and live `SyntaxHost`.
    unsafe {
        let mut start = command_argument(args);
        let mut illegal = false;
        let mut finished = false;
        if ends_command(*start) {
            syn_cmd_list(args, 1);
            return;
        }
        while !ends_command(*start) {
            let start_bytes = core::ffi::CStr::from_ptr(start.cast()).to_bytes();
            let token_len = skiptowhite_offset(start_bytes);
            let end = start.add(token_len);
            let mut next = skipwhite(end);
            let raw = &start_bytes[..token_len];
            match parse_syn_sync_arg(raw) {
                Some(SynSyncArg::CComment) => {
                    if !command_skipped(args) {
                        (*window_block()).sync_flags |= 1;
                    }
                    if !ends_command(*next) {
                        let group_len =
                            skiptowhite_offset(core::ffi::CStr::from_ptr(next.cast()).to_bytes());
                        if !command_skipped(args) {
                            (*window_block()).sync_id =
                                reovim_syntax_check_group(next, group_len) as i16;
                        }
                        next = skipwhite(next.add(group_len));
                    } else if !command_skipped(args) {
                        (*window_block()).sync_id =
                            reovim_syntax_group_id(c"Comment".as_ptr().cast(), 7) as i16;
                    }
                }
                Some(SynSyncArg::MinLines(n)) => {
                    if !command_skipped(args) {
                        (*window_block()).sync_minlines = n;
                    }
                }
                Some(SynSyncArg::MaxLines(n)) => {
                    if !command_skipped(args) {
                        (*window_block()).sync_maxlines = n;
                    }
                }
                Some(SynSyncArg::LineBreaks(n)) => {
                    if !command_skipped(args) {
                        (*window_block()).sync_linebreaks = n;
                    }
                }
                Some(SynSyncArg::FromStart) => {
                    if !command_skipped(args) {
                        (*window_block()).sync_minlines = i32::MAX;
                        (*window_block()).sync_maxlines = 0;
                    }
                }
                Some(SynSyncArg::LineCont) => {
                    if *next == 0 {
                        illegal = true;
                        break;
                    }
                    if !(*window_block()).linecont_pattern.is_null() {
                        syn_hf::plain_error(
                            c"E403: syntax sync: line continuations pattern specified twice"
                                .as_ptr()
                                .cast(),
                        );
                        finished = true;
                        break;
                    }
                    let end = crate::regex::reovim_skip_regexp_ex(
                        next.add(1),
                        i32::from(*next as i8),
                        1,
                        ptr::null_mut(),
                        ptr::null_mut(),
                        ptr::null_mut(),
                    );
                    if *end != *next {
                        illegal = true;
                        break;
                    }
                    if !command_skipped(args) {
                        (*window_block()).linecont_pattern =
                            syn_hf::strndup(next.add(1), end.offset_from(next) as usize - 1);
                        (*window_block()).linecont_ic = (*window_block()).ic;
                        let saved = *syn_hf::cpo();
                        *syn_hf::cpo() = empty_option();
                        (*window_block()).linecont_prog =
                            crate::regex::reovim_vim_regcomp((*window_block()).linecont_pattern, 1)
                                .cast();
                        *syn_hf::cpo() = saved;
                        (*window_block()).linecont_time.clear();
                        if (*window_block()).linecont_prog.is_null() {
                            reovim_base::array_host::free(
                                (*window_block()).linecont_pattern.cast(),
                            );
                            (*window_block()).linecont_pattern = ptr::null_mut();
                            finished = true;
                            break;
                        }
                    }
                    next = skipwhite(end.add(1));
                }
                Some(SynSyncArg::Match) => {
                    *field::<*mut u8>(args, syn_hf::ex_arg()) = next;
                    syn_cmd_match(args, 1);
                    finished = true;
                    break;
                }
                Some(SynSyncArg::Region) => {
                    *field::<*mut u8>(args, syn_hf::ex_arg()) = next;
                    syn_cmd_region(args, 1);
                    finished = true;
                    break;
                }
                Some(SynSyncArg::Clear) => {
                    *field::<*mut u8>(args, syn_hf::ex_arg()) = next;
                    syn_cmd_clear(args, 1);
                    finished = true;
                    break;
                }
                None => {
                    *field::<*mut u8>(args, syn_hf::ex_arg()) = next;
                    illegal = true;
                    finished = true;
                    break;
                }
            }
            start = next;
        }
        if illegal {
            syn_hf::error(20, start);
        } else if !finished {
            command_next(args, syn_hf::check_nextcmd(start));
            reovim_syntax_redraw_buffer(35);
            syn_stack_free_all(&mut *window_block());
        }
    }
}
fn syn_current_attr(
    syncing: bool,
    displaying: bool,
    can_spell: Option<&mut bool>,
    keep_state: bool,
) -> i32 {
    let can_spell: *mut bool = can_spell.map_or(ptr::null_mut(), |b| b as *mut bool);
    // SAFETY: `syn_current_attr` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut line = syn_hf::line(
            (*syn_hf::runtime_state()).syn_buf,
            (*syn_hf::runtime_state()).current_lnum,
        );
        let col = (*syn_hf::runtime_state()).current_col as usize;
        if *line.add(col) == 0 && col != 0 {
            if (*syn_hf::runtime_state()).next_match_idx >= 0
                && (*syn_hf::runtime_state()).next_match_col
                    >= (*syn_hf::runtime_state()).current_col
                && (*syn_hf::runtime_state()).next_match_col != i32::MAX
            {
                push_next_match();
            }
            (*syn_hf::runtime_state()).current_finished = true;
            (*syn_hf::runtime_state()).current_state_stored = false;
            return 0;
        }
        if *line.add(col) == 0 || *line.add(col + 1) == 0 {
            (*syn_hf::runtime_state()).current_finished = true;
            (*syn_hf::runtime_state()).current_state_stored = false;
        }
        if syn_hf::try_next_column() {
            (*syn_hf::runtime_state()).next_match_idx = -1;
            syn_hf::set_try_next_column(false);
        }
        let keywords = !syncing
            && ((*(*syn_hf::runtime_state()).syn_block).keywords.used > 0
                || (*(*syn_hf::runtime_state()).syn_block).keywords_ic.used > 0);
        let mut zero: Vec<i32> = Vec::new();
        let chartab_guard = ChartabGuard::install();
        let mut cur;
        let mut zero_next = false;
        let mut external = ptr::null_mut();
        let mut first_iteration = true;
        let mut m = empty_multi_match();
        let mp = &mut m as *mut crate::regex::MultiMatch;
        loop {
            let use_initial_line = first_iteration;
            first_iteration = false;
            let mut found = false;
            let mut keep_next = false;
            let mut id = 0;
            cur = (*syn_hf::runtime_state())
                .current_state
                .last_mut()
                .map_or(ptr::null_mut(), |item| item as *mut StateItem);
            if (*(*syn_hf::runtime_state()).syn_block).containedin != 0
                || cur.is_null()
                || !(*cur).cont_list.is_null()
            {
                if keywords {
                    // Before this first lookup, only chartab copies and state reads ran.
                    // Subsequent iterations reacquire the line after regexp/callback work.
                    if !use_initial_line {
                        line = syn_hf::line(
                            (*syn_hf::runtime_state()).syn_buf,
                            (*syn_hf::runtime_state()).current_lnum,
                        );
                    }
                    let at = line.add((*syn_hf::runtime_state()).current_col as usize);
                    if syntax_word(at, (*syn_hf::runtime_state()).syn_buf)
                        && ((*syn_hf::runtime_state()).current_col == 0
                            || !syntax_word(
                                {
                                    let previous = at.sub(1);
                                    // The original utf_head_off returns zero for ASCII.
                                    let offset = if (*previous).is_ascii() {
                                        0
                                    } else {
                                        syn_hf::head_off(line, previous) as usize
                                    };
                                    previous.sub(offset)
                                },
                                (*syn_hf::runtime_state()).syn_buf,
                            ))
                    {
                        let mut end = 0;
                        let mut flags = 0;
                        let mut next = ptr::null_mut();
                        let mut cchar = 0;
                        id = check_keyword_id(
                            line,
                            (*syn_hf::runtime_state()).current_col,
                            &mut end,
                            &mut flags,
                            &mut next,
                            cur,
                            &mut cchar,
                        );
                        if id != 0 {
                            push_current_state(-1);
                            let last_idx = (*syn_hf::runtime_state()).current_state.len() - 1;
                            cur = ptr::addr_of_mut!(
                                (&mut *syn_hf::runtime_state()).current_state[last_idx]
                            );
                            (*cur).start_col = (*syn_hf::runtime_state()).current_col;
                            (*cur).highlight_start = Pos {
                                line: (*syn_hf::runtime_state()).current_lnum,
                                col: 0,
                            };
                            (*cur).match_end = Pos {
                                line: (*syn_hf::runtime_state()).current_lnum,
                                col: end,
                            };
                            (*cur).highlight_end = Pos {
                                line: (*syn_hf::runtime_state()).current_lnum,
                                col: end,
                            };
                            (*cur).ends = 1;
                            (*cur).end_idx = 0;
                            (*cur).flags = flags;
                            (*cur).seqnr = (*syn_hf::runtime_state()).next_seqnr;
                            (*syn_hf::runtime_state()).next_seqnr += 1;
                            (*cur).cchar = cchar;
                            if (*syn_hf::runtime_state()).current_state.len() > 1 {
                                let prev_idx = (*syn_hf::runtime_state()).current_state.len() - 2;
                                (*cur).flags |= (&*syn_hf::runtime_state()).current_state[prev_idx]
                                    .flags
                                    & HL_CONCEAL;
                            }
                            (*cur).id = id;
                            (*cur).trans_id = id;
                            if flags & HL_TRANSP != 0 {
                                if (*syn_hf::runtime_state()).current_state.len() < 2 {
                                    (*cur).attr = 0;
                                    (*cur).trans_id = 0;
                                } else {
                                    let prev_idx =
                                        (*syn_hf::runtime_state()).current_state.len() - 2;
                                    let prev = &(&*syn_hf::runtime_state()).current_state[prev_idx];
                                    (*cur).attr = prev.attr;
                                    (*cur).trans_id = prev.trans_id;
                                }
                            } else {
                                (*cur).attr = reovim_syntax_id_attr(id);
                            }
                            (*cur).cont_list = ptr::null_mut();
                            (*cur).next_list = next;
                            let rt = &mut *syn_hf::runtime_state();
                            check_keepend_slice(&mut rt.current_state, rt.keepend_level);
                        }
                    }
                }
                if id == 0 && (*(*syn_hf::runtime_state()).syn_block).patterns.len != 0 {
                    if (*syn_hf::runtime_state()).next_match_idx < 0
                        || (*syn_hf::runtime_state()).next_match_col
                            < (*syn_hf::runtime_state()).current_col
                    {
                        (*syn_hf::runtime_state()).next_match_idx = 0;
                        (*syn_hf::runtime_state()).next_match_col = i32::MAX;
                        for idx in (0..(*(*syn_hf::runtime_state()).syn_block).patterns.len).rev() {
                            let pat = ptr::addr_of_mut!(
                                ga_slice_mut::<SynPattern>(
                                    &mut (*(*syn_hf::runtime_state()).syn_block).patterns
                                )[idx as usize]
                            );
                            if (*pat).syncing != syncing
                                || (!displaying && (*pat).flags & 0x1000 != 0)
                                || !matches!((*pat).kind, 1 | 2)
                            {
                                continue;
                            }
                            let eligible =
                                if !((*syn_hf::runtime_state()).current_next_list).is_null() {
                                    in_id_list(
                                        ptr::null_mut(),
                                        (*syn_hf::runtime_state()).current_next_list,
                                        ptr::addr_of_mut!((*pat).syn),
                                        0,
                                    ) != 0
                                } else if cur.is_null() {
                                    (*pat).flags & 1 == 0
                                } else {
                                    in_id_list(
                                        cur,
                                        (*cur).cont_list,
                                        ptr::addr_of_mut!((*pat).syn),
                                        (*pat).flags,
                                    ) != 0
                                };
                            if !eligible {
                                continue;
                            }
                            if (*pat).line_id == (*syn_hf::runtime_state()).current_line_id
                                && (*pat).start_col >= (*syn_hf::runtime_state()).next_match_col
                            {
                                continue;
                            }
                            (*pat).line_id = (*syn_hf::runtime_state()).current_line_id;
                            let start_column =
                                ((*syn_hf::runtime_state()).current_col - (*pat).offsets[6]).max(0);
                            (*mp).ic = (*pat).ic;
                            (*mp).prog = (*pat).prog.cast();
                            let matched = syn_regexec(
                                &mut *mp,
                                (*syn_hf::runtime_state()).current_lnum,
                                start_column,
                                &mut (*pat).time,
                            );
                            (*pat).prog = (*mp).prog.cast();
                            if !matched {
                                (*pat).start_col = i32::MAX;
                                continue;
                            }
                            let mut pos = Pos { line: 0, col: 0 };
                            syn_apply_match_offset(&mut pos, &*mp, &*pat, 0, -1, true);
                            if pos.line > (*syn_hf::runtime_state()).current_lnum {
                                (*pat).start_col = i32::MAX;
                                continue;
                            }
                            let start = pos.col;
                            (*pat).start_col = start;
                            if start >= (*syn_hf::runtime_state()).next_match_col {
                                continue;
                            }
                            let rt = &*syn_hf::runtime_state();
                            if did_match_already_in(
                                &rt.current_state,
                                rt.current_lnum,
                                rt.current_col,
                                &zero,
                                idx,
                            ) {
                                syn_hf::set_try_next_column(true);
                                continue;
                            }
                            let mut end = (*mp).end[0];
                            let mut hl_start = Pos { line: 0, col: 0 };
                            let mut eos = Pos { line: 0, col: 0 };
                            syn_apply_match_offset(&mut hl_start, &*mp, &*pat, 2, -1, true);
                            syn_apply_match_offset(&mut eos, &*mp, &*pat, 4, 0, false);
                            crate::regex::reovim_unref_extmatch(external);
                            external = *crate::regex::ext_out();
                            *crate::regex::ext_out() = ptr::null_mut();
                            let mut flags = 0;
                            let mut eoe = Pos { line: 0, col: 0 };
                            let mut end_idx = 0;
                            let mut hl_end = Pos { line: 0, col: 0 };
                            if (*pat).kind == 2 && (*pat).flags & HL_ONELINE != 0 {
                                let mut begin = end;
                                find_endpos(
                                    idx,
                                    &mut begin,
                                    &mut end,
                                    &mut hl_end,
                                    &mut flags,
                                    &mut eoe,
                                    &mut end_idx,
                                    external,
                                );
                                if end.line == 0 {
                                    continue;
                                }
                            } else if (*pat).kind == 1 {
                                syn_apply_match_offset(&mut hl_end, &*mp, &*pat, 3, 0, false);
                                syn_apply_match_offset(&mut end, &*mp, &*pat, 1, 0, false);
                                if end.line == (*syn_hf::runtime_state()).current_lnum
                                    && end.col + i32::from(syncing) < start
                                {
                                    if (*mp).start[0].col == (*mp).end[0].col {
                                        syn_hf::set_try_next_column(true);
                                    }
                                    continue;
                                }
                            }
                            if hl_start.line == (*syn_hf::runtime_state()).current_lnum
                                && hl_start.col < start
                            {
                                hl_start.col = start;
                            }
                            clamp_pos_zero(&mut hl_end, end);
                            (*syn_hf::runtime_state()).next_match_idx = idx;
                            (*syn_hf::runtime_state()).next_match_col = start;
                            (*syn_hf::runtime_state()).next_match_m_endpos = end;
                            (*syn_hf::runtime_state()).next_match_h_endpos = hl_end;
                            (*syn_hf::runtime_state()).next_match_h_startpos = hl_start;
                            (*syn_hf::runtime_state()).next_match_flags = flags;
                            (*syn_hf::runtime_state()).next_match_eos_pos = eos;
                            (*syn_hf::runtime_state()).next_match_eoe_pos = eoe;
                            (*syn_hf::runtime_state()).next_match_end_idx = end_idx;
                            crate::regex::reovim_unref_extmatch(
                                (*syn_hf::runtime_state()).next_match_extmatch,
                            );
                            (*syn_hf::runtime_state()).next_match_extmatch = external;
                            external = ptr::null_mut();
                        }
                    }
                    if (*syn_hf::runtime_state()).next_match_idx >= 0
                        && (*syn_hf::runtime_state()).next_match_col
                            == (*syn_hf::runtime_state()).current_col
                    {
                        let pat = ptr::addr_of_mut!(
                            ga_slice_mut::<SynPattern>(
                                &mut (*(*syn_hf::runtime_state()).syn_block).patterns
                            )[(*syn_hf::runtime_state()).next_match_idx as usize]
                        );
                        if ((*syn_hf::runtime_state()).next_match_m_endpos).line
                            == (*syn_hf::runtime_state()).current_lnum
                            && ((*syn_hf::runtime_state()).next_match_m_endpos).col
                                == (*syn_hf::runtime_state()).current_col
                            && !(*pat).next_list.is_null()
                        {
                            (*syn_hf::runtime_state()).current_next_list = (*pat).next_list;
                            (*syn_hf::runtime_state()).current_next_flags = (*pat).flags;
                            keep_next = true;
                            zero_next = true;
                            zero.push((*syn_hf::runtime_state()).next_match_idx);
                            (*syn_hf::runtime_state()).next_match_idx = -1;
                        } else {
                            cur = push_next_match();
                        }
                        found = true;
                    }
                }
            }
            if !((*syn_hf::runtime_state()).current_next_list).is_null() && !keep_next {
                if !found {
                    line = syn_hf::line(
                        (*syn_hf::runtime_state()).syn_buf,
                        (*syn_hf::runtime_state()).current_lnum,
                    );
                    if ((*syn_hf::runtime_state()).current_next_flags & 0x100 != 0
                        && matches!(
                            *line.add((*syn_hf::runtime_state()).current_col as usize),
                            b' ' | b'\t'
                        ))
                        || ((*syn_hf::runtime_state()).current_next_flags & 0x200 != 0
                            && *line == 0)
                    {
                        break;
                    }
                }
                (*syn_hf::runtime_state()).current_next_list = ptr::null_mut();
                (*syn_hf::runtime_state()).next_match_idx = -1;
                if !zero_next {
                    found = true;
                }
            }
            if !found {
                break;
            }
        }
        drop(chartab_guard);
        (*syn_hf::runtime_state()).current_attr = 0;
        (*syn_hf::runtime_state()).current_id = 0;
        (*syn_hf::runtime_state()).current_trans_id = 0;
        (*syn_hf::runtime_state()).current_flags = 0;
        (*syn_hf::runtime_state()).current_seqnr = 0;
        if !cur.is_null() {
            let mut active = ptr::null_mut();
            for idx in (0..(*syn_hf::runtime_state()).current_state.len()).rev() {
                active = ptr::addr_of_mut!((&mut *syn_hf::runtime_state()).current_state[idx]);
                if ((*syn_hf::runtime_state()).current_lnum > (*active).highlight_start.line
                    || ((*syn_hf::runtime_state()).current_lnum == (*active).highlight_start.line
                        && (*syn_hf::runtime_state()).current_col >= (*active).highlight_start.col))
                    && ((*active).highlight_end.line == 0
                        || (*syn_hf::runtime_state()).current_lnum < (*active).highlight_end.line
                        || ((*syn_hf::runtime_state()).current_lnum
                            == (*active).highlight_end.line
                            && (*syn_hf::runtime_state()).current_col
                                < (*active).highlight_end.col))
                {
                    (*syn_hf::runtime_state()).current_attr = (*active).attr;
                    (*syn_hf::runtime_state()).current_id = (*active).id;
                    (*syn_hf::runtime_state()).current_trans_id = (*active).trans_id;
                    (*syn_hf::runtime_state()).current_flags = (*active).flags;
                    (*syn_hf::runtime_state()).current_seqnr = (*active).seqnr;
                    (*syn_hf::runtime_state()).current_sub_char = (*active).cchar;
                    break;
                }
            }
            if !can_spell.is_null() {
                let block = (*syn_hf::runtime_state()).syn_block;
                let mut syn = SpSyn {
                    inc_tag: 0,
                    id: 0,
                    cont_in_list: ptr::null_mut(),
                };
                if (*block).spell_cluster == 0 {
                    if (*block).nospell_cluster == 0
                        || (*syn_hf::runtime_state()).current_trans_id == 0
                    {
                        *can_spell = (*block).spell != 2;
                    } else {
                        syn.id = (*block).nospell_cluster as i16;
                        *can_spell = in_id_list(active, (*active).cont_list, &mut syn, 0) == 0;
                    }
                } else if (*syn_hf::runtime_state()).current_trans_id == 0 {
                    *can_spell = (*block).spell == 1;
                } else {
                    syn.id = (*block).spell_cluster as i16;
                    *can_spell = in_id_list(active, (*active).cont_list, &mut syn, 0) != 0;
                    if (*block).nospell_cluster != 0 {
                        syn.id = (*block).nospell_cluster as i16;
                        if in_id_list(active, (*active).cont_list, &mut syn, 0) != 0 {
                            *can_spell = false;
                        }
                    }
                }
            }
            if !syncing && !keep_state {
                check_state_ends();
                if !(*syn_hf::runtime_state()).current_state.is_empty()
                    && *syn_hf::line(
                        (*syn_hf::runtime_state()).syn_buf,
                        (*syn_hf::runtime_state()).current_lnum,
                    )
                    .add((*syn_hf::runtime_state()).current_col as usize)
                        != 0
                {
                    (*syn_hf::runtime_state()).current_col += 1;
                    check_state_ends();
                    (*syn_hf::runtime_state()).current_col -= 1;
                }
            }
        } else if !can_spell.is_null() {
            *can_spell = if (*(*syn_hf::runtime_state()).syn_block).spell == 0 {
                (*(*syn_hf::runtime_state()).syn_block).spell_cluster == 0
            } else {
                (*(*syn_hf::runtime_state()).syn_block).spell == 1
            };
        }
        if !((*syn_hf::runtime_state()).current_next_list).is_null() {
            line = syn_hf::line(
                (*syn_hf::runtime_state()).syn_buf,
                (*syn_hf::runtime_state()).current_lnum,
            );
            let col = (*syn_hf::runtime_state()).current_col as usize;
            if *line.add(col) != 0
                && *line.add(col + 1) == 0
                && (*syn_hf::runtime_state()).current_next_flags & (0x80 | 0x200) == 0
            {
                (*syn_hf::runtime_state()).current_next_list = ptr::null_mut();
            }
        }
        crate::regex::reovim_unref_extmatch(*crate::regex::ext_out());
        *crate::regex::ext_out() = ptr::null_mut();
        crate::regex::reovim_unref_extmatch(external);
        (*syn_hf::runtime_state()).current_attr
    }
}

pub struct SynRuntime {
    pub current_attr: i32,
    pub current_id: i32,
    pub current_trans_id: i32,
    pub current_flags: i32,
    pub current_seqnr: i32,
    pub current_sub_char: i32,
    pub keepend_level: i32,
    pub next_seqnr: i32,
    pub next_match_col: i32,
    pub next_match_m_endpos: Pos,
    pub next_match_h_startpos: Pos,
    pub next_match_h_endpos: Pos,
    pub next_match_idx: i32,
    pub next_match_flags: i32,
    pub next_match_eos_pos: Pos,
    pub next_match_eoe_pos: Pos,
    pub next_match_end_idx: i32,
    pub next_match_extmatch: *mut ExtMatch,
    pub current_lnum: i32,
    pub current_col: i32,
    pub current_state_stored: bool,
    pub current_finished: bool,
    pub current_state: Vec<StateItem>,
    pub current_state_valid: bool,
    pub current_next_list: *mut i16,
    pub current_next_flags: i32,
    pub current_line_id: i32,
    pub syn_win: *mut c_void,
    pub syn_buf: *mut c_void,
    pub syn_block: *mut SynBlock,
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn syntax_struct_invariants() {
        assert_eq!(mem::offset_of!(Pos, line), 0);
        assert!(mem::offset_of!(Pos, col) >= mem::size_of::<i32>());
        assert_eq!(mem::offset_of!(SpSyn, inc_tag), 0);
        assert!(mem::offset_of!(SpSyn, cont_in_list) >= mem::offset_of!(SpSyn, id));
        assert_eq!(mem::offset_of!(SynTime, total), 0);
        assert!(
            mem::size_of::<SynPattern>()
                >= mem::offset_of!(SynPattern, time) + mem::size_of::<SynTime>()
        );
        assert!(
            mem::size_of::<StateItem>()
                >= mem::offset_of!(StateItem, extmatch) + mem::size_of::<*mut ExtMatch>()
        );
        assert!(
            mem::size_of::<SynBlock>()
                >= mem::offset_of!(SynBlock, last_tick) + mem::size_of::<u64>()
        );
        assert_eq!(mem::offset_of!(SynCluster, name), 0);
        assert_eq!(mem::offset_of!(Keyword, next), 0);
        assert_eq!(mem::offset_of!(TimeEntry, total), 0);
        assert_eq!(mem::offset_of!(SynOptions, flags), 0);
        assert_eq!(mem::offset_of!(KeyValue, key), 0);
    }
}

pub mod direct {
    pub(crate) use super::reovim_syn_maybe_enable as syn_maybe_enable;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_id_lists_union_and_difference() {
        assert_eq!(
            merge_id_lists(&[5, 1, 3], &[3, 2, 6], true),
            vec![1, 2, 3, 5, 6]
        );
        assert_eq!(merge_id_lists(&[5, 1, 3], &[3, 2, 6], false), vec![1, 5]);
        assert_eq!(merge_id_lists(&[1, 2], &[1, 2], false), Vec::<i16>::new());
    }

    #[test]
    fn slice_eq_ascii_upper_matches_without_alloc() {
        assert!(slice_eq_ascii_upper(b"cComment", b"CCOMMENT"));
        assert!(!slice_eq_ascii_upper(b"cComment", b"COMMENT"));
        assert!(slice_eq_ascii_upper(b"Spell", b"SPELL"));
    }

    #[test]
    fn id_list_slice_handles_null_and_terminated() {
        assert_eq!(id_list_until_zero(&[]), &[]);
        let data = [10i16, 20, 30, 0];
        assert_eq!(id_list_until_zero(&data), &[10, 20, 30]);
    }

    #[test]
    fn skipwhite_and_skiptowhite_offsets() {
        assert_eq!(skipwhite_offset(b""), 0);
        assert_eq!(skipwhite_offset(b" \t  abc"), 4);
        assert_eq!(skipwhite_offset(b"   \t"), 4);
        assert_eq!(skipwhite_offset(b"abc"), 0);

        assert_eq!(skiptowhite_offset(b""), 0);
        assert_eq!(skiptowhite_offset(b"keyword foo"), 7);
        assert_eq!(skiptowhite_offset(b"tab\tsep"), 3);
        assert_eq!(skiptowhite_offset(b"single"), 6);
        assert_eq!(skiptowhite_offset(b" leading"), 0);
    }

    #[test]
    fn classify_syntax_cmd_context_cases() {
        assert_eq!(
            classify_syntax_cmd_context(b""),
            SyntaxCmdContext::Subcommand
        );
        assert_eq!(
            classify_syntax_cmd_context(b"key"),
            SyntaxCmdContext::Subcommand
        );
        assert_eq!(
            classify_syntax_cmd_context(b"CASE ig"),
            SyntaxCmdContext::ExpandWhat {
                pattern_offset: 5,
                what: 1,
            }
        );
        assert_eq!(
            classify_syntax_cmd_context(b"sp top"),
            SyntaxCmdContext::ExpandWhat {
                pattern_offset: 3,
                what: 2,
            }
        );
        assert_eq!(
            classify_syntax_cmd_context(b"sy "),
            SyntaxCmdContext::ExpandWhat {
                pattern_offset: 3,
                what: 3,
            }
        );
        assert_eq!(
            classify_syntax_cmd_context(b"list @Cluster"),
            SyntaxCmdContext::ExpandWhat {
                pattern_offset: 5,
                what: 4,
            }
        );
        assert_eq!(
            classify_syntax_cmd_context(b"list Comment"),
            SyntaxCmdContext::Highlight { pattern_offset: 5 }
        );
        assert_eq!(
            classify_syntax_cmd_context(b"reg String"),
            SyntaxCmdContext::Highlight { pattern_offset: 4 }
        );
        assert_eq!(
            classify_syntax_cmd_context(b"keyword Foo bar"),
            SyntaxCmdContext::Nothing { pattern_offset: 8 }
        );
        assert_eq!(
            classify_syntax_cmd_context(b"unknown arg"),
            SyntaxCmdContext::Nothing { pattern_offset: 8 }
        );
    }

    #[test]
    fn parse_syn_pattern_offsets_specs() {
        let mut offsets = [0i32; 7];
        let mut flags = 0i16;
        let consumed =
            parse_syn_pattern_offsets(b"ms=s+2,me=e-1,hs=b+1,lc=3 rest", &mut offsets, &mut flags);
        assert_eq!(consumed, 25);
        assert_eq!(offsets[0], 2);
        assert_eq!(offsets[1], -1);
        assert_eq!(offsets[2], 1);
        assert_eq!(offsets[6], 3);
        assert_eq!(flags, (1 << 0) | (1 << 8) | (1 << 2) | (1 << 6));

        // Standalone lc= populates ms= (offsets[0]) and sets bit 0 when ms= was not given.
        let mut lc_offsets = [0i32; 7];
        let mut lc_flags = 0i16;
        assert_eq!(
            parse_syn_pattern_offsets(b"lc=4", &mut lc_offsets, &mut lc_flags),
            4
        );
        assert_eq!(lc_offsets[6], 4);
        assert_eq!(lc_offsets[0], 4);
        assert_eq!(lc_flags, (1 << 6) | 1);

        // Invalid anchor stops before consuming the token.
        let mut bad_offsets = [0i32; 7];
        let mut bad_flags = 0i16;
        assert_eq!(
            parse_syn_pattern_offsets(b"ms=x+1", &mut bad_offsets, &mut bad_flags),
            0
        );
        assert_eq!(bad_flags, 0);
    }

    #[test]
    fn get_group_name_bytes_splits_group_and_next_arg() {
        assert_eq!(get_group_name_bytes(b"Comment /foo/"), (7, Some(8)));
        assert_eq!(get_group_name_bytes(b"String\t\trest"), (6, Some(8)));
        assert_eq!(get_group_name_bytes(b"OnlyGroup"), (9, None));
        assert_eq!(get_group_name_bytes(b"OnlyGroup   "), (9, None));
        assert_eq!(get_group_name_bytes(b""), (0, None));
        assert_eq!(get_group_name_bytes(b"|cmd rest"), (4, None));
        assert_eq!(get_group_name_bytes(b"\"comment rest"), (8, None));
    }

    #[test]
    fn parse_syn_subcommand_args_handle_case_and_errors() {
        assert_eq!(parse_syn_conceal_arg(b""), Some(None));
        assert_eq!(parse_syn_conceal_arg(b"ON"), Some(Some(1)));
        assert_eq!(parse_syn_conceal_arg(b"off extra"), Some(Some(0)));
        assert_eq!(parse_syn_conceal_arg(b"invalid"), None);

        assert_eq!(parse_syn_case_arg(b""), Some(None));
        assert_eq!(parse_syn_case_arg(b"Match"), Some(Some(0)));
        assert_eq!(parse_syn_case_arg(b"IGNORE"), Some(Some(1)));
        assert_eq!(parse_syn_case_arg(b"other"), None);

        assert_eq!(parse_syn_foldlevel_arg(b""), Ok(None));
        assert_eq!(parse_syn_foldlevel_arg(b"start"), Ok(Some(0)));
        assert_eq!(parse_syn_foldlevel_arg(b"MINIMUM   "), Ok(Some(1)));
        assert_eq!(parse_syn_foldlevel_arg(b"start extra"), Err(6));
        assert_eq!(parse_syn_foldlevel_arg(b"bad"), Err(0));

        assert_eq!(parse_syn_spell_arg(b""), Some(None));
        assert_eq!(parse_syn_spell_arg(b"toplevel"), Some(Some(1)));
        assert_eq!(parse_syn_spell_arg(b"NoTopLevel"), Some(Some(2)));
        assert_eq!(parse_syn_spell_arg(b"DEFAULT"), Some(Some(0)));
        assert_eq!(parse_syn_spell_arg(b"bogus"), None);
    }

    #[test]
    fn clamp_pos_and_clamp_pos_zero_enforce_bounds() {
        let mut p = Pos { line: 10, col: 5 };
        clamp_pos(&mut p, Pos { line: 8, col: 2 });
        assert_eq!((p.line, p.col), (8, 2));

        let mut same_line = Pos { line: 8, col: 9 };
        clamp_pos(&mut same_line, Pos { line: 8, col: 3 });
        assert_eq!((same_line.line, same_line.col), (8, 3));

        let mut zero = Pos { line: 0, col: 0 };
        clamp_pos_zero(&mut zero, Pos { line: 4, col: 7 });
        assert_eq!((zero.line, zero.col), (4, 7));
    }

    #[test]
    fn decode_id_list_prefix_handles_all_tag_ranges() {
        assert_eq!(decode_id_list_prefix(42, 0, 0), Some(true));
        assert_eq!(decode_id_list_prefix(20003, 3, 0), Some(false));
        assert_eq!(decode_id_list_prefix(20003, 2, 0), None);
        assert_eq!(decode_id_list_prefix(21001, 1, 0), Some(false));
        assert_eq!(decode_id_list_prefix(21001, 1, 1), None);
        assert_eq!(decode_id_list_prefix(22001, 1, 1), Some(false));
        assert_eq!(decode_id_list_prefix(22001, 1, 0), None);
    }

    #[test]
    fn match_syn_option_parses_flags_and_filters_keyword_only_disallowed() {
        assert_eq!(
            match_syn_option(b"CONTAINED rest", false),
            Some(SynOptionMatch {
                len: 9,
                kind: 0,
                flags: 1,
            })
        );
        assert_eq!(
            match_syn_option(b"contains=Foo,Bar", false),
            Some(SynOptionMatch {
                len: 8,
                kind: 1,
                flags: 0,
            })
        );
        assert_eq!(
            match_syn_option(b"cchar=* next", false),
            Some(SynOptionMatch {
                len: 5,
                kind: 11,
                flags: 0,
            })
        );
        assert!(match_syn_option(b"fold ", false).is_some());
        assert_eq!(match_syn_option(b"fold ", true), None);
        assert_eq!(match_syn_option(b"display ", true), None);
        assert_eq!(match_syn_option(b"extend ", true), None);
        assert_eq!(match_syn_option(b"unknown ", false), None);
    }

    #[test]
    fn syntime_comparison_and_arg_names() {
        assert_eq!(compare_syntime_totals(10, 10), 0);
        assert_eq!(compare_syntime_totals(20, 10), -1);
        assert_eq!(compare_syntime_totals(10, 20), 1);
        assert_eq!(syntime_arg_name(0), Some(c"on"));
        assert_eq!(syntime_arg_name(3), Some(c"report"));
        assert_eq!(syntime_arg_name(4), None);
    }

    #[test]
    fn classify_syntax_id_covers_all_ranges() {
        assert_eq!(classify_syntax_id(20000, false), SyntaxIdEntry::All);
        assert_eq!(classify_syntax_id(20000, true), SyntaxIdEntry::AllBut);
        assert_eq!(classify_syntax_id(20999, false), SyntaxIdEntry::All);
        assert_eq!(classify_syntax_id(21000, false), SyntaxIdEntry::Top);
        assert_eq!(classify_syntax_id(22000, true), SyntaxIdEntry::Contained);
        assert_eq!(classify_syntax_id(23000, false), SyntaxIdEntry::Cluster(0));
        assert_eq!(classify_syntax_id(23042, true), SyntaxIdEntry::Cluster(42));
        assert_eq!(classify_syntax_id(1, false), SyntaxIdEntry::Group(0));
        assert_eq!(classify_syntax_id(17, true), SyntaxIdEntry::Group(16));
    }

    #[test]
    fn parse_syn_region_key_recognizes_case_insensitive_clauses() {
        assert_eq!(
            parse_syn_region_key(b"start=/a/"),
            Some((SynRegionKey::Start, 5))
        );
        assert_eq!(
            parse_syn_region_key(b"SKIP = /b/"),
            Some((SynRegionKey::Skip, 4))
        );
        assert_eq!(
            parse_syn_region_key(b"End\t=/c/"),
            Some((SynRegionKey::End, 3))
        );
        assert_eq!(
            parse_syn_region_key(b"MatchGroup=NONE"),
            Some((SynRegionKey::MatchGroup, 10))
        );
        assert_eq!(parse_syn_region_key(b"contains=ALL"), None);
        assert_eq!(parse_syn_region_key(b""), None);
    }

    #[test]
    fn push_unescaped_syn_keyword_unescapes_and_nul_terminates() {
        let mut out = Vec::new();
        let n = push_unescaped_syn_keyword(b"foo\\ bar baz", &mut out);
        assert_eq!(n, 8);
        assert_eq!(out, b"foo bar\0");

        out.clear();
        let n = push_unescaped_syn_keyword(b"end\\", &mut out);
        assert_eq!(n, 4);
        assert_eq!(out, b"end\\\0");
    }

    #[test]
    fn cmp_syntime_desc_orders_largest_first() {
        assert_eq!(cmp_syntime_desc(100, 100), core::cmp::Ordering::Equal);
        assert_eq!(cmp_syntime_desc(200, 100), core::cmp::Ordering::Less);
        assert_eq!(cmp_syntime_desc(50, 100), core::cmp::Ordering::Greater);

        let mut totals = [10u64, 500, 0, 250, 250];
        totals.sort_by(|&a, &b| cmp_syntime_desc(a, b));
        assert_eq!(totals, [500, 250, 250, 10, 0]);
    }

    fn blank_state_item(idx: i32, flags: i32) -> StateItem {
        StateItem {
            idx,
            id: 0,
            trans_id: 0,
            match_lnum: 0,
            start_col: 0,
            match_end: Pos { line: 0, col: 0 },
            highlight_start: Pos { line: 0, col: 0 },
            highlight_end: Pos { line: 0, col: 0 },
            end_of_end: Pos { line: 0, col: 0 },
            end_idx: 0,
            ends: 0,
            attr: 0,
            flags,
            seqnr: 0,
            cchar: 0,
            cont_list: ptr::null_mut(),
            next_list: ptr::null_mut(),
            extmatch: ptr::null_mut(),
        }
    }

    fn blank_syn_pattern(id: i16, match_id: i16, flags: i32) -> SynPattern {
        SynPattern {
            kind: 0,
            syncing: false,
            match_id,
            off_flags: 0,
            offsets: [0; 7],
            flags,
            cchar: 0,
            ic: 0,
            sync_idx: 0,
            line_id: 0,
            start_col: 0,
            cont_list: ptr::null_mut(),
            next_list: ptr::null_mut(),
            syn: SpSyn {
                inc_tag: 0,
                id,
                cont_in_list: ptr::null_mut(),
            },
            pattern: ptr::null_mut(),
            prog: ptr::null_mut(),
            time: SynTime {
                total: 0,
                slowest: 0,
                count: 0,
                matched: 0,
            },
        }
    }

    #[test]
    fn syn_time_clear_zeroes_all_counters() {
        let mut t = SynTime {
            total: 42,
            slowest: 17,
            count: 9,
            matched: 3,
        };
        t.clear();
        assert_eq!((t.total, t.slowest, t.count, t.matched), (0, 0, 0, 0));
    }

    #[test]
    fn cur_foldlevel_counts_hl_fold_items() {
        let items = [
            blank_state_item(0, HL_FOLD),
            blank_state_item(1, 0),
            blank_state_item(2, HL_FOLD | HL_KEEPEND),
        ];
        assert_eq!(cur_foldlevel(&items), 2);
        assert_eq!(cur_foldlevel(&[]), 0);
    }

    #[test]
    fn did_match_already_in_checks_state_stack_and_matched_ids() {
        let mut s0 = blank_state_item(5, 0);
        s0.match_lnum = 10;
        s0.start_col = 4;
        let items = [s0];
        assert!(did_match_already_in(&items, 10, 4, &[], 5));
        assert!(!did_match_already_in(&items, 10, 5, &[], 5));
        assert!(did_match_already_in(&items, 10, 5, &[3, 7], 7));
        assert!(!did_match_already_in(&items, 10, 5, &[3, 7], 9));
    }

    #[test]
    fn check_keepend_slice_clamps_inner_items_to_outer_keepend() {
        let mut outer = blank_state_item(0, HL_KEEPEND);
        outer.ends = 1;
        outer.match_end = Pos { line: 5, col: 10 };
        outer.highlight_end = Pos { line: 5, col: 8 };

        let mut inner = blank_state_item(1, 0);
        inner.match_end = Pos { line: 7, col: 2 };
        inner.highlight_end = Pos { line: 0, col: 0 };

        let mut items = [outer, inner];
        check_keepend_slice(&mut items, 0);
        assert_eq!(items[1].ends, 1);
        assert_eq!((items[1].match_end.line, items[1].match_end.col), (5, 10));
        assert_eq!(
            (items[1].highlight_end.line, items[1].highlight_end.col),
            (5, 8)
        );
        assert_eq!((items[1].end_of_end.line, items[1].end_of_end.col), (5, 10));
    }

    #[test]
    fn update_si_attr_in_handles_normal_match_and_transparent_inheritance() {
        let patterns = [
            blank_syn_pattern(11, 22, 0),
            blank_syn_pattern(33, 44, HL_TRANSP),
        ];
        let mut items = [blank_state_item(0, 0), blank_state_item(1, 0)];
        update_si_attr_in(&mut items, &patterns, 0, |id| id * 10);
        assert_eq!(
            (items[0].id, items[0].attr, items[0].trans_id),
            (11, 110, 11)
        );

        update_si_attr_in(&mut items, &patterns, 1, |id| id * 10);
        assert_eq!(items[1].id, 33);
        assert_eq!(items[1].attr, 110);
        assert_eq!(items[1].trans_id, 11);
        assert_ne!(items[1].flags & HL_TRANS_CONT, 0);

        let mut match_items = [blank_state_item(0, HL_MATCH)];
        update_si_attr_in(&mut match_items, &patterns, 0, |id| id * 10);
        assert_eq!((match_items[0].id, match_items[0].attr), (22, 220));
    }

    fn blank_syn_block() -> SynBlock {
        SynBlock {
            keywords: HashTable {
                mask: 0,
                used: 0,
                filled: 0,
                locked: 0,
                changed: 0,
                array: ptr::null_mut(),
                smallarray: [crate::hashtab::HashItem {
                    hash: 0,
                    key: ptr::null_mut(),
                }; 16],
            },
            keywords_ic: HashTable {
                mask: 0,
                used: 0,
                filled: 0,
                locked: 0,
                changed: 0,
                array: ptr::null_mut(),
                smallarray: [crate::hashtab::HashItem {
                    hash: 0,
                    key: ptr::null_mut(),
                }; 16],
            },
            error: false,
            slow: false,
            ic: 0,
            foldlevel: 0,
            spell: 0,
            patterns: GArray {
                len: 0,
                maxlen: 0,
                itemsize: 0,
                growsize: 0,
                data: ptr::null_mut(),
            },
            clusters: GArray {
                len: 0,
                maxlen: 0,
                itemsize: 0,
                growsize: 0,
                data: ptr::null_mut(),
            },
            spell_cluster: 0,
            nospell_cluster: 0,
            containedin: 0,
            sync_flags: 0,
            sync_id: 0,
            sync_minlines: 0,
            sync_maxlines: 0,
            sync_linebreaks: 0,
            linecont_pattern: ptr::null_mut(),
            linecont_prog: ptr::null_mut(),
            linecont_time: SynTime {
                total: 0,
                slowest: 0,
                count: 0,
                matched: 0,
            },
            linecont_ic: 0,
            topgroup: 0,
            conceal: 0,
            folditems: 0,
            state_array: ptr::null_mut(),
            state_len: 0,
            first: ptr::null_mut(),
            firstfree: ptr::null_mut(),
            free_count: 0,
            check_lnum: 0,
            last_tick: 0,
        }
    }

    #[test]
    fn syn_block_is_present_checks_patterns_clusters_and_keywords() {
        let mut block = blank_syn_block();
        assert!(!block.is_present());
        block.patterns.len = 1;
        assert!(block.is_present());
        block.patterns.len = 0;
        block.keywords_ic.used = 2;
        assert!(block.is_present());
    }

    #[test]
    fn syn_stack_apply_changes_entry_handles_unaffected_freed_and_shifted_lines() {
        assert_eq!(
            syn_stack_apply_changes_entry(5, 0, 0, 10, 15, 2),
            Some((5, 0))
        );
        assert_eq!(syn_stack_apply_changes_entry(12, 0, 0, 10, 15, 2), None);
        assert_eq!(
            syn_stack_apply_changes_entry(20, 12, 0, 10, 15, 3),
            Some((23, 15))
        );
        assert_eq!(
            syn_stack_apply_changes_entry(20, 0, 0, 10, 15, -2),
            Some((18, 15))
        );
    }

    #[test]
    fn syn_stack_equal_slices_compares_len_next_list_idx_and_extmatch() {
        let saved = [BufState {
            idx: 3,
            flags: 0,
            seqnr: 1,
            cchar: 0,
            extmatch: ptr::null_mut(),
        }];
        let cur = [blank_state_item(3, 0)];
        assert!(syn_stack_equal_slices(
            &saved,
            &cur,
            ptr::null_mut(),
            ptr::null_mut(),
            |_, _, _| false
        ));
        assert!(!syn_stack_equal_slices(
            &saved,
            &[],
            ptr::null_mut(),
            ptr::null_mut(),
            |_, _, _| true
        ));
        let cur_diff = [blank_state_item(4, 0)];
        assert!(!syn_stack_equal_slices(
            &saved,
            &cur_diff,
            ptr::null_mut(),
            ptr::null_mut(),
            |_, _, _| true
        ));
    }

    #[test]
    fn apply_syn_toggle_cmd_covers_conceal_case_foldlevel_and_spell() {
        let mut block = blank_syn_block();
        assert_eq!(
            apply_syn_toggle_cmd(SynToggleCmd::Conceal, &mut block, b"on"),
            SynToggleOutcome::Done { redraw: false }
        );
        assert_eq!(block.conceal, 1);
        assert_eq!(
            apply_syn_toggle_cmd(SynToggleCmd::Conceal, &mut block, b""),
            SynToggleOutcome::Message(c"syntax conceal on", false)
        );
        assert_eq!(
            apply_syn_toggle_cmd(SynToggleCmd::Case, &mut block, b"ignore"),
            SynToggleOutcome::Done { redraw: false }
        );
        assert_eq!(block.ic, 1);
        assert_eq!(
            apply_syn_toggle_cmd(SynToggleCmd::Foldlevel, &mut block, b"minimum extra"),
            SynToggleOutcome::IllegalArg(8)
        );
        assert_eq!(block.foldlevel, 1);
        assert_eq!(
            apply_syn_toggle_cmd(SynToggleCmd::Spell, &mut block, b"toplevel"),
            SynToggleOutcome::Done { redraw: true }
        );
        assert_eq!(block.spell, 1);
        assert_eq!(
            apply_syn_toggle_cmd(SynToggleCmd::Spell, &mut block, b"bogus"),
            SynToggleOutcome::IllegalArg(0)
        );
    }

    #[test]
    fn syn_chartab_is_ascii_word_checks_bitset_bounds_and_nul() {
        let mut chartab = [0u64; 4];
        chartab[usize::from(b'a') >> 6] |= 1u64 << (b'a' & 63);
        chartab[usize::from(b'_') >> 6] |= 1u64 << (b'_' & 63);
        chartab[0] |= 1u64; // NUL bit must still return false
        assert!(syn_chartab_is_ascii_word(&chartab, b'a'));
        assert!(syn_chartab_is_ascii_word(&chartab, b'_'));
        assert!(!syn_chartab_is_ascii_word(&chartab, 0));
        assert!(!syn_chartab_is_ascii_word(&chartab, b' '));
        assert!(!syn_chartab_is_ascii_word(&chartab, 0x80));
    }

    #[test]
    fn syn_runtime_invalidate_and_pop_bookkeeping_update_state_fields() {
        let mut rt = SynRuntime {
            current_attr: 0,
            current_id: 0,
            current_trans_id: 0,
            current_flags: 0,
            current_seqnr: 0,
            current_sub_char: 0,
            keepend_level: 1,
            next_seqnr: 0,
            next_match_col: 0,
            next_match_m_endpos: Pos { line: 0, col: 0 },
            next_match_h_startpos: Pos { line: 0, col: 0 },
            next_match_h_endpos: Pos { line: 0, col: 0 },
            next_match_idx: 5,
            next_match_flags: 0,
            next_match_eos_pos: Pos { line: 0, col: 0 },
            next_match_eoe_pos: Pos { line: 0, col: 0 },
            next_match_end_idx: 0,
            next_match_extmatch: ptr::null_mut(),
            current_lnum: 0,
            current_col: 0,
            current_state_stored: false,
            current_finished: false,
            current_state: vec![StateItem::default(), StateItem::default()],
            current_state_valid: true,
            current_next_list: ptr::null_mut(),
            current_next_flags: 0,
            current_line_id: 0,
            syn_win: ptr::null_mut(),
            syn_buf: ptr::null_mut(),
            syn_block: ptr::null_mut(),
        };
        rt.pop_state_bookkeeping();
        assert_eq!(rt.current_state.len(), 1);
        assert_eq!(rt.next_match_idx, -1);
        assert_eq!(rt.keepend_level, -1);

        rt.keepend_level = 2;
        rt.next_match_idx = 5;
        rt.next_match_end_idx = 3;
        rt.current_state_stored = true;
        rt.invalidate_fields();
        assert!(!rt.current_state_valid);
        assert_eq!(rt.keepend_level, -1);
        assert_eq!(rt.next_match_idx, -1);
        assert_eq!(rt.next_match_end_idx, 0);
        assert!(!rt.current_state_stored);
        assert!(rt.current_next_list.is_null());
    }

    #[test]
    fn state_storage_handles_inline_heap_and_clear_without_unsafe() {
        let mut storage = StateStorage::default();
        assert!(storage.as_slice().is_empty());

        let small: Vec<StateItem> = (0..3)
            .map(|i| StateItem {
                idx: i,
                flags: i * 2,
                seqnr: i + 10,
                cchar: i + 65,
                ..StateItem::default()
            })
            .collect();
        storage.replace_from(&small, |em| em);
        assert!(matches!(storage, StateStorage::Inline { len: 3, .. }));
        assert_eq!(storage.as_slice().len(), 3);
        assert_eq!(storage.as_slice()[2].idx, 2);
        assert_eq!(storage.as_slice()[2].cchar, 67);

        let large: Vec<StateItem> = (0..10)
            .map(|i| StateItem {
                idx: i + 100,
                flags: 1,
                seqnr: i,
                cchar: 0,
                ..StateItem::default()
            })
            .collect();
        storage.replace_from(&large, |em| em);
        assert!(matches!(storage, StateStorage::Heap(_)));
        assert_eq!(storage.as_slice().len(), 10);
        assert_eq!(storage.as_slice()[9].idx, 109);

        storage.clear();
        assert!(matches!(storage, StateStorage::Inline { len: 0, .. }));
        assert!(storage.as_slice().is_empty());
    }

    #[test]
    fn build_syntime_entries_filters_zero_counts_sums_and_sorts_desc() {
        let mut p0 = blank_syn_pattern(10, 0, 0);
        p0.time = SynTime {
            total: 50,
            slowest: 30,
            count: 2,
            matched: 1,
        };
        let mut p1 = blank_syn_pattern(20, 0, 0);
        p1.time = SynTime {
            total: 0,
            slowest: 0,
            count: 0,
            matched: 0,
        };
        let mut p2 = blank_syn_pattern(30, 0, 0);
        p2.time = SynTime {
            total: 200,
            slowest: 120,
            count: 4,
            matched: 3,
        };

        let (entries, total, total_count) =
            build_syntime_entries(&[p0, p1, p2], |t, c| t / c as u64);
        assert_eq!(total, 250);
        assert_eq!(total_count, 6);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].id, 30);
        assert_eq!(entries[0].average, 50);
        assert_eq!(entries[1].id, 10);
        assert_eq!(entries[1].average, 25);
    }

    #[test]
    fn adjust_sync_indices_on_remove_shifts_and_invalidates_targets() {
        let mut sync_before = blank_syn_pattern(1, 0, HL_SYNC);
        sync_before.sync_idx = 0;

        let mut sync_target = blank_syn_pattern(2, 0, HL_SYNC);
        sync_target.sync_idx = 2;

        let mut sync_after = blank_syn_pattern(3, 0, HL_SYNC);
        sync_after.sync_idx = 4;

        let mut non_sync = blank_syn_pattern(4, 0, 0);
        non_sync.sync_idx = 2;

        let mut pats = [sync_before, sync_target, sync_after, non_sync];
        adjust_sync_indices_on_remove(&mut pats, 2);

        assert_eq!(pats[0].sync_idx, 0);
        assert_eq!(pats[1].sync_idx, NONE_IDX);
        assert_eq!(pats[2].sync_idx, 3);
        assert_eq!(pats[3].sync_idx, 2);

        // Removing index 0 shifts remaining sync_idx > 0 down and invalidates sync_idx == 0.
        adjust_sync_indices_on_remove(&mut pats, 0);
        assert_eq!(pats[0].sync_idx, NONE_IDX);
        assert_eq!(pats[1].sync_idx, NONE_IDX);
        assert_eq!(pats[2].sync_idx, 2);
    }

    #[test]
    fn cluster_op_and_id_list_token_parsers_handle_all_variants() {
        assert_eq!(parse_cluster_op(b"ADD=foo"), Some((3, ClusterOp::Add)));
        assert_eq!(
            parse_cluster_op(b"remove\tbar"),
            Some((6, ClusterOp::Remove))
        );
        assert_eq!(
            parse_cluster_op(b"contains =baz"),
            Some((8, ClusterOp::Contains))
        );
        assert_eq!(parse_cluster_op(b"adding=foo"), None);
        assert_eq!(parse_cluster_op(b"add"), None);

        assert_eq!(next_id_list_token_len(b"@cCluster,cFoo"), 9);
        assert_eq!(next_id_list_token_len(b"cComment nextgroup=x"), 8);
        assert_eq!(next_id_list_token_len(b"ALL"), 3);

        assert_eq!(
            classify_id_list_token(b"ALLBUT"),
            IdListToken::Special {
                name: c"ALLBUT",
                base_id: 20000,
            }
        );
        assert_eq!(
            classify_id_list_token(b"TOP"),
            IdListToken::Special {
                name: c"TOP",
                base_id: 21000,
            }
        );
        assert_eq!(
            classify_id_list_token(b"@cCluster"),
            IdListToken::Cluster(b"cCluster")
        );
        assert_eq!(
            classify_id_list_token(b"cString"),
            IdListToken::Group(b"cString")
        );
        assert_eq!(classify_id_list_token(b"c.*"), IdListToken::Pattern(b"c.*"));
    }

    #[test]
    fn syn_keyword_optional_expander_and_cluster_completion_formatting() {
        let mut emitted = Vec::new();
        assert_eq!(
            expand_syn_keyword_optional(b"for", |_| 1, |kw| emitted.push(kw.to_vec())),
            Ok(())
        );
        assert_eq!(emitted, vec![b"for".to_vec()]);

        emitted.clear();
        assert_eq!(
            expand_syn_keyword_optional(b"wh[ile]", |_| 1, |kw| emitted.push(kw.to_vec())),
            Ok(())
        );
        assert_eq!(
            emitted,
            vec![
                b"wh".to_vec(),
                b"whi".to_vec(),
                b"whil".to_vec(),
                b"while".to_vec()
            ]
        );

        // Missing closing bracket reports accumulated keyword.
        emitted.clear();
        assert_eq!(
            expand_syn_keyword_optional(b"ab[cd", |_| 1, |kw| emitted.push(kw.to_vec())),
            Err(SynKeywordError::MissingCloseBracket(b"abcd".to_vec()))
        );
        assert_eq!(
            emitted,
            vec![b"ab".to_vec(), b"abc".to_vec(), b"abcd".to_vec()]
        );

        // Trailing bytes after `]` report both prefix and trailing slice.
        emitted.clear();
        assert_eq!(
            expand_syn_keyword_optional(b"ab[c]xy", |_| 1, |kw| emitted.push(kw.to_vec())),
            Err(SynKeywordError::TrailingChars {
                prefix: b"abc".to_vec(),
                trailing: b"xy".to_vec(),
            })
        );

        // Multi-byte step in optional tail advances whole UTF-8 character.
        emitted.clear();
        let utf8_kw = "a[é]".as_bytes();
        assert_eq!(
            expand_syn_keyword_optional(
                utf8_kw,
                |s| if s[0] >= 0x80 { 2 } else { 1 },
                |kw| emitted.push(kw.to_vec()),
            ),
            Ok(())
        );
        assert_eq!(emitted, vec![b"a".to_vec(), "aé".as_bytes().to_vec()]);

        let mut buf = [0xAAu8; 6];
        assert_eq!(format_cluster_completion_name(b"cTop", &mut buf), 5);
        assert_eq!(&buf[..6], b"@cTop\0");

        let mut tiny = [0xAAu8; 4];
        assert_eq!(format_cluster_completion_name(b"abcdef", &mut tiny), 3);
        assert_eq!(&tiny[..4], b"@ab\0");
    }

    #[test]
    fn syn_sync_arg_matchgroup_and_region_lookup_parsers() {
        assert_eq!(parse_syn_sync_arg(b"ccomment"), Some(SynSyncArg::CComment));
        assert_eq!(
            parse_syn_sync_arg(b"FROMSTART"),
            Some(SynSyncArg::FromStart)
        );
        assert_eq!(parse_syn_sync_arg(b"LineCont"), Some(SynSyncArg::LineCont));
        assert_eq!(parse_syn_sync_arg(b"match"), Some(SynSyncArg::Match));
        assert_eq!(parse_syn_sync_arg(b"region"), Some(SynSyncArg::Region));
        assert_eq!(parse_syn_sync_arg(b"clear"), Some(SynSyncArg::Clear));

        assert_eq!(
            parse_syn_sync_arg(b"lines=200"),
            Some(SynSyncArg::MinLines(200))
        );
        assert_eq!(
            parse_syn_sync_arg(b"minlines=50"),
            Some(SynSyncArg::MinLines(50))
        );
        assert_eq!(
            parse_syn_sync_arg(b"MAXLINES=100"),
            Some(SynSyncArg::MaxLines(100))
        );
        assert_eq!(
            parse_syn_sync_arg(b"linebreaks=3"),
            Some(SynSyncArg::LineBreaks(3))
        );
        assert_eq!(
            parse_syn_sync_arg(b"lines=42extra"),
            Some(SynSyncArg::MinLines(42))
        );
        // Overflow returns default 0 matching getdigits_int(..., strict=false, default=0).
        assert_eq!(
            parse_syn_sync_arg(b"lines=999999999999999"),
            Some(SynSyncArg::MinLines(0))
        );

        assert_eq!(parse_syn_sync_arg(b"lines"), None);
        assert_eq!(parse_syn_sync_arg(b"lines="), None);
        assert_eq!(parse_syn_sync_arg(b"lines=abc"), None);
        assert_eq!(parse_syn_sync_arg(b"unknown"), None);

        assert_eq!(parse_matchgroup_token(b"NONE start=/a/"), (4, true));
        assert_eq!(parse_matchgroup_token(b"NoneGroup rest"), (9, false));
        assert_eq!(parse_matchgroup_token(b"Comment"), (7, false));

        let mk_pat = |id: i16, kind: u8| SynPattern {
            kind,
            syncing: false,
            match_id: 0,
            off_flags: 0,
            offsets: [0; 7],
            flags: 0,
            cchar: 0,
            ic: 0,
            sync_idx: 0,
            line_id: 0,
            start_col: 0,
            cont_list: core::ptr::null_mut(),
            next_list: core::ptr::null_mut(),
            syn: SpSyn {
                inc_tag: 0,
                id,
                cont_in_list: core::ptr::null_mut(),
            },
            pattern: core::ptr::null_mut(),
            prog: core::ptr::null_mut(),
            time: SynTime {
                total: 0,
                slowest: 0,
                count: 0,
                matched: 0,
            },
        };
        let patterns = [mk_pat(12, 2), mk_pat(12, 1), mk_pat(12, 2)];
        assert_eq!(find_sync_region_pattern_idx(&patterns, 12), Some(2));
        assert_eq!(find_sync_region_pattern_idx(&patterns[..2], 12), Some(0));
        assert_eq!(find_sync_region_pattern_idx(&patterns, 99), None);
    }

    #[test]
    fn chartab_swap_pattern_removal_and_match_offset_helpers() {
        let mut buf_tab = [1u8; CHARTAB_LEN];
        let block_tab = [9u8; CHARTAB_LEN];
        let saved = swap_chartab(&mut buf_tab, &block_tab);
        assert_eq!(saved, [1u8; CHARTAB_LEN]);
        assert_eq!(buf_tab, [9u8; CHARTAB_LEN]);

        assert_eq!(syn_stack_target_len(0, 24), 150);
        assert_eq!(syn_stack_target_len(100_000, 50), 1000);
        assert_eq!(syn_stack_target_len(2000, 50), 287);

        let mk_pat = |id: i16, flags: i32, sync_idx: i32| SynPattern {
            kind: 1,
            syncing: false,
            match_id: 0,
            off_flags: 0,
            offsets: [0; 7],
            flags,
            cchar: 0,
            ic: 0,
            sync_idx,
            line_id: 0,
            start_col: 0,
            cont_list: core::ptr::null_mut(),
            next_list: core::ptr::null_mut(),
            syn: SpSyn {
                inc_tag: 0,
                id,
                cont_in_list: core::ptr::null_mut(),
            },
            pattern: core::ptr::null_mut(),
            prog: core::ptr::null_mut(),
            time: SynTime {
                total: 0,
                slowest: 0,
                count: 0,
                matched: 0,
            },
        };
        let mut pats = [
            mk_pat(10, 0, -1),
            mk_pat(20, HL_SYNC, 1),
            mk_pat(30, HL_SYNC, 2),
        ];
        let new_len = remove_pattern_at_slice(&mut pats, 1);
        assert_eq!(new_len, 2);
        assert_eq!(pats[0].syn.id, 10);
        assert_eq!(pats[1].syn.id, 30);
        assert_eq!(pats[1].sync_idx, 1);

        // Character-offset stepper handles forward, backward, multibyte steps, and clamping.
        assert_eq!(step_line_by_chars(10, 2, 3, |_| 2, |_| 1), 8);
        assert_eq!(step_line_by_chars(10, 8, 5, |_| 2, |_| 1), 10);
        assert_eq!(step_line_by_chars(10, 6, -2, |_| 1, |_| 2), 2);
        assert_eq!(step_line_by_chars(10, 1, -5, |_| 1, |_| 2), 0);

        // Skip-column advancement handles non-advancing, in-match, and clamped beyond-end positions.
        assert_eq!(advance_skip_column(5, 3, 8, 20), 6);
        assert_eq!(advance_skip_column(5, 7, 8, 20), 7);
        assert_eq!(advance_skip_column(5, 12, 8, 20), 12);
        assert_eq!(advance_skip_column(5, 25, 8, 20), 20);
        assert_eq!(advance_skip_column(5, 25, 22, 20), 22);
    }

    #[test]
    fn syn_defaults_and_ascii_alpha_prefix() {
        let pat = SynPattern::default();
        assert_eq!(pat.kind, 0);
        assert!(!pat.syncing);
        assert!(pat.cont_list.is_null());
        assert!(pat.next_list.is_null());
        assert!(pat.pattern.is_null());
        assert!(pat.prog.is_null());
        assert!(pat.syn.cont_in_list.is_null());

        let m = empty_regex_match();
        assert!(m.prog.is_null());
        assert!(!m.ic);
        assert_eq!(m.col, 0);

        let mm = empty_multi_match();
        assert!(mm.prog.is_null());
        assert_eq!(mm.ic, 0);
        assert_eq!(mm.maxcol, 0);

        assert_eq!(ascii_alpha_prefix(b"keyword foo bar"), b"keyword");
        assert_eq!(ascii_alpha_prefix(b"clear"), b"clear");
        assert_eq!(ascii_alpha_prefix(b"123abc"), b"");
        assert_eq!(ascii_alpha_prefix(b""), b"");
    }

    #[test]
    fn link_syn_state_chain_and_keyword_list_state_without_unsafe() {
        let mut nodes = [
            SynState::default(),
            SynState::default(),
            SynState::default(),
        ];
        let p1 = ptr::from_ref(&nodes[1]);
        let p2 = ptr::from_ref(&nodes[2]);
        link_syn_state_chain(&mut nodes);
        assert_eq!(nodes[0].next.cast_const(), p1);
        assert_eq!(nodes[1].next.cast_const(), p2);
        assert!(nodes[2].next.is_null());

        let mut empty: [SynState; 0] = [];
        link_syn_state_chain(&mut empty);

        let mut st = KeywordListState::default();
        assert!(!st.needs_newline(0, ptr::null(), ptr::null()));
        assert!(st.needs_newline(1, ptr::null(), ptr::null()));
        assert!(st.needs_newline(0x80, ptr::null(), ptr::null()));
        st.contained = 1;
        st.skipwhite = 0x100;
        assert!(!st.needs_newline(0x101, ptr::null(), ptr::null()));
        st.reset();
        assert_eq!(st, KeywordListState::default());
    }
}
