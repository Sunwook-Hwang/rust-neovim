//! Link-time upcall exports provided by L4 `reovim-display`.
#![allow(clippy::missing_safety_doc, unused_unsafe)]

use crate::value::Value;
use crate::value::abi_types::EvalFuncData as Data;
use core::ffi::c_void;

type V = *mut c_void;
type CV = *const c_void;
type N = i32;
type B = bool;

macro_rules! e {
    ($name:ident, ($($arg:ident: $ty:ty),* $(,)?) -> $ret:ty, $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        pub unsafe extern "C-unwind" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: link-time upcall contract verified in `upcall_checks_l4_display`.
            unsafe { $body }
        }
    };
    ($name:ident, ($($arg:ident: $ty:ty),* $(,)?), $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        pub unsafe extern "C-unwind" fn $name($($arg: $ty),*) {
            // SAFETY: link-time upcall contract verified in `upcall_checks_l4_display`.
            unsafe { $body }
        }
    };
}

// Moved L2 diff upcall exports (originally in fileio/upcall_exports.rs + upcall_exports_l2.rs).
e!(reovim_upcall_l2_diff_mode_buf, (buffer: V) -> B, crate::diff::reovim_diff_mode_buf(buffer, crate::diff::diff_tabs()));
e!(reovim_upcall_l2_diff_buf_add, (buffer: V) -> B, crate::diff::reovim_diff_buf_add(buffer, crate::diff::diff_tabs()));
e!(reovim_upcall_l2_diff_buf_delete, (buffer: V, redraw: *mut B, valid: N), crate::diff::reovim_diff_buf_delete(buffer, crate::diff::diff_tabs(), redraw, valid));
e!(reovim_upcall_l2_diff_buf_adjust, (win: V), crate::diff::retired::diff_buf_adjust(win));
e!(reovim_upcall_l2_diffanchors_changed, (buflocal: B) -> N, crate::diff::retired::diffanchors_changed(buflocal));
e!(reovim_upcall_l2_diffopt_changed, () -> N, crate::diff::retired::diffopt_changed());
e!(reovim_upcall_l2_diffopt_horizontal, () -> B, crate::diff::retired::diffopt_horizontal());
e!(reovim_upcall_l2_diffopt_closeoff, () -> B, crate::diff::retired::diffopt_closeoff());
e!(reovim_upcall_l2_diffopt_hiddenoff, () -> B, crate::diff::retired::diffopt_hiddenoff());
e!(reovim_upcall_l2_diff_clear, (tp: V), crate::diff::retired::diff_clear(tp));
e!(reovim_upcall_l2_diff_win_options, (wp: V, addbuf: B), crate::diff::windows::diff_win_options(wp, addbuf));
e!(reovim_upcall_l2_diff_cluster, (p: *const u8) -> N, crate::diff::compare::cluster(p));
e!(reovim_upcall_l2_diff_fold, (code: N) -> N, crate::diff::compare::fold(code));
e!(reovim_upcall_l2_diff_xdiff_out, (sa: N, ca: N, sb: N, cb: N, priv_: V) -> N, crate::diff::hunk::reovim_xdiff_out(sa, ca, sb, cb, priv_));

