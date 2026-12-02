//! Link-time downcalls from `reovim-state` (and sibling crates) into L4 `reovim-display`.
#![allow(clippy::missing_safety_doc)]

use crate::value::Value;
use crate::value::abi_types::EvalFuncData as Data;
use core::ffi::c_void;

type V = *mut c_void;
type CV = *const c_void;
type N = i32;
type B = bool;

#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    pub fn reovim_upcall_l4d_diff_buf_add(buf: V);
    pub fn reovim_upcall_l4d_diff_invalidate(buf: V);
    pub fn reovim_upcall_l4d_diff_win_options(wp: V, addbuf: B);
    pub fn reovim_upcall_l4d_diff_clear(tp: V);
    pub fn reovim_upcall_l4d_diff_set_topline(fromwin: V, towin: V);
    pub fn reovim_upcall_l4d_diff_internal() -> N;
    pub fn reovim_upcall_l4d_diff_update_line(lnum: N);
    pub fn reovim_upcall_l4d_diff_change_parse(
        diffline: CV,
        change: CV,
        change_start: *mut N,
        change_end: *mut N,
    ) -> B;
    pub fn reovim_upcall_l4d_diff_check_with_linestatus(wp: V, lnum: N, linestatus: *mut N) -> N;
    pub fn reovim_upcall_l4d_diff_check_fill(wp: V, lnum: N) -> N;
    pub fn reovim_upcall_l4d_diff_find_change(wp: V, lnum: N, diffline: V) -> B;
    pub fn reovim_upcall_l4d_diff_infold(wp: V, lnum: N) -> B;
    pub fn reovim_upcall_l4d_diffopt_filler() -> B;
    pub fn reovim_upcall_l4d_nv_diffgetput(put: B, count: usize);
    pub fn reovim_upcall_l4d_diff_move_to(dir: N, count: N) -> N;
    pub fn reovim_upcall_l4d_diff_get_corresponding_line(buf1: V, lnum1: N) -> N;
    pub fn reovim_upcall_l4d_diff_lnum_win(lnum: N, wp: V) -> N;
    pub fn reovim_upcall_l4d_diff_redraw(dofold: B);
    pub fn reovim_upcall_l4d_diff_mark_adjust(buf: V, first: N, last: N, amount: N, after: N);
    pub fn reovim_upcall_l4d_ex_diffupdate(eap: V);
    pub fn reovim_upcall_l4d_ex_diffpatch(eap: V);
    pub fn reovim_upcall_l4d_ex_diffsplit(eap: V);
    pub fn reovim_upcall_l4d_ex_diffthis(eap: V);
    pub fn reovim_upcall_l4d_ex_diffoff(eap: V);
    pub fn reovim_upcall_l4d_ex_diffgetput(eap: V);
    pub fn reovim_upcall_l4d_f_diff_filler(a: *mut Value, r: *mut Value);
    pub fn reovim_upcall_l4d_f_diff_hlID(a: *mut Value, r: *mut Value);
    pub fn reovim_upcall_l4d_fuzzy_match(
        text: *mut u8,
        pattern: *const u8,
        sequence: B,
        score: *mut N,
        matches: *mut u32,
        maximum_matches: N,
    ) -> B;
    pub fn reovim_upcall_l4d_fuzzy_match_str(text: *mut u8, pattern: *const u8) -> N;
    pub fn reovim_upcall_l4d_fuzzy_match_str_with_pos(
        text: *mut u8,
        pattern: *const u8,
    ) -> *mut crate::garray::GArray;
    pub fn reovim_upcall_l4d_fuzzy_match_str_in_line(
        text: *mut *mut u8,
        pattern: *mut u8,
        length: *mut N,
        position: *mut crate::value::mbyte::Position,
        score: *mut N,
    ) -> B;
    pub fn reovim_upcall_l4d_fuzzy_search_for_match(
        buffer: V,
        position: *mut crate::value::mbyte::Position,
        pattern: *mut u8,
        direction: N,
        start: *mut crate::value::mbyte::Position,
        length: *mut N,
        text: *mut *mut u8,
        score: *mut N,
    ) -> B;
    pub fn reovim_upcall_l4d_fuzzy_fuzzymatches_to_strmatches(
        fuzzy: V,
        matches: *mut *mut *mut u8,
        count: N,
        functions: B,
    );
    pub fn reovim_upcall_l4d_fuzzy_dump_stats();
    pub fn reovim_upcall_l4d_hg_syn_check_group(name: *const u8, len: usize) -> N;
    pub fn reovim_upcall_l4d_hg_syn_name2id(name: *const u8) -> N;
    pub fn reovim_upcall_l4d_hg_syn_name2id_len(name: *const u8, len: usize) -> N;
    pub fn reovim_upcall_l4d_hg_syn_name2attr(name: *const u8) -> N;
    pub fn reovim_upcall_l4d_hg_syn_id2attr(id: N) -> N;
    pub fn reovim_upcall_l4d_hg_syn_id2name(id: N) -> *mut u8;
    pub fn reovim_upcall_l4d_hg_syn_ns_id2attr(ns_id: N, hl_id: N, optional: *mut B) -> N;
    pub fn reovim_upcall_l4d_hg_syn_get_final_id(hl_id: N) -> N;
    pub fn reovim_upcall_l4d_hg_set_hl_group(
        id: N,
        attrs: crate::highlight::HlAttrs,
        dict: *const u8,
        link_id: N,
    );
    pub fn reovim_upcall_l4d_hg_name_to_color(name: *const u8, idx: *mut N) -> N;
    pub fn reovim_upcall_l4d_hg_name_to_ctermcolor(name: *const u8) -> N;
    pub fn reovim_upcall_l4d_hg_attr_set_all();
    pub fn reovim_upcall_l4d_hg_changed();
    pub fn reovim_upcall_l4d_hg_init(both: B, reset: B);
    pub fn reovim_upcall_l4d_hg_free_all();
    pub fn reovim_upcall_l4d_hg_do_highlight(line: *const u8, forceit: B, init: B);
    pub fn reovim_upcall_l4d_hg_load_colors(name: *mut u8) -> N;
    pub fn reovim_upcall_l4d_hg_set_context_cmd(xp: *mut u8, arg: *const u8);
    pub fn reovim_upcall_l4d_hg_get_name(xp: V, idx: N) -> *mut u8;
    pub fn reovim_upcall_l4d_hg_get_name_ext(xp: V, idx: N, skip_cleared: B) -> *const u8;
    pub fn reovim_upcall_l4d_hg_color(id: N, what: *const u8, modec: N) -> *const u8;
    pub fn reovim_upcall_l4d_hg_exists(name: *const u8) -> N;
    pub fn reovim_upcall_l4d_hg_has_attr(id: N, flag: N, modec: N) -> *const u8;
    pub fn reovim_upcall_l4d_hl_check_ns();
    pub fn reovim_upcall_l4d_hl_combine_attr(low: N, high: N) -> N;
    pub fn reovim_upcall_l4d_hl_add_url(attr: N, url: *const u8) -> N;
    pub fn reovim_upcall_l4d_hl_init();
    pub fn reovim_upcall_l4d_hl_clear_tables(reinit: B);
    pub fn reovim_upcall_l4d_em_splice(
        buf: V,
        start_row: N,
        start_col: N,
        old_row: N,
        old_col: N,
        old_byte: isize,
        new_row: N,
        new_col: N,
        new_byte: isize,
        undo: N,
    );
    pub fn reovim_upcall_l4d_em_splice_cols(
        buf: V,
        start_row: N,
        start_col: N,
        old_col: N,
        new_col: N,
        undo: N,
    );
    pub fn reovim_upcall_l4d_em_splice_delete(
        buf: V,
        l_row: N,
        l_col: N,
        u_row: N,
        u_col: N,
        uvp: *mut crate::decoration::NativeVec<crate::extmark::UndoObject>,
        only_copy: B,
        op: N,
    );
    pub fn reovim_upcall_l4d_em_move_region(
        buf: V,
        start_row: N,
        start_col: N,
        start_byte: isize,
        extent_row: N,
        extent_col: N,
        extent_byte: isize,
        new_row: N,
        new_col: N,
        new_byte: isize,
        undo: N,
    );
    pub fn reovim_upcall_l4d_em_adjust(
        buf: V,
        line1: N,
        line2: N,
        amount: N,
        amount_after: N,
        undo: N,
    );
    pub fn reovim_upcall_l4d_em_apply_undo(undo_info: crate::extmark::UndoObject, undo: B);
    pub fn reovim_upcall_l4d_em_set(
        buf: V,
        ns_id: u32,
        idp: *mut u32,
        row: N,
        col: N,
        end_row: N,
        end_col: N,
        decor: crate::decoration::InlineDecoration,
        decor_flags: u16,
        right_gravity: B,
        end_right_gravity: B,
        no_undo: B,
        invalidate: B,
        err: V,
    );
    pub fn reovim_upcall_l4d_em_clear(
        buf: V,
        ns_id: u32,
        l_row: N,
        l_col: N,
        u_row: N,
        u_col: N,
    ) -> B;
    pub fn reovim_upcall_l4d_decor_free_all_mem();
    pub fn reovim_upcall_l4d_decor_next_virt_text_chunk(
        text: crate::decoration::NativeVec<crate::decoration::VirtChunk>,
        position: *mut usize,
        attr: *mut N,
    ) -> *mut u8;
    pub fn reovim_upcall_l4d_decor_clear_virttext(
        text: *mut crate::decoration::NativeVec<crate::decoration::VirtChunk>,
    );
    pub fn reovim_upcall_l4d_decor_win_lines_concealed(w: V) -> B;
    pub fn reovim_upcall_l4d_decor_conceal_line(w: V, row: N, check_cursor: B) -> B;
    pub fn reovim_upcall_l4d_decor_virt_lines(
        window: V,
        start: N,
        end: N,
        below: *mut N,
        lines: *mut crate::decoration::NativeVec<crate::decoration::VirtLine>,
        apply_folds: B,
    ) -> N;
    pub fn reovim_upcall_l4d_decor_visible_ns(namespace: u32, window: V) -> B;
    pub fn reovim_upcall_l2_path_get_cmd_output(
        cmd: *mut u8,
        infile: *mut u8,
        flags: N,
        len: *mut usize,
    ) -> *mut u8;
    pub fn reovim_upcall_l2_path_os_expand_wildcards(
        num_pat: N,
        pat: *mut *mut u8,
        num_file: *mut N,
        file: *mut *mut *mut u8,
        flags: N,
    ) -> N;
    pub fn reovim_upcall_l4d_os_call_shell(cmd: *mut u8, flags: N, extra: *mut u8) -> N;
    pub fn reovim_upcall_l4d_os_system(
        argv: *mut *mut u8,
        input: *const u8,
        len: usize,
        output: *mut *mut u8,
        nread: *mut usize,
    ) -> N;
    pub fn reovim_upcall_l4d_decor_bufhl_add_hl_pos_offset(
        buffer: V,
        namespace: N,
        highlight: N,
        start: crate::decoration::MarkPos,
        end: crate::decoration::MarkPos,
        offset: N,
    );
    pub fn reovim_upcall_l4d_fuzzy_match_score(
        text: *const u8,
        text_len: usize,
        pattern: *const u8,
        pattern_len: usize,
        out_score: *mut i64,
    ) -> B;
}

