//! Link-time downcalls from L1 (`reovim-state`) to L2 (`reovim-storage` non-storage modules).
//!
//! Per R1b: direct link-time `extern "C-unwind"` symbols (inlined under fat LTO, hidden from
//! final binary dynamic exports by `_reovim_*` / `reovim_*` unexport lists). Zero runtime hook
//! tables. Every declaration is type-checked at compile time in `crate::upcall_checks_l2`.

use crate::garray::GArray;
use crate::highlight::HlAttrs;
use crate::value::List;
use crate::value::abi_types::Exarg;
use core::ffi::{c_char, c_void};

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    // --- fileio ---
    pub fn reovim_upcall_l2_fileio_forward_slash(name: *mut u8);
    pub fn reovim_upcall_l2_check_timestamps(focus: i32) -> i32;
    pub fn reovim_upcall_l2_file_pat_to_reg_pat(
        pat: *const u8,
        pat_end: *const u8,
        allow_dirs: *mut u8,
        no_bslash: i32,
    ) -> *mut u8;
    pub fn reovim_upcall_l2_match_file_pat(
        pattern: *mut u8,
        prog: *mut *mut c_void,
        fname: *mut u8,
        sfname: *mut u8,
        tail: *mut u8,
        allow_dirs: i32,
    ) -> bool;
    pub fn reovim_upcall_l2_match_file_pat_list(
        list: *mut u8,
        short: *mut u8,
        full: *mut u8,
        scratch: *mut u8,
        cap: usize,
    ) -> bool;
    pub fn reovim_upcall_l2_shorten_fnames(force: i32);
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
    pub fn reovim_upcall_l2_time_differs(
        file_info: *const c_void,
        mtime: i64,
        mtime_ns: i64,
    ) -> bool;
    pub fn reovim_upcall_l2_buf_check_timestamp(buf: *mut c_void) -> i32;
    pub fn reovim_upcall_l2_prep_exarg(eap: *mut Exarg, buf: *const c_void);
    pub fn reovim_upcall_l2_filemess(buf: *mut c_void, name: *const u8, s: *const u8);
    pub fn reovim_upcall_l2_need_conversion(fenc: *const u8) -> bool;
    pub fn reovim_upcall_l2_add_quoted_fname(
        ret_buf: *mut u8,
        buf_len: usize,
        buf: *const c_void,
        fname: *const u8,
    );
    pub fn reovim_upcall_l2_msg_add_lines(insert_space: i32, lnum: i32, nchars: i64);
    pub fn reovim_upcall_l2_buf_store_file_info(buf: *mut c_void, file_info: *const c_void);
    pub fn reovim_upcall_l2_get_fio_flags(name: *const u8) -> i32;
    pub fn reovim_upcall_l2_modname(fname: *const u8, ext: *const u8, prepend_dot: bool)
    -> *mut u8;
    pub fn reovim_upcall_l2_msg_add_fileformat(eol_type: i32) -> bool;
    pub fn reovim_upcall_l2_set_rw_fname(fname: *const u8, sfname: *const u8) -> i32;
    pub fn reovim_upcall_l2_vim_rename(from: *const u8, to: *const u8) -> i32;
    pub fn reovim_upcall_l2_vim_tempname() -> *mut u8;

    // --- diff ---
    pub fn reovim_upcall_l2_diff_mode_buf(buffer: *mut c_void) -> bool;
    pub fn reovim_upcall_l2_diff_buf_add(buffer: *mut c_void) -> bool;
    pub fn reovim_upcall_l2_diff_buf_delete(buffer: *mut c_void, redraw: *mut bool, valid: i32);
    pub fn reovim_upcall_l2_diff_buf_adjust(win: *mut c_void);
    pub fn reovim_upcall_l2_diffanchors_changed(buflocal: bool) -> i32;
    pub fn reovim_upcall_l2_diffopt_changed() -> i32;
    pub fn reovim_upcall_l2_diffopt_horizontal() -> bool;
    pub fn reovim_upcall_l2_diffopt_closeoff() -> bool;
    pub fn reovim_upcall_l2_diffopt_hiddenoff() -> bool;
    pub fn reovim_upcall_l2_diff_clear(tp: *mut c_void);
    pub fn reovim_upcall_l2_diff_win_options(wp: *mut c_void, addbuf: bool);

    // --- fold ---
    pub fn reovim_upcall_l2_fold_method_expr(w: *mut c_void) -> bool;
    pub fn reovim_upcall_l2_fold_method_indent(w: *mut c_void) -> bool;
    pub fn reovim_upcall_l2_fold_method_marker(w: *mut c_void) -> bool;
    pub fn reovim_upcall_l2_fold_method_diff(w: *mut c_void) -> bool;
    pub fn reovim_upcall_l2_fold_method_syntax(w: *mut c_void) -> bool;
    pub fn reovim_upcall_l2_fold_update_all(w: *mut c_void);
    pub fn reovim_upcall_l2_fold_new_level();
    pub fn reovim_upcall_l2_fold_deepest_window(w: *mut c_void) -> i32;
    pub fn reovim_upcall_l2_fold_delete_tree(b: *mut c_void, folds: *mut GArray);
    pub fn reovim_upcall_l2_fold_copy_state(old: *mut c_void, new: *mut c_void);
    pub fn reovim_upcall_l2_fold_init(w: *mut c_void);
    pub fn reovim_upcall_l2_fold_clear(w: *mut c_void);
    pub fn reovim_upcall_l2_fold_clone(source: *mut GArray, target: *mut GArray);
    pub fn reovim_upcall_l2_has_folding(
        w: *mut c_void,
        line: i32,
        first: *mut i32,
        last: *mut i32,
    ) -> bool;

    // --- highlight & highlight_group ---
    pub fn reovim_upcall_l2_hl_combine_attr(low: i32, high: i32) -> i32;
    pub fn reovim_upcall_l2_hl_invalidate_blends();
    pub fn reovim_upcall_l2_ns_hl_def(
        ns_id: i32,
        hl_id: i32,
        attrs: HlAttrs,
        link_id: i32,
        dict: *mut c_void,
    );
    pub fn reovim_upcall_l2_dump_hl_inspect_stats();
    pub fn reovim_upcall_l2_init_highlight(both: bool, reset: bool);
    pub fn reovim_upcall_l2_highlight_changed();
    pub fn reovim_upcall_l2_syn_check_group(name: *const u8, len: usize) -> i32;
    pub fn reovim_upcall_l2_group_syn_id2attr(id: i32) -> i32;
    pub fn reovim_upcall_l2_get_highlight_name(xp: *mut c_void, idx: i32) -> *mut u8;

    // --- decoration, extmark, signs, shada ---
    pub fn reovim_upcall_l2_bump_decor_provider_hl_valid(namespace: i32);
    pub fn reovim_upcall_l2_decor_conceal_line(
        window: *mut c_void,
        row: i32,
        check_cursor: bool,
    ) -> bool;
    pub fn reovim_upcall_l2_clear_virttext(text: *mut c_void);
    pub fn reovim_upcall_l2_extmark_free_all(buf: *mut c_void);
    pub fn reovim_upcall_l2_extmark_clear(
        buf: *mut c_void,
        ns_id: u32,
        l_row: i32,
        l_col: i32,
        u_row: i32,
        u_col: i32,
    ) -> bool;
    pub fn reovim_upcall_l2_extmark_splice_cols(
        buf: *mut c_void,
        start_row: i32,
        start_col: i32,
        old_col: i32,
        new_col: i32,
        undo: i32,
    );
    pub fn reovim_upcall_l2_sign_set_context_in_sign_cmd(xp: *mut c_void, arg: *mut u8);
    pub fn reovim_upcall_l2_buf_has_signs(buf: *mut c_void) -> bool;
    pub fn reovim_upcall_l2_get_buffer_signs(buf: *mut c_void) -> *mut List;
    pub fn reovim_upcall_l2_get_shada_parameter(kind: i32) -> i32;
    pub fn reovim_upcall_l2_shada_write_file(path: *const c_char, nomerge: bool) -> i32;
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
        reovim_upcall_l2_fold_update_all(*mut c_void);
        reovim_upcall_l2_has_folding(*mut c_void, i32, *mut i32, *mut i32) -> bool;
    }
}
