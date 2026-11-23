//! Retired `tag.c` (`REOVIM_RUST_CORE`): all 14 non-static C entry points, all 14
//! `reovim_tag_*_host` tables, and the file-scope statics previously owned by `tag.c`.
#![allow(non_upper_case_globals, non_snake_case)]

use super::{
    TagHost,
    collect::CollectHost,
    controller::{ControllerHost, reovim_tag_control},
    display::{DisplayHost, reovim_tag_show_stack},
    enumerate::{EnumerateHost, reovim_tag_next_filename},
    files::{FileHost, NameState, reovim_tag_free_match, reovim_tag_free_name},
    function::FunctionHost,
    jump::JumpHost,
    matching::MatchHost,
    resources::{
        ResourceHost, reovim_tag_option_local, reovim_tag_option_reference, reovim_tag_option_set,
    },
    results::{ResultHost, reovim_tag_expand, reovim_tag_get_results},
    search::{SearchControllerHost, reovim_tag_find},
    stack::{Entry, StackHost, reovim_tag_stack_free, reovim_tag_stack_get, reovim_tag_stack_set},
    stream::StreamHost,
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
    quickfix::lifecycle::LifecycleHost as QuickfixLifecycleHost,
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
    fn simplify_filename(filename: *mut u8) -> usize;
    fn path_full_compare(a: *mut u8, b: *mut u8, checkname: bool, expandenv: bool) -> i32;
    fn vim_findfile_cleanup(ctx: *mut c_void);
    fn vim_findfile(search_ctx: *mut c_void) -> *mut u8;
    fn vim_findfile_init(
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

    static reovim_regex_host: RegexHost;
    static reovim_option_host: OptionHost;
    static reovim_command_boundary_host: CommandBoundaryHost;
    static reovim_regex_boundary_host: RegexBoundaryHost;
    static reovim_mbyte_host: MbyteHost;
    static reovim_hash_host: HashHost;
    static reovim_message_core_host: MessageCoreHost;
    static reovim_complete_host: CompleteHost;
    static reovim_search_host: SearchHost;
    static reovim_value_host: ValueHost;
    static reovim_evaluator_host: EvaluatorHost;
    static reovim_cursor_host: CursorHost;
    static reovim_expression_host: ExpressionHost;
    static reovim_mark_host: MarkHost;
    static reovim_quickfix_lifecycle_host: QuickfixLifecycleHost;
    static reovim_window_host: WindowHost;
    static reovim_window_control_host: ControlHost;
    static reovim_write_host: WriteHost;
    static reovim_printing_host: PrintingHost;
    static reovim_ex_service_host: ServiceHost;
    static reovim_ex_setting_host: SettingHost;
    static reovim_autocmd_execution_host: ExecutionHost;

    static p_tl: i64;
    static p_tr: i32;
    static p_hlg: *mut u8;
    static p_enc: *mut u8;
    static mut p_ic: i32;
    static p_sft: i32;
    static p_verbose: i64;
    static p_tags: *mut u8;
    static p_hf: *mut u8;
    static p_tbs: i32;
    static p_tgst: i32;
    static mut curbuf: *mut c_void;
    static mut curwin: *mut c_void;
    static mut vim_ignored: i32;
    static State: i32;
    static got_int: bool;
    static tc_flags: u32;
    static mut emsg_off: i32;
    static g_tag_at_cursor: bool;
    static g_do_tagpreview: i32;
    static mut IObuff: u8;
    static mut keep_help_flag: bool;
    static mut magic_overruled: i32;
    static mut sandbox: i32;
    static postponed_split_flags: i32;
    static mut reovim_dictionary_number_buffer: u8;
}

/// `sizeof(expand_T)` (392 bytes, 8-byte aligned).
const EXPAND_SIZE: usize = 392;

#[repr(C, align(8))]
struct Expand([u8; EXPAND_SIZE]);
const _: () = assert!(size_of::<Expand>() == EXPAND_SIZE);

/// Process-lifetime C string pointer wrapper that is `Sync` for static tables.
#[repr(transparent)]
struct SyncConstPtr(*const u8);
// SAFETY: points to immutable static C string literals.
unsafe impl Sync for SyncConstPtr {}

const fn s(text: &CStr) -> *const u8 {
    text.as_ptr().cast()
}

// File-scope statics previously owned by `tag.c`.

static MT_NAMES: [SyncConstPtr; 8] = [
    SyncConstPtr(s(c"FSC")),
    SyncConstPtr(s(c"F C")),
    SyncConstPtr(s(c"F  ")),
    SyncConstPtr(s(c"FS ")),
    SyncConstPtr(s(c" SC")),
    SyncConstPtr(s(c"  C")),
    SyncConstPtr(s(c"   ")),
    SyncConstPtr(s(c" S ")),
];

static mut nofile_fname: *mut u8 = ptr::null_mut();
static mut tagmatchname: *mut u8 = ptr::null_mut();
static mut tag_fnames: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: 0,
    growsize: 0,
    data: ptr::null_mut(),
};
static mut ptag_entry: Entry = Entry {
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
static mut tfu_in_use: bool = false;
static mut tfu_cb: Callback = Callback {
    data: CallbackPayload {
        pointer: ptr::null_mut(),
    },
    kind: 0,
};

// SAFETY: all 14 host tables are immutable and their pointers name process-lifetime objects.
unsafe impl Sync for TagHost {}
unsafe impl Sync for FileHost {}
unsafe impl Sync for StreamHost {}
unsafe impl Sync for MatchHost {}
unsafe impl Sync for CollectHost {}
unsafe impl Sync for EnumerateHost {}
unsafe impl Sync for SearchControllerHost {}
unsafe impl Sync for FunctionHost {}
unsafe impl Sync for StackHost {}
unsafe impl Sync for ResourceHost {}
unsafe impl Sync for ResultHost {}
unsafe impl Sync for DisplayHost {}
unsafe impl Sync for JumpHost {}
unsafe impl Sync for ControllerHost {}

#[unsafe(no_mangle)]
pub static reovim_tag_host: TagHost = TagHost {
    regex: &raw const reovim_regex_host,
    options: &raw const reovim_option_host,
    length: &raw const p_tl,
};

#[unsafe(no_mangle)]
pub static reovim_tag_file_host: FileHost = FileHost {
    tag: &raw const reovim_tag_host,
    command: &raw const reovim_command_boundary_host,
    relative: &raw const p_tr,
    buffer: (&raw mut curbuf).cast_const(),
    buffer_help: 11170,
    max_path: 4096,
    expansion: [2, 65, 2],
    simplify: simplify_filename,
    compare: path_full_compare,
    match_name: &raw mut tagmatchname,
    names: &raw mut tag_fnames,
    cleanup: vim_findfile_cleanup,
};

#[unsafe(no_mangle)]
pub static reovim_tag_stream_host: StreamHost = StreamHost {
    tag: &raw const reovim_tag_host,
    regex_boundary: &raw const reovim_regex_boundary_host,
    mbyte: &raw const reovim_mbyte_host,
    buffer: (&raw mut curbuf).cast_const(),
    buffer_name: 176,
    help_language: &raw const p_hlg,
    encoding: &raw const p_enc,
    ignore_case: (&raw mut p_ic).cast_const(),
    ignored: &raw mut vim_ignored,
    max_path: 4096,
    line_size: 512,
    flags: [1, 128, 4, 8],
};

#[unsafe(no_mangle)]
pub static reovim_tag_match_host: MatchHost = MatchHost {
    stream: &raw const reovim_tag_stream_host,
    hash: &raw const reovim_hash_host,
    fold_flags: 1024,
};

#[unsafe(no_mangle)]
pub static reovim_tag_collect_host: CollectHost = CollectHost {
    matching: &raw const reovim_tag_match_host,
    files: &raw const reovim_tag_file_host,
    message: &raw const reovim_message_core_host,
    completion: &raw const reovim_complete_host,
    mode: &raw const State,
    show_full: &raw const p_sft,
    interrupted: &raw const got_int,
    verbose: &raw const p_verbose,
    flags: [16, 64, 300],
};

#[unsafe(no_mangle)]
pub static reovim_tag_enumerate_host: EnumerateHost = EnumerateHost {
    files: &raw const reovim_tag_file_host,
    options: &raw const reovim_option_host,
    buffer_tags: 10856,
    buffer_filename: 160,
    tags: &raw const p_tags,
    help_file: &raw const p_hf,
    runtime_flags: 1,
    next: vim_findfile,
    init: vim_findfile_init,
};

#[unsafe(no_mangle)]
pub static reovim_tag_search_host: SearchControllerHost = SearchControllerHost {
    collect: &raw const reovim_tag_collect_host,
    enumerate: &raw const reovim_tag_enumerate_host,
    search: &raw const reovim_search_host,
    ignore_case: &raw mut p_ic,
    tag_case: &raw const tc_flags,
    buffer_tag_case: 10872,
    buffer_tagfunc: 10328,
    tagfunc_active: &raw mut tfu_in_use,
    errors_off: &raw mut emsg_off,
    binary_search: &raw const p_tbs,
    flags: [4, 8, 32, 128, 1, 256],
    cases: [1, 2, 4, 8, 16],
    many: 300,
    function: &raw const reovim_tag_function_host,
};

#[unsafe(no_mangle)]
pub static reovim_tag_function_host: FunctionHost = FunctionHost {
    values: &raw const reovim_value_host,
    evaluator: &raw const reovim_evaluator_host,
    cursor: &raw const reovim_cursor_host,
    message: &raw const reovim_message_core_host,
    buffer: (&raw mut curbuf).cast_const(),
    window: (&raw mut curwin).cast_const(),
    buffer_option: 10328,
    buffer_callback: 10336,
    window_stack: 9016,
    stack_size: 64,
    stack_user: 56,
    window_length: 10300,
    window_index: 10296,
    window_cursor: 136,
    at_cursor: &raw const g_tag_at_cursor,
};

#[unsafe(no_mangle)]
pub static reovim_tag_stack_host: StackHost = StackHost {
    function: &raw const reovim_tag_function_host,
    active: (&raw mut tfu_in_use).cast_const(),
    number_buffer: &raw mut reovim_dictionary_number_buffer,
    capacity: 20,
    max_line: i32::MAX,
};

#[unsafe(no_mangle)]
pub static reovim_tag_resource_host: ResourceHost = ResourceHost {
    options: &raw const reovim_option_host,
    expression: &raw const reovim_expression_host,
    stack: &raw const reovim_tag_stack_host,
    files: &raw const reovim_tag_file_host,
    global: &raw mut tfu_cb,
    preview: &raw mut ptag_entry,
    flags: [2, 1],
};

#[unsafe(no_mangle)]
pub static reovim_tag_result_host: ResultHost = ResultHost {
    search: &raw const reovim_tag_search_host,
    message: &raw const reovim_message_core_host,
    verbose: &raw const p_verbose,
};

#[unsafe(no_mangle)]
pub static reovim_tag_display_host: DisplayHost = DisplayHost {
    results: &raw const reovim_tag_result_host,
    stack: &raw const reovim_tag_stack_host,
    marks: &raw const reovim_mark_host,
    quickfix: &raw const reovim_quickfix_lifecycle_host,
    preview: (&raw mut ptag_entry).cast_const(),
    preview_mode: &raw const g_do_tagpreview,
    buffer_number: 0,
    io: &raw mut IObuff,
    labels: [
        s(c"\n  # TO tag         FROM line  in file/text"),
        s(c"  # pri kind tag"),
        s(c"file\n"),
    ],
    highlights: [5, 23, 11],
    priorities: (&raw const MT_NAMES).cast(),
    priority_mask: 7,
    command_size: 1024,
};

#[unsafe(no_mangle)]
pub static reovim_tag_jump_host: JumpHost = JumpHost {
    display: &raw const reovim_tag_display_host,
    windows: &raw const reovim_window_host,
    control: &raw const reovim_window_control_host,
    search: &raw const reovim_search_host,
    write: &raw const reovim_write_host,
    printing: &raw const reovim_printing_host,
    commands: &raw const reovim_ex_service_host,
    settings: &raw const reovim_ex_setting_host,
    folds: &raw const crate::fold::retired::reovim_fold_query_host,
    boundary: &raw const reovim_regex_boundary_host,
    autocmd: &raw const reovim_autocmd_execution_host,
    keep_help: &raw mut keep_help_flag,
    magic: &raw mut magic_overruled,
    sandbox: &raw mut sandbox,
    nofile: &raw mut nofile_fname,
    split_flags: &raw const postponed_split_flags,
    line_size: 512,
    magic_off: 2,
    keep_search: 1024,
    fold_tag: 128,
    valid_redraw: 10,
    bufread_event: 12,
};

#[unsafe(no_mangle)]
pub static reovim_tag_controller_host: ControllerHost = ControllerHost {
    jump: &raw const reovim_tag_jump_host,
    marks: &raw const reovim_mark_host,
    cache: ptr::null_mut(),
    stack_enabled: &raw const p_tgst,
    view_flag: 2,
    getfile_mark: 1,
    swap_variable: 49,
    warning_highlight: 26,
    exit_free: false,
    errors: [
        s(c"E986: Cannot modify the tag stack within tagfunc"),
        s(c"E73: Tag stack empty"),
        s(c"E555: At bottom of tag stack"),
        s(c"E556: At top of tag stack"),
        s(c"E425: Cannot go before first matching tag"),
        s(c"E1299: Window unexpectedly closed while searching for tags"),
        s(c"E427: There is only one matching tag"),
        s(c"E428: Cannot go beyond last matching tag"),
    ],
};

// All 14 non-static C entry points of the retired `tag.c`.

/// `const char *did_set_tagfunc(optset_T *args)`
///
/// # Safety
/// `args` is a live option-set descriptor.
#[unsafe(export_name = "did_set_tagfunc")]
pub unsafe extern "C-unwind" fn did_set_tagfunc(args: *mut OptionSet) -> *const u8 {
    unsafe { reovim_tag_option_set(args, &raw const reovim_tag_resource_host) }
}

/// `bool set_ref_in_tagfunc(int copyID)`
///
/// # Safety
/// Runs on the editor thread during garbage collection.
#[unsafe(export_name = "set_ref_in_tagfunc")]
pub unsafe extern "C" fn set_ref_in_tagfunc(copy_id: i32) -> bool {
    unsafe { reovim_tag_option_reference(copy_id, &raw const reovim_tag_resource_host) }
}

/// `void set_buflocal_tfu_callback(buf_T *buf)`
///
/// # Safety
/// `buf` is a live buffer pointer.
#[unsafe(export_name = "set_buflocal_tfu_callback")]
pub unsafe extern "C" fn set_buflocal_tfu_callback(buf: *mut c_void) {
    unsafe { reovim_tag_option_local(buf, &raw const reovim_tag_resource_host) }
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
            &raw const reovim_tag_controller_host,
        );
    }
}

