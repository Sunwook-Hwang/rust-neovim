//! Retired `quickfix.c` (REOVIM_RUST_CORE): its 40 C entry points, all 19
//! `reovim_quickfix_*_host` tables, file-scope state, and static C callback shims.
#![allow(non_upper_case_globals, non_snake_case)]

use super::{
    Delete, Host, Stack,
    buffer::BufferHost,
    command::{self, CommandHost},
    control::{self, ControlHost},
    display::{self, DisplayHost},
    dummy::DummyHost,
    flow::FlowHost,
    help::{self, HelpSearchHost},
    input::InputHost,
    intake::{self, IntakeHost},
    jump::{self, JumpHost},
    lifecycle::{self, LifecycleHost},
    make::{self, MakeHost},
    navigation::{self, NavigationHost},
    open::{self, OpenHost},
    parser::{Format, ParserHost},
    render::RenderHost,
    setters::SetHost,
    vimgrep::{self, VimgrepHost},
    window_state,
};
use crate::{
    autocmd::{context::ContextHost, dispatch::DispatchHost},
    command::{
        buffer_commands::BufferCommandHost, directories::DirectoryHost, file_edit::FileEditHost,
        help::HelpHost, lookup::LookupHost, ranges::Exarg, shell_controller::ShellControllerHost,
    },
    decoration::ApiString,
    ex_eval::cleanup::CleanupHost,
    garray::GArray,
    input::edit::motion::MotionHost,
    message,
    options::OptionHost,
    regex::boundaries::BoundaryHost,
    search::patterns::{SearchHost, state::StateHost},
    storage::{buffer, memline},
    value::{
        Callback, Dict, List as Values, Value, ValueHost,
        expression::{
            EvalFuncData, ExpressionHost,
            evaluator::{AutoCommandSave, EvaluatorHost},
            text::TextHost,
        },
        mbyte::MbyteHost,
        window::WindowHost,
    },
};
use core::{
    ffi::c_void,
    mem::{MaybeUninit, size_of},
    ptr,
};

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    #[cfg(target_os = "macos")]
    fn __error() -> *mut i32;
    #[cfg(not(target_os = "macos"))]
    fn __errno_location() -> *mut i32;
    fn fgets(buf: *mut u8, size: i32, file: *mut c_void) -> *mut u8;
    fn fclose(file: *mut c_void) -> i32;
    fn fdopen(fd: i32, mode: *const u8) -> *mut c_void;
    fn ferror(file: *mut c_void) -> i32;
    fn os_open_stdin_fd() -> i32;
    fn check_secure() -> bool;
    fn shorten_buf_fname(buf: *mut c_void, dir: *mut u8, force: bool);
    fn redraw_buf_later(buf: *mut c_void, kind: i32);
    fn redraw_curbuf_later(kind: i32);
    fn set_internal_string_var(name: *const u8, value: *mut u8);
    fn u_clearallandblockfree(buf: *mut c_void);
    fn internal_error(where_: *const u8);
    fn check_lnums(do_curwin: bool);
    fn set_option_value_give_err(index: i32, value: OptVal, flags: i32);
    fn tv_get_string_chk(tv: *const Value) -> *const u8;
    fn get_region_bytecount(
        buf: *mut c_void,
        start_row: i32,
        end_row: i32,
        start_col: i32,
        end_col: i32,
    ) -> isize;
    fn coladvance(win: *mut c_void, col: i32) -> i32;
    fn os_fileinfo_link(path: *const u8, info: *mut crate::filesystem::Stat) -> bool;

    static reovim_value_host: ValueHost;
    static reovim_expression_host: ExpressionHost;
    static reovim_regex_boundary_host: BoundaryHost;
    static reovim_option_host: OptionHost;
    static reovim_mbyte_host: MbyteHost;
    static reovim_memline_host: memline::Host;
    static reovim_window_host: WindowHost;
    static reovim_storage_buffer_host: buffer::Host;
    static reovim_text_host: TextHost;
    static reovim_evaluator_host: EvaluatorHost;
    static reovim_ex_lookup_host: LookupHost;
    static reovim_file_edit_host: FileEditHost;
    static reovim_search_host: SearchHost;
    static reovim_insert_motion_host: MotionHost;
    static reovim_message_core_host: message::Host;
    static reovim_autocmd_dispatch_host: DispatchHost;
    static reovim_shell_controller_host: ShellControllerHost;
    static reovim_buffer_command_host: BufferCommandHost;
    static reovim_help_host: HelpHost;
    static reovim_autocmd_context_host: ContextHost;
    static reovim_directory_host: DirectoryHost;
    static reovim_ex_cleanup_host: CleanupHost;
    static reovim_search_state_host: StateHost;

    static mut reovim_dictionary_number_buffer: u8;
    static mut IObuff: u8;
    static mut KeyTyped: bool;
    static mut got_int: bool;
    static mut textlock: i32;
    static p_chi: i64;
    static p_efm: *mut u8;
    static p_qftf: *mut u8;
    static mut p_swb: *mut u8;
    static mut swb_flags: u32;
    static p_hh: i64;
    static fdo_flags: u32;
    static must_redraw: i32;
    static p_ef: *mut u8;
    static p_menc: *mut u8;
    static p_shq: *mut u8;
    static p_sp: *mut u8;
    static p_mef: *mut u8;
    static p_gp: *mut u8;
    static p_gefm: *mut u8;
    static mut p_cpo: *mut u8;
    static mut p_mls: i64;
    static p_ic: i32;
}

