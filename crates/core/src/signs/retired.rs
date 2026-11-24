//! Retired `sign.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state
//! (`sign_map`, `sign_ns`, `expand_what`, the message/error text tables, the number
//! scratch buffer) and the `reovim_sign_host` table now live here. Every scalar is the
//! value of the original C initializer and every pointer names the same object or
//! function (checked by `tests/misc_retired_sign_verify.py`).
#![allow(non_upper_case_globals)]
use super::{Definition, Host, builtins, commands};
use crate::{
    api::extmark::{reovim_api_create_namespace_native, reovim_api_describe_ns_native},
    command::ranges::Exarg,
    decoration::NativeVec,
    maps::Map,
    value::{List, Value},
};
use core::{ffi::c_void, mem, ptr};

unsafe extern "C" {
    static reovim_allocation_host: u8;
    static reovim_array_host: u8;
    static mut namespace_ids: Map;
    static mut decor_items: u8;
    static reovim_highlight_group_boundary_host: u8;
    static reovim_screen_host: u8;
    static reovim_option_host: u8;
    static reovim_regex_host: u8;
    static reovim_value_host: u8;
    static reovim_extmark_host: u8;
    static firstbuf: *mut c_void;
    static reovim_expression_host: u8;
    static reovim_buffer_builtin_host: u8;
    static reovim_window_host: u8;
    static reovim_cursor_host: u8;
    static reovim_insert_motion_host: u8;
    static reovim_ex_service_host: u8;
    static reovim_text_host: u8;

    static e_dictreq: u8;
    static e_invarg: u8;
    static e_listreq: u8;
    static e_argreq: u8;
    static e_invarg2: u8;
    static e_trailing_arg: u8;
    static e_invalid_buffer_name_str: u8;

    fn utf8proc_grapheme_break(a: i32, b: i32) -> bool;
    fn foldOpenCursor();
}

// File-scope state of the retired file.
/// `static PMap(cstr_t) sign_map = MAP_INIT;`
static mut SIGN_MAP: Map = unsafe { mem::zeroed() };
/// `static kvec_t(Integer) sign_ns = KV_INITIAL_VALUE;`
static mut SIGN_NS: NativeVec<i64> = NativeVec {
    size: 0,
    capacity: 0,
    items: ptr::null_mut(),
};
/// `static enum { EXP_SUBCMD, ... } expand_what;`
static mut EXPAND_WHAT: i32 = 0;
/// `static char reovim_sign_number_scratch[NUMBUFLEN];`
static mut NUMBER_SCRATCH: [u8; 65] = [0; 65];

struct Texts<const N: usize>([*const u8; N]);
// SAFETY: immutable tables of pointers to process-lifetime C strings.
unsafe impl<const N: usize> Sync for Texts<N> {}

/// `reovim_sign_error_texts` (the `N_()` markers are no-ops).
static ERROR_TEXTS: Texts<14> = Texts([
    c"E239: Invalid sign text: %s".as_ptr().cast(),
    c"E155: Unknown sign: %s".as_ptr().cast(),
    &raw const e_dictreq,
    c"E885: Not possible to change sign %s".as_ptr().cast(),
    &raw const e_invarg,
    &raw const e_listreq,
    c"E934: Cannot jump to a buffer that does not have a name"
        .as_ptr()
        .cast(),
    c"E159: Missing sign number".as_ptr().cast(),
    &raw const e_argreq,
    &raw const e_invarg2,
    &raw const e_trailing_arg,
    &raw const e_invalid_buffer_name_str,
    c"E160: Unknown sign command: %s".as_ptr().cast(),
    c"E156: Missing sign name".as_ptr().cast(),
]);
/// `reovim_sign_message_formats` (`PRIdLINENR` is `"d"`).
static MESSAGE_FORMATS: Texts<7> = Texts([
    c"\n--- Signs ---".as_ptr().cast(),
    c"Signs for %s:".as_ptr().cast(),
    c"  name=%s".as_ptr().cast(),
    c"  group=%s".as_ptr().cast(),
    c"    line=%d  id=%u%s%s  priority=%d".as_ptr().cast(),
    c" (not supported)".as_ptr().cast(),
    c"E157: Invalid sign ID: %d".as_ptr().cast(),
]);

// SAFETY: the table is immutable; its pointers name process-lifetime Native objects.
unsafe impl Sync for Host {}

