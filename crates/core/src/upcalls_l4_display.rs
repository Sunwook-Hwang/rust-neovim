//! Link-time downcalls from `reovim-state` (and sibling crates) into L4 `reovim-display`.
#![allow(clippy::missing_safety_doc)]

use core::ffi::c_void;
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, LiveWindow};

type V = *mut c_void;
type N = i32;
type B = bool;

#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    pub safe fn reovim_upcall_l4d_diff_invalidate(buf: V);
    pub safe fn reovim_upcall_l4d_diff_internal() -> N;
    pub safe fn reovim_upcall_l4d_diff_update_line(lnum: N);
    pub safe fn reovim_upcall_l4d_fuzzy_dump_stats();
    pub safe fn reovim_upcall_l4d_hg_syn_id2attr(id: N) -> N;
    pub safe fn reovim_upcall_l4d_hg_changed();
    pub safe fn reovim_upcall_l4d_hg_init(both: B, reset: B);
    pub safe fn reovim_upcall_l4d_hg_free_all();
    pub safe fn reovim_upcall_l4d_hl_combine_attr(low: N, high: N) -> N;
    pub safe fn reovim_upcall_l4d_hl_init();
    pub safe fn reovim_upcall_l4d_hl_clear_tables(reinit: B);
    pub safe fn reovim_upcall_l4d_em_replace_bytes(row: N, col: N, count: N);
    pub safe fn reovim_upcall_l4d_em_apply_undo(
        undo_info: &reovim_storage::undo::UndoObject,
        undo: B,
    );
    pub safe fn reovim_upcall_l4d_decor_free_all_mem();
}

