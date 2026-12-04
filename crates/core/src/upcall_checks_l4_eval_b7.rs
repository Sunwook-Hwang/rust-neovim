//! Compile-time signature checks for L4 downcalls defined in `reovim_eval::upcall_exports` (B7).
use core::ffi::c_void;
type N = i32;
type V = *mut c_void;
type U = *const u8;

macro_rules! c {
    ($n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = crate::upcalls_l4_eval::$n;
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = reovim_eval::upcall_exports::$n;
    };
}

c!(reovim_upcall_l4e_put_eol, (V) -> N);
c!(reovim_upcall_l4e_put_line, (V, U) -> N);

const _: unsafe extern "C-unwind" fn(crate::value::abi_types::CommandExprAst) =
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_viml_free_ast;
const _: unsafe extern "C-unwind" fn(crate::value::abi_types::CommandExprAst) =
    reovim_eval::upcall_exports::reovim_upcall_l4e_viml_free_ast;
const _: unsafe extern "C-unwind" fn(
    *mut core::ffi::c_void,
    i32,
) -> crate::value::abi_types::CommandExprAst =
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_viml_parse;
const _: unsafe extern "C-unwind" fn(
    *mut core::ffi::c_void,
    i32,
) -> crate::value::abi_types::CommandExprAst =
    reovim_eval::upcall_exports::reovim_upcall_l4e_viml_parse;
const _: unsafe extern "C-unwind" fn(*mut core::ffi::c_void) =
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_viml_destroy;
const _: unsafe extern "C-unwind" fn(*mut core::ffi::c_void) =
    reovim_eval::upcall_exports::reovim_upcall_l4e_viml_destroy;
const _: unsafe extern "C-unwind" fn(
    *mut core::ffi::c_void,
    *mut core::ffi::c_void,
    *mut core::ffi::c_void,
) = reovim_state::upcalls_l4_eval::reovim_upcall_l4e_viml_init_simple;
const _: unsafe extern "C-unwind" fn(
    *mut core::ffi::c_void,
    *mut core::ffi::c_void,
    *mut core::ffi::c_void,
) = reovim_eval::upcall_exports::reovim_upcall_l4e_viml_init_simple;