#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    fn extmark_splice(
        buf: *mut c_void,
        row: i32,
        col: i32,
        old_row: i32,
        old_col: i32,
        old_bytes: i64,
        new_row: i32,
        new_col: i32,
        new_bytes: i64,
        op: i32,
    );
    fn eval_expr(arg: *mut u8, eap: *mut Exarg) -> *mut Value;
    fn get_arglist_exp(
        str_: *mut u8,
        fcountp: *mut i32,
        fnamesp: *mut *mut *mut u8,
        wig: bool,
    ) -> i32;
}

const IOSIZE: usize = 1025;
const OPT_VAL_STRING: i32 = 2;
const OPT_LOCAL: i32 = 2;
const K_OPT_FILETYPE: i32 = 97;
const EVENT_BUFREADPOST: i32 = 13;
const EVENT_BUFWINENTER: i32 = 16;
const K_EXTMARK_NO_UNDO: i32 = 2;

#[repr(C)]
struct OptVal {
    kind: i32,
    data: ApiString,
}
const _: () = assert!(size_of::<OptVal>() == 24);

// File-scope state owned by the retired `quickfix.c`.
static mut ql_info_actual: MaybeUninit<Stack> = MaybeUninit::zeroed();
static mut ql_info: *mut Stack = ptr::null_mut();
static mut last_qf_id: u32 = 0;
static mut quickfix_busy: i32 = 0;
static mut qf_delq_head: *mut Delete = ptr::null_mut();
static mut fmt_start: *mut Format = ptr::null_mut();
static mut qf_last_bufname: *mut u8 = ptr::null_mut();
static mut qf_last_bufref: MaybeUninit<buffer::Reference> = MaybeUninit::zeroed();
static mut reovim_qf_format_cache: *mut Format = ptr::null_mut();
static mut reovim_qf_last_format: *mut u8 = ptr::null_mut();
static mut reovim_qf_buffer_error_seen: bool = false;
static mut qftf_cb: MaybeUninit<Callback> = MaybeUninit::zeroed();
static mut qfga: MaybeUninit<GArray> = MaybeUninit::zeroed();
static mut reovim_qf_render_initialized: bool = false;
static mut reovim_qf_render_recursive: bool = false;
static mut reovim_qf_render_short: [u8; 3] = [0; 3];
static mut reovim_qf_render_number: [u8; 20] = [0; 20];
static mut reovim_qf_command_recursive: i32 = 0;
static mut reovim_qf_command_title_buffer: [u8; IOSIZE] = [0; IOSIZE];
static mut qfFile_hl_id: i32 = 0;
static mut qfSep_hl_id: i32 = 0;
static mut qfLine_hl_id: i32 = 0;
static mut reovim_qf_make_start: i32 = -1;
static mut reovim_qf_make_offset: i32 = 0;

// Static callback shims matching the retired `quickfix.c` helpers.
unsafe extern "C" fn reovim_qf_input_errno() -> *mut i32 {
    #[cfg(target_os = "macos")]
    unsafe {
        __error()
    }
    #[cfg(not(target_os = "macos"))]
    unsafe {
        __errno_location()
    }
}

unsafe extern "C" fn reovim_qf_input_read(p: *mut u8, n: i32, f: *mut c_void) -> *mut u8 {
    unsafe { fgets(p, n, f) }
}

unsafe extern "C" fn reovim_qf_input_close(f: *mut c_void) -> i32 {
    unsafe { fclose(f) }
}

unsafe extern "C" fn reovim_qf_input_fdopen(fd: i32, mode: *const u8) -> *mut c_void {
    unsafe { fdopen(fd, mode) }
}

unsafe extern "C" fn reovim_qf_slash(_p: *mut u8) {}

unsafe extern "C" fn reovim_qf_breakcheck() {
    unsafe { crate::input::os::line_breakcheck() }
}

unsafe extern "C" fn reovim_qf_file_error(f: *mut c_void) -> i32 {
    unsafe { ferror(f) }
}

unsafe extern "C" fn reovim_qf_render_shorten(b: *mut c_void, p: *mut u8) {
    unsafe { shorten_buf_fname(b, p, false) }
}

unsafe extern "C" fn reovim_qf_buffer_topline(w: *mut c_void) {
    unsafe { crate::cursor::viewport::scroll::update_topline(w) }
}