/// `reovim_sign_host` of the retired `sign.c`.
#[unsafe(no_mangle)]
pub static reovim_sign_host: Host = Host {
    allocation: (&raw const reovim_allocation_host).cast(),
    arrays: (&raw const reovim_array_host).cast(),
    names: &raw mut SIGN_MAP,
    namespaces: &raw mut namespace_ids,
    items: (&raw mut decor_items).cast(),
    groups: (&raw const reovim_highlight_group_boundary_host).cast(),
    screen: (&raw const reovim_screen_host).cast(),
    options: (&raw const reovim_option_host).cast(),
    regex: (&raw const reovim_regex_host).cast(),
    values: (&raw const reovim_value_host).cast(),
    // offsetof(buf_T, b_marktree)
    buffer_tree: 12504,
    first_break: utf8proc_grapheme_break,
    error_texts: (&raw const ERROR_TEXTS).cast(),
    number_scratch: (&raw mut NUMBER_SCRATCH).cast(),
    // UPD_NOT_VALID
    redraw_invalid: 40,
    extmarks: (&raw const reovim_extmark_host).cast(),
    namespace_ids: &raw mut SIGN_NS,
    create_namespace: reovim_api_create_namespace_native,
    first_buffer: &raw const firstbuf,
    // offsetof(buf_T, b_next), offsetof(buf_T, b_ml.ml_line_count), offsetof(buf_T, b_fnum)
    buffer_next: 120,
    buffer_lines: 8,
    buffer_number: 0,
    describe_namespace: reovim_api_describe_ns_native,
    expression: (&raw const reovim_expression_host).cast(),
    builtin_buffers: (&raw const reovim_buffer_builtin_host).cast(),
    windows: (&raw const reovim_window_host).cast(),
    cursor: (&raw const reovim_cursor_host).cast(),
    motion: (&raw const reovim_insert_motion_host).cast(),
    services: (&raw const reovim_ex_service_host).cast(),
    // offsetof(buf_T, b_fname)
    buffer_name: 176,
    fold_open: foldOpenCursor,
    text: (&raw const reovim_text_host).cast(),
    expand_state: &raw mut EXPAND_WHAT,
    // offsetof(expand_T, xp_context), offsetof(expand_T, xp_pattern)
    expand_offsets: [8, 0],
    // EXPAND_SIGN, EXPAND_NOTHING, EXPAND_HIGHLIGHT, EXPAND_FILES, EXPAND_BUFFERS
    expand_contexts: [34, 0, 13, 2, 9],
    message_formats: (&raw const MESSAGE_FORMATS).cast(),
    // HLF_D
    display_highlight: 5,
};

const HOST: &Host = &reovim_sign_host;

// C entry points of the retired `sign.c`, calling the Rust controllers directly.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)$(->$ret:ty)?,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `sign.c`; Native editor state is live.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)$(->$ret)?{unsafe{$body}}
}}
entry!("buf_has_signs",buf_has_signs,(buf:*mut c_void)->bool,super::buf_has_signs(buf,HOST));
entry!("describe_sign_text",describe_sign_text,(buf:*mut u8,sign_text:*mut u32)->usize,super::describe_sign_text(buf,sign_text,HOST));
entry!("init_sign_text",init_sign_text,(sp:*mut Definition,sign_text:*mut u32,text:*mut u8)->i32,super::init_sign_text(sp,sign_text,text,HOST));
entry!("ex_sign",ex_sign,(eap:*mut Exarg),commands::ex_sign(eap,HOST));
entry!("get_buffer_signs",get_buffer_signs,(buf:*mut c_void)->*mut List,super::get_buffer_signs(buf,HOST));
entry!("free_signs", free_signs, (), super::free_signs(HOST));
entry!("get_sign_name",get_sign_name,(xp:*mut c_void,idx:i32)->*mut u8,commands::get_sign_name(xp,idx,HOST));
entry!("set_context_in_sign_cmd",set_context_in_sign_cmd,(xp:*mut c_void,arg:*mut u8),commands::set_context_in_sign_cmd(xp,arg,HOST));
// `void f_*(typval_T *argvars, typval_T *rettv, EvalFuncData fptr)`; `fptr` is unused.
entry!("f_sign_define",f_sign_define,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void),builtins::f_sign_define(argvars,rettv,HOST));
entry!("f_sign_getdefined",f_sign_getdefined,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void),builtins::f_sign_getdefined(argvars,rettv,HOST));
entry!("f_sign_getplaced",f_sign_getplaced,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void),builtins::f_sign_getplaced(argvars,rettv,HOST));
entry!("f_sign_jump",f_sign_jump,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void),builtins::f_sign_jump(argvars,rettv,HOST));
entry!("f_sign_place",f_sign_place,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void),builtins::f_sign_place(argvars,rettv,HOST));
entry!("f_sign_placelist",f_sign_placelist,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void),builtins::f_sign_placelist(argvars,rettv,HOST));
entry!("f_sign_undefine",f_sign_undefine,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void),builtins::f_sign_undefine(argvars,rettv,HOST));
entry!("f_sign_unplace",f_sign_unplace,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void),builtins::f_sign_unplace(argvars,rettv,HOST));
entry!("f_sign_unplacelist",f_sign_unplacelist,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void),builtins::f_sign_unplacelist(argvars,rettv,HOST));
