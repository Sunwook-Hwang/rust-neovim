//! Link-time downcalls from L1 (`reovim-state`) to L2 (`reovim-storage` non-storage modules).
//!
//! Per R1b: direct link-time `extern "C-unwind"` symbols (inlined under fat LTO, hidden from
//! final binary dynamic exports by `_reovim_*` / `reovim_*` unexport lists). Zero runtime hook
//! tables. Every declaration is type-checked at compile time in `crate::upcall_checks_l2`.

use crate::garray::GArray;
use crate::value::List;
use crate::value::abi_types::Exarg;
use core::ffi::{c_char, c_void};
use reovim_base::typed_refs::{LiveBuffer, LiveWindow, LiveWindowMut};

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    // --- fileio ---
    pub safe fn reovim_upcall_l2_check_timestamps(focus: i32) -> i32;
    pub fn reovim_upcall_l2_file_pat_to_reg_pat(
        pat: *const u8,
        pat_end: *const u8,
        allow_dirs: *mut u8,
        no_bslash: i32,
    ) -> *mut u8;
    pub fn reovim_upcall_l2_match_file_pat_list(
        list: *mut u8,
        short: *mut u8,
        full: *mut u8,
        scratch: *mut u8,
        cap: usize,
    ) -> bool;
    pub safe fn reovim_upcall_l2_shorten_fnames(force: i32);
    pub fn reovim_upcall_l2_time_differs(
        file_info: *const c_void,
        mtime: i64,
        mtime_ns: i64,
    ) -> bool;
    pub safe fn reovim_upcall_l2_buf_check_timestamp(buf: *mut c_void) -> i32;
    pub fn reovim_upcall_l2_filemess(buf: *mut c_void, name: *const u8, s: *const u8);
    pub fn reovim_upcall_l2_need_conversion(fenc: *const u8) -> bool;
    pub fn reovim_upcall_l2_add_quoted_fname(
        ret_buf: *mut u8,
        buf_len: usize,
        buf: *const c_void,
        fname: *const u8,
    );
    pub safe fn reovim_upcall_l2_msg_add_lines(insert_space: i32, lnum: i32, nchars: i64);
    pub fn reovim_upcall_l2_buf_store_file_info(buf: *mut c_void, file_info: *const c_void);
    pub fn reovim_upcall_l2_get_fio_flags(name: *const u8) -> i32;
    pub fn reovim_upcall_l2_modname(fname: *const u8, ext: *const u8, prepend_dot: bool)
    -> *mut u8;
    pub safe fn reovim_upcall_l2_msg_add_fileformat(eol_type: i32) -> bool;
    pub fn reovim_upcall_l2_set_rw_fname(fname: *const u8, sfname: *const u8) -> i32;
    pub fn reovim_upcall_l2_vim_rename(from: *const u8, to: *const u8) -> i32;
    pub fn reovim_upcall_l2_vim_tempname() -> *mut u8;

    // --- diff ---
    pub safe fn reovim_upcall_l2_diff_mode_buf(
        buffer: reovim_base::typed_refs::LiveBuffer<'_>,
    ) -> bool;
    pub safe fn reovim_upcall_l2_diff_buf_delete(buffer: LiveBuffer<'_>, valid: i32);
    pub safe fn reovim_upcall_l2_diff_buf_adjust(window: LiveWindow<'_>);
    pub safe fn reovim_upcall_l2_diffanchors_changed(buflocal: bool) -> i32;
    pub safe fn reovim_upcall_l2_diffopt_changed() -> i32;
    pub safe fn reovim_upcall_l2_diffopt_horizontal() -> bool;
    pub safe fn reovim_upcall_l2_diffopt_closeoff() -> bool;
    pub safe fn reovim_upcall_l2_diffopt_hiddenoff() -> bool;

    // --- fold ---
    pub safe fn reovim_upcall_l2_fold_method_expr(window: LiveWindow<'_>) -> bool;
    pub safe fn reovim_upcall_l2_fold_method_indent(window: LiveWindow<'_>) -> bool;
    pub safe fn reovim_upcall_l2_fold_method_marker(window: LiveWindow<'_>) -> bool;
    pub safe fn reovim_upcall_l2_fold_method_diff(window: LiveWindow<'_>) -> bool;
    pub safe fn reovim_upcall_l2_fold_method_syntax(window: LiveWindow<'_>) -> bool;
    pub safe fn reovim_upcall_l2_fold_update_all(window: &mut LiveWindowMut<'_>);
    pub safe fn reovim_upcall_l2_fold_new_level();
    pub fn reovim_upcall_l2_fold_deepest_window(w: *mut c_void) -> i32;
    pub fn reovim_upcall_l2_fold_delete_tree(b: *mut c_void, folds: *mut GArray);
    pub fn reovim_upcall_l2_fold_copy_state(old: *mut c_void, new: *mut c_void);
    pub fn reovim_upcall_l2_fold_init(w: *mut c_void);
    pub fn reovim_upcall_l2_fold_clear(w: *mut c_void);
    pub fn reovim_upcall_l2_fold_clone(source: *mut GArray, target: *mut GArray);

    // --- highlight & highlight_group ---
    pub safe fn reovim_upcall_l2_hl_invalidate_blends();
    /// Links `group` to `target` in the highlight namespace of a window.
    pub safe fn reovim_upcall_l2_ns_link_group(namespace: i32, group: i32, target: i32);
    pub safe fn reovim_upcall_l2_dump_hl_inspect_stats();

    // --- decoration, extmark, signs, shada ---
    pub safe fn reovim_upcall_l2_bump_decor_provider_hl_valid(namespace: i32);
    pub fn reovim_upcall_l2_extmark_free_all(buf: *mut c_void);
    pub fn reovim_upcall_l2_extmark_clear(
        buf: *mut c_void,
        ns_id: u32,
        l_row: i32,
        l_col: i32,
        u_row: i32,
        u_col: i32,
    ) -> bool;
    pub fn reovim_upcall_l2_buf_has_signs(buf: *mut c_void) -> bool;
    pub safe fn reovim_upcall_l2_get_shada_parameter(kind: i32) -> i32;
    pub fn reovim_upcall_l2_shada_write_file(path: *const c_char, nomerge: bool) -> i32;
}
// A `List` is a Rust type without a fixed layout and the argument of `:sign` is lent, so the Rust
// ABI is used.
unsafe extern "Rust" {
    pub fn reovim_upcall_l2_readfile(
        fname: *mut u8,
        sfname: *mut u8,
        from: i32,
        skip: i32,
        count: i32,
        eap: *mut Exarg,
        flags: i32,
        silent: bool,
    ) -> i32;
    /// Fills `command` with the format, encoding and other ways to read a file again as `buffer`.
    pub safe fn reovim_upcall_l2_prep_exarg(
        command: &mut Exarg,
        buffer: reovim_base::typed_refs::LiveBuffer<'_>,
    );
    pub fn reovim_upcall_l2_get_buffer_signs(buf: *mut c_void) -> *mut List;
    /// Sets what the argument of `:sign` completes to.
    pub safe fn reovim_upcall_l2_sign_set_context_in_sign_cmd(
        xp: &reovim_base::expand::Expand,
        argument: &core::ffi::CStr,
    );
}

/// Link stubs for `cargo test -p reovim-state`: these downcalls are defined in sibling crates.
#[cfg(test)]
mod link_test_stubs_split {
    #[allow(unused_imports)]
    use super::*;
    crate::upcall_link_test_stubs! {
        reovim_upcall_l2_fold_clear(*mut c_void);
        reovim_upcall_l2_fold_clone(*mut GArray, *mut GArray);
        reovim_upcall_l2_fold_delete_tree(*mut c_void, *mut GArray);
        reovim_upcall_l2_fold_update_all(&mut LiveWindowMut<'_>);
    }
}
