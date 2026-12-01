//! L2 (`reovim-storage` non-storage modules) link-time downcall shims for L1 (`upcalls_l2.rs`).

use crate::garray::GArray;
use crate::highlight::HlAttrs;
use crate::value::List;
use crate::value::abi_types::Exarg;
use core::ffi::{c_char, c_void};

macro_rules! upcall_export {
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?) -> $ret:ty, $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(unused_unsafe, clippy::too_many_arguments)]
        pub(crate) unsafe extern "C-unwind" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller obeys target L2 ABI contract; static hosts are singletons.
            unsafe { $body }
        }
    };
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?), $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(unused_unsafe, clippy::too_many_arguments)]
        pub(crate) unsafe extern "C-unwind" fn $name($($arg: $ty),*) {
            // SAFETY: Caller obeys target L2 ABI contract; static hosts are singletons.
            unsafe { $body }
        }
    };
}

// --- fileio ---
upcall_export!(reovim_upcall_l2_fileio_forward_slash, (name: *mut u8), super::names::reovim_fileio_forward_slash(name));
upcall_export!(reovim_upcall_l2_check_timestamps, (focus: i32) -> i32, super::retired::c_check_timestamps(focus));
upcall_export!(reovim_upcall_l2_file_pat_to_reg_pat, (pat: *const u8, pat_end: *const u8, allow_dirs: *mut u8, no_bslash: i32) -> *mut u8, super::retired::c_file_pat_to_reg_pat(pat, pat_end, allow_dirs, no_bslash));
upcall_export!(reovim_upcall_l2_match_file_pat, (pattern: *mut u8, prog: *mut *mut c_void, fname: *mut u8, sfname: *mut u8, tail: *mut u8, allow_dirs: i32) -> bool, super::retired::c_match_file_pat(pattern, prog, fname, sfname, tail, allow_dirs));
upcall_export!(
    reovim_upcall_l2_match_file_pat_list,
    (list: *mut u8, short: *mut u8, full: *mut u8, scratch: *mut u8, cap: usize) -> bool,
    super::retired::reovim_file_pattern_host.matches_list(list, short, full, scratch, cap)
);
upcall_export!(reovim_upcall_l2_shorten_fnames, (force: i32), super::retired::c_shorten_fnames(force));
upcall_export!(reovim_upcall_l2_readfile, (fname: *mut u8, sfname: *mut u8, from: i32, skip: i32, count: i32, eap: *mut Exarg, flags: i32, silent: bool) -> i32, super::read::readfile(fname, sfname, from, skip, count, eap, flags, silent));
upcall_export!(reovim_upcall_l2_time_differs, (file_info: *const c_void, mtime: i64, mtime_ns: i64) -> bool, super::retired::c_time_differs(file_info.cast(), mtime, mtime_ns));
upcall_export!(reovim_upcall_l2_buf_check_timestamp, (buf: *mut c_void) -> i32, super::retired::c_buf_check_timestamp(buf));
upcall_export!(reovim_upcall_l2_prep_exarg, (eap: *mut Exarg, buf: *const c_void), super::retired::c_prep_exarg(eap, buf));
upcall_export!(reovim_upcall_l2_filemess, (buf: *mut c_void, name: *const u8, s: *const u8), super::retired::c_filemess(buf, name, s));
upcall_export!(reovim_upcall_l2_need_conversion, (fenc: *const u8) -> bool, super::retired::c_need_conversion(fenc));
upcall_export!(reovim_upcall_l2_add_quoted_fname, (ret_buf: *mut u8, buf_len: usize, buf: *const c_void, fname: *const u8), super::retired::c_add_quoted_fname(ret_buf, buf_len, buf, fname));
upcall_export!(reovim_upcall_l2_msg_add_lines, (insert_space: i32, lnum: i32, nchars: i64), super::retired::c_msg_add_lines(insert_space, lnum, nchars));
upcall_export!(reovim_upcall_l2_buf_store_file_info, (buf: *mut c_void, file_info: *const c_void), super::retired::c_buf_store_file_info(buf, file_info.cast()));
upcall_export!(reovim_upcall_l2_get_fio_flags, (name: *const u8) -> i32, super::retired::c_get_fio_flags(name));
upcall_export!(reovim_upcall_l2_modname, (fname: *const u8, ext: *const u8, prepend_dot: bool) -> *mut u8, super::retired::c_modname(fname, ext, prepend_dot));
upcall_export!(reovim_upcall_l2_msg_add_fileformat, (eol_type: i32) -> bool, super::retired::c_msg_add_fileformat(eol_type));
upcall_export!(reovim_upcall_l2_set_rw_fname, (fname: *const u8, sfname: *const u8) -> i32, super::retired::c_set_rw_fname(fname, sfname));
upcall_export!(reovim_upcall_l2_vim_rename, (from: *const u8, to: *const u8) -> i32, super::retired::c_vim_rename(from, to));
upcall_export!(reovim_upcall_l2_vim_tempname, () -> *mut u8, super::retired::c_vim_tempname());

