//! Compile-time signature verification for L4 `reovim-display` upcalls.
use crate::upcalls_l4_display as decls;
use crate::value::Value;
use core::ffi::c_void;
use reovim_display::upcall_exports as defs;

type V = *mut c_void;
type CV = *const c_void;
type N = i32;
type B = bool;

macro_rules! c {
    ($name:ident, ($($arg:ty),* $(,)?) -> $ret:ty) => {
        const _: () = {
            let _: unsafe extern "C-unwind" fn($($arg),*) -> $ret = decls::$name;
            let _: unsafe extern "C-unwind" fn($($arg),*) -> $ret = defs::$name;
        };
    };
    ($name:ident, ($($arg:ty),* $(,)?)) => {
        const _: () = {
            let _: unsafe extern "C-unwind" fn($($arg),*) = decls::$name;
            let _: unsafe extern "C-unwind" fn($($arg),*) = defs::$name;
        };
    };
}

macro_rules! c_l2 {
    ($name:ident, ($($arg:ty),* $(,)?) -> $ret:ty) => {
        const _: () = {
            let _: unsafe extern "C-unwind" fn($($arg),*) -> $ret = reovim_state::upcalls_l2::$name;
            let _: unsafe extern "C-unwind" fn($($arg),*) -> $ret = defs::$name;
        };
    };
    ($name:ident, ($($arg:ty),* $(,)?)) => {
        const _: () = {
            let _: unsafe extern "C-unwind" fn($($arg),*) = reovim_state::upcalls_l2::$name;
            let _: unsafe extern "C-unwind" fn($($arg),*) = defs::$name;
        };
    };
}

// Moved L2 diff upcalls.
c_l2!(reovim_upcall_l2_diff_mode_buf, (V) -> B);
c_l2!(reovim_upcall_l2_diff_buf_add, (V) -> B);
c_l2!(reovim_upcall_l2_diff_buf_delete, (V, *mut B, N));
c_l2!(reovim_upcall_l2_diff_buf_adjust, (V));
c_l2!(reovim_upcall_l2_diffanchors_changed, (B) -> N);
c_l2!(reovim_upcall_l2_diffopt_changed, () -> N);
c_l2!(reovim_upcall_l2_diffopt_horizontal, () -> B);
c_l2!(reovim_upcall_l2_diffopt_closeoff, () -> B);
c_l2!(reovim_upcall_l2_diffopt_hiddenoff, () -> B);
c_l2!(reovim_upcall_l2_diff_clear, (V));
c_l2!(reovim_upcall_l2_diff_win_options, (V, B));
const _: unsafe extern "C-unwind" fn(*const u8) -> i32 =
    reovim_storage::upcalls::reovim_upcall_l2_diff_cluster;
const _: unsafe extern "C-unwind" fn(*const u8) -> i32 = defs::reovim_upcall_l2_diff_cluster;
const _: unsafe extern "C-unwind" fn(i32) -> i32 =
    reovim_storage::upcalls::reovim_upcall_l2_diff_fold;
const _: unsafe extern "C-unwind" fn(i32) -> i32 = defs::reovim_upcall_l2_diff_fold;
const _: unsafe extern "C-unwind" fn(i32, i32, i32, i32, *mut c_void) -> i32 =
    reovim_storage::upcalls::reovim_upcall_l2_diff_xdiff_out;
const _: unsafe extern "C-unwind" fn(i32, i32, i32, i32, *mut c_void) -> i32 =
    defs::reovim_upcall_l2_diff_xdiff_out;

// L4 display (`diff`) upcalls.
c!(reovim_upcall_l4d_diff_buf_add, (V));
c!(reovim_upcall_l4d_diff_invalidate, (V));
c!(reovim_upcall_l4d_diff_win_options, (V, B));
c!(reovim_upcall_l4d_diff_clear, (V));
c!(reovim_upcall_l4d_diff_set_topline, (V, V));
c!(reovim_upcall_l4d_diff_internal, () -> N);
c!(reovim_upcall_l4d_diff_update_line, (N));
c!(reovim_upcall_l4d_diff_change_parse, (CV, CV, *mut N, *mut N) -> B);
c!(reovim_upcall_l4d_diff_check_with_linestatus, (V, N, *mut N) -> N);
c!(reovim_upcall_l4d_diff_check_fill, (V, N) -> N);
c!(reovim_upcall_l4d_diff_find_change, (V, N, V) -> B);
c!(reovim_upcall_l4d_diff_infold, (V, N) -> B);
c!(reovim_upcall_l4d_diffopt_filler, () -> B);
c!(reovim_upcall_l4d_nv_diffgetput, (B, usize));
c!(reovim_upcall_l4d_diff_move_to, (N, N) -> N);
c!(reovim_upcall_l4d_diff_get_corresponding_line, (V, N) -> N);
c!(reovim_upcall_l4d_diff_lnum_win, (N, V) -> N);
c!(reovim_upcall_l4d_diff_redraw, (B));
c!(reovim_upcall_l4d_diff_mark_adjust, (V, N, N, N, N));
c!(reovim_upcall_l4d_ex_diffupdate, (V));
c!(reovim_upcall_l4d_ex_diffpatch, (V));
c!(reovim_upcall_l4d_ex_diffsplit, (V));
c!(reovim_upcall_l4d_ex_diffthis, (V));
c!(reovim_upcall_l4d_ex_diffoff, (V));
c!(reovim_upcall_l4d_ex_diffgetput, (V));
c!(reovim_upcall_l4d_f_diff_filler, (*mut Value, *mut Value));
c!(reovim_upcall_l4d_f_diff_hlID, (*mut Value, *mut Value));