unsafe extern "C" fn reovim_qf_buffer_redraw_window(w: *mut c_void, kind: i32) {
    unsafe { crate::screen::redraw_later(w, kind) }
}

unsafe extern "C" fn reovim_qf_buffer_title_service(p: *mut u8) {
    unsafe { set_internal_string_var(c"w:quickfix_title".as_ptr().cast(), p) }
}

unsafe extern "C" fn reovim_qf_buffer_internal() {
    unsafe { internal_error(c"qf_fill_buffer()".as_ptr().cast()) }
}

unsafe extern "C" fn reovim_qf_buffer_filetype() {
    unsafe {
        set_option_value_give_err(
            K_OPT_FILETYPE,
            OptVal {
                kind: OPT_VAL_STRING,
                data: ApiString {
                    data: c"qf".as_ptr().cast::<u8>().cast_mut(),
                    size: 2,
                },
            },
            OPT_LOCAL,
        )
    }
}

unsafe extern "C" fn reovim_qf_buffer_autocmd(event: i32, b: *mut c_void) {
    unsafe {
        crate::autocmd::apply_autocmds(
            if event != 0 {
                EVENT_BUFWINENTER
            } else {
                EVENT_BUFREADPOST
            },
            c"quickfix".as_ptr().cast(),
            ptr::null(),
            false,
            b,
        );
    }
}

unsafe extern "C" fn reovim_qf_buffer_prepare(save: *mut AutoCommandSave, b: *mut c_void) {
    unsafe { crate::autocmd::context::aucmd_prepbuf(save, b) }
}

unsafe extern "C" fn reovim_qf_buffer_restore(save: *mut AutoCommandSave) {
    unsafe { crate::autocmd::context::aucmd_restbuf(save) }
}

unsafe extern "C" fn reovim_qf_buffer_splice(
    b: *mut c_void,
    row: i32,
    col: i32,
    old_row: i32,
    old_col: i32,
    old_bytes: isize,
    new_row: i32,
    new_col: i32,
    new_bytes: isize,
) {
    unsafe {
        extmark_splice(
            b,
            row,
            col,
            old_row,
            old_col,
            old_bytes as i64,
            new_row,
            new_col,
            new_bytes as i64,
            K_EXTMARK_NO_UNDO,
        )
    }
}

unsafe extern "C" fn reovim_qf_buffer_changed(
    b: *mut c_void,
    line: i32,
    col: i32,
    end: i32,
    extra: i32,
    do_buf_event: bool,
) {
    unsafe { crate::storage::change::views::changed_lines(b, line, col, end, extra, do_buf_event) }
}

unsafe extern "C" fn reovim_qf_navigation_translate(text: *const u8) -> *const u8 {
    text
}

unsafe extern "C" fn reovim_qf_display_screen() -> i32 {
    unsafe { crate::screen::update_screen() }
}

unsafe extern "C" fn reovim_qf_make_exists(name: *const u8) -> bool {
    let mut info = MaybeUninit::<crate::filesystem::Stat>::uninit();
    unsafe { os_fileinfo_link(name, info.as_mut_ptr()) }
}

unsafe extern "C" fn reovim_qf_dummy_swap(newfile: bool) {
    unsafe { crate::storage::memline::native::check_need_swap(newfile) }
}

// SAFETY: All 19 host tables are immutable and their pointers name process-lifetime objects.
unsafe impl Sync for Host {}
unsafe impl Sync for ParserHost {}
unsafe impl Sync for InputHost {}
unsafe impl Sync for FlowHost {}
unsafe impl Sync for ControlHost {}
unsafe impl Sync for SetHost {}
unsafe impl Sync for LifecycleHost {}
unsafe impl Sync for RenderHost {}
unsafe impl Sync for BufferHost {}
unsafe impl Sync for CommandHost {}
unsafe impl Sync for OpenHost {}
unsafe impl Sync for JumpHost {}
unsafe impl Sync for NavigationHost {}
unsafe impl Sync for DisplayHost {}
unsafe impl Sync for IntakeHost {}
unsafe impl Sync for MakeHost {}
unsafe impl Sync for HelpSearchHost {}
unsafe impl Sync for DummyHost {}
unsafe impl Sync for VimgrepHost {}

#[unsafe(no_mangle)]
pub static reovim_quickfix_host: Host = Host {
    values: &raw const reovim_value_host,
    expression: &raw const reovim_expression_host,
    actual: (&raw mut ql_info_actual).cast(),
    global: &raw mut ql_info,
    last_id: &raw mut last_qf_id,
    busy: &raw mut quickfix_busy,
    delete_queue: &raw mut qf_delq_head,
    window_list: 10928,
    window_reference: 10936,
    abort_on_internal: false,
};

#[unsafe(no_mangle)]
pub static reovim_quickfix_parser_host: ParserHost = ParserHost {
    ownership: &raw const reovim_quickfix_host,
    regex: &raw const reovim_regex_boundary_host,
    options: &raw const reovim_option_host,
    start: &raw mut fmt_start,
    backslash_filename: false,
    compile_flags: 3,
    command_size: 1024,
};

