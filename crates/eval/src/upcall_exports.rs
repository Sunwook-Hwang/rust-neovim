//! L4 link-time downcall shims defined in `reovim-eval` (decls in `reovim_state::upcalls_l4_eval`).
type N = i32;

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
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_has_nvim_version(version: &[u8]) -> bool {
    crate::version::retired::has_nvim_version(version)
}
#[unsafe(export_name = "reovim_upcall_l4e_has_vim_patch")]
pub extern "C-unwind" fn reovim_upcall_l4e_has_vim_patch(n: N, major_minor_version: N) -> bool {
    crate::version::retired::has_vim_patch(n, major_minor_version)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_list_in_columns(items: &[&core::ffi::CStr], current: N) {
    crate::version::retired::list_in_columns(items, current);
}
