//! Thin facade over `reovim_text::regex_engine`, retaining `upcall_exports`
//! and typed `*mut Value` / `*mut List` wrappers.
pub mod upcall_exports;

pub use reovim_text::regex_engine::*;

/// # Safety
/// Typed wrapper forwarding to `reovim_text::regex_engine::reovim_reg_submatch_list_raw`.
pub unsafe extern "C" fn reovim_reg_submatch_list(
    no: i32,
    host: *const RegexHost,
) -> *mut crate::value::List {
    // SAFETY: `reovim_reg_submatch_list_raw` returns a `List` allocated via `tv_list_alloc`.
    unsafe { reovim_text::regex_engine::reovim_reg_submatch_list_raw(no, host).cast() }
}

/// # Safety
/// Typed wrapper forwarding to `reovim_text::regex_engine::entry_reg_submatch_list_raw`.
pub unsafe extern "C" fn entry_reg_submatch_list(no: i32) -> *mut crate::value::List {
    // SAFETY: `entry_reg_submatch_list_raw` returns a `List` allocated via `tv_list_alloc`.
    unsafe { reovim_text::regex_engine::entry_reg_submatch_list_raw(no).cast() }
}

/// # Safety
/// Typed wrapper forwarding to `reovim_text::regex_engine::reovim_vim_regsub_raw`.
pub unsafe extern "C" fn reovim_vim_regsub(
    rmp: *mut Match,
    source: *mut u8,
    expr: *mut crate::value::Value,
    dest: *mut u8,
    destlen: i32,
    flags: i32,
    host: *const RegexHost,
) -> i32 {
    // SAFETY: `expr` is forwarded opaquely to `reovim_upcall_l3_regex_sub_eval_expr`.
    unsafe {
        reovim_text::regex_engine::reovim_vim_regsub_raw(
            rmp,
            source,
            expr.cast(),
            dest,
            destlen,
            flags,
            host,
        )
    }
}

/// # Safety
/// Typed wrapper forwarding to `reovim_text::regex_engine::entry_vim_regsub_raw`.
pub unsafe extern "C" fn entry_vim_regsub(
    rmp: *mut Match,
    source: *mut u8,
    expr: *mut crate::value::Value,
    dest: *mut u8,
    destlen: i32,
    flags: i32,
) -> i32 {
    // SAFETY: `expr` is forwarded opaquely to `reovim_upcall_l3_regex_sub_eval_expr`.
    unsafe {
        reovim_text::regex_engine::entry_vim_regsub_raw(
            rmp,
            source,
            expr.cast(),
            dest,
            destlen,
            flags,
        )
    }
}
