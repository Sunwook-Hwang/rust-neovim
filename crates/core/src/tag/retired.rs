//! Retired `tag.c` (`REOVIM_RUST_CORE`): all 14 non-static C entry points and the
//! file-scope statics previously owned by `tag.c`.
#![allow(non_upper_case_globals, non_snake_case)]

use super::{
    controller::reovim_tag_control,
    display::reovim_tag_show_stack,
    enumerate::reovim_tag_next_filename,
    files::{NameState, reovim_tag_free_match, reovim_tag_free_name},
    resources::{reovim_tag_option_local, reovim_tag_option_reference, reovim_tag_option_set},
    results::{reovim_tag_expand, reovim_tag_get_results},
    search::reovim_tag_find,
    stack::{Entry, reovim_tag_stack_free, reovim_tag_stack_get, reovim_tag_stack_set},
};
use crate::{
    garray::GArray,
    hashtab::HashHost,
    options::{OptionHost, OptionSet},
    paths::file_search,
    startup::globals_retired,
    value::{
        Callback, CallbackPayload, Dict, List,
        expression::ExpressionHost,
        marks::{Mark, View},
        mbyte::Position,
        typval_retired::reovim_dictionary_number_buffer as dict_num_buf,
        window::{WindowHost, eval_retired::REOVIM_WINDOW_HOST},
    },
};
use core::{
    ffi::{CStr, c_void},
    mem::{MaybeUninit, size_of},
    ptr,
};

pub(super) use crate::autocmd::retired::reovim_autocmd_execution_host;
pub(super) use crate::command::ex_cmds_retired::{reovim_printing_host, reovim_write_host};
pub(super) use crate::command::ex_docmd_retired::{reovim_ex_service_host, reovim_ex_setting_host};
pub(super) use crate::completion::ex_getln_retired::reovim_command_boundary_host;
pub(super) use crate::cursor::retired::reovim_cursor_host;
pub(super) use crate::decoration_provider::reovim_message_core_host;
pub(super) use crate::input::complete::retired::reovim_complete_host;
pub(super) use crate::paths::retired::{
    entry_path_full_compare as path_full_compare, entry_simplify_filename as simplify_filename,
};
pub(super) use crate::regex::{reovim_regex_boundary_host, reovim_regex_host};
pub(super) use crate::search::patterns::retired::reovim_search_host;
pub(super) use crate::value::expression::evaluator::vars::retired::reovim_evaluator_host;
pub(super) use crate::value::marks::retired::reovim_mark_host;
pub(super) use crate::value::mbyte::retired::reovim_mbyte_host;
pub(super) use crate::value::typval_retired::reovim_value_host;
pub(super) use crate::value::window::retired::reovim_window_control_host;

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_option_host: OptionHost;
    static reovim_hash_host: HashHost;
    static reovim_expression_host: ExpressionHost;
}

#[inline]
pub(super) unsafe fn vim_findfile_cleanup(ctx: *mut c_void) {
    unsafe { file_search::vim_findfile_cleanup(ctx.cast()) }
}
#[inline]
pub(super) unsafe fn vim_findfile(search_ctx: *mut c_void) -> *mut u8 {
    unsafe { file_search::vim_findfile(search_ctx.cast()) }
}
#[inline]
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn vim_findfile_init(
    path: *mut u8,
    filename: *mut u8,
    filename_len: usize,
    stopdirs: *mut u8,
    level: i32,
    free_visited: i32,
    find_what: i32,
    search_ctx_arg: *mut c_void,
    tagfile: i32,
    rel_fname: *mut u8,
) -> *mut c_void {
    unsafe {
        file_search::vim_findfile_init(
            path,
            filename,
            filename_len,
            stopdirs,
            level,
            free_visited,
            find_what,
            search_ctx_arg.cast(),
            tagfile,
            rel_fname,
        )
        .cast()
    }
}

#[inline]
pub(super) fn option_host() -> &'static OptionHost {
    unsafe { &reovim_option_host }
}
#[inline]
pub(super) fn hash_host() -> &'static HashHost {
    unsafe { &reovim_hash_host }
}
#[inline]
pub(super) fn window_host() -> &'static WindowHost {
    &REOVIM_WINDOW_HOST.0
}
#[inline]
pub(super) fn expression_host() -> &'static ExpressionHost {
    unsafe { &reovim_expression_host }
}

