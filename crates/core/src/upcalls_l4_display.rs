//! Link-time downcalls from `reovim-state` (and sibling crates) into L4 `reovim-display`.
#![allow(clippy::missing_safety_doc)]

use core::ffi::c_void;

type V = *mut c_void;
type N = i32;
type B = bool;

#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    pub fn reovim_upcall_l4d_diff_buf_add(buf: V);
    pub fn reovim_upcall_l4d_diff_invalidate(buf: V);
    pub fn reovim_upcall_l4d_diff_win_options(wp: V, addbuf: B);
    pub safe fn reovim_upcall_l4d_diff_internal() -> N;
    pub safe fn reovim_upcall_l4d_diff_update_line(lnum: N);
    pub fn reovim_upcall_l4d_diff_infold(wp: V, lnum: N) -> B;
    pub fn reovim_upcall_l4d_diff_lnum_win(lnum: N, wp: V) -> N;
    pub fn reovim_upcall_l4d_ex_diffupdate(eap: V);
    pub fn reovim_upcall_l4d_ex_diffpatch(eap: V);
    pub fn reovim_upcall_l4d_ex_diffsplit(eap: V);
    pub fn reovim_upcall_l4d_ex_diffthis(eap: V);
    pub fn reovim_upcall_l4d_ex_diffoff(eap: V);
    pub fn reovim_upcall_l4d_ex_diffgetput(eap: V);
    pub fn reovim_upcall_l4d_fuzzy_match(
        text: *mut u8,
        pattern: *const u8,
        sequence: B,
        score: *mut N,
        matches: *mut u32,
        maximum_matches: N,
    ) -> B;
    pub fn reovim_upcall_l4d_fuzzy_match_str(text: *mut u8, pattern: *const u8) -> N;
    pub fn reovim_upcall_l4d_fuzzy_fuzzymatches_to_strmatches(
        fuzzy: V,
        matches: *mut *mut *mut u8,
        count: N,
        functions: B,
    );
    pub safe fn reovim_upcall_l4d_fuzzy_dump_stats();
    pub fn reovim_upcall_l4d_hg_syn_name2id(name: *const u8) -> N;
    pub fn reovim_upcall_l4d_hg_syn_name2id_len(name: *const u8, len: usize) -> N;
    pub safe fn reovim_upcall_l4d_hg_syn_id2attr(id: N) -> N;
    pub fn reovim_upcall_l4d_hg_syn_ns_id2attr(ns_id: N, hl_id: N, optional: *mut B) -> N;
    pub safe fn reovim_upcall_l4d_hg_changed();
    pub fn reovim_upcall_l4d_hg_init(both: B, reset: B);
    pub safe fn reovim_upcall_l4d_hg_free_all();
    pub safe fn reovim_upcall_l4d_hl_combine_attr(low: N, high: N) -> N;
    pub safe fn reovim_upcall_l4d_hl_init();
    pub safe fn reovim_upcall_l4d_hl_clear_tables(reinit: B);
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
    pub safe fn reovim_upcall_l4d_em_replace_bytes(row: N, col: N, count: N);
    pub fn reovim_upcall_l4d_em_adjust(
        buf: V,
        line1: N,
        line2: N,
        amount: N,
        amount_after: N,
        undo: N,
    );
    pub fn reovim_upcall_l4d_em_apply_undo(undo_info: reovim_storage::undo::UndoObject, undo: B);
    pub fn reovim_upcall_l4d_decor_free_all_mem();
    pub fn reovim_upcall_l4d_decor_next_virt_text_chunk(
        text: crate::decoration::NativeVec<crate::decoration::VirtChunk>,
        position: *mut usize,
        attr: *mut N,
    ) -> *mut u8;
    pub fn reovim_upcall_l4d_decor_clear_virttext(
        text: *mut crate::decoration::NativeVec<crate::decoration::VirtChunk>,
    );
    pub safe fn reovim_upcall_l4d_decor_conceal_line(
        w: reovim_base::typed_refs::LiveWindow<'_>,
        row: N,
        check_cursor: B,
    ) -> B;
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
}

unsafe extern "Rust" {
    /// The number of the highlight group `name`, which is added when it is new. 0 when it cannot be.
    pub safe fn reovim_upcall_l4d_hg_check_group(name: &[u8]) -> N;
}

// The argument is lent here, so the Rust ABI is used.
unsafe extern "Rust" {
    /// Sets what the argument of `:highlight` completes to.
    pub safe fn reovim_upcall_l4d_hg_set_context_cmd(
        xp: &reovim_base::expand::Expand,
        argument: &core::ffi::CStr,
    );
}

// The names that the generic completion asks for one at a time: the completion is lent, so the
// Rust ABI is used.
unsafe extern "Rust" {
    pub safe fn reovim_upcall_l4d_hg_get_name(xp: &reovim_base::expand::Expand, idx: N) -> *mut u8;
    /// How well `text` matches `pattern`; `None` when it does not.
    pub safe fn reovim_upcall_l4d_fuzzy_score(text: &[u8], pattern: &[u8]) -> Option<N>;
}