// DirectSymbolIndex-resolved C-ABI wrappers for Ex commands and Vimscript builtins in `reovim-display`.
pub unsafe extern "C" fn ex_diffupdate(eap: *mut c_void) {
    // SAFETY: `eap` is a live Ex command argument passed by `ex_docmd`.
    unsafe { reovim_upcall_l4d_ex_diffupdate(eap) }
}
pub unsafe extern "C" fn ex_diffpatch(eap: *mut c_void) {
    // SAFETY: `eap` is a live Ex command argument passed by `ex_docmd`.
    unsafe { reovim_upcall_l4d_ex_diffpatch(eap) }
}
pub unsafe extern "C" fn ex_diffsplit(eap: *mut c_void) {
    // SAFETY: `eap` is a live Ex command argument passed by `ex_docmd`.
    unsafe { reovim_upcall_l4d_ex_diffsplit(eap) }
}
pub unsafe extern "C" fn ex_diffthis(eap: *mut c_void) {
    // SAFETY: `eap` is a live Ex command argument passed by `ex_docmd`.
    unsafe { reovim_upcall_l4d_ex_diffthis(eap) }
}
pub unsafe extern "C" fn ex_diffoff(eap: *mut c_void) {
    // SAFETY: `eap` is a live Ex command argument passed by `ex_docmd`.
    unsafe { reovim_upcall_l4d_ex_diffoff(eap) }
}
pub unsafe extern "C" fn ex_diffgetput(eap: *mut c_void) {
    // SAFETY: `eap` is a live Ex command argument passed by `ex_docmd`.
    unsafe { reovim_upcall_l4d_ex_diffgetput(eap) }
}
pub unsafe extern "C" fn f_diff_filler(a: *mut Value, r: *mut Value, _d: Data) {
    // SAFETY: `a` and `r` follow the Vimscript builtin contract.
    unsafe { reovim_upcall_l4d_f_diff_filler(a, r) }
}
#[allow(non_snake_case)]
pub unsafe extern "C" fn f_diff_hlID(a: *mut Value, r: *mut Value, _d: Data) {
    // SAFETY: `a` and `r` follow the Vimscript builtin contract.
    unsafe { reovim_upcall_l4d_f_diff_hlID(a, r) }
}