// L4 display (`diff`) upcall exports.
e!(reovim_upcall_l4d_diff_buf_add, (buf: V), crate::diff::retired::diff_buf_add(buf));
e!(reovim_upcall_l4d_diff_invalidate, (buf: V), crate::diff::retired::diff_invalidate(buf));
e!(reovim_upcall_l4d_diff_win_options, (wp: V, addbuf: B), crate::diff::windows::diff_win_options(wp, addbuf));
e!(reovim_upcall_l4d_diff_clear, (tp: V), crate::diff::retired::diff_clear(tp));
e!(reovim_upcall_l4d_diff_set_topline, (fromwin: V, towin: V), crate::diff::retired::diff_set_topline(fromwin, towin));
e!(reovim_upcall_l4d_diff_internal, () -> N, crate::diff::retired::diff_internal());
e!(reovim_upcall_l4d_diff_update_line, (lnum: N), crate::diff::retired::diff_update_line(lnum));
e!(reovim_upcall_l4d_diff_change_parse, (diffline: CV, change: CV, change_start: *mut N, change_end: *mut N) -> B, crate::diff::retired::diff_change_parse(&*diffline.cast(), &*change.cast(), change_start, change_end));
e!(reovim_upcall_l4d_diff_check_with_linestatus, (wp: V, lnum: N, linestatus: *mut N) -> N, crate::diff::retired::diff_check_with_linestatus(wp, lnum, linestatus));
e!(reovim_upcall_l4d_diff_check_fill, (wp: V, lnum: N) -> N, crate::diff::retired::diff_check_fill(wp, lnum));
e!(reovim_upcall_l4d_diff_find_change, (wp: V, lnum: N, diffline: V) -> B, crate::diff::retired::diff_find_change(wp, lnum, diffline.cast()));
e!(reovim_upcall_l4d_diff_infold, (wp: V, lnum: N) -> B, crate::diff::retired::diff_infold(wp, lnum));
e!(reovim_upcall_l4d_diffopt_filler, () -> B, crate::diff::retired::diffopt_filler());
e!(reovim_upcall_l4d_nv_diffgetput, (put: B, count: usize), crate::diff::retired::nv_diffgetput(put, count));
e!(reovim_upcall_l4d_diff_move_to, (dir: N, count: N) -> N, crate::diff::retired::diff_move_to(dir, count));
e!(reovim_upcall_l4d_diff_get_corresponding_line, (buf1: V, lnum1: N) -> N, crate::diff::retired::diff_get_corresponding_line(buf1, lnum1));
e!(reovim_upcall_l4d_diff_lnum_win, (lnum: N, wp: V) -> N, crate::diff::retired::diff_lnum_win(lnum, wp));
e!(reovim_upcall_l4d_diff_redraw, (dofold: B), crate::diff::reovim_diff_redraw(dofold));
e!(reovim_upcall_l4d_diff_mark_adjust, (buf: V, first: N, last: N, amount: N, after: N), crate::diff::reovim_diff_mark_adjust(buf, first, last, amount, after));
e!(reovim_upcall_l4d_ex_diffupdate, (eap: V), crate::diff::retired::ex_diffupdate(eap.cast()));
e!(reovim_upcall_l4d_ex_diffpatch, (eap: V), crate::diff::retired::ex_diffpatch(eap.cast()));
e!(reovim_upcall_l4d_ex_diffsplit, (eap: V), crate::diff::retired::ex_diffsplit(eap.cast()));
e!(reovim_upcall_l4d_ex_diffthis, (eap: V), crate::diff::retired::ex_diffthis(eap.cast()));
e!(reovim_upcall_l4d_ex_diffoff, (eap: V), crate::diff::retired::ex_diffoff(eap.cast()));
e!(reovim_upcall_l4d_ex_diffgetput, (eap: V), crate::diff::retired::ex_diffgetput(eap.cast()));
e!(reovim_upcall_l4d_f_diff_filler, (a: *mut Value, r: *mut Value), crate::diff::retired::f_diff_filler(a, r, Data { null: core::ptr::null_mut() }));
#[allow(non_snake_case)]
#[unsafe(export_name = "reovim_upcall_l4d_f_diff_hlID")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4d_f_diff_hlID(a: *mut Value, r: *mut Value) {
    // SAFETY: link-time upcall contract verified in `upcall_checks_l4_display`.
    unsafe {
        crate::diff::retired::f_diff_hlID(
            a,
            r,
            Data {
                null: core::ptr::null_mut(),
            },
        )
    }
}