#[cfg(test)]
mod link_test_stubs {
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4d_hg_check_group(_: &[u8]) -> N {
        0
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4d_hg_get_name(_: &reovim_base::expand::Expand, _: N) -> *mut u8 {
        core::ptr::null_mut()
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4d_fuzzy_score(_: &[u8], _: &[u8]) -> Option<N> {
        None
    }

    #[allow(unused_imports)]
    use super::*;
    crate::upcall_link_test_stubs! {
        reovim_upcall_l2_diff_mode_buf(V) -> B;
        reovim_upcall_l2_diff_buf_delete(V, N);
        reovim_upcall_l2_diff_buf_adjust(reovim_base::typed_refs::LiveWindow<'_>);
        reovim_upcall_l2_diffanchors_changed(B) -> N;
        reovim_upcall_l2_diffopt_changed() -> N;
        reovim_upcall_l2_diffopt_horizontal() -> B;
        reovim_upcall_l2_diffopt_closeoff() -> B;
        reovim_upcall_l2_diffopt_hiddenoff() -> B;
        reovim_upcall_l2_diff_xdiff_out(N, N, N, N, V) -> N;
        reovim_upcall_l4d_diff_buf_add(V);
        reovim_upcall_l4d_diff_invalidate(V);
        reovim_upcall_l4d_diff_win_options(V, B);
        reovim_upcall_l4d_diff_internal() -> N;
        reovim_upcall_l4d_diff_update_line(N);
        reovim_upcall_l4d_diff_infold(V, N) -> B;
        reovim_upcall_l4d_diff_lnum_win(N, V) -> N;
        reovim_upcall_l4d_ex_diffupdate(V);
        reovim_upcall_l4d_ex_diffpatch(V);
        reovim_upcall_l4d_ex_diffsplit(V);
        reovim_upcall_l4d_ex_diffthis(V);
        reovim_upcall_l4d_ex_diffoff(V);
        reovim_upcall_l4d_ex_diffgetput(V);
        reovim_upcall_l4d_fuzzy_match(*mut u8, *const u8, B, *mut N, *mut u32, N) -> B;
        reovim_upcall_l4d_fuzzy_match_str(*mut u8, *const u8) -> N;
        reovim_upcall_l4d_fuzzy_fuzzymatches_to_strmatches(V, *mut *mut *mut u8, N, B);
        reovim_upcall_l4d_fuzzy_dump_stats();
        reovim_upcall_l4d_hg_syn_name2id(*const u8) -> N;
        reovim_upcall_l4d_hg_syn_name2id_len(*const u8, usize) -> N;
        reovim_upcall_l4d_hg_syn_id2attr(N) -> N;
        reovim_upcall_l4d_hg_syn_ns_id2attr(N, N, *mut B) -> N;
        reovim_upcall_l4d_hg_changed();
        reovim_upcall_l4d_hg_init(B, B);
        reovim_upcall_l4d_hg_free_all();
        reovim_upcall_l2_hl_invalidate_blends();
        reovim_upcall_l2_ns_link_group(N, N, N);
        reovim_upcall_l2_dump_hl_inspect_stats();
        reovim_upcall_l4d_hl_combine_attr(N, N) -> N;
        reovim_upcall_l4d_hl_init();
        reovim_upcall_l4d_hl_clear_tables(B);
        reovim_upcall_l2_extmark_free_all(V);
        reovim_upcall_l2_extmark_clear(V, u32, N, N, N, N) -> B;
        reovim_upcall_l4d_em_splice(V, N, N, N, N, isize, N, N, isize, N);
        reovim_upcall_l4d_em_splice_cols(V, N, N, N, N, N);
        reovim_upcall_l4d_em_replace_bytes(N, N, N);
        reovim_upcall_l4d_em_adjust(V, N, N, N, N, N);
        reovim_upcall_l4d_em_apply_undo(reovim_storage::undo::UndoObject, B);
        reovim_upcall_l2_bump_decor_provider_hl_valid(N);
        reovim_upcall_l3_decor_spell_col(V, N, *mut N, N) -> N;
        reovim_upcall_l3_decor_state_push() -> V;
        reovim_upcall_l3_decor_state_pop(V);
        reovim_upcall_l4d_decor_free_all_mem();
        reovim_upcall_l4d_decor_next_virt_text_chunk(crate::decoration::NativeVec<crate::decoration::VirtChunk>, *mut usize, *mut N) -> *mut u8;
        reovim_upcall_l4d_decor_clear_virttext(*mut crate::decoration::NativeVec<crate::decoration::VirtChunk>);
        reovim_upcall_l4d_decor_conceal_line(reovim_base::typed_refs::LiveWindow<'_>, N, B) -> B;
        reovim_upcall_l2_path_get_cmd_output(*mut u8, *mut u8, N, *mut usize) -> *mut u8;
        reovim_upcall_l2_path_os_expand_wildcards(N, *mut *mut u8, *mut N, *mut *mut *mut u8, N) -> N;
        reovim_upcall_l4d_os_call_shell(*mut u8, N, *mut u8) -> N;
        reovim_upcall_l4d_os_system(*mut *mut u8, *const u8, usize, *mut *mut u8, *mut usize) -> N;
    }
}
