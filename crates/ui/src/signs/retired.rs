//! Retired `sign.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state
//! (`sign_map`, `sign_ns`, `expand_what`, the message/error text tables, the number
//! scratch buffer) and the `reovim_sign_host` table now live here. Every scalar is the
//! value of the original C initializer and every pointer names the same object or
//! function (checked by `tests/misc_retired_sign_verify.py`).
#![allow(non_upper_case_globals)]
use super::{Definition, builtins, commands};
use crate::value::{List, Value};
use core::ffi::c_void;

pub(super) use crate::fold::retired::entry_foldOpenCursor as foldOpenCursor;

/// `reovim_sign_error_texts` (the `N_()` markers are no-ops).
pub(super) static ERROR_TEXTS: [&core::ffi::CStr; 14] = [
    c"E239: Invalid sign text: %s",
    c"E155: Unknown sign: %s",
    reovim_base::errors::E_DICTREQ,
    c"E885: Not possible to change sign %s",
    reovim_base::errors::E_INVARG,
    reovim_base::errors::E_LISTREQ,
    c"E934: Cannot jump to a buffer that does not have a name",
    c"E159: Missing sign number",
    reovim_base::errors::E_ARGREQ,
    reovim_base::errors::E_INVARG2,
    reovim_base::errors::E_TRAILING_ARG,
    reovim_base::errors::E_INVALID_BUFFER_NAME_STR,
    c"E160: Unknown sign command: %s",
    c"E156: Missing sign name",
];

// C entry points of the retired `sign.c`, calling the Rust controllers directly.
macro_rules! entry {
    (raw $c:literal,$name:ident,($($arg:ident:$ty:ty),*)$(->$ret:ty)?,$body:expr)=>{
        /// # Safety
        /// Retains the C entry point of the retired `sign.c`; Native editor state is live.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)$(->$ret)? {
            $body
        }
    };
    ($c:literal,$name:ident,($($arg:ident:$ty:ty),*)$(->$ret:ty)?,$body:expr)=>{
        /// # Safety
        /// Retains the C entry point of the retired `sign.c`; Native editor state is live.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)$(->$ret)? {
            // SAFETY: C caller satisfies the `sign.c` entry-point contract on the main editor thread.
            unsafe { $body }
        }
    };
}
entry!(raw "buf_has_signs",buf_has_signs,(buf:*mut c_void)->bool,reovim_state::typed_refs::BufferRef::from_raw(buf).is_some_and(super::buf_has_signs));
entry!("describe_sign_text",describe_sign_text,(buf:*mut u8,sign_text:*mut u32)->usize,super::describe_sign_text(buf,sign_text));
entry!("init_sign_text",init_sign_text,(sp:*mut Definition,sign_text:*mut u32,text:*mut u8)->i32,super::init_sign_text(sp,sign_text,text));
entry!(raw "get_buffer_signs",get_buffer_signs,(buf:*mut c_void)->*mut List,reovim_state::typed_refs::BufferRef::from_raw(buf).map_or(core::ptr::null_mut(),super::get_buffer_signs));
entry!("set_context_in_sign_cmd",set_context_in_sign_cmd,(xp:*mut c_void,arg:*mut u8),commands::set_context_in_sign_cmd(xp,arg));