// L4 display (`fuzzy`) upcall exports.
e!(reovim_upcall_l4d_fuzzy_match, (text: *mut u8, pattern: *const u8, sequence: B, score: *mut N, matches: *mut u32, maximum_matches: N) -> B, crate::fuzzy::reovim_fuzzy_match(text, pattern, sequence, score, matches, maximum_matches, &raw const crate::fuzzy::retired::reovim_fuzzy_host));
e!(reovim_upcall_l4d_fuzzy_match_str, (text: *mut u8, pattern: *const u8) -> N, crate::fuzzy::reovim_fuzzy_match_str(text, pattern, &raw const crate::fuzzy::retired::reovim_fuzzy_host));
e!(reovim_upcall_l4d_fuzzy_match_str_with_pos, (text: *mut u8, pattern: *const u8) -> *mut crate::garray::GArray, crate::fuzzy::reovim_fuzzy_match_str_with_pos(text, pattern, &raw const crate::fuzzy::retired::reovim_fuzzy_host));
e!(reovim_upcall_l4d_fuzzy_match_str_in_line, (text: *mut *mut u8, pattern: *mut u8, length: *mut N, position: *mut crate::value::mbyte::Position, score: *mut N) -> B, crate::fuzzy::reovim_fuzzy_match_str_in_line(text, pattern, length, position, score, &raw const crate::fuzzy::retired::reovim_fuzzy_host));
e!(reovim_upcall_l4d_fuzzy_search_for_match, (buffer: V, position: *mut crate::value::mbyte::Position, pattern: *mut u8, direction: N, start: *mut crate::value::mbyte::Position, length: *mut N, text: *mut *mut u8, score: *mut N) -> B, crate::fuzzy::reovim_search_for_fuzzy_match(buffer, position, pattern, direction, start, length, text, score, &raw const crate::fuzzy::retired::reovim_fuzzy_host));
e!(reovim_upcall_l4d_fuzzy_fuzzymatches_to_strmatches, (fuzzy: V, matches: *mut *mut *mut u8, count: N, functions: B), crate::fuzzy::reovim_fuzzymatches_to_strmatches(fuzzy.cast(), matches, count, functions, &raw const crate::fuzzy::retired::reovim_fuzzy_host));
e!(
    reovim_upcall_l4d_fuzzy_dump_stats,
    (),
    crate::fuzzy::dump_fuzzy_stats()
);
#[unsafe(export_name = "reovim_upcall_l4d_fuzzy_match_score")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4d_fuzzy_match_score(
    text: *const u8,
    text_len: usize,
    pattern: *const u8,
    pattern_len: usize,
    out_score: *mut i64,
) -> B {
    // SAFETY: caller guarantees `text`/`pattern` point to valid byte slices and `out_score` is writable.
    let ts = unsafe { core::slice::from_raw_parts(text, text_len) };
    let ps = unsafe { core::slice::from_raw_parts(pattern, pattern_len) };
    if let Some(s) = crate::fuzzy::match_score(ts, ps) {
        unsafe { *out_score = s };
        true
    } else {
        false
    }
}

// Moved L2 highlight_group upcall exports.
e!(reovim_upcall_l2_init_highlight, (both: B, reset: B), crate::highlight_group::reovim_init_highlight(both, reset, &raw const crate::highlight_group::retired::reovim_highlight_group_host));
e!(
    reovim_upcall_l2_highlight_changed,
    (),
    crate::highlight_group::reovim_highlight_changed(
        &raw const crate::highlight_group::retired::reovim_highlight_group_host
    )
);
e!(reovim_upcall_l2_syn_check_group, (name: *const u8, len: usize) -> N, crate::highlight_group::reovim_syn_check_group(name, len, &raw const crate::highlight_group::retired::reovim_highlight_group_host));
e!(reovim_upcall_l2_group_syn_id2attr, (id: N) -> N, crate::highlight_group::boundary::reovim_group_syn_id2attr(id));
e!(reovim_upcall_l2_get_highlight_name, (xp: V, idx: N) -> *mut u8, crate::highlight_group::retired::get_highlight_name(xp, idx));

