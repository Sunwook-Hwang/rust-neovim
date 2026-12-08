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
    cell::{Cell, RefCell},
    ffi::{CStr, c_void},
    mem::size_of,
    ptr,
};

macro_rules! global_ptr {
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
global_ptr!(cell curbuf_ptr, curbuf, *mut c_void);
global_ptr!(cell curwin_ptr, curwin, *mut c_void);
global_ptr!(cell state_ptr, State, i32);
global_ptr!(cell got_int_ptr, got_int, bool);
global_ptr!(cell tc_flags_ptr, tc_flags, u32);
global_ptr!(cell iobuff_ptr, IObuff, u8);
global_ptr!(cell sandbox_ptr, sandbox, i32);
global_ptr!(cell postponed_split_flags_ptr, postponed_split_flags, i32);

#[inline]
pub(super) fn dict_number_buffer_ptr() -> *mut u8 {
    dict_num_buf.get().cast()
}

/// `sizeof(expand_T)` (392 bytes, 8-byte aligned).
const EXPAND_SIZE: usize = 392;

#[repr(C, align(8))]
struct Expand([u8; EXPAND_SIZE]);
const _: () = assert!(size_of::<Expand>() == EXPAND_SIZE);

impl Expand {
    const fn empty() -> Self {
        Self([0; EXPAND_SIZE])
    }
}

// File-scope statics previously owned by `tag.c`.

pub(super) static MT_NAMES: [&CStr; 8] = [
    c"FSC", c"F C", c"F  ", c"FS ", c" SC", c"  C", c"   ", c" S ",
];

/// Thread-local runtime state for the tag subsystem (replacing the retired C file-scope globals).
struct TagRuntimeState {
    nofile_fname: RefCell<Option<Vec<u8>>>,
    tag_match_name: RefCell<Option<Vec<u8>>>,
    tag_fnames: RefCell<Vec<Vec<u8>>>,
    ptag_entry: Cell<Entry>,
    tfu_in_use: Cell<bool>,
    tfu_cb: Cell<Callback>,
}

impl TagRuntimeState {
    const fn new() -> Self {
        Self {
            nofile_fname: RefCell::new(None),
            tag_match_name: RefCell::new(None),
            tag_fnames: RefCell::new(Vec::new()),
            ptag_entry: Cell::new(Entry {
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
            }),
            tfu_in_use: Cell::new(false),
            tfu_cb: Cell::new(Callback {
                data: CallbackPayload {
                    pointer: ptr::null_mut(),
                },
                kind: 0,
            }),
        }
    }
}

std::thread_local! {
    static TAG_STATE: TagRuntimeState = const { TagRuntimeState::new() };
}

fn to_nul_terminated(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + 1);
    out.extend_from_slice(bytes);
    out.push(0);
    out
}

#[inline]
pub(super) fn clear_nofile_fname() {
    TAG_STATE.with(|s| *s.nofile_fname.borrow_mut() = None);
}

#[inline]
pub(super) fn has_nofile_fname() -> bool {
    TAG_STATE.with(|s| s.nofile_fname.borrow().is_some())
}

#[inline]
pub(super) fn set_nofile_fname(bytes: &[u8]) {
    TAG_STATE.with(|s| *s.nofile_fname.borrow_mut() = Some(to_nul_terminated(bytes)));
}

#[inline]
pub(super) fn clone_nofile_fname() -> Option<Vec<u8>> {
    TAG_STATE.with(|s| s.nofile_fname.borrow().clone())
}

#[inline]
pub(super) fn clear_tag_match_name() {
    TAG_STATE.with(|s| *s.tag_match_name.borrow_mut() = None);
}

#[inline]
pub(super) fn tag_match_name_differs(name: &[u8]) -> bool {
    TAG_STATE.with(|s| {
        let current = s.tag_match_name.borrow();
        match current.as_deref() {
            Some(buf) => buf.strip_suffix(&[0]).unwrap_or(buf) != name,
            None => true,
        }
    })
}

#[inline]
pub(super) fn set_tag_match_name(name: &[u8]) {
    TAG_STATE.with(|s| *s.tag_match_name.borrow_mut() = Some(to_nul_terminated(name)));
}

#[inline]
pub(super) fn clear_tag_fnames() {
    TAG_STATE.with(|s| s.tag_fnames.borrow_mut().clear());
}

#[inline]
pub(super) fn push_tag_fname(name: Vec<u8>) {
    TAG_STATE.with(|s| s.tag_fnames.borrow_mut().push(name));
}

#[inline]
pub(super) fn tag_fnames_len() -> usize {
    TAG_STATE.with(|s| s.tag_fnames.borrow().len())
}