pub fn fuzzy_match_score(text: &[u8], pattern: &[u8]) -> Option<i64> {
    let mut score = 0i64;
    // SAFETY: `text` and `pattern` are valid byte slices and `score` is writable.
    let ok = unsafe {
        reovim_upcall_l4d_fuzzy_match_score(
            text.as_ptr(),
            text.len(),
            pattern.as_ptr(),
            pattern.len(),
            &raw mut score,
        )
    };
    ok.then_some(score)
}

#[cfg(test)]
mod link_test_stubs {
    #[allow(unused_imports)]
    use super::*;
    crate::upcall_link_test_stubs! {
        reovim_upcall_l2_diff_mode_buf(V) -> B;
        reovim_upcall_l2_diff_buf_add(V) -> B;
        reovim_upcall_l2_diff_buf_delete(V, *mut B, N);
        reovim_upcall_l2_diff_buf_adjust(V);
        reovim_upcall_l2_diffanchors_changed(B) -> N;
        reovim_upcall_l2_diffopt_changed() -> N;
        reovim_upcall_l2_diffopt_horizontal() -> B;
        reovim_upcall_l2_diffopt_closeoff() -> B;
        reovim_upcall_l2_diffopt_hiddenoff() -> B;
        reovim_upcall_l2_diff_clear(V);
        reovim_upcall_l2_diff_win_options(V, B);
        reovim_upcall_l2_diff_cluster(*const u8) -> N;
        reovim_upcall_l2_diff_fold(N) -> N;
        reovim_upcall_l2_diff_xdiff_out(N, N, N, N, V) -> N;
        reovim_upcall_l4d_diff_buf_add(V);
        reovim_upcall_l4d_diff_invalidate(V);
        reovim_upcall_l4d_diff_win_options(V, B);
        reovim_upcall_l4d_diff_clear(V);
        reovim_upcall_l4d_diff_set_topline(V, V);
        reovim_upcall_l4d_diff_internal() -> N;
        reovim_upcall_l4d_diff_update_line(N);
        reovim_upcall_l4d_diff_change_parse(CV, CV, *mut N, *mut N) -> B;
        reovim_upcall_l4d_diff_check_with_linestatus(V, N, *mut N) -> N;
        reovim_upcall_l4d_diff_check_fill(V, N) -> N;
        reovim_upcall_l4d_diff_find_change(V, N, V) -> B;
        reovim_upcall_l4d_diff_infold(V, N) -> B;
        reovim_upcall_l4d_diffopt_filler() -> B;
        reovim_upcall_l4d_nv_diffgetput(B, usize);
        reovim_upcall_l4d_diff_move_to(N, N) -> N;
        reovim_upcall_l4d_diff_get_corresponding_line(V, N) -> N;
        reovim_upcall_l4d_diff_lnum_win(N, V) -> N;
        reovim_upcall_l4d_diff_redraw(B);
        reovim_upcall_l4d_diff_mark_adjust(V, N, N, N, N);
        reovim_upcall_l4d_ex_diffupdate(V);
        reovim_upcall_l4d_ex_diffpatch(V);
        reovim_upcall_l4d_ex_diffsplit(V);
        reovim_upcall_l4d_ex_diffthis(V);
        reovim_upcall_l4d_ex_diffoff(V);
        reovim_upcall_l4d_ex_diffgetput(V);
        reovim_upcall_l4d_f_diff_filler(*mut Value, *mut Value);
        reovim_upcall_l4d_f_diff_hlID(*mut Value, *mut Value);
        f_matchfuzzy(*mut Value, *mut Value, V);
        f_matchfuzzypos(*mut Value, *mut Value, V);
        reovim_upcall_l4d_fuzzy_match(*mut u8, *const u8, B, *mut N, *mut u32, N) -> B;
        reovim_upcall_l4d_fuzzy_match_str(*mut u8, *const u8) -> N;
        reovim_upcall_l4d_fuzzy_match_str_with_pos(*mut u8, *const u8) -> *mut crate::garray::GArray;
        reovim_upcall_l4d_fuzzy_match_str_in_line(*mut *mut u8, *mut u8, *mut N, *mut crate::value::mbyte::Position, *mut N) -> B;
        reovim_upcall_l4d_fuzzy_search_for_match(V, *mut crate::value::mbyte::Position, *mut u8, N, *mut crate::value::mbyte::Position, *mut N, *mut *mut u8, *mut N) -> B;
        reovim_upcall_l4d_fuzzy_fuzzymatches_to_strmatches(V, *mut *mut *mut u8, N, B);
        reovim_upcall_l4d_fuzzy_dump_stats();
        reovim_upcall_l2_init_highlight(B, B);
        reovim_upcall_l2_highlight_changed();
        reovim_upcall_l2_syn_check_group(*const u8, usize) -> N;
        reovim_upcall_l2_group_syn_id2attr(N) -> N;
        reovim_upcall_l2_get_highlight_name(V, N) -> *mut u8;
        reovim_upcall_l4d_hg_syn_check_group(*const u8, usize) -> N;
        reovim_upcall_l4d_hg_syn_name2id(*const u8) -> N;
        reovim_upcall_l4d_hg_syn_name2id_len(*const u8, usize) -> N;
        reovim_upcall_l4d_hg_syn_name2attr(*const u8) -> N;
        reovim_upcall_l4d_hg_syn_id2attr(N) -> N;
        reovim_upcall_l4d_hg_syn_id2name(N) -> *mut u8;
        reovim_upcall_l4d_hg_syn_ns_id2attr(N, N, *mut B) -> N;
        reovim_upcall_l4d_hg_syn_get_final_id(N) -> N;
        reovim_upcall_l4d_hg_set_hl_group(N, crate::highlight::HlAttrs, *const u8, N);
        reovim_upcall_l4d_hg_name_to_color(*const u8, *mut N) -> N;
        reovim_upcall_l4d_hg_name_to_ctermcolor(*const u8) -> N;
        reovim_upcall_l4d_hg_attr_set_all();
        reovim_upcall_l4d_hg_changed();
        reovim_upcall_l4d_hg_init(B, B);
        reovim_upcall_l4d_hg_free_all();
        reovim_upcall_l4d_hg_do_highlight(*const u8, B, B);
        reovim_upcall_l4d_hg_load_colors(*mut u8) -> N;
        reovim_upcall_l4d_hg_set_context_cmd(*mut u8, *const u8);
        reovim_upcall_l4d_hg_get_name(V, N) -> *mut u8;
        reovim_upcall_l4d_hg_get_name_ext(V, N, B) -> *const u8;
        reovim_upcall_l4d_hg_color(N, *const u8, N) -> *const u8;
        reovim_upcall_l4d_hg_exists(*const u8) -> N;
        reovim_upcall_l4d_hg_has_attr(N, N, N) -> *const u8;
        reovim_upcall_l2_hl_combine_attr(N, N) -> N;
        reovim_upcall_l2_hl_invalidate_blends();
        reovim_upcall_l2_ns_hl_def(N, N, crate::highlight::HlAttrs, N, V);
        reovim_upcall_l2_dump_hl_inspect_stats();
        reovim_upcall_l4d_hl_check_ns();
        reovim_upcall_l4d_hl_combine_attr(N, N) -> N;
        reovim_upcall_l4d_hl_add_url(N, *const u8) -> N;
        reovim_upcall_l4d_hl_init();
        reovim_upcall_l4d_hl_clear_tables(B);
        reovim_upcall_l2_extmark_free_all(V);
        reovim_upcall_l2_extmark_clear(V, u32, N, N, N, N) -> B;
        reovim_upcall_l2_extmark_splice_cols(V, N, N, N, N, N);
        reovim_upcall_l4d_em_splice(V, N, N, N, N, isize, N, N, isize, N);
        reovim_upcall_l4d_em_splice_cols(V, N, N, N, N, N);
        reovim_upcall_l4d_em_splice_delete(V, N, N, N, N, *mut crate::decoration::NativeVec<crate::extmark::UndoObject>, B, N);
        reovim_upcall_l4d_em_move_region(V, N, N, isize, N, N, isize, N, N, isize, N);
        reovim_upcall_l4d_em_adjust(V, N, N, N, N, N);
        reovim_upcall_l4d_em_apply_undo(crate::extmark::UndoObject, B);
        reovim_upcall_l4d_em_set(V, u32, *mut u32, N, N, N, N, crate::decoration::InlineDecoration, u16, B, B, B, B, V);
        reovim_upcall_l4d_em_clear(V, u32, N, N, N, N) -> B;
        reovim_upcall_l2_bump_decor_provider_hl_valid(N);
        reovim_upcall_l2_decor_conceal_line(V, N, B) -> B;
        reovim_upcall_l2_clear_virttext(V);
        reovim_upcall_l3_decor_spell_col(V, N, *mut N, N) -> N;
        reovim_upcall_l3_decor_state_push() -> V;
        reovim_upcall_l3_decor_state_pop(V);
        reovim_upcall_l4d_decor_free_all_mem();
        reovim_upcall_l4d_decor_next_virt_text_chunk(crate::decoration::NativeVec<crate::decoration::VirtChunk>, *mut usize, *mut N) -> *mut u8;
        reovim_upcall_l4d_decor_clear_virttext(*mut crate::decoration::NativeVec<crate::decoration::VirtChunk>);
        reovim_upcall_l4d_decor_win_lines_concealed(V) -> B;
        reovim_upcall_l4d_decor_conceal_line(V, N, B) -> B;
        reovim_upcall_l4d_decor_bufhl_add_hl_pos_offset(V, N, N, crate::decoration::MarkPos, crate::decoration::MarkPos, N);
        reovim_upcall_l4d_decor_virt_lines(V, N, N, *mut N, *mut crate::decoration::NativeVec<crate::decoration::VirtLine>, B) -> N;
        reovim_upcall_l4d_decor_visible_ns(u32, V) -> B;
        reovim_upcall_l2_path_get_cmd_output(*mut u8, *mut u8, N, *mut usize) -> *mut u8;
        reovim_upcall_l2_path_os_expand_wildcards(N, *mut *mut u8, *mut N, *mut *mut *mut u8, N) -> N;
        reovim_upcall_l4d_os_call_shell(*mut u8, N, *mut u8) -> N;
        reovim_upcall_l4d_os_system(*mut *mut u8, *const u8, usize, *mut *mut u8, *mut usize) -> N;
        reovim_upcall_l4d_fuzzy_match_score(*const u8, usize, *const u8, usize, *mut i64) -> B;
    }
}