// L4 display (`highlight_group`) upcall exports.
e!(reovim_upcall_l4d_hg_syn_check_group, (name: *const u8, len: usize) -> N, crate::highlight_group::retired::syn_check_group(name, len));
e!(reovim_upcall_l4d_hg_syn_name2id, (name: *const u8) -> N, crate::highlight_group::boundary::reovim_group_syn_name2id(name));
e!(reovim_upcall_l4d_hg_syn_name2id_len, (name: *const u8, len: usize) -> N, crate::highlight_group::retired::syn_name2id_len(name, len));
e!(reovim_upcall_l4d_hg_syn_name2attr, (name: *const u8) -> N, crate::highlight_group::boundary::reovim_group_syn_name2attr(name));
e!(reovim_upcall_l4d_hg_syn_id2attr, (id: N) -> N, crate::highlight_group::boundary::reovim_group_syn_id2attr(id));
e!(reovim_upcall_l4d_hg_syn_id2name, (id: N) -> *mut u8, crate::highlight_group::boundary::reovim_group_syn_id2name(id));
e!(reovim_upcall_l4d_hg_syn_ns_id2attr, (ns_id: N, hl_id: N, optional: *mut B) -> N, crate::highlight_group::retired::syn_ns_id2attr(ns_id, hl_id, optional));
e!(reovim_upcall_l4d_hg_syn_get_final_id, (hl_id: N) -> N, crate::highlight_group::retired::syn_get_final_id(hl_id));
e!(reovim_upcall_l4d_hg_set_hl_group, (id: N, attrs: crate::highlight::HlAttrs, dict: *const u8, link_id: N), crate::highlight_group::retired::set_hl_group(id, attrs, dict, link_id));
e!(reovim_upcall_l4d_hg_name_to_color, (name: *const u8, idx: *mut N) -> N, crate::highlight_group::retired::name_to_color(name, idx));
e!(reovim_upcall_l4d_hg_name_to_ctermcolor, (name: *const u8) -> N, crate::highlight_group::retired::name_to_ctermcolor(name));
e!(
    reovim_upcall_l4d_hg_attr_set_all,
    (),
    crate::highlight_group::retired::highlight_attr_set_all()
);
e!(
    reovim_upcall_l4d_hg_changed,
    (),
    crate::highlight_group::retired::highlight_changed()
);
e!(reovim_upcall_l4d_hg_init, (both: B, reset: B), crate::highlight_group::init_highlight(both, reset));
e!(
    reovim_upcall_l4d_hg_free_all,
    (),
    crate::highlight_group::boundary::reovim_group_free_highlight()
);
e!(reovim_upcall_l4d_hg_do_highlight, (line: *const u8, forceit: B, init: B), crate::highlight_group::retired::do_highlight(line, forceit, init));
e!(reovim_upcall_l4d_hg_load_colors, (name: *mut u8) -> N, crate::highlight_group::retired::load_colors(name));
e!(reovim_upcall_l4d_hg_set_context_cmd, (xp: *mut u8, arg: *const u8), crate::highlight_group::retired::set_context_in_highlight_cmd(xp, arg));
e!(reovim_upcall_l4d_hg_get_name, (xp: V, idx: N) -> *mut u8, crate::highlight_group::retired::get_highlight_name(xp, idx));
e!(reovim_upcall_l4d_hg_get_name_ext, (xp: V, idx: N, skip_cleared: B) -> *const u8, crate::highlight_group::retired::get_highlight_name_ext(xp, idx, skip_cleared));
e!(reovim_upcall_l4d_hg_color, (id: N, what: *const u8, modec: N) -> *const u8, crate::highlight_group::retired::highlight_color(id, what, modec));
e!(reovim_upcall_l4d_hg_exists, (name: *const u8) -> N, crate::highlight_group::retired::highlight_exists(name));
e!(reovim_upcall_l4d_hg_has_attr, (id: N, flag: N, modec: N) -> *const u8, crate::highlight_group::retired::highlight_has_attr(id, flag, modec));

// Moved L2 highlight::core upcall exports.
e!(reovim_upcall_l2_hl_combine_attr, (low: N, high: N) -> N, crate::highlight_core::hl_combine_attr(low, high, &crate::highlight_core::retired::reovim_highlight_core_host));
e!(
    reovim_upcall_l2_hl_invalidate_blends,
    (),
    crate::highlight_core::abi::reovim_hlcore_hl_invalidate_blends(
        &raw const crate::highlight_core::retired::reovim_highlight_core_host
    )
);
e!(reovim_upcall_l2_ns_hl_def, (ns_id: N, hl_id: N, attrs: crate::highlight::HlAttrs, link_id: N, dict: V), crate::highlight_core::abi::reovim_hlcore_ns_hl_def(ns_id, hl_id, attrs, link_id, dict.cast(), &raw const crate::highlight_core::retired::reovim_highlight_core_host));
e!(
    reovim_upcall_l2_dump_hl_inspect_stats,
    (),
    crate::highlight_core::dump_hl_inspect_stats()
);

// L4 display (`highlight_core`) upcall exports.
e!(reovim_upcall_l4d_hl_check_ns, (), {
    let _ = crate::highlight_core::abi::reovim_hlcore_hl_check_ns(
        &raw const crate::highlight_core::retired::reovim_highlight_core_host,
    );
});
e!(reovim_upcall_l4d_hl_combine_attr, (low: N, high: N) -> N, crate::highlight_core::abi::reovim_hlcore_hl_combine_attr(low, high, &raw const crate::highlight_core::retired::reovim_highlight_core_host));
e!(reovim_upcall_l4d_hl_add_url, (attr: N, url: *const u8) -> N, crate::highlight_core::abi::reovim_hlcore_hl_add_url(attr, url, &raw const crate::highlight_core::retired::reovim_highlight_core_host));
e!(
    reovim_upcall_l4d_hl_init,
    (),
    crate::highlight_core::abi::direct::highlight_init()
);
e!(reovim_upcall_l4d_hl_clear_tables, (reinit: B), crate::highlight_core::retired::entry_clear_hl_tables(reinit));