#[unsafe(no_mangle)]
pub static reovim_quickfix_input_host: InputHost = InputHost {
    ownership: &raw const reovim_quickfix_host,
    mbyte: &raw const reovim_mbyte_host,
    memline: &raw const reovim_memline_host,
    io: &raw mut IObuff,
    io_size: IOSIZE,
    max_line: 4096,
    crnl: false,
    errno: reovim_qf_input_errno,
    interrupted: 4,
    read: reovim_qf_input_read,
    close: reovim_qf_input_close,
    stdin_fd: os_open_stdin_fd,
    fdopen: reovim_qf_input_fdopen,
};

#[unsafe(no_mangle)]
pub static reovim_quickfix_flow_host: FlowHost = FlowHost {
    parser: &raw const reovim_quickfix_parser_host,
    input: &raw const reovim_quickfix_input_host,
    windows: &raw const reovim_window_host,
    buffer: &raw const reovim_storage_buffer_host,
    cache_name: &raw mut qf_last_bufname,
    cache_reference: (&raw mut qf_last_bufref).cast(),
    buffer_entry: 10168,
    path_flags: 1,
    text: &raw const reovim_text_host,
    slash: reovim_qf_slash,
    breakcheck: reovim_qf_breakcheck,
};

#[unsafe(no_mangle)]
pub static reovim_quickfix_control_host: ControlHost = ControlHost {
    flow: &raw const reovim_quickfix_flow_host,
    formats: &raw mut reovim_qf_format_cache,
    last_format: &raw mut reovim_qf_last_format,
    global_format: &raw const p_efm,
    buffer_format: 10824,
    window_history: 1000,
    interrupted: &raw mut got_int,
    file_error: reovim_qf_file_error,
};

#[unsafe(no_mangle)]
pub static reovim_quickfix_set_host: SetHost = SetHost {
    control: &raw const reovim_quickfix_control_host,
    evaluator: &raw const reovim_evaluator_host,
    number_buffer: &raw mut reovim_dictionary_number_buffer,
    buffer_error_seen: &raw mut reovim_qf_buffer_error_seen,
    secure: check_secure,
};

#[unsafe(no_mangle)]
pub static reovim_quickfix_lifecycle_host: LifecycleHost = LifecycleHost {
    setters: &raw const reovim_quickfix_set_host,
    callback: (&raw mut qftf_cb).cast(),
};

#[unsafe(no_mangle)]
pub static reovim_quickfix_render_host: RenderHost = RenderHost {
    lifecycle: &raw const reovim_quickfix_lifecycle_host,
    array: (&raw mut qfga).cast(),
    initialized: &raw mut reovim_qf_render_initialized,
    short_type: (&raw mut reovim_qf_render_short).cast(),
    numbered_type: (&raw mut reovim_qf_render_number).cast(),
    recursive: &raw mut reovim_qf_render_recursive,
    textlock: &raw mut textlock,
    buffer_name: 176,
    buffer_short_name: 168,
    shorten: reovim_qf_render_shorten,
};

#[unsafe(no_mangle)]
pub static reovim_quickfix_buffer_host: BufferHost = BufferHost {
    render: &raw const reovim_quickfix_render_host,
    key_typed: &raw mut KeyTyped,
    buffer: [152, 10584, 7743, 208],
    redraw: [692, 696],
    topline: reovim_qf_buffer_topline,
    redraw_window: reovim_qf_buffer_redraw_window,
    redraw_buffer: redraw_buf_later,
    redraw_current: redraw_curbuf_later,
    title: reovim_qf_buffer_title_service,
    undo: u_clearallandblockfree,
    internal_error: reovim_qf_buffer_internal,
    check_lines: check_lnums,
    filetype: reovim_qf_buffer_filetype,
    autocmd: reovim_qf_buffer_autocmd,
    string: tv_get_string_chk,
    prepare: reovim_qf_buffer_prepare,
    restore: reovim_qf_buffer_restore,
    byte_count: get_region_bytecount,
    splice: reovim_qf_buffer_splice,
    changed: reovim_qf_buffer_changed,
};

#[unsafe(no_mangle)]
pub static reovim_quickfix_command_host: CommandHost = CommandHost {
    buffer: &raw const reovim_quickfix_buffer_host,
    lookup: &raw const reovim_ex_lookup_host,
    ids: [62, 228, 66, 234],
    recursive: &raw mut reovim_qf_command_recursive,
    title: (&raw mut reovim_qf_command_title_buffer).cast(),
    text_function: &raw const p_qftf,
    invalid: c"E474: Invalid argument".as_ptr().cast(),
};

