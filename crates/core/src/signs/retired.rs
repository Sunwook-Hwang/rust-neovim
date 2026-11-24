//! Retired `sign.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state
//! (`sign_map`, `sign_ns`, `expand_what`, the message/error text tables, the number
//! scratch buffer) and the `reovim_sign_host` table now live here. Every scalar is the
//! value of the original C initializer and every pointer names the same object or
//! function (checked by `tests/misc_retired_sign_verify.py`).
#![allow(non_upper_case_globals)]
use super::{Definition, Host, builtins, commands};
use crate::{
    command::ranges::Exarg,
    decoration::NativeVec,
    maps::Map,
    value::{List, Value},
};
use core::{ffi::c_void, mem, ptr};

pub(super) use crate::command::ex_docmd_retired::reovim_ex_service_host;
pub(super) use crate::cursor::retired::reovim_cursor_host;
pub(super) use crate::extmark::native::REOVIM_EXTMARK_HOST as reovim_extmark_host;
pub(super) use crate::ffi::utf8proc::utf8proc_grapheme_break;
pub(super) use crate::foundations::garray_retired::reovim_array_host;
pub(super) use crate::foundations::memory_retired::reovim_allocation_host;
pub(super) use crate::highlight_group::retired::reovim_highlight_group_boundary_host;
pub(super) use crate::input::edit::retired::reovim_insert_motion_host;
pub(super) use crate::options::retired::REOVIM_OPTION_HOST as reovim_option_host;
pub(super) use crate::regex::reovim_regex_host;
pub(super) use crate::screen::retired::reovim_screen_host;
pub(super) use crate::startup::globals_retired::{
    decor_items, e_argreq, e_dictreq, e_invalid_buffer_name_str, e_invarg, e_invarg2, e_listreq,
    e_trailing_arg, firstbuf, namespace_ids,
};
pub(super) use crate::value::expression::evaluator::buffer_builtins::buffer_builtins_funcs_retired::reovim_buffer_builtin_host;
pub(super) use crate::value::expression::evaluator::retired::hosts::reovim_expression_host;
pub(super) use crate::value::expression::text::retired::reovim_text_host;
pub(super) use crate::value::typval_retired::reovim_value_host;
pub(super) use crate::value::window::eval_retired::REOVIM_WINDOW_HOST as reovim_window_host;

#[allow(non_snake_case)]
pub(super) unsafe extern "C" fn foldOpenCursor() {
    unsafe { crate::fold::retired::entry_foldOpenCursor() }
}

// File-scope state of the retired file.
/// `static PMap(cstr_t) sign_map = MAP_INIT;`
pub(super) static mut SIGN_MAP: Map = unsafe { mem::zeroed() };
/// `static kvec_t(Integer) sign_ns = KV_INITIAL_VALUE;`
pub(super) static mut SIGN_NS: NativeVec<i64> = NativeVec {
    size: 0,
    capacity: 0,
    items: ptr::null_mut(),
};
/// `static enum { EXP_SUBCMD, ... } expand_what;`
pub(super) static mut EXPAND_WHAT: i32 = 0;
/// `static char reovim_sign_number_scratch[NUMBUFLEN];`
pub(super) static mut NUMBER_SCRATCH: [u8; 65] = [0; 65];

pub(super) struct Texts<const N: usize>([*const u8; N]);
// SAFETY: immutable tables of pointers to process-lifetime C strings.
unsafe impl<const N: usize> Sync for Texts<N> {}

/// `reovim_sign_error_texts` (the `N_()` markers are no-ops).
pub(super) static ERROR_TEXTS: Texts<14> = Texts([
    c"E239: Invalid sign text: %s".as_ptr().cast(),
    c"E155: Unknown sign: %s".as_ptr().cast(),
    (&raw const e_dictreq).cast(),
    c"E885: Not possible to change sign %s".as_ptr().cast(),
    (&raw const e_invarg).cast(),
    (&raw const e_listreq).cast(),
    c"E934: Cannot jump to a buffer that does not have a name"
        .as_ptr()
        .cast(),
    c"E159: Missing sign number".as_ptr().cast(),
    (&raw const e_argreq).cast(),
    (&raw const e_invarg2).cast(),
    (&raw const e_trailing_arg).cast(),
    (&raw const e_invalid_buffer_name_str).cast(),
    c"E160: Unknown sign command: %s".as_ptr().cast(),
    c"E156: Missing sign name".as_ptr().cast(),
]);
/// `reovim_sign_message_formats` (`PRIdLINENR` is `"d"`).
pub(super) static MESSAGE_FORMATS: Texts<7> = Texts([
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
pub static reovim_sign_host: Host = Host(0);

pub(super) const HOST: &Host = &reovim_sign_host;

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