// Moved L2 extmark upcall exports.
e!(reovim_upcall_l2_extmark_free_all, (buf: V), crate::extmark::extmark_free_all(buf));
e!(reovim_upcall_l2_extmark_clear, (buf: V, ns_id: u32, l_row: N, l_col: N, u_row: N, u_col: N) -> B, crate::extmark::abi::reovim_em_extmark_clear(buf, ns_id, l_row, l_col, u_row, u_col));
e!(reovim_upcall_l2_extmark_splice_cols, (buf: V, start_row: N, start_col: N, old_col: N, new_col: N, undo: N), crate::extmark::native::extmark_splice_cols(buf, start_row, start_col, old_col, new_col, undo));

// L4 display (`extmark`) upcall exports.
e!(reovim_upcall_l4d_em_splice, (buf: V, start_row: N, start_col: N, old_row: N, old_col: N, old_byte: isize, new_row: N, new_col: N, new_byte: isize, undo: N), crate::extmark::native::extmark_splice(buf, start_row, start_col, old_row, old_col, old_byte, new_row, new_col, new_byte, undo));
e!(reovim_upcall_l4d_em_splice_cols, (buf: V, start_row: N, start_col: N, old_col: N, new_col: N, undo: N), crate::extmark::native::extmark_splice_cols(buf, start_row, start_col, old_col, new_col, undo));
e!(reovim_upcall_l4d_em_splice_delete, (buf: V, l_row: N, l_col: N, u_row: N, u_col: N, uvp: *mut crate::decoration::NativeVec<crate::extmark::UndoObject>, only_copy: B, op: N), crate::extmark::native::extmark_splice_delete(buf, l_row, l_col, u_row, u_col, uvp, only_copy, op));
e!(reovim_upcall_l4d_em_move_region, (buf: V, start_row: N, start_col: N, start_byte: isize, extent_row: N, extent_col: N, extent_byte: isize, new_row: N, new_col: N, new_byte: isize, undo: N), crate::extmark::native::extmark_move_region(buf, start_row, start_col, start_byte, extent_row, extent_col, extent_byte, new_row, new_col, new_byte, undo));
e!(reovim_upcall_l4d_em_adjust, (buf: V, line1: N, line2: N, amount: N, amount_after: N, undo: N), crate::extmark::native::extmark_adjust(buf, line1, line2, amount, amount_after, undo));
e!(reovim_upcall_l4d_em_apply_undo, (undo_info: crate::extmark::UndoObject, undo: B), crate::extmark::native::extmark_apply_undo(undo_info, undo));
e!(reovim_upcall_l4d_em_set, (buf: V, ns_id: u32, idp: *mut u32, row: N, col: N, end_row: N, end_col: N, decor: crate::decoration::InlineDecoration, decor_flags: u16, right_gravity: B, end_right_gravity: B, no_undo: B, invalidate: B, err: V), crate::extmark::native::extmark_set(buf, ns_id, idp, row, col, end_row, end_col, decor, decor_flags, right_gravity, end_right_gravity, no_undo, invalidate, err));
e!(reovim_upcall_l4d_em_clear, (buf: V, ns_id: u32, l_row: N, l_col: N, u_row: N, u_col: N) -> B, crate::extmark::abi::reovim_em_extmark_clear(buf, ns_id, l_row, l_col, u_row, u_col));

// Moved L2 decoration upcall exports.
e!(reovim_upcall_l2_bump_decor_provider_hl_valid, (namespace: N), {
    let provider = crate::decoration::reovim_get_decor_provider(
        namespace,
        true,
        (&raw const crate::decoration_provider::REOVIM_DECOR_PROVIDER_HOST.0).cast(),
    );
    if !provider.is_null() {
        (*provider).hl_valid = (*provider).hl_valid.wrapping_add(1);
    }
});
e!(reovim_upcall_l2_decor_conceal_line, (window: V, row: N, check_cursor: B) -> B, crate::decoration::reovim_decor_conceal_line(window, row, check_cursor, &raw const crate::decoration_retired::reovim_decoration_host));
e!(reovim_upcall_l2_clear_virttext, (text: V), crate::decoration::reovim_clear_virttext(text.cast(), &raw const crate::decoration_retired::reovim_decoration_host));