#[unsafe(no_mangle)]
pub static reovim_quickfix_open_host: OpenHost = OpenHost {
    commands: &raw const reovim_quickfix_command_host,
    file_edit: &raw const reovim_file_edit_host,
    option_ids: [297, 29, 27, 109],
    option_local: OPT_LOCAL,
    switchbuf: &raw mut p_swb,
    switch_flags: &raw mut swb_flags,
    use_last: 32,
};

#[unsafe(no_mangle)]
pub static reovim_quickfix_jump_host: JumpHost = JumpHost {
    opens: &raw const reovim_quickfix_open_host,
    search: &raw const reovim_search_host,
    motion: &raw const reovim_insert_motion_host,
    folds: &raw const crate::fold::retired::reovim_fold_query_host,
    help_height: &raw const p_hh,
    buffer_windows: 136,
    fold_flags: &raw const fdo_flags,
    fold_quickfix: 32,
    advance: coladvance,
    display: &raw const reovim_quickfix_display_host,
};

#[unsafe(no_mangle)]
pub static reovim_quickfix_navigation_host: NavigationHost = NavigationHost {
    jumps: &raw const reovim_quickfix_jump_host,
    messages: &raw const reovim_message_core_host,
    ids: [
        91, 257, 59, 243, 104, 261, 67, 235, 62, 228, 66, 234, 101, 259, 44, 211, 86, 252, 102,
        260, 45, 212, 48, 57, 56, 52, 214, 223, 222, 219, 85, 251,
    ],
    buffer_flags: 10168,
    translate: reovim_qf_navigation_translate,
};

#[unsafe(no_mangle)]
pub static reovim_quickfix_display_host: DisplayHost = DisplayHost {
    navigation: &raw const reovim_quickfix_navigation_host,
    highlights: [
        &raw mut qfFile_hl_id,
        &raw mut qfSep_hl_id,
        &raw mut qfLine_hl_id,
    ],
    fallback: [5, 12, 58],
    redraw: &raw const must_redraw,
    screen: reovim_qf_display_screen,
};

#[unsafe(no_mangle)]
pub static reovim_quickfix_intake_host: IntakeHost = IntakeHost {
    jumps: &raw const reovim_quickfix_jump_host,
    autocmd: &raw const reovim_autocmd_dispatch_host,
    ids: [
        65, 68, 51, 233, 236, 218, 55, 69, 49, 221, 237, 217, 64, 70, 50, 232, 238, 216,
    ],
    events: [90, 89],
    errorfile: &raw const p_ef,
    encoding: &raw const p_menc,
    buffer_encoding: 10560,
    errorfile_option: 86,
    evaluate: eval_expr,
};

#[unsafe(no_mangle)]
pub static reovim_quickfix_make_host: MakeHost = MakeHost {
    intake: &raw const reovim_quickfix_intake_host,
    messages: &raw const reovim_message_core_host,
    shell: &raw const reovim_shell_controller_host,
    buffers: &raw const reovim_buffer_command_host,
    ids: [274, 248, 172, 239, 173, 240],
    quote: &raw const p_shq,
    pipe: &raw const p_sp,
    errorfile: &raw const p_mef,
    grep: &raw const p_gp,
    grepformat: &raw const p_gefm,
    local_grep: 10808,
    local_grepformat: 10800,
    start: &raw mut reovim_qf_make_start,
    offset: &raw mut reovim_qf_make_offset,
    exists: reovim_qf_make_exists,
};

#[unsafe(no_mangle)]
pub static reovim_quickfix_help_host: HelpSearchHost = HelpSearchHost {
    intake: &raw const reovim_quickfix_intake_host,
    help: &raw const reovim_help_host,
    options: &raw const reovim_option_host,
    regex: &raw const reovim_regex_boundary_host,
    ids: [178, 241],
    flags: [34, 3],
    cpo: &raw mut p_cpo,
    cpo_option: 61,
};

#[unsafe(no_mangle)]
pub static reovim_quickfix_dummy_host: DummyHost = DummyHost {
    intake: &raw const reovim_quickfix_intake_host,
    context: &raw const reovim_autocmd_context_host,
    options: &raw const reovim_option_host,
    directory: &raw const reovim_directory_host,
    cleanup: &raw const reovim_ex_cleanup_host,
    shell: &raw const reovim_shell_controller_host,
    flags: [128, 16, 5, 17, 4, 2],
    ids: [61, 225],
    swap: reovim_qf_dummy_swap,
};

#[unsafe(no_mangle)]
pub static reovim_quickfix_vimgrep_host: VimgrepHost = VimgrepHost {
    make: &raw const reovim_quickfix_make_host,
    dummy: &raw const reovim_quickfix_dummy_host,
    help: &raw const reovim_quickfix_help_host,
    search: &raw const reovim_search_state_host,
    fuzzy: &raw const crate::fuzzy::retired::reovim_fuzzy_host,
    memory: &raw const reovim_memline_host,
    folds: &raw const crate::fold::retired::reovim_fold_mutation_host,
    ids: [510, 267, 511, 268, 172, 239, 173, 240],
    flags: [4, 1, 2, 32, 16, 1, 58],
    modelines: &raw mut p_mls,
    ignorecase: &raw const p_ic,
    arguments: get_arglist_exp,
};