macro_rules! global_ptr {
    ($fn_name:ident, $sym:ident, $ty:ty) => {
        #[inline]
        pub(super) fn $fn_name() -> *mut $ty {
            (&raw mut globals_retired::$sym).cast()
        }
    };
}
global_ptr!(p_tl_ptr, p_tl, i64);
global_ptr!(p_tr_ptr, p_tr, i32);
global_ptr!(p_hlg_ptr, p_hlg, *mut u8);
global_ptr!(p_enc_ptr, p_enc, *mut u8);
global_ptr!(p_ic_ptr, p_ic, i32);
global_ptr!(p_sft_ptr, p_sft, i32);
global_ptr!(p_verbose_ptr, p_verbose, i64);
global_ptr!(p_tags_ptr, p_tags, *mut u8);
global_ptr!(p_hf_ptr, p_hf, *mut u8);
global_ptr!(p_tbs_ptr, p_tbs, i32);
global_ptr!(p_tgst_ptr, p_tgst, i32);
global_ptr!(curbuf_ptr, curbuf, *mut c_void);
global_ptr!(curwin_ptr, curwin, *mut c_void);
global_ptr!(vim_ignored_ptr, vim_ignored, i32);
global_ptr!(state_ptr, State, i32);
global_ptr!(got_int_ptr, got_int, bool);
global_ptr!(tc_flags_ptr, tc_flags, u32);
global_ptr!(emsg_off_ptr, emsg_off, i32);
global_ptr!(g_tag_at_cursor_ptr, g_tag_at_cursor, bool);
global_ptr!(g_do_tagpreview_ptr, g_do_tagpreview, i32);
global_ptr!(iobuff_ptr, IObuff, u8);
global_ptr!(keep_help_flag_ptr, keep_help_flag, bool);
global_ptr!(magic_overruled_ptr, magic_overruled, i32);
global_ptr!(sandbox_ptr, sandbox, i32);
global_ptr!(postponed_split_flags_ptr, postponed_split_flags, i32);

#[inline]
pub(super) fn dict_number_buffer_ptr() -> *mut u8 {
    (&raw mut dict_num_buf).cast()
}

/// `sizeof(expand_T)` (392 bytes, 8-byte aligned).
const EXPAND_SIZE: usize = 392;

#[repr(C, align(8))]
struct Expand([u8; EXPAND_SIZE]);
const _: () = assert!(size_of::<Expand>() == EXPAND_SIZE);

// File-scope statics previously owned by `tag.c`.

pub(super) static MT_NAMES: [&CStr; 8] = [
    c"FSC", c"F C", c"F  ", c"FS ", c" SC", c"  C", c"   ", c" S ",
];

pub(super) static mut nofile_fname: *mut u8 = ptr::null_mut();
pub(super) static mut tagmatchname: *mut u8 = ptr::null_mut();
pub(super) static mut tag_fnames: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: 0,
    growsize: 0,
    data: ptr::null_mut(),
};
pub(super) static mut ptag_entry: Entry = Entry {
    name: ptr::null_mut(),
    mark: Mark {
        position: Position {
            line: 0,
            col: 0,
            extra: 0,
        },
        number: 0,
        timestamp: 0,
        view: View {
            top_offset: i32::MAX,
            skipcol: 0,
        },
        additional: ptr::null_mut(),
    },
    current: 0,
    number: 0,
    user: ptr::null_mut(),
};
pub(super) static mut tfu_in_use: bool = false;
pub(super) static mut tfu_cb: Callback = Callback {
    data: CallbackPayload {
        pointer: ptr::null_mut(),
    },
    kind: 0,
};

// All 14 non-static C entry points of the retired `tag.c`.

/// `const char *did_set_tagfunc(optset_T *args)`
///
/// # Safety
/// `args` is a live option-set descriptor.
#[unsafe(export_name = "did_set_tagfunc")]
pub unsafe extern "C-unwind" fn did_set_tagfunc(args: *mut OptionSet) -> *const u8 {
    unsafe { reovim_tag_option_set(args) }
}

/// `bool set_ref_in_tagfunc(int copyID)`
///
/// # Safety
/// Runs on the editor thread during garbage collection.
#[unsafe(export_name = "set_ref_in_tagfunc")]
pub unsafe extern "C" fn set_ref_in_tagfunc(copy_id: i32) -> bool {
    unsafe { reovim_tag_option_reference(copy_id) }
}

/// `void set_buflocal_tfu_callback(buf_T *buf)`
///
/// # Safety
/// `buf` is a live buffer pointer.
#[unsafe(export_name = "set_buflocal_tfu_callback")]
pub unsafe extern "C" fn set_buflocal_tfu_callback(buf: *mut c_void) {
    unsafe { reovim_tag_option_local(buf) }
}

