//! Retired `insexpand.c` (`REOVIM_RUST_CORE`): all 78 non-static C entry points,
//! `reovim_complete_host`, and all file-scope statics and callbacks previously owned by
//! `insexpand.c`.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::{
    NextState, Source, reovim_f_complete, reovim_f_complete_check, reovim_f_complete_info,
    tail::{reovim_f_complete_add, reovim_f_preinserted},
};
use crate::value::typval_retired::reovim_dictionary_number_buffer;
use crate::{
    decoration::ApiString,
    input::HistoryFunctionData,
    value::{Callback, Value, mbyte::Position},
};
use core::{
    ffi::{CStr, c_void},
    mem::{offset_of, size_of},
    ptr,
};
use reovim_state::typed_refs::BufferRef;

const _: () = assert!(size_of::<Source>() == 32);
const _: () = assert!(offset_of!(Source, start_column) == 4);

const fn s(text: &CStr) -> *const u8 {
    text.as_ptr().cast()
}

pub(super) const EMPTY_STRING: ApiString = ApiString {
    data: ptr::null_mut(),
    size: 0,
};

pub(super) const EMPTY_CALLBACK: Callback = Callback::None;

pub(super) const EMPTY_POS: Position = Position {
    line: 0,
    col: 0,
    extra: 0,
};

