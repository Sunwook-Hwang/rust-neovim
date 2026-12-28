//! Link-time downcalls from L1 (`reovim-state`) to L2 (`reovim-storage` non-storage modules).
//!
//! Per R1b: direct link-time `extern "C-unwind"` symbols (inlined under fat LTO, hidden from
//! final binary dynamic exports by `_reovim_*` / `reovim_*` unexport lists). Zero runtime hook
//! tables. Every declaration is type-checked at compile time in `crate::upcall_checks_l2`.

use crate::value::abi_types::{Exarg, LinesToRead};
use core::ffi::{CStr, c_void};
use reovim_base::typed_refs::{LiveBuffer, LiveWindow, LiveWindowMut};

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    // --- fileio ---
    pub safe fn reovim_upcall_l2_check_timestamps(focus: i32) -> i32;
    pub safe fn reovim_upcall_l2_shorten_fnames(force: i32);
    pub fn reovim_upcall_l2_time_differs(
        file_info: *const c_void,
        mtime: i64,
        mtime_ns: i64,
    ) -> bool;
    pub safe fn reovim_upcall_l2_buf_check_timestamp(buf: *mut c_void) -> i32;
    pub fn reovim_upcall_l2_buf_store_file_info(buf: *mut c_void, file_info: *const c_void);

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
    pub safe fn reovim_upcall_l2_fold_deepest_window(window: LiveWindow<'_>) -> i32;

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
    pub safe fn reovim_upcall_l2_get_shada_parameter(kind: i32) -> i32;
}
// A `List` is a Rust type without a fixed layout and the argument of `:sign` is lent, so the Rust
// ABI is used.
unsafe extern "Rust" {
    pub safe fn reovim_upcall_l2_shada_write_file(path: Option<&CStr>, nomerge: bool) -> i32;
    /// Fills `command` with the format, encoding and other ways to read a file again as `buffer`.
    pub safe fn reovim_upcall_l2_prep_exarg(
        command: &mut Exarg,
        buffer: reovim_base::typed_refs::LiveBuffer<'_>,
    );
    /// Reads `lines` of a file into the current buffer; 1 when that is done.
    pub safe fn reovim_upcall_l2_readfile(
        name: Option<&CStr>,
        short: Option<&CStr>,
        lines: LinesToRead,
        command: Option<&Exarg>,
        flags: i32,
        silent: bool,
    ) -> i32;
    /// nvim's `file_pat_to_reg_pat()` without backslashes: the regular expression for a file name
    /// pattern, and whether it is for whole paths. `None` after an error message.
    pub safe fn reovim_upcall_l2_file_pat_to_reg_pat(
        pattern: &[u8],
    ) -> Option<(std::ffi::CString, bool)>;
    /// The regular expression for the file name pattern in the first `limit` bytes of `pattern`.
    pub safe fn reovim_upcall_l2_file_pattern(
        pattern: &CStr,
        limit: Option<usize>,
    ) -> Option<std::ffi::CString>;
    /// Whether an item of the option value `list` matches the file with these names.
    pub safe fn reovim_upcall_l2_match_file_list(
        list: &CStr,
        short: Option<&CStr>,
        full: Option<&CStr>,
    ) -> bool;
    /// Shows the name of a file with `text` after it.
    pub safe fn reovim_upcall_l2_filemess(
        buffer: Option<LiveBuffer<'_>>,
        name: Option<&CStr>,
        text: &CStr,
    );
    /// The name of the backup file of `name` in the directory `part` of 'backupdir'.
    pub safe fn reovim_upcall_l2_backup_name(
        part: &[u8],
        name: &CStr,
        extension: &[u8],
    ) -> Option<std::ffi::CString>;
    /// `name` with `extension` added; with `prepend` a dot goes in front of it.
    pub safe fn reovim_upcall_l2_modname(
        name: Option<&[u8]>,
        extension: &[u8],
        prepend: bool,
    ) -> Option<Vec<u8>>;
    /// Renames a file, or copies it when that is not possible; whether that is done.
    pub safe fn reovim_upcall_l2_vim_rename(from: &CStr, to: &CStr) -> bool;
    /// Gives the current buffer, which has no name, the name of the file that is read or written.
    pub safe fn reovim_upcall_l2_set_rw_fname(full: Option<&CStr>, short: Option<&CStr>) -> bool;
    /// Whether text in the encoding `name` has to be converted.
    pub safe fn reovim_upcall_l2_need_conversion(name: &CStr) -> bool;
    /// The way to convert text to the encoding `name`.
    pub safe fn reovim_upcall_l2_get_fio_flags(name: &CStr) -> i32;
    pub safe fn reovim_upcall_l2_buf_has_signs(buffer: LiveBuffer<'_>) -> bool;
    pub safe fn reovim_upcall_l2_get_buffer_signs(
        buffer: LiveBuffer<'_>,
    ) -> Option<crate::value::ListMut<'static>>;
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
        reovim_upcall_l2_fold_update_all(&mut LiveWindowMut<'_>);
    }
}