// All 40 non-static C entry points of the retired `quickfix.c`.

/// `int cexpr_core(const exarg_T *eap, typval_T *tv)`
///
/// # Safety
/// `eap` and `tv` obey the Neovim C contract.
#[unsafe(export_name = "cexpr_core")]
pub unsafe extern "C-unwind" fn cexpr_core(eap: *const Exarg, tv: *mut Value) -> i32 {
    unsafe { intake::reovim_qf_intake_expr_core(eap, tv, &raw const reovim_quickfix_intake_host) }
}

/// `void copy_loclist_stack(win_T *from, win_T *to)`
///
/// # Safety
/// `from` and `to` are live windows.
#[unsafe(export_name = "copy_loclist_stack")]
pub unsafe extern "C" fn copy_loclist_stack(from: *mut c_void, to: *mut c_void) {
    unsafe { control::reovim_qf_copy_stack(from, to, &raw const reovim_quickfix_control_host) }
}

/// `const char *did_set_quickfixtextfunc(optset_T *args)`
///
/// # Safety
/// `args` obeys the option callback contract.
#[unsafe(export_name = "did_set_quickfixtextfunc")]
pub unsafe extern "C" fn did_set_quickfixtextfunc(args: *mut c_void) -> *const u8 {
    unsafe { command::reovim_qf_command_option(args, &raw const reovim_quickfix_command_host) }
}

/// `void ex_cbelow(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_cbelow")]
pub unsafe extern "C-unwind" fn ex_cbelow(eap: *mut Exarg) {
    unsafe { navigation::reovim_qf_nearby(eap, &raw const reovim_quickfix_navigation_host) }
}

/// `void ex_cbottom(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_cbottom")]
pub unsafe extern "C" fn ex_cbottom(eap: *mut Exarg) {
    unsafe { command::reovim_qf_command_bottom(eap, &raw const reovim_quickfix_command_host) }
}

/// `void ex_cbuffer(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_cbuffer")]
pub unsafe extern "C-unwind" fn ex_cbuffer(eap: *mut Exarg) {
    unsafe { intake::reovim_qf_intake_buffer(eap, &raw const reovim_quickfix_intake_host) }
}

/// `void ex_cc(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_cc")]
pub unsafe extern "C-unwind" fn ex_cc(eap: *mut Exarg) {
    unsafe { navigation::reovim_qf_select(eap, &raw const reovim_quickfix_navigation_host) }
}

/// `void ex_cclose(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_cclose")]
pub unsafe extern "C" fn ex_cclose(eap: *mut Exarg) {
    unsafe { command::reovim_qf_command_close(eap, &raw const reovim_quickfix_command_host) }
}

/// `void ex_cexpr(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_cexpr")]
pub unsafe extern "C-unwind" fn ex_cexpr(eap: *mut Exarg) {
    unsafe { intake::reovim_qf_intake_expr(eap, &raw const reovim_quickfix_intake_host) }
}

/// `void ex_cfile(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_cfile")]
pub unsafe extern "C-unwind" fn ex_cfile(eap: *mut Exarg) {
    unsafe { intake::reovim_qf_intake_file(eap, &raw const reovim_quickfix_intake_host) }
}

/// `void ex_cnext(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_cnext")]
pub unsafe extern "C-unwind" fn ex_cnext(eap: *mut Exarg) {
    unsafe { navigation::reovim_qf_next(eap, &raw const reovim_quickfix_navigation_host) }
}

/// `void ex_copen(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_copen")]
pub unsafe extern "C-unwind" fn ex_copen(eap: *mut Exarg) {
    unsafe { open::reovim_qf_open(eap, &raw const reovim_quickfix_open_host) }
}

/// `void ex_cwindow(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_cwindow")]
pub unsafe extern "C" fn ex_cwindow(eap: *mut Exarg) {
    unsafe { command::reovim_qf_command_window(eap, &raw const reovim_quickfix_command_host) }
}

/// `void ex_helpgrep(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_helpgrep")]
pub unsafe extern "C-unwind" fn ex_helpgrep(eap: *mut Exarg) {
    unsafe { help::reovim_qf_help(eap, &raw const reovim_quickfix_help_host) }
}

/// `void ex_make(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_make")]
pub unsafe extern "C-unwind" fn ex_make(eap: *mut Exarg) {
    unsafe { make::reovim_qf_make(eap, &raw const reovim_quickfix_make_host) }
}

/// `void ex_vimgrep(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_vimgrep")]
pub unsafe extern "C-unwind" fn ex_vimgrep(eap: *mut Exarg) {
    unsafe { vimgrep::reovim_qf_vimgrep(eap, &raw const reovim_quickfix_vimgrep_host) }
}

