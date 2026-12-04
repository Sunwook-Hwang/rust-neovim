//! L4 link-time downcall shims defined in `reovim-eval` (decls in `reovim_state::upcalls_l4_eval`).
use core::ffi::c_void;
type N = i32;
type V = *mut c_void;
type U = *const u8;
macro_rules! e {
    ($n:ident, ($($a:ident : $t:ty),* $(,)?) -> $r:ty, $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub unsafe extern "C-unwind" fn $n($($a: $t),*) -> $r {
            // SAFETY: Caller obeys target L4 ex_session ABI contract.
            unsafe { $b }
        }
    };
}
e!(reovim_upcall_l4e_put_eol, (a: V) -> N, crate::ex_session::reovim_put_eol(a));
e!(reovim_upcall_l4e_put_line, (a: V, b: U) -> N, crate::ex_session::reovim_put_line(a, b));

use crate::value::abi_types::CommandExprAst;
use crate::viml::{self as vl, expressions::retired as vler, retired as vlr};

#[unsafe(export_name = "reovim_upcall_l4e_viml_free_ast")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_viml_free_ast(a: CommandExprAst) {
    // SAFETY: Caller obeys target L4 viml ABI contract.
    unsafe {
        vler::viml_pexpr_free_ast(core::mem::transmute::<CommandExprAst, vl::expressions::Ast>(a))
    }
}
#[unsafe(export_name = "reovim_upcall_l4e_viml_parse")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_viml_parse(a: V, b: N) -> CommandExprAst {
    // SAFETY: Caller obeys target L4 viml ABI contract.
    unsafe {
        core::mem::transmute::<vl::expressions::Ast, CommandExprAst>(vler::viml_pexpr_parse(
            a.cast(),
            b,
        ))
    }
}
#[unsafe(export_name = "reovim_upcall_l4e_viml_destroy")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_viml_destroy(a: V) {
    // SAFETY: Caller obeys target L4 viml ABI contract.
    unsafe { vlr::viml_parser_destroy(a.cast()) }
}
#[unsafe(export_name = "reovim_upcall_l4e_viml_init_simple")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_viml_init_simple(a: V, b: V, c: V) {
    // SAFETY: Caller obeys target L4 viml ABI contract.
    unsafe { vl::reovim_viml_init(a.cast(), vlr::parser_simple_get_line, b, c.cast()) }
}

#[unsafe(export_name = "reovim_upcall_l4e_list_version")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_list_version() {
    unsafe { crate::version::retired::list_version() }
}
#[unsafe(export_name = "reovim_upcall_l4e_min_vim_version")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_min_vim_version() -> N {
    crate::version::reovim_min_vim_version()
}
#[unsafe(export_name = "reovim_upcall_l4e_highest_patch")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_highest_patch() -> N {
    crate::version::reovim_highest_patch()
}
#[unsafe(export_name = "reovim_upcall_l4e_has_nvim_version")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_has_nvim_version(
    version_str: *const core::ffi::c_char,
) -> bool {
    unsafe { crate::version::retired::has_nvim_version(version_str) }
}
#[unsafe(export_name = "reovim_upcall_l4e_has_vim_patch")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_has_vim_patch(
    n: N,
    major_minor_version: N,
) -> bool {
    crate::version::retired::has_vim_patch(n, major_minor_version)
}
#[unsafe(export_name = "reovim_upcall_l4e_list_in_columns")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_list_in_columns(
    items: *const *const u8,
    size: N,
    current: N,
) {
    unsafe { crate::version::retired::list_in_columns(items, size, current) }
}