// L4 display (`fuzzy`) upcalls.
c!(reovim_upcall_l4d_fuzzy_match, (*mut u8, *const u8, B, *mut N, *mut u32, N) -> B);
c!(reovim_upcall_l4d_fuzzy_match_str, (*mut u8, *const u8) -> N);
c!(reovim_upcall_l4d_fuzzy_match_str_with_pos, (*mut u8, *const u8) -> *mut crate::garray::GArray);
c!(reovim_upcall_l4d_fuzzy_match_str_in_line, (*mut *mut u8, *mut u8, *mut N, *mut crate::value::mbyte::Position, *mut N) -> B);
c!(reovim_upcall_l4d_fuzzy_search_for_match, (V, *mut crate::value::mbyte::Position, *mut u8, N, *mut crate::value::mbyte::Position, *mut N, *mut *mut u8, *mut N) -> B);
c!(
    reovim_upcall_l4d_fuzzy_fuzzymatches_to_strmatches,
    (V, *mut *mut *mut u8, N, B)
);
c!(reovim_upcall_l4d_fuzzy_dump_stats, ());
c!(reovim_upcall_l4d_fuzzy_match_score, (*const u8, usize, *const u8, usize, *mut i64) -> B);

// Moved L2 highlight_group upcalls.
c_l2!(reovim_upcall_l2_init_highlight, (B, B));
c_l2!(reovim_upcall_l2_highlight_changed, ());
c_l2!(reovim_upcall_l2_syn_check_group, (*const u8, usize) -> N);
c_l2!(reovim_upcall_l2_group_syn_id2attr, (N) -> N);
c_l2!(reovim_upcall_l2_get_highlight_name, (V, N) -> *mut u8);

// L4 display (`highlight_group`) upcalls.
c!(reovim_upcall_l4d_hg_syn_check_group, (*const u8, usize) -> N);
c!(reovim_upcall_l4d_hg_syn_name2id, (*const u8) -> N);
c!(reovim_upcall_l4d_hg_syn_name2id_len, (*const u8, usize) -> N);
c!(reovim_upcall_l4d_hg_syn_name2attr, (*const u8) -> N);
c!(reovim_upcall_l4d_hg_syn_id2attr, (N) -> N);
c!(reovim_upcall_l4d_hg_syn_id2name, (N) -> *mut u8);
c!(reovim_upcall_l4d_hg_syn_ns_id2attr, (N, N, *mut B) -> N);
c!(reovim_upcall_l4d_hg_syn_get_final_id, (N) -> N);
c!(
    reovim_upcall_l4d_hg_set_hl_group,
    (N, crate::highlight::HlAttrs, *const u8, N)
);
c!(reovim_upcall_l4d_hg_name_to_color, (*const u8, *mut N) -> N);
c!(reovim_upcall_l4d_hg_name_to_ctermcolor, (*const u8) -> N);
c!(reovim_upcall_l4d_hg_attr_set_all, ());
c!(reovim_upcall_l4d_hg_changed, ());
c!(reovim_upcall_l4d_hg_init, (B, B));
c!(reovim_upcall_l4d_hg_free_all, ());
c!(reovim_upcall_l4d_hg_do_highlight, (*const u8, B, B));
c!(reovim_upcall_l4d_hg_load_colors, (*mut u8) -> N);
c!(reovim_upcall_l4d_hg_set_context_cmd, (*mut u8, *const u8));
c!(reovim_upcall_l4d_hg_get_name, (V, N) -> *mut u8);
c!(reovim_upcall_l4d_hg_get_name_ext, (V, N, B) -> *const u8);
c!(reovim_upcall_l4d_hg_color, (N, *const u8, N) -> *const u8);
c!(reovim_upcall_l4d_hg_exists, (*const u8) -> N);
c!(reovim_upcall_l4d_hg_has_attr, (N, N, N) -> *const u8);

// Moved L2 highlight_core upcalls.
c_l2!(reovim_upcall_l2_hl_combine_attr, (N, N) -> N);
c_l2!(reovim_upcall_l2_hl_invalidate_blends, ());
c_l2!(
    reovim_upcall_l2_ns_hl_def,
    (N, N, crate::highlight::HlAttrs, N, V)
);
c_l2!(reovim_upcall_l2_dump_hl_inspect_stats, ());