// --- diff ---
upcall_export!(reovim_upcall_l2_diff_mode_buf, (buffer: *mut c_void) -> bool, crate::diff::reovim_diff_mode_buf(buffer, crate::diff::diff_tabs()));
upcall_export!(reovim_upcall_l2_diff_buf_add, (buffer: *mut c_void) -> bool, crate::diff::reovim_diff_buf_add(buffer, crate::diff::diff_tabs()));
upcall_export!(reovim_upcall_l2_diff_buf_delete, (buffer: *mut c_void, redraw: *mut bool, valid: i32), crate::diff::reovim_diff_buf_delete(buffer, crate::diff::diff_tabs(), redraw, valid));
upcall_export!(reovim_upcall_l2_diff_buf_adjust, (win: *mut c_void), crate::diff::retired::diff_buf_adjust(win));
upcall_export!(reovim_upcall_l2_diffanchors_changed, (buflocal: bool) -> i32, crate::diff::retired::diffanchors_changed(buflocal));
upcall_export!(reovim_upcall_l2_diffopt_changed, () -> i32, crate::diff::retired::diffopt_changed());
upcall_export!(reovim_upcall_l2_diffopt_horizontal, () -> bool, crate::diff::retired::diffopt_horizontal());
upcall_export!(reovim_upcall_l2_diffopt_closeoff, () -> bool, crate::diff::retired::diffopt_closeoff());
upcall_export!(reovim_upcall_l2_diffopt_hiddenoff, () -> bool, crate::diff::retired::diffopt_hiddenoff());
upcall_export!(reovim_upcall_l2_diff_clear, (tp: *mut c_void), crate::diff::retired::diff_clear(tp));
upcall_export!(reovim_upcall_l2_diff_win_options, (wp: *mut c_void, addbuf: bool), crate::diff::windows::diff_win_options(wp, addbuf));

// --- fold ---
upcall_export!(reovim_upcall_l2_fold_method_expr, (w: *mut c_void) -> bool, crate::fold::reovim_fold_method_expr(w, &raw const crate::fold::retired::reovim_fold_host));
upcall_export!(reovim_upcall_l2_fold_method_indent, (w: *mut c_void) -> bool, crate::fold::reovim_fold_method_indent(w, &raw const crate::fold::retired::reovim_fold_host));
upcall_export!(reovim_upcall_l2_fold_method_marker, (w: *mut c_void) -> bool, crate::fold::reovim_fold_method_marker(w, &raw const crate::fold::retired::reovim_fold_host));
upcall_export!(reovim_upcall_l2_fold_method_diff, (w: *mut c_void) -> bool, crate::fold::reovim_fold_method_diff(w, &raw const crate::fold::retired::reovim_fold_host));
upcall_export!(reovim_upcall_l2_fold_method_syntax, (w: *mut c_void) -> bool, crate::fold::reovim_fold_method_syntax(w, &raw const crate::fold::retired::reovim_fold_host));
upcall_export!(reovim_upcall_l2_fold_update_all, (w: *mut c_void), crate::fold::reovim_fold_update_all(w, &raw const crate::fold::retired::reovim_fold_mutation_host));
upcall_export!(
    reovim_upcall_l2_fold_new_level,
    (),
    crate::fold::reovim_fold_new_level(&raw const crate::fold::retired::reovim_fold_query_host)
);
upcall_export!(reovim_upcall_l2_fold_deepest_window, (w: *mut c_void) -> i32, crate::fold::reovim_fold_deepest_window(w, crate::fold::retired::reovim_fold_query_host.control()));
upcall_export!(reovim_upcall_l2_fold_delete_tree, (b: *mut c_void, folds: *mut GArray), crate::fold::reovim_fold_delete_tree(b, folds, &raw const crate::fold::retired::reovim_fold_host));
upcall_export!(reovim_upcall_l2_fold_copy_state, (old: *mut c_void, new: *mut c_void), crate::fold::reovim_fold_copy_state(old, new, &raw const crate::fold::retired::reovim_fold_host));
upcall_export!(reovim_upcall_l2_fold_init, (w: *mut c_void), crate::fold::reovim_fold_init(w, &raw const crate::fold::retired::reovim_fold_host));
upcall_export!(reovim_upcall_l2_fold_clear, (w: *mut c_void), crate::fold::reovim_fold_clear(w, &raw const crate::fold::retired::reovim_fold_host));
upcall_export!(reovim_upcall_l2_fold_clone, (source: *mut GArray, target: *mut GArray), crate::fold::reovim_fold_clone(source, target, &raw const crate::fold::retired::reovim_fold_host));
upcall_export!(reovim_upcall_l2_has_folding, (w: *mut c_void, line: i32, first: *mut i32, last: *mut i32) -> bool, crate::fold::retired::entry_hasFolding(w, line, first, last));