/// `void f_getloclist(typval_T *argvars, typval_T *rettv, EvalFuncData fptr)`
///
/// # Safety
/// `argvars` and `rettv` obey the Vimscript builtin contract.
#[unsafe(export_name = "f_getloclist")]
pub unsafe extern "C" fn f_getloclist(argvars: *mut Value, rettv: *mut Value, _fptr: EvalFuncData) {
    unsafe {
        command::reovim_qf_command_get_location(
            argvars,
            rettv,
            &raw const reovim_quickfix_command_host,
        )
    }
}

/// `void f_getqflist(typval_T *argvars, typval_T *rettv, EvalFuncData fptr)`
///
/// # Safety
/// `argvars` and `rettv` obey the Vimscript builtin contract.
#[unsafe(export_name = "f_getqflist")]
pub unsafe extern "C" fn f_getqflist(argvars: *mut Value, rettv: *mut Value, _fptr: EvalFuncData) {
    unsafe {
        command::reovim_qf_command_get_quick(
            argvars,
            rettv,
            &raw const reovim_quickfix_command_host,
        )
    }
}

/// `void f_setloclist(typval_T *argvars, typval_T *rettv, EvalFuncData fptr)`
///
/// # Safety
/// `argvars` and `rettv` obey the Vimscript builtin contract.
#[unsafe(export_name = "f_setloclist")]
pub unsafe extern "C" fn f_setloclist(argvars: *mut Value, rettv: *mut Value, _fptr: EvalFuncData) {
    unsafe {
        command::reovim_qf_command_set_location(
            argvars,
            rettv,
            &raw const reovim_quickfix_command_host,
        )
    }
}

/// `void f_setqflist(typval_T *argvars, typval_T *rettv, EvalFuncData fptr)`
///
/// # Safety
/// `argvars` and `rettv` obey the Vimscript builtin contract.
#[unsafe(export_name = "f_setqflist")]
pub unsafe extern "C" fn f_setqflist(argvars: *mut Value, rettv: *mut Value, _fptr: EvalFuncData) {
    unsafe {
        command::reovim_qf_command_set_quick(
            argvars,
            rettv,
            &raw const reovim_quickfix_command_host,
        )
    }
}

/// `int grep_internal(cmdidx_T cmdidx)`
///
/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "grep_internal")]
pub unsafe extern "C-unwind" fn grep_internal(cmdidx: i32) -> i32 {
    unsafe { make::reovim_qf_make_internal(cmdidx, &raw const reovim_quickfix_make_host) }
}

/// `void ll_resize_stack(win_T *wp, int n)`
///
/// # Safety
/// `wp` is a live window.
#[unsafe(export_name = "ll_resize_stack")]
pub unsafe extern "C" fn ll_resize_stack(wp: *mut c_void, n: i32) {
    unsafe {
        window_state::reovim_qf_resize_location(wp, n, &raw const reovim_quickfix_lifecycle_host)
    }
}

/// `void qf_age(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "qf_age")]
pub unsafe extern "C-unwind" fn qf_age(eap: *mut Exarg) {
    unsafe { navigation::reovim_qf_age(eap, &raw const reovim_quickfix_navigation_host) }
}

/// `linenr_T qf_current_entry(win_T *wp)`
///
/// # Safety
/// `wp` is a live window or null.
#[unsafe(export_name = "qf_current_entry")]
pub unsafe extern "C" fn qf_current_entry(wp: *mut c_void) -> i32 {
    unsafe { window_state::reovim_qf_current(wp, &raw const reovim_quickfix_control_host) }
}

/// `void qf_free_all(win_T *wp)`
///
/// # Safety
/// `wp` is a live window or null.
#[unsafe(export_name = "qf_free_all")]
pub unsafe extern "C" fn qf_free_all(wp: *mut c_void) {
    unsafe { super::reovim_qf_free_all(wp, &raw const reovim_quickfix_host) }
}

/// `size_t qf_get_cur_idx(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "qf_get_cur_idx")]
pub unsafe extern "C" fn qf_get_cur_idx(eap: *mut Exarg) -> usize {
    unsafe { command::reovim_qf_command_index(eap, &raw const reovim_quickfix_command_host) }
}

/// `int qf_get_cur_valid_idx(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "qf_get_cur_valid_idx")]
pub unsafe extern "C" fn qf_get_cur_valid_idx(eap: *mut Exarg) -> i32 {
    unsafe { command::reovim_qf_command_valid_index(eap, &raw const reovim_quickfix_command_host) }
}

/// `size_t qf_get_size(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "qf_get_size")]
pub unsafe extern "C" fn qf_get_size(eap: *mut Exarg) -> usize {
    unsafe { command::reovim_qf_command_size(eap, &raw const reovim_quickfix_command_host) }
}

/// `size_t qf_get_valid_size(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "qf_get_valid_size")]
pub unsafe extern "C" fn qf_get_valid_size(eap: *mut Exarg) -> usize {
    unsafe { command::reovim_qf_command_valid_size(eap, &raw const reovim_quickfix_command_host) }
}