// L4 display (`highlight_core`) upcalls.
c!(reovim_upcall_l4d_hl_check_ns, ());
c!(reovim_upcall_l4d_hl_combine_attr, (N, N) -> N);
c!(reovim_upcall_l4d_hl_add_url, (N, *const u8) -> N);
c!(reovim_upcall_l4d_hl_init, ());
c!(reovim_upcall_l4d_hl_clear_tables, (B));

// Moved L2 extmark upcalls.
c_l2!(reovim_upcall_l2_extmark_free_all, (V));
c_l2!(reovim_upcall_l2_extmark_clear, (V, u32, N, N, N, N) -> B);
c_l2!(reovim_upcall_l2_extmark_splice_cols, (V, N, N, N, N, N));

// L4 display (`extmark`) upcalls.
c!(
    reovim_upcall_l4d_em_splice,
    (V, N, N, N, N, isize, N, N, isize, N)
);
c!(reovim_upcall_l4d_em_splice_cols, (V, N, N, N, N, N));
c!(
    reovim_upcall_l4d_em_splice_delete,
    (
        V,
        N,
        N,
        N,
        N,
        *mut crate::decoration::NativeVec<crate::extmark::UndoObject>,
        B,
        N
    )
);
c!(
    reovim_upcall_l4d_em_move_region,
    (V, N, N, isize, N, N, isize, N, N, isize, N)
);
c!(reovim_upcall_l4d_em_adjust, (V, N, N, N, N, N));
c!(
    reovim_upcall_l4d_em_apply_undo,
    (crate::extmark::UndoObject, B)
);
c!(
    reovim_upcall_l4d_em_set,
    (
        V,
        u32,
        *mut u32,
        N,
        N,
        N,
        N,
        crate::decoration::InlineDecoration,
        u16,
        B,
        B,
        B,
        B,
        V
    )
);
c!(reovim_upcall_l4d_em_clear, (V, u32, N, N, N, N) -> B);

// Moved L2/L3 decoration upcalls.
c_l2!(reovim_upcall_l2_bump_decor_provider_hl_valid, (N));
c_l2!(reovim_upcall_l2_decor_conceal_line, (V, N, B) -> B);
c_l2!(reovim_upcall_l2_clear_virttext, (V));
const _: unsafe extern "C-unwind" fn(V, N, *mut N, N) -> N =
    reovim_text::upcalls::reovim_upcall_l3_decor_spell_col;
const _: unsafe extern "C-unwind" fn(V, N, *mut N, N) -> N = defs::reovim_upcall_l3_decor_spell_col;
const _: unsafe extern "C-unwind" fn() -> V =
    reovim_text::upcalls::reovim_upcall_l3_decor_state_push;
const _: unsafe extern "C-unwind" fn() -> V = defs::reovim_upcall_l3_decor_state_push;
const _: unsafe extern "C-unwind" fn(V) = reovim_text::upcalls::reovim_upcall_l3_decor_state_pop;
const _: unsafe extern "C-unwind" fn(V) = defs::reovim_upcall_l3_decor_state_pop;

// L4 display (`decoration`) upcalls.
c!(reovim_upcall_l4d_decor_free_all_mem, ());
c!(reovim_upcall_l4d_decor_next_virt_text_chunk, (crate::decoration::NativeVec<crate::decoration::VirtChunk>, *mut usize, *mut N) -> *mut u8);
c!(
    reovim_upcall_l4d_decor_clear_virttext,
    (*mut crate::decoration::NativeVec<crate::decoration::VirtChunk>)
);
c!(reovim_upcall_l4d_decor_win_lines_concealed, (V) -> B);
c!(reovim_upcall_l4d_decor_conceal_line, (V, N, B) -> B);
c!(
    reovim_upcall_l4d_decor_bufhl_add_hl_pos_offset,
    (
        V,
        N,
        N,
        crate::decoration::MarkPos,
        crate::decoration::MarkPos,
        N
    )
);
c!(reovim_upcall_l4d_decor_virt_lines, (V, N, N, *mut N, *mut crate::decoration::NativeVec<crate::decoration::VirtLine>, B) -> N);
c!(reovim_upcall_l4d_decor_visible_ns, (u32, V) -> B);

// L4 display (`os_shell`) upcalls.
c!(reovim_upcall_l2_path_get_cmd_output, (*mut u8, *mut u8, N, *mut usize) -> *mut u8);
c!(reovim_upcall_l2_path_os_expand_wildcards, (N, *mut *mut u8, *mut N, *mut *mut *mut u8, N) -> N);
c!(reovim_upcall_l4d_os_call_shell, (*mut u8, N, *mut u8) -> N);
c!(reovim_upcall_l4d_os_system, (*mut *mut u8, *const u8, usize, *mut *mut u8, *mut usize) -> N);