/// `void tag_freematch(void)`
///
/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "tag_freematch")]
pub unsafe extern "C" fn tag_freematch() {
    unsafe { reovim_tag_free_match(&raw const reovim_tag_file_host) }
}

/// `void do_tags(exarg_T *eap)`
///
/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "do_tags")]
pub unsafe extern "C-unwind" fn do_tags(_eap: *mut c_void) {
    unsafe { reovim_tag_show_stack(&raw const reovim_tag_display_host) }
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
            &raw const reovim_tag_search_host,
        )
    }
}

/// `int get_tagfname(tagname_T *tnp, int first, char *buf)`
///
/// # Safety
/// `tnp` and `buf` follow the C `get_tagfname` contract.
#[unsafe(export_name = "get_tagfname")]
pub unsafe extern "C-unwind" fn get_tagfname(tnp: *mut NameState, first: i32, buf: *mut u8) -> i32 {
    unsafe { reovim_tag_next_filename(tnp, first, buf, &raw const reovim_tag_enumerate_host) }
}

/// `void tagname_free(tagname_T *tnp)`
///
/// # Safety
/// `tnp` is a live `tagname_T`.
#[unsafe(export_name = "tagname_free")]
pub unsafe extern "C" fn tagname_free(tnp: *mut NameState) {
    unsafe { reovim_tag_free_name(tnp, &raw const reovim_tag_file_host) }
}