// Moved L3 decoration upcall exports (for reovim-text::spell_navigation).
e!(reovim_upcall_l3_decor_spell_col, (w: V, lnum: N, previous: *mut N, col: N) -> N, {
    let dh = &raw const crate::decoration_retired::reovim_decoration_host;
    let state = (&raw mut crate::startup::globals_retired::decor_state).cast::<crate::decoration::DecorState>();
    if *previous != lnum {
        crate::decoration::reovim_decor_redraw_reset(w, state, dh);
        crate::decoration::reovim_decor_providers_invoke_spell(w, lnum - 1, col, lnum - 1, -1, (*dh).provider_host());
        crate::decoration::reovim_decor_redraw_line(w, lnum - 1, state, dh);
        *previous = lnum;
    }
    crate::decoration::decor_redraw_col(w, col, 0, false, state, i32::MAX, dh);
    (*state).spell
});
e!(reovim_upcall_l3_decor_state_push, () -> V, {
    let state = (&raw mut crate::startup::globals_retired::decor_state).cast::<crate::decoration::DecorState>();
    let saved = Box::new(core::ptr::read(state));
    core::ptr::write(state, core::mem::zeroed());
    Box::into_raw(saved).cast()
});
e!(reovim_upcall_l3_decor_state_pop, (saved: V), {
    let state = (&raw mut crate::startup::globals_retired::decor_state).cast::<crate::decoration::DecorState>();
    crate::decoration_lifecycle::reovim_decor_state_free(state);
    let boxed = Box::from_raw(saved.cast::<crate::decoration::DecorState>());
    core::ptr::write(state, *boxed);
});

// L4 display (`decoration`) upcall exports.
e!(
    reovim_upcall_l4d_decor_free_all_mem,
    (),
    crate::decoration_provider::decor_free_all_mem()
);
e!(reovim_upcall_l4d_decor_next_virt_text_chunk, (text: crate::decoration::NativeVec<crate::decoration::VirtChunk>, position: *mut usize, attr: *mut N) -> *mut u8, crate::decoration::reovim_next_virt_text_chunk(text, position, attr, &raw const crate::decoration_retired::reovim_decoration_host));
e!(reovim_upcall_l4d_decor_clear_virttext, (text: *mut crate::decoration::NativeVec<crate::decoration::VirtChunk>), crate::decoration::reovim_clear_virttext(text, &raw const crate::decoration_retired::reovim_decoration_host));
e!(reovim_upcall_l4d_decor_win_lines_concealed, (w: V) -> B, crate::decoration_lifecycle::reovim_win_lines_concealed(w));
e!(reovim_upcall_l4d_decor_conceal_line, (w: V, row: N, check_cursor: B) -> B, crate::decoration::reovim_decor_conceal_line(w, row, check_cursor, &raw const crate::decoration_retired::reovim_decoration_host));
e!(reovim_upcall_l4d_decor_bufhl_add_hl_pos_offset, (buffer: V, namespace: N, highlight: N, start: crate::decoration::MarkPos, end: crate::decoration::MarkPos, offset: N), crate::decoration::reovim_bufhl_add_hl_pos_offset(buffer, namespace, highlight, start, end, offset, &raw const crate::decoration_retired::reovim_decoration_host));
e!(reovim_upcall_l4d_decor_virt_lines, (window: V, start: N, end: N, below: *mut N, lines: *mut crate::decoration::NativeVec<crate::decoration::VirtLine>, apply_folds: B) -> N, crate::decoration::reovim_decor_virt_lines(window, start, end, below, lines, apply_folds, &raw const crate::decoration_retired::reovim_decoration_host));
e!(reovim_upcall_l4d_decor_visible_ns, (namespace: u32, window: V) -> B, crate::decoration_retired::visible_namespace(namespace, window));

// L4 display (`os_shell`) upcall exports.
e!(reovim_upcall_l2_path_get_cmd_output, (cmd: *mut u8, infile: *mut u8, flags: N, len: *mut usize) -> *mut u8, crate::os_shell::command::entry_get_cmd_output(cmd, infile, flags, len));
e!(reovim_upcall_l2_path_os_expand_wildcards, (num_pat: N, pat: *mut *mut u8, num_file: *mut N, file: *mut *mut *mut u8, flags: N) -> N, crate::os_shell::wildcard::entry_os_expand_wildcards(num_pat, pat, num_file, file, flags));
e!(reovim_upcall_l4d_os_call_shell, (cmd: *mut u8, flags: N, extra: *mut u8) -> N, crate::os_shell::command::reovim_call_shell(cmd, flags, extra));
e!(reovim_upcall_l4d_os_system, (argv: *mut *mut u8, input: *const u8, len: usize, output: *mut *mut u8, nread: *mut usize) -> N, crate::os_shell::process::entry_os_system(argv, input, len, output, nread));
