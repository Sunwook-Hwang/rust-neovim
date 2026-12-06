//! Retired `tag.c` (`REOVIM_RUST_CORE`): all 14 non-static C entry points and the
//! file-scope statics previously owned by `tag.c`.
#![allow(non_upper_case_globals, non_snake_case)]

use super::{
    controller::reovim_tag_control,
    files::NameState,
    resources::reovim_tag_option_set,
    results::{reovim_tag_expand, reovim_tag_get_results},
    search::reovim_tag_find,
    stack::Entry,
};
pub(super) use crate::paths::retired::{
    entry_path_full_compare as path_full_compare, entry_simplify_filename as simplify_filename,
};
use crate::{
    garray::GArray,
    options::OptionSet,
    startup::globals_retired,
    value::{
        Callback, CallbackPayload, List,
        abi_types::{Mark, MarkView as View},
        mbyte::Position,
        typval_retired::reovim_dictionary_number_buffer as dict_num_buf,
    },
};
use core::{
    ffi::{CStr, c_void},
    mem::{MaybeUninit, size_of},
    ptr,
};
use reovim_base::SyncCell;

macro_rules! global_ptr {
    ($fn_name:ident, $sym:ident, $ty:ty) => {
        #[inline]
        pub(super) fn $fn_name() -> *mut $ty {
            (&raw mut globals_retired::$sym).cast()
        }
    };

    (cell $fn_name:ident, $sym:ident, $ty:ty) => {
        #[inline]
        pub(super) fn $fn_name() -> *mut $ty {
            globals_retired::$sym.get().cast()
        }
    };
}
global_ptr!(cell p_tl_ptr, p_tl, i64);
global_ptr!(cell p_tr_ptr, p_tr, i32);
global_ptr!(cell p_hlg_ptr, p_hlg, *mut u8);
global_ptr!(cell p_enc_ptr, p_enc, *mut u8);
global_ptr!(cell p_ic_ptr, p_ic, i32);
global_ptr!(cell p_sft_ptr, p_sft, i32);
global_ptr!(cell p_verbose_ptr, p_verbose, i64);
global_ptr!(cell p_tags_ptr, p_tags, *mut u8);
global_ptr!(cell p_hf_ptr, p_hf, *mut u8);
global_ptr!(cell p_tbs_ptr, p_tbs, i32);
global_ptr!(cell p_tgst_ptr, p_tgst, i32);
global_ptr!(curbuf_ptr, curbuf, *mut c_void);
global_ptr!(curwin_ptr, curwin, *mut c_void);
global_ptr!(cell vim_ignored_ptr, vim_ignored, i32);
global_ptr!(state_ptr, State, i32);
global_ptr!(cell got_int_ptr, got_int, bool);
global_ptr!(cell tc_flags_ptr, tc_flags, u32);
global_ptr!(cell emsg_off_ptr, emsg_off, i32);
global_ptr!(cell g_tag_at_cursor_ptr, g_tag_at_cursor, bool);
global_ptr!(cell g_do_tagpreview_ptr, g_do_tagpreview, i32);
global_ptr!(cell iobuff_ptr, IObuff, u8);
global_ptr!(cell keep_help_flag_ptr, keep_help_flag, bool);
global_ptr!(cell magic_overruled_ptr, magic_overruled, i32);
global_ptr!(cell sandbox_ptr, sandbox, i32);
global_ptr!(cell postponed_split_flags_ptr, postponed_split_flags, i32);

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

pub(super) static nofile_fname: SyncCell<*mut u8> = SyncCell::new(ptr::null_mut());
pub(super) static tagmatchname: SyncCell<*mut u8> = SyncCell::new(ptr::null_mut());
pub(super) static tag_fnames: SyncCell<GArray> = SyncCell::new(GArray {
    len: 0,
    maxlen: 0,
    itemsize: 0,
    growsize: 0,
    data: ptr::null_mut(),
});
pub(super) static ptag_entry: SyncCell<Entry> = SyncCell::new(Entry {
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
});
pub(super) static tfu_in_use: SyncCell<bool> = SyncCell::new(false);
pub(super) static tfu_cb: SyncCell<Callback> = SyncCell::new(Callback {
    data: CallbackPayload {
        pointer: ptr::null_mut(),
    },
    kind: 0,
});

// All 14 non-static C entry points of the retired `tag.c`.

/// `const char *did_set_tagfunc(optset_T *args)`
///
/// # Safety
/// `args` is a live option-set descriptor.
#[unsafe(export_name = "did_set_tagfunc")]
pub unsafe extern "C-unwind" fn did_set_tagfunc(args: *mut OptionSet) -> *const u8 {
    unsafe { reovim_tag_option_set(args) }
}

/// `void free_tagfunc_option(void)`
///
/// # Safety
/// Runs on exit under `exitfree`.
#[cfg(feature = "exitfree")]
pub(crate) unsafe extern "C" fn free_tagfunc_option() {
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(tfu_cb.get().cast()) }
}

/// `void do_tag(char *tag, int type, int count, int forceit, bool verbose)`
///
/// # Safety
/// `tag` is a NUL-terminated tag string and editor state is live.
pub unsafe extern "C-unwind" fn do_tag(
    tag: *mut u8,
    kind: i32,
    count: i32,
    forceit: i32,
    verbose: bool,
) {
    let mut frame = MaybeUninit::<Expand>::uninit();
    // SAFETY: Caller satisfies `do_tag` contract; `frame` provides aligned `expand_T` scratch storage.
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

/// `int find_tags(char *pat, int *num_matches, char ***matchesp, int flags, int mincount, char *buf_ffname)`
///
/// # Safety
/// Arguments follow the C `find_tags` contract.
pub unsafe extern "C-unwind" fn find_tags(
    pat: *mut u8,
    num_matches: *mut i32,
    matchesp: *mut *mut *mut u8,
    flags: i32,
    mincount: i32,
    buf_ffname: *mut u8,
) -> i32 {
    let mut frame = MaybeUninit::<Expand>::uninit();
    // SAFETY: Caller satisfies `find_tags` contract; `frame` provides aligned `expand_T` scratch storage.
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

/// `int expand_tags(bool tagnames, char *pat, int *num_file, char ***file)`
///
/// # Safety
/// Arguments follow the C `expand_tags` contract.
pub unsafe extern "C-unwind" fn expand_tags(
    tagnames: bool,
    pat: *mut u8,
    num_file: *mut i32,
    file: *mut *mut *mut u8,
) -> i32 {
    let mut frame = MaybeUninit::<Expand>::uninit();
    // SAFETY: Caller satisfies `expand_tags` contract; `frame` provides aligned `expand_T` scratch storage.
    unsafe { reovim_tag_expand(tagnames, pat, num_file, file, frame.as_mut_ptr().cast()) }
}

/// `int get_tags(list_T *list, char *pat, char *buf_fname)`
///
/// # Safety
/// Arguments follow the C `get_tags` contract.
pub unsafe extern "C-unwind" fn get_tags(list: *mut List, pat: *mut u8, buf_fname: *mut u8) -> i32 {
    let mut frame = MaybeUninit::<Expand>::uninit();
    // SAFETY: Caller satisfies `get_tags` contract; `frame` provides aligned `expand_T` scratch storage.
    unsafe { reovim_tag_get_results(list, pat, buf_fname, frame.as_mut_ptr().cast()) }
}