/// `void tagstack_clear_entry(taggy_T *item)`
///
/// # Safety
/// `item` is a live `taggy_T`.
#[unsafe(export_name = "tagstack_clear_entry")]
pub unsafe extern "C" fn tagstack_clear_entry(item: *mut Entry) {
    unsafe { reovim_tag_stack_free(item, &raw const reovim_tag_stack_host) }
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
    unsafe {
        reovim_tag_expand(
            tagnames,
            pat,
            num_file,
            file,
            frame.as_mut_ptr().cast(),
            &raw const reovim_tag_result_host,
        )
    }
}

/// `int get_tags(list_T *list, char *pat, char *buf_fname)`
///
/// # Safety
/// Arguments follow the C `get_tags` contract.
#[unsafe(export_name = "get_tags")]
pub unsafe extern "C-unwind" fn get_tags(list: *mut List, pat: *mut u8, buf_fname: *mut u8) -> i32 {
    let mut frame = MaybeUninit::<Expand>::uninit();
    unsafe {
        reovim_tag_get_results(
            list,
            pat,
            buf_fname,
            frame.as_mut_ptr().cast(),
            &raw const reovim_tag_result_host,
        )
    }
}

/// `void get_tagstack(win_T *wp, dict_T *retdict)`
///
/// # Safety
/// `wp` and `retdict` are live pointers.
#[unsafe(export_name = "get_tagstack")]
pub unsafe extern "C" fn get_tagstack(wp: *mut c_void, retdict: *mut Dict) {
    unsafe { reovim_tag_stack_get(wp, retdict, &raw const reovim_tag_stack_host) }
}

/// `int set_tagstack(win_T *wp, const dict_T *d, int action)`
///
/// # Safety
/// `wp` and `d` are live pointers.
#[unsafe(export_name = "set_tagstack")]
pub unsafe extern "C-unwind" fn set_tagstack(wp: *mut c_void, d: *const Dict, action: i32) -> i32 {
    unsafe { reovim_tag_stack_set(wp, d, action, &raw const reovim_tag_stack_host) }
}