// --- highlight & highlight_group ---
upcall_export!(reovim_upcall_l2_hl_combine_attr, (low: i32, high: i32) -> i32, crate::highlight::core::hl_combine_attr(low, high, &crate::highlight::core::retired::reovim_highlight_core_host));
upcall_export!(
    reovim_upcall_l2_hl_invalidate_blends,
    (),
    crate::highlight::core::abi::reovim_hlcore_hl_invalidate_blends(
        &raw const crate::highlight::core::retired::reovim_highlight_core_host
    )
);
upcall_export!(reovim_upcall_l2_ns_hl_def, (ns_id: i32, hl_id: i32, attrs: HlAttrs, link_id: i32, dict: *mut c_void), crate::highlight::core::abi::reovim_hlcore_ns_hl_def(ns_id, hl_id, attrs, link_id, dict.cast(), &raw const crate::highlight::core::retired::reovim_highlight_core_host));
#[unsafe(export_name = "reovim_upcall_l2_dump_hl_inspect_stats")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l2_dump_hl_inspect_stats() {
    crate::highlight::core::dump_hl_inspect_stats();
}
upcall_export!(reovim_upcall_l2_init_highlight, (both: bool, reset: bool), crate::highlight_group::reovim_init_highlight(both, reset, &raw const crate::highlight_group::retired::reovim_highlight_group_host));
upcall_export!(
    reovim_upcall_l2_highlight_changed,
    (),
    crate::highlight_group::reovim_highlight_changed(
        &raw const crate::highlight_group::retired::reovim_highlight_group_host
    )
);
upcall_export!(reovim_upcall_l2_syn_check_group, (name: *const u8, len: usize) -> i32, crate::highlight_group::reovim_syn_check_group(name, len, &raw const crate::highlight_group::retired::reovim_highlight_group_host));
upcall_export!(reovim_upcall_l2_group_syn_id2attr, (id: i32) -> i32, crate::highlight_group::boundary::reovim_group_syn_id2attr(id));
upcall_export!(reovim_upcall_l2_get_highlight_name, (xp: *mut c_void, idx: i32) -> *mut u8, crate::highlight_group::retired::get_highlight_name(xp, idx));

// --- decoration, extmark, signs, shada ---
upcall_export!(
    reovim_upcall_l2_bump_decor_provider_hl_valid,
    (namespace: i32),
    {
        let provider = crate::decoration::reovim_get_decor_provider(
            namespace,
            true,
            (&raw const crate::decoration_provider::REOVIM_DECOR_PROVIDER_HOST.0).cast(),
        );
        if !provider.is_null() {
            (*provider).hl_valid = (*provider).hl_valid.wrapping_add(1);
        }
    }
);
upcall_export!(reovim_upcall_l2_decor_conceal_line, (window: *mut c_void, row: i32, check_cursor: bool) -> bool, crate::decoration::reovim_decor_conceal_line(window, row, check_cursor, &raw const crate::decoration_retired::reovim_decoration_host));
upcall_export!(reovim_upcall_l2_clear_virttext, (text: *mut c_void), crate::decoration::reovim_clear_virttext(text.cast(), &raw const crate::decoration_retired::reovim_decoration_host));
upcall_export!(reovim_upcall_l2_extmark_free_all, (buf: *mut c_void), crate::extmark::extmark_free_all(buf));
upcall_export!(reovim_upcall_l2_extmark_clear, (buf: *mut c_void, ns_id: u32, l_row: i32, l_col: i32, u_row: i32, u_col: i32) -> bool, crate::extmark::abi::reovim_em_extmark_clear(buf, ns_id, l_row, l_col, u_row, u_col));
upcall_export!(reovim_upcall_l2_extmark_splice_cols, (buf: *mut c_void, start_row: i32, start_col: i32, old_col: i32, new_col: i32, undo: i32), crate::extmark::native::extmark_splice_cols(buf, start_row, start_col, old_col, new_col, undo));
upcall_export!(reovim_upcall_l2_sign_set_context_in_sign_cmd, (xp: *mut c_void, arg: *mut u8), crate::signs::abi::reovim_sign_set_context_in_sign_cmd(xp, arg, &raw const crate::signs::retired::reovim_sign_host));
upcall_export!(reovim_upcall_l2_buf_has_signs, (buf: *mut c_void) -> bool, crate::signs::retired::buf_has_signs(buf));
upcall_export!(reovim_upcall_l2_get_buffer_signs, (buf: *mut c_void) -> *mut List, crate::signs::retired::get_buffer_signs(buf));
upcall_export!(reovim_upcall_l2_get_shada_parameter, (kind: i32) -> i32, crate::shada::retired::c_get_shada_parameter(kind));
upcall_export!(reovim_upcall_l2_shada_write_file, (path: *const c_char, nomerge: bool) -> i32, crate::shada::write_file(path, nomerge));