/// `void do_tag(char *tag, int type, int count, int forceit, bool verbose)`
///
/// # Safety
/// `tag` is a NUL-terminated tag string and editor state is live.
#[unsafe(export_name = "do_tag")]
pub unsafe extern "C-unwind" fn do_tag(
    tag: *mut u8,
    kind: i32,
    count: i32,
    forceit: i32,
    verbose: bool,
) {
    let mut frame = MaybeUninit::<Expand>::uninit();
    unsafe {
        reovim_tag_control(
            tag,
            kind,
            count,
            forceit,
            verbose,
            frame.as_mut_ptr().cast(),
        );
    }
}

/// `void tag_freematch(void)`
///
/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "tag_freematch")]
pub unsafe extern "C" fn tag_freematch() {
    unsafe { reovim_tag_free_match() }
}

/// `void do_tags(exarg_T *eap)`
///
/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "do_tags")]
pub unsafe extern "C-unwind" fn do_tags(_eap: *mut c_void) {
    unsafe { reovim_tag_show_stack() }
}

/// `int find_tags(char *pat, int *num_matches, char ***matchesp, int flags, int mincount, char *buf_ffname)`
///
/// # Safety
/// Arguments follow the C `find_tags` contract.
#[unsafe(export_name = "find_tags")]
pub unsafe extern "C-unwind" fn find_tags(
    pat: *mut u8,
    num_matches: *mut i32,
    matchesp: *mut *mut *mut u8,
    flags: i32,
    mincount: i32,
    buf_ffname: *mut u8,
) -> i32 {
    let mut frame = MaybeUninit::<Expand>::uninit();
    unsafe {
        reovim_tag_find(
            pat,
            num_matches,
            matchesp,
            flags,
            mincount,
            buf_ffname,
            frame.as_mut_ptr().cast(),
        )
    }
}

/// `int get_tagfname(tagname_T *tnp, int first, char *buf)`
///
/// # Safety
/// `tnp` and `buf` follow the C `get_tagfname` contract.
#[unsafe(export_name = "get_tagfname")]
pub unsafe extern "C-unwind" fn get_tagfname(tnp: *mut NameState, first: i32, buf: *mut u8) -> i32 {
    unsafe { reovim_tag_next_filename(tnp, first, buf) }
}

/// `void tagname_free(tagname_T *tnp)`
///
/// # Safety
/// `tnp` is a live `tagname_T`.
#[unsafe(export_name = "tagname_free")]
pub unsafe extern "C" fn tagname_free(tnp: *mut NameState) {
    unsafe { reovim_tag_free_name(tnp) }
}

/// `void tagstack_clear_entry(taggy_T *item)`
///
/// # Safety
/// `item` is a live `taggy_T`.
#[unsafe(export_name = "tagstack_clear_entry")]
pub unsafe extern "C" fn tagstack_clear_entry(item: *mut Entry) {
    unsafe { reovim_tag_stack_free(item) }
}

/// `int expand_tags(bool tagnames, char *pat, int *num_file, char ***file)`
///
/// # Safety
/// Arguments follow the C `expand_tags` contract.
#[unsafe(export_name = "expand_tags")]
pub unsafe extern "C-unwind" fn expand_tags(
    tagnames: bool,
    pat: *mut u8,
    num_file: *mut i32,
    file: *mut *mut *mut u8,
) -> i32 {
    let mut frame = MaybeUninit::<Expand>::uninit();
    unsafe { reovim_tag_expand(tagnames, pat, num_file, file, frame.as_mut_ptr().cast()) }
}

/// `int get_tags(list_T *list, char *pat, char *buf_fname)`
///
/// # Safety
/// Arguments follow the C `get_tags` contract.
#[unsafe(export_name = "get_tags")]
pub unsafe extern "C-unwind" fn get_tags(list: *mut List, pat: *mut u8, buf_fname: *mut u8) -> i32 {
    let mut frame = MaybeUninit::<Expand>::uninit();
    unsafe { reovim_tag_get_results(list, pat, buf_fname, frame.as_mut_ptr().cast()) }
}

/// `void get_tagstack(win_T *wp, dict_T *retdict)`
///
/// # Safety
/// `wp` and `retdict` are live pointers.
#[unsafe(export_name = "get_tagstack")]
pub unsafe extern "C" fn get_tagstack(wp: *mut c_void, retdict: *mut Dict) {
    unsafe { reovim_tag_stack_get(wp, retdict) }
}

/// `int set_tagstack(win_T *wp, const dict_T *d, int action)`
///
/// # Safety
/// `wp` and `d` are live pointers.
#[unsafe(export_name = "set_tagstack")]
pub unsafe extern "C-unwind" fn set_tagstack(wp: *mut c_void, d: *const Dict, action: i32) -> i32 {
    unsafe { reovim_tag_stack_set(wp, d, action) }
}
