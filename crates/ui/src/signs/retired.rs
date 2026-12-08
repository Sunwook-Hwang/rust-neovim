//! Retired `sign.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state
//! (`sign_map`, `sign_ns`, `expand_what`, the message/error text tables, the number
//! scratch buffer) and the `reovim_sign_host` table now live here. Every scalar is the
//! value of the original C initializer and every pointer names the same object or
//! function (checked by `tests/misc_retired_sign_verify.py`).
#![allow(non_upper_case_globals)]
use super::{Definition, builtins, commands};
pub(super) use crate::grapheme::utf8proc_grapheme_break;
pub(super) use crate::startup::globals_retired::{
    decor_items, e_argreq, e_dictreq, e_invalid_buffer_name_str, e_invarg, e_invarg2, e_listreq,
    e_trailing_arg, firstbuf,
};
use crate::{
    value::abi_types::Exarg,
    value::{List, Value},
};
use core::ffi::c_void;

pub(super) use crate::fold::retired::entry_foldOpenCursor as foldOpenCursor;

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

// C entry points of the retired `sign.c`, calling the Rust controllers directly.
macro_rules! entry {
    ($c:literal,$name:ident,($($arg:ident:$ty:ty),*)$(->$ret:ty)?,$body:expr)=>{
        /// # Safety
        /// Retains the C entry point of the retired `sign.c`; Native editor state is live.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg:$ty),*)$(->$ret)? {
            // SAFETY: C caller satisfies the `sign.c` entry-point contract on the main editor thread.
            unsafe { $body }
        }
    };
    (safe $c:literal,$name:ident,($($arg:ident:$ty:ty),*)$(->$ret:ty)?,$body:expr)=>{
        /// # Safety
        /// Retains the C entry point of the retired `sign.c`; Native editor state is live.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg:$ty),*)$(->$ret)? {
            $body
        }
    };
}
/// # Safety
/// `argvars` is a non-null `VAR_UNKNOWN`-terminated array of `Value`s from Neovim's eval ABI.
pub(crate) unsafe fn argvars_slice<'a>(argvars: *mut Value) -> &'a mut [Value] {
    let mut len = 0usize;
    // SAFETY: Caller guarantees `argvars` is terminated by `kind == 0` (`VAR_UNKNOWN`) within 20 args.
    unsafe {
        while len < 20 && (*argvars.add(len)).kind != 0 {
            len += 1;
        }
        core::slice::from_raw_parts_mut(argvars, len + 1)
    }
}

entry!("buf_has_signs",buf_has_signs,(buf:*mut c_void)->bool,super::buf_has_signs(reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)));
entry!("describe_sign_text",describe_sign_text,(buf:*mut u8,sign_text:*mut u32)->usize,super::describe_sign_text(buf,sign_text));
entry!("init_sign_text",init_sign_text,(sp:*mut Definition,sign_text:*mut u32,text:*mut u8)->i32,super::init_sign_text(sp,sign_text,text));
entry!("ex_sign",ex_sign,(eap:*mut Exarg),commands::ex_sign(&mut *eap));
entry!("get_buffer_signs",get_buffer_signs,(buf:*mut c_void)->*mut List,super::get_buffer_signs(reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)));
entry!(safe "free_signs", free_signs, (), super::free_signs());
entry!(safe "get_sign_name",get_sign_name,(xp:*mut c_void,idx:i32)->*mut u8,commands::get_sign_name(xp,idx));
entry!("set_context_in_sign_cmd",set_context_in_sign_cmd,(xp:*mut c_void,arg:*mut u8),commands::set_context_in_sign_cmd(xp,arg));
// `void f_*(typval_T *argvars, typval_T *rettv, EvalFuncData fptr)`; `fptr` is unused.
entry!("f_sign_define",f_sign_define,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void),builtins::f_sign_define(argvars_slice(argvars),&mut *rettv));
entry!("f_sign_getdefined",f_sign_getdefined,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void),builtins::f_sign_getdefined(argvars_slice(argvars),&mut *rettv));
entry!("f_sign_getplaced",f_sign_getplaced,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void),builtins::f_sign_getplaced(argvars_slice(argvars),&mut *rettv));
entry!("f_sign_jump",f_sign_jump,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void),builtins::f_sign_jump(argvars_slice(argvars),&mut *rettv));
entry!("f_sign_place",f_sign_place,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void),builtins::f_sign_place(argvars_slice(argvars),&mut *rettv));
entry!("f_sign_placelist",f_sign_placelist,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void),builtins::f_sign_placelist(argvars_slice(argvars),&mut *rettv));
entry!("f_sign_undefine",f_sign_undefine,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void),builtins::f_sign_undefine(argvars_slice(argvars),&mut *rettv));
entry!("f_sign_unplace",f_sign_unplace,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void),builtins::f_sign_unplace(argvars_slice(argvars),&mut *rettv));
entry!("f_sign_unplacelist",f_sign_unplacelist,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void),builtins::f_sign_unplacelist(argvars_slice(argvars),&mut *rettv));
