//! Compile-time signature verification for L4 `reovim-display` upcalls.
use crate::upcalls_l4_display as decls;
use core::ffi::c_void;
use reovim_base::typed_refs::{LiveBufferMut, LiveWindow};
use reovim_display::upcall_exports as defs;

type V = *mut c_void;
type N = i32;
type B = bool;

macro_rules! r {
    ($n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: fn($($t),*) $(-> $r)? = decls::$n;
        const _: fn($($t),*) $(-> $r)? = defs::$n;
    };
}
macro_rules! c {
    ($n:ident, rust ($($a:ty),* $(,)?) -> $r:ty) => {
        const _: () = { let _: fn($($a),*) -> $r = decls::$n; let _: fn($($a),*) -> $r = defs::$n; };
    };
    ($name:ident, ($($arg:ty),* $(,)?) -> $ret:ty) => {
        const _: () = {
            let _: extern "C-unwind" fn($($arg),*) -> $ret = decls::$name;
            let _: extern "C-unwind" fn($($arg),*) -> $ret = defs::$name;
        };
    };
    ($name:ident, ($($arg:ty),* $(,)?)) => {
        const _: () = {
            let _: extern "C-unwind" fn($($arg),*) = decls::$name;
            let _: extern "C-unwind" fn($($arg),*) = defs::$name;
        };
    };
    ($name:ident, rust ($($arg:ty),* $(,)?) -> $ret:ty) => {
        const _: () = {
            let _: fn($($arg),*) -> $ret = decls::$name;
            let _: fn($($arg),*) -> $ret = defs::$name;
        };
    };
    ($name:ident, rust ($($arg:ty),* $(,)?)) => {
        const _: () = {
            let _: fn($($arg),*) = decls::$name;
            let _: fn($($arg),*) = defs::$name;
        };
    };
}

macro_rules! c_l2 {
    ($name:ident, ($($arg:ty),* $(,)?) -> $ret:ty) => {
        const _: () = {
            let _: extern "C-unwind" fn($($arg),*) -> $ret = reovim_state::upcalls_l2::$name;
            let _: extern "C-unwind" fn($($arg),*) -> $ret = defs::$name;
        };
    };
    ($name:ident, ($($arg:ty),* $(,)?)) => {
        const _: () = {
            let _: extern "C-unwind" fn($($arg),*) = reovim_state::upcalls_l2::$name;
            let _: extern "C-unwind" fn($($arg),*) = defs::$name;
        };
    };
    ($name:ident, rust ($($arg:ty),* $(,)?) -> $ret:ty) => {
        const _: () = {
            let _: fn($($arg),*) -> $ret = reovim_state::upcalls_l2::$name;
            let _: fn($($arg),*) -> $ret = defs::$name;
        };
    };
    ($name:ident, rust ($($arg:ty),* $(,)?)) => {
        const _: () = {
            let _: fn($($arg),*) = reovim_state::upcalls_l2::$name;
            let _: fn($($arg),*) = defs::$name;
        };
    };
}

