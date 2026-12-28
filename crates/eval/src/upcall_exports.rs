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

use crate::viml as vl;

#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_expression_highlights(
    line: &[u8],
    flags: N,
) -> Vec<(usize, usize, &'static core::ffi::CStr)> {
    vl::expressions::Parsed::parse(line, flags, true)
        .highlights
        .into_iter()
        .map(|span| (span.start.column, span.end, span.group))
        .collect()
}

#[unsafe(export_name = "reovim_upcall_l4e_list_version")]
pub extern "C-unwind" fn reovim_upcall_l4e_list_version() {
    crate::version::retired::list_version()
}
#[unsafe(export_name = "reovim_upcall_l4e_min_vim_version")]
pub extern "C-unwind" fn reovim_upcall_l4e_min_vim_version() -> N {
    crate::version::reovim_min_vim_version()
}
#[unsafe(export_name = "reovim_upcall_l4e_highest_patch")]
pub extern "C-unwind" fn reovim_upcall_l4e_highest_patch() -> N {
    crate::version::reovim_highest_patch()
}
#[unsafe(export_name = "reovim_upcall_l4e_has_nvim_version")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_has_nvim_version(
    version_str: *const core::ffi::c_char,
) -> bool {
    unsafe { crate::version::retired::has_nvim_version(version_str) }
}
#[unsafe(export_name = "reovim_upcall_l4e_has_vim_patch")]
pub extern "C-unwind" fn reovim_upcall_l4e_has_vim_patch(n: N, major_minor_version: N) -> bool {
    crate::version::retired::has_vim_patch(n, major_minor_version)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_list_in_columns(items: &[&core::ffi::CStr], current: N) {
    crate::version::retired::list_in_columns(items, current);
}