/// `void qf_history(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "qf_history")]
pub unsafe extern "C-unwind" fn qf_history(eap: *mut Exarg) {
    unsafe { navigation::reovim_qf_history(eap, &raw const reovim_quickfix_navigation_host) }
}

/// `int qf_init(win_T *wp, const char *efile, char *errorformat, int newlist, const char *qf_title, char *enc)`
///
/// # Safety
/// Arguments obey the Neovim C contract.
#[unsafe(export_name = "qf_init")]
pub unsafe extern "C" fn qf_init(
    wp: *mut c_void,
    efile: *const u8,
    errorformat: *mut u8,
    newlist: i32,
    qf_title: *const u8,
    enc: *mut u8,
) -> i32 {
    unsafe {
        command::reovim_qf_command_initialize(
            wp,
            efile,
            errorformat,
            newlist,
            qf_title,
            enc,
            &raw const reovim_quickfix_command_host,
        )
    }
}

/// `void qf_init_stack(void)`
///
/// # Safety
/// Runs once during editor startup.
#[unsafe(export_name = "qf_init_stack")]
pub unsafe extern "C" fn qf_init_stack() {
    unsafe { super::reovim_qf_init_stack(p_chi as i32, &raw const reovim_quickfix_host) }
}

/// `void qf_jump(qf_info_T *qi, int dir, int errornr, int forceit)`
///
/// # Safety
/// `qi` is a live quickfix stack or null.
#[unsafe(export_name = "qf_jump")]
pub unsafe extern "C-unwind" fn qf_jump(qi: *mut Stack, dir: i32, errornr: i32, forceit: i32) {
    unsafe {
        jump::reovim_qf_jump(
            qi,
            dir,
            errornr,
            forceit,
            &raw const reovim_quickfix_jump_host,
        )
    }
}

/// `void qf_list(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "qf_list")]
pub unsafe extern "C-unwind" fn qf_list(eap: *mut Exarg) {
    unsafe { display::reovim_qf_display_list(eap, &raw const reovim_quickfix_display_host) }
}

/// `bool qf_mark_adjust(buf_T *buf, win_T *wp, linenr_T line1, linenr_T line2, linenr_T amount, linenr_T amount_after)`
///
/// # Safety
/// `buf` and `wp` obey the Neovim mark-adjust contract.
#[unsafe(export_name = "qf_mark_adjust")]
pub unsafe extern "C" fn qf_mark_adjust(
    buf: *mut c_void,
    wp: *mut c_void,
    line1: i32,
    line2: i32,
    amount: i32,
    amount_after: i32,
) -> bool {
    unsafe {
        window_state::reovim_qf_adjust(
            buf,
            wp,
            line1,
            line2,
            amount,
            amount_after,
            &raw const reovim_quickfix_control_host,
        )
    }
}

/// `void qf_resize_stack(int n)`
///
/// # Safety
/// Runs on the editor thread after `qf_init_stack`.
#[unsafe(export_name = "qf_resize_stack")]
pub unsafe extern "C" fn qf_resize_stack(n: i32) {
    unsafe { super::reovim_qf_resize_global(n, &raw const reovim_quickfix_host) }
}

/// `int qf_stack_get_bufnr(void)`
///
/// # Safety
/// Runs on the editor thread after `qf_init_stack`.
#[unsafe(export_name = "qf_stack_get_bufnr")]
pub unsafe extern "C" fn qf_stack_get_bufnr() -> i32 {
    unsafe { super::reovim_qf_stack_buffer(&raw const reovim_quickfix_host) }
}

/// `void qf_view_result(bool split)`
///
/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "qf_view_result")]
pub unsafe extern "C-unwind" fn qf_view_result(split: bool) {
    unsafe { navigation::reovim_qf_view(split, &raw const reovim_quickfix_navigation_host) }
}

/// `int set_errorlist(win_T *wp, list_T *list, int action, char *title, dict_T *what)`
///
/// # Safety
/// Arguments obey the Neovim C contract.
#[unsafe(export_name = "set_errorlist")]
pub unsafe extern "C" fn set_errorlist(
    wp: *mut c_void,
    list: *mut Values,
    action: i32,
    title: *mut u8,
    what: *mut Dict,
) -> i32 {
    unsafe {
        lifecycle::reovim_qf_set_errors(
            wp,
            list,
            action,
            title,
            what,
            &raw const reovim_quickfix_lifecycle_host,
        )
    }
}

/// `bool set_ref_in_quickfix(int copyID)`
///
/// # Safety
/// Runs during Vimscript garbage collection.
#[unsafe(export_name = "set_ref_in_quickfix")]
pub unsafe extern "C" fn set_ref_in_quickfix(copy_id: i32) -> bool {
    unsafe { lifecycle::reovim_qf_mark(copy_id, &raw const reovim_quickfix_lifecycle_host) }
}
