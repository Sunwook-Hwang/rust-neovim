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
    autocmd::execution::ExecutionHost,
    command::{
        printing::PrintingHost, services::ServiceHost, settings::SettingHost,
        write_commands::WriteHost,
    },
    completion::boundary::BoundaryHost as CommandBoundaryHost,
    cursor::CursorHost,
    garray::GArray,
    hashtab::HashHost,
    input::complete::CompleteHost,
    message::Host as MessageCoreHost,
    options::{OptionHost, OptionSet},
    regex::{RegexHost, boundaries::BoundaryHost as RegexBoundaryHost},
    search::patterns::SearchHost,
    value::{
        Callback, CallbackPayload, Dict, List, ValueHost,
        expression::{ExpressionHost, evaluator::EvaluatorHost},
        marks::{Mark, MarkHost, View},
        mbyte::{MbyteHost, Position},
        window::{WindowHost, control::ControlHost},
    },
};
use core::{
    ffi::{CStr, c_void},
    mem::{MaybeUninit, size_of},
    ptr,
};

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    pub(super) fn simplify_filename(filename: *mut u8) -> usize;
    pub(super) fn path_full_compare(
        a: *mut u8,
        b: *mut u8,
        checkname: bool,
        expandenv: bool,
    ) -> i32;
    pub(super) fn vim_findfile_cleanup(ctx: *mut c_void);
    pub(super) fn vim_findfile(search_ctx: *mut c_void) -> *mut u8;
    pub(super) fn vim_findfile_init(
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
    ) -> *mut c_void;

    pub(super) static reovim_regex_host: RegexHost;
    pub(super) static reovim_option_host: OptionHost;
    pub(super) static reovim_command_boundary_host: CommandBoundaryHost;
    pub(super) static reovim_regex_boundary_host: RegexBoundaryHost;
    pub(super) static reovim_mbyte_host: MbyteHost;
    pub(super) static reovim_hash_host: HashHost;
    pub(super) static reovim_message_core_host: MessageCoreHost;
    pub(super) static reovim_complete_host: CompleteHost;
    pub(super) static reovim_search_host: SearchHost;
    pub(super) static reovim_value_host: ValueHost;
    pub(super) static reovim_evaluator_host: EvaluatorHost;
    pub(super) static reovim_cursor_host: CursorHost;
    pub(super) static reovim_expression_host: ExpressionHost;
    pub(super) static reovim_mark_host: MarkHost;
    pub(super) static reovim_window_host: WindowHost;
    pub(super) static reovim_window_control_host: ControlHost;
    pub(super) static reovim_write_host: WriteHost;
    pub(super) static reovim_printing_host: PrintingHost;
    pub(super) static reovim_ex_service_host: ServiceHost;
    pub(super) static reovim_ex_setting_host: SettingHost;
    pub(super) static reovim_autocmd_execution_host: ExecutionHost;

    pub(super) static p_tl: i64;
    pub(super) static p_tr: i32;
    pub(super) static p_hlg: *mut u8;
    pub(super) static p_enc: *mut u8;
    pub(super) static mut p_ic: i32;
    pub(super) static p_sft: i32;
    pub(super) static p_verbose: i64;
    pub(super) static p_tags: *mut u8;
    pub(super) static p_hf: *mut u8;
    pub(super) static p_tbs: i32;
    pub(super) static p_tgst: i32;
    pub(super) static mut curbuf: *mut c_void;
    pub(super) static mut curwin: *mut c_void;
    pub(super) static mut vim_ignored: i32;
    pub(super) static State: i32;
    pub(super) static got_int: bool;
    pub(super) static tc_flags: u32;
    pub(super) static mut emsg_off: i32;
    pub(super) static g_tag_at_cursor: bool;
    pub(super) static g_do_tagpreview: i32;
    pub(super) static mut IObuff: u8;
    pub(super) static mut keep_help_flag: bool;
    pub(super) static mut magic_overruled: i32;
    pub(super) static mut sandbox: i32;
    pub(super) static postponed_split_flags: i32;
    pub(super) static mut reovim_dictionary_number_buffer: u8;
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