#[inline]
pub(super) fn tag_fname_copy(index: usize) -> Option<Vec<u8>> {
    TAG_STATE.with(|s| s.tag_fnames.borrow().get(index).cloned())
}

#[inline]
pub(super) fn tag_fnames_contains(path: &[u8]) -> bool {
    TAG_STATE.with(|s| {
        s.tag_fnames
            .borrow()
            .iter()
            .any(|entry| entry.strip_suffix(&[0]).unwrap_or(entry) == path)
    })
}

#[inline]
pub(super) fn ptag_entry_ptr() -> *mut Entry {
    TAG_STATE.with(|s| s.ptag_entry.as_ptr())
}

#[inline]
pub(super) fn ptag_current() -> i32 {
    TAG_STATE.with(|s| s.ptag_entry.get().current)
}

#[inline]
pub(super) fn tfu_in_use() -> bool {
    TAG_STATE.with(|s| s.tfu_in_use.get())
}

/// Unwind-safe guard that sets `tfu_in_use` while invoking `tagfunc` and clears it on drop.
pub(super) struct TagFuncInUseGuard;

impl TagFuncInUseGuard {
    pub(super) fn enter() -> Self {
        TAG_STATE.with(|s| s.tfu_in_use.set(true));
        Self
    }
}

impl Drop for TagFuncInUseGuard {
    fn drop(&mut self) {
        TAG_STATE.with(|s| s.tfu_in_use.set(false));
    }
}

#[inline]
pub(super) fn tfu_cb_ptr() -> *mut Callback {
    TAG_STATE.with(|s| s.tfu_cb.as_ptr())
}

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
    // SAFETY: `tfu_cb_ptr()` points to the thread-local global `tagfunc` callback.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(tfu_cb_ptr().cast()) }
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
    let mut frame = Expand::empty();
    // SAFETY: Caller satisfies `do_tag` contract; `frame` provides aligned `expand_T` scratch storage.
    unsafe {
        reovim_tag_control(tag, kind, count, forceit, verbose, (&raw mut frame).cast());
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
    let mut frame = Expand::empty();
    // SAFETY: Caller satisfies `find_tags` contract; `frame` provides aligned `expand_T` scratch storage.
    unsafe {
        reovim_tag_find(
            pat,
            num_matches,
            matchesp,
            flags,
            mincount,
            buf_ffname,
            (&raw mut frame).cast(),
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
    let mut frame = Expand::empty();
    // SAFETY: Caller satisfies `expand_tags` contract; `frame` provides aligned `expand_T` scratch storage.
    unsafe { reovim_tag_expand(tagnames, pat, num_file, file, (&raw mut frame).cast()) }
}

/// `int get_tags(list_T *list, char *pat, char *buf_fname)`
///
/// # Safety
/// Arguments follow the C `get_tags` contract.
pub unsafe extern "C-unwind" fn get_tags(list: *mut List, pat: *mut u8, buf_fname: *mut u8) -> i32 {
    let mut frame = Expand::empty();
    // SAFETY: Caller satisfies `get_tags` contract; `frame` provides aligned `expand_T` scratch storage.
    unsafe { reovim_tag_get_results(list, pat, buf_fname, (&raw mut frame).cast()) }
}

#[cfg(test)]
mod runtime_state_tests {
    use super::*;

    #[test]
    fn tag_runtime_state_tracks_nofile_match_name_fnames_and_guard() {
        clear_nofile_fname();
        assert!(!has_nofile_fname());
        set_nofile_fname(b"missing.c");
        assert!(has_nofile_fname());
        assert_eq!(clone_nofile_fname().as_deref(), Some(&b"missing.c\0"[..]));
        clear_nofile_fname();
        assert!(!has_nofile_fname());

        clear_tag_match_name();
        assert!(tag_match_name_differs(b"foo"));
        set_tag_match_name(b"foo");
        assert!(!tag_match_name_differs(b"foo"));
        assert!(tag_match_name_differs(b"bar"));
        clear_tag_match_name();

        clear_tag_fnames();
        push_tag_fname(b"doc/tags\0".to_vec());
        assert_eq!(tag_fnames_len(), 1);
        assert!(tag_fnames_contains(b"doc/tags"));
        assert!(!tag_fnames_contains(b"other/tags"));
        assert_eq!(tag_fname_copy(0).as_deref(), Some(&b"doc/tags\0"[..]));
        clear_tag_fnames();
        assert_eq!(tag_fnames_len(), 0);

        assert!(!tfu_in_use());
        {
            let _guard = TagFuncInUseGuard::enter();
            assert!(tfu_in_use());
        }
        assert!(!tfu_in_use());
    }
}