unsafe extern "Rust" {
    pub safe fn reovim_upcall_l4d_diff_buf_add(buf: LiveBuffer<'_>);
    pub safe fn reovim_upcall_l4d_diff_win_options(wp: LiveWindow<'_>, addbuf: B);
    pub safe fn reovim_upcall_l4d_diff_infold(wp: LiveWindow<'_>, lnum: N) -> B;
    pub safe fn reovim_upcall_l4d_diff_lnum_win(lnum: N, wp: LiveWindow<'_>) -> N;
    pub safe fn reovim_upcall_l4d_em_splice(
        buf: &mut LiveBufferMut<'_>,
        row: i32,
        col: i32,
        old: reovim_storage::undo::extmark::Extent,
        new: reovim_storage::undo::extmark::Extent,
        undo: i32,
    );
    pub safe fn reovim_upcall_l4d_em_splice_cols(
        buf: &mut LiveBufferMut<'_>,
        row: i32,
        col: i32,
        old_col: i32,
        new_col: i32,
        undo: i32,
    );
    pub safe fn reovim_upcall_l4d_em_adjust(
        buf: &mut LiveBufferMut<'_>,
        line1: i32,
        line2: i32,
        amount: i32,
        amount_after: i32,
        undo: i32,
    );
    pub safe fn reovim_upcall_l4d_decor_conceal_line(
        w: reovim_base::typed_refs::LiveWindow<'_>,
        row: N,
        check_cursor: B,
    ) -> B;
}

unsafe extern "Rust" {
    /// What the shell writes for `cmd`; `None`, and the user knows why, when it did not run.
    pub safe fn reovim_upcall_l2_path_get_cmd_output(
        cmd: &core::ffi::CStr,
        flags: i32,
    ) -> Option<Vec<u8>>;
    pub safe fn reovim_upcall_l4d_os_call_shell(
        command: Option<&core::ffi::CStr>,
        flags: N,
        extra: Option<&core::ffi::CStr>,
    ) -> N;
    /// Runs `argv` with `input`; gives its exit status and all that it wrote.
    pub safe fn reovim_upcall_l4d_os_system(
        argv: Vec<std::ffi::CString>,
        input: Vec<u8>,
    ) -> (i32, Vec<u8>);
    pub safe fn reovim_upcall_l4d_hg_syn_name2id(name: &core::ffi::CStr) -> N;
    /// The number of the highlight group `name`, 0 when there is none.
    pub safe fn reovim_upcall_l4d_hg_lookup(name: &[u8]) -> N;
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
    pub safe fn reovim_upcall_l4d_hg_get_name(
        xp: &reovim_base::expand::Expand,
        idx: N,
        take: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool;
    /// How well `text` matches `pattern`; `None` when it does not.
    pub safe fn reovim_upcall_l4d_fuzzy_score(text: &[u8], pattern: &[u8]) -> Option<N>;
    /// Whether each word of `pattern` matches `text`; the places go to `positions`.
    pub safe fn reovim_upcall_l4d_fuzzy_match_words(
        text: &[u8],
        pattern: &[u8],
        positions: &mut [u32],
    ) -> bool;
}

#[cfg(test)]
mod link_test_stubs {
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4d_hg_check_group(_: &[u8]) -> N {
        0
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4d_hg_get_name(
        _: &reovim_base::expand::Expand,
        _: N,
        _: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool {
        false
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4d_fuzzy_score(_: &[u8], _: &[u8]) -> Option<N> {
        None
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4d_fuzzy_match_words(_: &[u8], _: &[u8], _: &mut [u32]) -> bool {
        false
    }

    #[allow(unused_imports)]
    use super::*;
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l2_path_get_cmd_output(_: &core::ffi::CStr, _: N) -> Option<Vec<u8>> {
        None
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4d_os_call_shell(
        _: Option<&core::ffi::CStr>,
        _: N,
        _: Option<&core::ffi::CStr>,
    ) -> N {
        0
    }

    crate::upcall_link_test_stubs! {
        reovim_upcall_l2_diffanchors_changed(B) -> N;
        reovim_upcall_l2_diffopt_changed() -> N;
        reovim_upcall_l2_diffopt_horizontal() -> B;
        reovim_upcall_l2_diffopt_closeoff() -> B;
        reovim_upcall_l2_diffopt_hiddenoff() -> B;
        reovim_upcall_l4d_diff_invalidate(V);
        reovim_upcall_l4d_diff_internal() -> N;
        reovim_upcall_l4d_diff_update_line(N);
        reovim_upcall_l4d_fuzzy_dump_stats();
        reovim_upcall_l4d_hg_syn_name2id(*const u8) -> N;
        reovim_upcall_l4d_hg_syn_id2attr(N) -> N;
        reovim_upcall_l4d_hg_changed();
        reovim_upcall_l4d_hg_init(B, B);
        reovim_upcall_l4d_hg_free_all();
        reovim_upcall_l2_hl_invalidate_blends();
        reovim_upcall_l2_ns_link_group(N, N, N);
        reovim_upcall_l2_dump_hl_inspect_stats();
        reovim_upcall_l4d_hl_combine_attr(N, N) -> N;
        reovim_upcall_l4d_hl_init();
        reovim_upcall_l4d_hl_clear_tables(B);
        reovim_upcall_l2_extmark_clear(V, u32, N, N, N, N) -> B;
        reovim_upcall_l4d_em_replace_bytes(N, N, N);
        reovim_upcall_l4d_em_apply_undo(&reovim_storage::undo::UndoObject, B);
        reovim_upcall_l2_bump_decor_provider_hl_valid(N);
        reovim_upcall_l4d_decor_free_all_mem();
    }
    crate::upcall_link_test_stubs! {
        rust:
        reovim_upcall_l2_diff_mode_buf(reovim_base::typed_refs::LiveBuffer<'_>) -> B;
        reovim_upcall_l2_diff_buf_delete(LiveBuffer<'_>, N);
        reovim_upcall_l2_diff_buf_adjust(reovim_base::typed_refs::LiveWindow<'_>);
        reovim_upcall_l4d_diff_buf_add(LiveBuffer<'_>);
        reovim_upcall_l4d_diff_win_options(LiveWindow<'_>, B);
        reovim_upcall_l4d_diff_infold(LiveWindow<'_>, N) -> B;
        reovim_upcall_l4d_diff_lnum_win(N, LiveWindow<'_>) -> N;
        reovim_upcall_l2_extmark_free_all(&mut LiveBufferMut<'_>);
        reovim_upcall_l4d_em_splice(&mut LiveBufferMut<'_>, N, N, reovim_storage::undo::extmark::Extent, reovim_storage::undo::extmark::Extent, N);
        reovim_upcall_l4d_em_splice_cols(&mut LiveBufferMut<'_>, N, N, N, N, N);
        reovim_upcall_l4d_em_adjust(&mut LiveBufferMut<'_>, N, N, N, N, N);
        reovim_upcall_l4d_decor_conceal_line(reovim_base::typed_refs::LiveWindow<'_>, N, B) -> B;
    }
}