// Moved L2 diff upcalls.
c_l2!(
    reovim_upcall_l2_diff_mode_buf,
    rust(reovim_base::typed_refs::LiveBuffer<'_>) -> B
);
c_l2!(
    reovim_upcall_l2_diff_buf_delete,
    rust(reovim_base::typed_refs::LiveBuffer<'_>, N)
);
c_l2!(
    reovim_upcall_l2_diff_buf_adjust,
    rust(reovim_base::typed_refs::LiveWindow<'_>)
);
c_l2!(reovim_upcall_l2_diffanchors_changed, (B) -> N);
c_l2!(reovim_upcall_l2_diffopt_changed, () -> N);
c_l2!(reovim_upcall_l2_diffopt_horizontal, () -> B);
c_l2!(reovim_upcall_l2_diffopt_closeoff, () -> B);
c_l2!(reovim_upcall_l2_diffopt_hiddenoff, () -> B);

// L4 display (`diff`) upcalls.
c!(
    reovim_upcall_l4d_diff_buf_add,
    rust(reovim_base::typed_refs::LiveBuffer<'_>)
);
c!(reovim_upcall_l4d_diff_invalidate, (V));
c!(reovim_upcall_l4d_diff_win_options, rust(LiveWindow<'_>, B));
c!(reovim_upcall_l4d_diff_internal, () -> N);
c!(reovim_upcall_l4d_diff_update_line, (N));
c!(reovim_upcall_l4d_diff_infold, rust(LiveWindow<'_>, N) -> B);
c!(
    reovim_upcall_l4d_diff_lnum_win,
    rust(N, LiveWindow<'_>) -> N
);

// L4 display (`fuzzy`) upcalls.
c!(reovim_upcall_l4d_fuzzy_dump_stats, ());

// Moved L2 highlight_group upcalls.

// L4 display (`highlight_group`) upcalls.
const _: () = {
    let _: fn(&[u8]) -> N = decls::reovim_upcall_l4d_hg_check_group;
    let _: fn(&[u8]) -> N = defs::reovim_upcall_l4d_hg_check_group;
};
r!(reovim_upcall_l4d_hg_syn_name2id, (&core::ffi::CStr) -> N);
r!(reovim_upcall_l4d_hg_lookup, (&[u8]) -> N);
c!(reovim_upcall_l4d_hg_syn_id2attr, (N) -> N);
c!(reovim_upcall_l4d_hg_changed, ());
c!(reovim_upcall_l4d_hg_init, (B, B));
c!(reovim_upcall_l4d_hg_free_all, ());
const _: () = {
    type Parser = fn(&reovim_base::expand::Expand, &core::ffi::CStr);
    let _: Parser = decls::reovim_upcall_l4d_hg_set_context_cmd;
    let _: Parser = defs::reovim_upcall_l4d_hg_set_context_cmd;
};
const _: reovim_base::expand::NameGetter = decls::reovim_upcall_l4d_hg_get_name;
const _: reovim_base::expand::NameGetter = defs::reovim_upcall_l4d_hg_get_name;
const _: fn(&[u8], &[u8]) -> Option<N> = decls::reovim_upcall_l4d_fuzzy_score;
const _: fn(&[u8], &[u8]) -> Option<N> = defs::reovim_upcall_l4d_fuzzy_score;
const _: fn(&[u8], &[u8], &mut [u32]) -> bool = decls::reovim_upcall_l4d_fuzzy_match_words;
const _: fn(&[u8], &[u8], &mut [u32]) -> bool = defs::reovim_upcall_l4d_fuzzy_match_words;

// Moved L2 highlight_core upcalls.
c_l2!(reovim_upcall_l2_hl_invalidate_blends, ());
c_l2!(reovim_upcall_l2_ns_link_group, (N, N, N));
c_l2!(reovim_upcall_l2_dump_hl_inspect_stats, ());

// L4 display (`highlight_core`) upcalls.
c!(reovim_upcall_l4d_hl_combine_attr, (N, N) -> N);
c!(reovim_upcall_l4d_hl_init, ());
c!(reovim_upcall_l4d_hl_clear_tables, (B));

// Moved L2 extmark upcalls.
c_l2!(
    reovim_upcall_l2_extmark_free_all,
    rust(&mut LiveBufferMut<'_>)
);
c_l2!(reovim_upcall_l2_extmark_clear, (V, u32, N, N, N, N) -> B);

// L4 display (`extmark`) upcalls.
c!(
    reovim_upcall_l4d_em_splice,
    rust(
        &mut LiveBufferMut<'_>,
        N,
        N,
        reovim_storage::undo::extmark::Extent,
        reovim_storage::undo::extmark::Extent,
        N,
    )
);
c!(
    reovim_upcall_l4d_em_splice_cols,
    rust(&mut LiveBufferMut<'_>, N, N, N, N, N)
);
c!(reovim_upcall_l4d_em_replace_bytes, (N, N, N));
c!(
    reovim_upcall_l4d_em_adjust,
    rust(&mut LiveBufferMut<'_>, N, N, N, N, N)
);
c!(
    reovim_upcall_l4d_em_apply_undo,
    (&reovim_storage::undo::UndoObject, B)
);

// Moved L2/L3 decoration upcalls.
c_l2!(reovim_upcall_l2_bump_decor_provider_hl_valid, (N));
const _: fn(reovim_base::typed_refs::LiveWindow<'_>, N, &mut N, N) -> N =
    reovim_text::upcalls::reovim_upcall_l3_decor_spell_col;
const _: fn(reovim_base::typed_refs::LiveWindow<'_>, N, &mut N, N) -> N =
    defs::reovim_upcall_l3_decor_spell_col;
const _: fn() -> Box<dyn core::any::Any> = reovim_text::upcalls::reovim_upcall_l3_decor_state_push;
const _: fn() -> Box<dyn core::any::Any> = defs::reovim_upcall_l3_decor_state_push;
const _: fn(Box<dyn core::any::Any>) = reovim_text::upcalls::reovim_upcall_l3_decor_state_pop;
const _: fn(Box<dyn core::any::Any>) = defs::reovim_upcall_l3_decor_state_pop;

// L4 display (`decoration`) upcalls.
c!(reovim_upcall_l4d_decor_free_all_mem, ());
c!(
    reovim_upcall_l4d_decor_conceal_line,
    rust(reovim_base::typed_refs::LiveWindow<'_>, N, B) -> B
);

// L4 display (`os_shell`) upcalls.
c!(reovim_upcall_l2_path_get_cmd_output, rust (&core::ffi::CStr, N) -> Option<Vec<u8>>);
c!(
    reovim_upcall_l4d_os_call_shell,
    rust(Option<&core::ffi::CStr>, N, Option<&core::ffi::CStr>) -> N
);
type StatusAndOutput = (N, Vec<u8>);
const _: fn(Vec<std::ffi::CString>, Vec<u8>) -> StatusAndOutput =
    reovim_state::upcalls_l4_display::reovim_upcall_l4d_os_system;