// Live `insexpand.c` entry points re-exported directly without redundant wrappers.
pub use super::{
    reovim_ctrl_x_mode_not_default as ctrl_x_mode_not_default,
    reovim_did_set_completefunc as did_set_completefunc,
    reovim_did_set_omnifunc as did_set_omnifunc,
    reovim_did_set_thesaurusfunc as did_set_thesaurusfunc,
    reovim_ins_compl_add_infercase as ins_compl_add_infercase,
    reovim_ins_compl_check_keys as ins_compl_check_keys,
    reovim_set_buflocal_cfu_callback as set_buflocal_cfu_callback,
    reovim_set_buflocal_cpt_callbacks as set_buflocal_cpt_callbacks,
    reovim_set_buflocal_ofu_callback as set_buflocal_ofu_callback,
    reovim_set_ref_in_cpt_callbacks as set_ref_in_cpt_callbacks,
    reovim_set_ref_in_insexpand_funcs as set_ref_in_insexpand_funcs,
    tail::{
        reovim_compl_status_adding as compl_status_adding,
        reovim_compl_status_sol as compl_status_sol, reovim_ins_compl_active as ins_compl_active,
        reovim_ins_compl_interrupted as ins_compl_interrupted,
        reovim_ins_compl_len as ins_compl_len,
    },
};

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_complete(
    argvars: *mut Value,
    rettv: *mut Value,
    fptr: HistoryFunctionData,
) {
    // SAFETY: Caller obeys the VimL builtin C-ABI contract for `f_complete`.
    unsafe { reovim_f_complete(argvars, rettv, fptr) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_complete_add(
    argvars: *mut Value,
    rettv: *mut Value,
    _fptr: HistoryFunctionData,
) {
    // SAFETY: Caller obeys the VimL builtin C-ABI contract for `f_complete_add`.
    unsafe { reovim_f_complete_add(argvars, rettv) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_complete_check(
    argvars: *mut Value,
    rettv: *mut Value,
    fptr: HistoryFunctionData,
) {
    // SAFETY: Caller obeys the VimL builtin C-ABI contract for `f_complete_check`.
    unsafe { reovim_f_complete_check(argvars, rettv, fptr) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_complete_info(
    argvars: *mut Value,
    rettv: *mut Value,
    fptr: HistoryFunctionData,
) {
    // SAFETY: Caller obeys the VimL builtin C-ABI contract for `f_complete_info`.
    unsafe { reovim_f_complete_info(argvars, rettv, fptr) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_preinserted(
    _argvars: *mut Value,
    rettv: *mut Value,
    _fptr: HistoryFunctionData,
) {
    // SAFETY: Caller obeys the VimL builtin C-ABI contract for `f_preinserted`.
    unsafe { reovim_f_preinserted(rettv) }
}

pub mod host_retired {
    use super::*;

    #[inline(always)]
    pub fn current_buffer() -> *const *mut c_void {
        crate::startup::globals_retired::curbuf
            .get()
            .cast_const()
            .cast::<*mut c_void>()
    }
    #[inline(always)]
    pub fn search_options() -> i32 {
        1032
    }
    #[inline(always)]
    pub fn last_pattern() -> i32 {
        2
    }
    #[inline(always)]
    pub fn extmark_undo() -> i32 {
        1
    }
    #[inline(always)]
    pub fn expand_action() -> i32 {
        5
    }
    #[inline(always)]
    pub fn maximum_line() -> i32 {
        i32::MAX
    }
    #[inline(always)]
    pub fn dictionary_number_buffer() -> *mut u8 {
        reovim_dictionary_number_buffer.get().cast::<u8>()
    }
    #[inline(always)]
    pub fn completed_item_index() -> i32 {
        61
    }
    #[inline(always)]
    pub fn completion_events() -> [i32; 3] {
        [34, 35, 36]
    }
    #[inline(always)]
    pub fn redraw_valid_kind() -> i32 {
        10
    }

    #[inline(always)]
    pub fn drive_letter_platform() -> bool {
        cfg!(windows)
    }
    #[inline(always)]
    pub fn complete_option_offset() -> usize {
        10256
    }
    #[inline(always)]
    pub fn buffer_fnum(buf: BufferRef) -> i32 {
        // SAFETY: `BufferRef` guarantees `buf` is a live `buf_T` with `handle` (`b_fnum`) at offset 0.
        unsafe { *buf.as_ptr().cast::<i32>() }
    }
    #[inline(always)]
    pub fn buffer_changedtick(buf: BufferRef) -> i64 {
        // SAFETY: `BufferRef` guarantees `buf` is a live `buf_T` with `changedtick` at offset 224.
        unsafe { *buf.as_ptr().byte_add(224).cast::<i64>() }
    }
    #[inline(always)]
    pub fn buffer_chartab(buf: BufferRef) -> [u64; 4] {
        // SAFETY: `BufferRef` guarantees `buf` is a live `buf_T` with `b_chartab` at offset 5592.
        unsafe { *buf.as_ptr().byte_add(5592).cast::<[u64; 4]>() }
    }
    #[inline(always)]
    pub fn deferred_keys() -> [i32; 3] {
        [-26365, -26877, -26621]
    }
    #[inline(always)]
    pub fn backward_keys() -> [i32; 6] {
        [-20587, -13131, -1277, -30059, 16, 12]
    }
    #[inline(always)]
    pub fn vertical_keys() -> [i32; 2] {
        [-30059, -25707]
    }
    #[inline(always)]
    pub fn leader() -> *mut ApiString {
        super::super::compl_state(|s| s.leader.get())
    }
    #[inline(always)]
    pub fn menu_one() -> u32 {
        2
    }
    #[inline(always)]
    pub fn fuzzy() -> u32 {
        128
    }
    #[inline(always)]
    pub fn preinsert() -> u32 {
        512
    }
    #[inline(always)]
    pub fn callback_offsets() -> [usize; 3] {
        [10288, 10312, 10912]
    }
    #[inline(always)]
    pub fn function_offsets() -> [usize; 3] {
        [10280, 10304, 10904]
    }
    #[inline(always)]
    pub fn global_callbacks() -> [*mut Callback; 3] {
        super::super::compl_state(|s| [s.cfu_cb.get(), s.ofu_cb.get(), s.tsrfu_cb.get()])
    }
    #[inline(always)]
    pub fn buffer_callbacks_offset() -> usize {
        10264
    }
    #[inline(always)]
    pub fn buffer_callback_count_offset() -> usize {
        10272
    }
    #[inline(always)]
    pub fn invalid_argument() -> *const u8 {
        s(c"E474: Invalid argument")
    }
    #[inline(always)]
    pub fn original() -> *mut ApiString {
        super::super::compl_state(|s| s.orig_text.get())
    }
    #[inline(always)]
    pub fn backspace() -> i32 {
        -25195
    }
    #[inline(always)]
    pub fn adjusted_leader() -> *mut ApiString {
        super::super::compl_state(|s| s.adjusted_leader.get())
    }
    #[inline(always)]
    pub fn nearest() -> u32 {
        1024
    }
    #[inline(always)]
    pub fn longest_flag() -> u32 {
        4
    }
    #[inline(always)]
    pub fn io_buffer() -> *mut u8 {
        crate::startup::globals_retired::IObuff.get().cast::<u8>()
    }
    #[inline(always)]
    pub fn io_capacity() -> i32 {
        1025
    }
    #[inline(always)]
    pub fn buffer_infer_case_offset() -> usize {
        10440
    }
    #[inline(always)]
    pub fn navigation_keys() -> [i32; 8] {
        [-30059, -25707, -20075, -13643, -1533, -20587, -13131, -1277]
    }
    #[inline(always)]
    pub fn maximum_column() -> i32 {
        i32::MAX
    }
    #[inline(always)]
    pub fn text_lock() -> *mut i32 {
        crate::startup::globals_retired::textlock
            .get()
            .cast::<i32>()
    }
    #[inline(always)]
    pub fn buffer_scan_offsets() -> [usize; 5] {
        [120, 7832, 10172, 16, 168]
    }
    #[inline(always)]
    pub fn window_scan_offsets() -> [usize; 5] {
        [112, 8, 10473, 600, 384]
    }
    #[inline(always)]
    pub fn open_line_flags() -> i32 {
        68
    }
    #[inline(always)]
    pub fn popup_flags() -> [u32; 4] {
        [64, 256, 32, 1]
    }
    #[inline(always)]
    pub fn local_autocomplete_offset() -> usize {
        10104
    }
    #[inline(always)]
    pub fn buffer_handle_offset() -> usize {
        0
    }
    #[inline(always)]
    pub fn dictionary_capacity() -> i32 {
        512
    }
    #[inline(always)]
    pub fn spell_offset() -> usize {
        1036
    }
    #[inline(always)]
    pub fn dictionary_offsets() -> [usize; 2] {
        [10880, 10896]
    }

    #[inline(always)]
    pub fn completion_beep() -> u32 {
        8
    }
    #[inline(always)]
    pub fn tag_flags() -> [i32; 3] {
        [78, 32, 300]
    }
    #[inline(always)]
    pub fn buffer_filename_offset() -> usize {
        160
    }
    pub(crate) use crate::upcalls_features::reovim_upcall_feat_tag_find_tags as find_tags;
    #[inline(always)]
    pub fn expansion_modes() -> [i32; 4] {
        [2, 63, -2, 0]
    }
    #[inline(always)]
    pub fn windows() -> bool {
        cfg!(windows)
    }
    #[inline(always)]
    pub fn mode_keys() -> [i32; 2] {
        [-17003, -16715]
    }
    #[inline(always)]
    pub fn ignore_prep_keys() -> [i32; 9] {
        [
            -22773, -19453, -19709, -19965, -20221, -25853, -26365, -26877, -26621,
        ]
    }
    #[inline(always)]
    pub fn complete_key() -> i32 {
        259
    }
    #[inline(always)]
    pub fn highlights() -> [i32; 4] {
        [6, 26, 76, 18]
    }
    #[inline(always)]
    pub fn next_state() -> *mut NextState {
        super::super::compl_state(|s| s.next_state.get())
    }
    #[inline(always)]
    pub fn collection_timeouts() -> [u64; 3] {
        [80, 300, 1000]
    }
    #[inline(always)]
    pub fn backslash_paths() -> bool {
        false
    }
    #[inline(always)]
    pub fn path_separator() -> u8 {
        b'/'
    }
    #[inline(always)]
    pub fn complete_slash_offset() -> usize {
        0
    }
    #[inline(always)]
    pub fn find_define() -> i32 {
        2
    }
    #[inline(always)]
    pub fn find_any() -> i32 {
        1
    }
}
