//! Retired `main.c` `EXTERN` globals (`REOVIM_RUST_CORE`) that still have Rust
//! readers (incl. build-generated option/ex/eval tables), with exact size, alignment, initial bytes, and pointer relocations.
#![allow(non_upper_case_globals, non_snake_case, dead_code)]

use crate::SyncCell;
use core::cell::Cell;

#[repr(C, align(8))]
pub struct Align8<const N: usize>(pub [u8; N]);

/// The scalars of a C global, read and written by value. `at` is the byte offset in the global.
impl<const N: usize> SyncCell<Align8<N>> {
    /// The `int` at `at`.
    #[inline(always)]
    pub fn int(&self, at: usize) -> i32 {
        i32::from_ne_bytes(self.slot(at).get())
    }

    #[inline(always)]
    pub fn set_int(&self, at: usize, value: i32) {
        self.slot(at).set(value.to_ne_bytes());
    }

    /// The `OptInt` at `at`.
    #[inline(always)]
    pub fn long(&self, at: usize) -> i64 {
        i64::from_ne_bytes(self.slot(at).get())
    }

    #[inline(always)]
    pub fn set_long(&self, at: usize, value: i64) {
        self.slot(at).set(value.to_ne_bytes());
    }

    /// The `bool` at `at`.
    #[inline(always)]
    pub fn flag(&self, at: usize) -> bool {
        self.slot::<1>(at).get() != [0]
    }

    #[inline(always)]
    fn slot<const LEN: usize>(&self, at: usize) -> &Cell<[u8; LEN]> {
        assert!(at + LEN <= N);
        // SAFETY: The range is inside the global. Only the editor main thread uses it, `Cell` lets
        // C-layout pointers to it write, and every byte pattern is a valid array.
        unsafe { &*self.get().cast::<u8>().add(at).cast::<Cell<[u8; LEN]>>() }
    }
}

#[cfg(test)]
mod scalar_tests {
    use super::{Align8, SyncCell};

    #[test]
    fn scalars_round_trip_at_their_offset() {
        let cell = SyncCell::new(Align8([0; 16]));
        cell.set_int(4, -7);
        cell.set_long(8, i64::MIN + 3);
        assert_eq!(
            (cell.int(0), cell.int(4), cell.long(8)),
            (0, -7, i64::MIN + 3)
        );
        assert!(!cell.flag(0));
        assert!(cell.flag(4));
    }

    #[test]
    #[should_panic(expected = "at + LEN <= N")]
    fn a_scalar_past_the_global_is_refused() {
        SyncCell::new(Align8([0; 8])).int(6);
    }
}

#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct MutPtr(pub *mut u8);
unsafe impl Sync for MutPtr {}

#[unsafe(no_mangle)]
pub static Columns: SyncCell<Align8<4>> = SyncCell::new(Align8([80, 0, 0, 0]));
pub static EVALARG_EVALUATE: SyncCell<Align8<32>> = SyncCell::new(Align8([
    1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
]));
pub static IObuff: SyncCell<Align8<1025>> = SyncCell::new(Align8([0; 1025]));
pub static NameBuff: SyncCell<Align8<4096>> = SyncCell::new(Align8([0; 4096]));
#[unsafe(no_mangle)]
pub static Rows: SyncCell<Align8<4>> = SyncCell::new(Align8([24, 0, 0, 0]));
#[unsafe(no_mangle)]
pub static State: SyncCell<Align8<4>> = SyncCell::new(Align8([1, 0, 0, 0]));
pub static au_new_curbuf: SyncCell<Align8<16>> = SyncCell::new(Align8([0; 16]));
pub static au_pending_free_buf: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static au_pending_free_win: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static aucmd_win_vec: SyncCell<Align8<24>> = SyncCell::new(Align8([0; 24]));
pub static bkc_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static bo_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static breakat_flags: SyncCell<Align8<256>> = SyncCell::new(Align8([0; 256]));
pub static buffer_handles: SyncCell<Align8<48>> = SyncCell::new(Align8([0; 48]));
pub static capture_ga: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static caught_stack: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static cb_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static ch_before_blocking_events: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static cia_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static cmdline_win: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static cmdmod: SyncCell<Align8<248>> = SyncCell::new(Align8([0; 248]));
#[unsafe(no_mangle)]
pub static cmdpreview: SyncCell<Align8<1>> = SyncCell::new(Align8([0; 1]));
pub static cmdwin_buf: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static cmdwin_old_curwin: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static cmdwin_win: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static cmp_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static cot_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
#[unsafe(no_mangle)]
pub static curbuf: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static current_exception: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static current_sctx: SyncCell<Align8<24>> = SyncCell::new(Align8([0; 24]));
pub static curtab: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
#[unsafe(no_mangle)]
pub static curwin: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static decor_items: SyncCell<Align8<24>> = SyncCell::new(Align8([0; 24]));
pub static decor_state: SyncCell<Align8<328>> = SyncCell::new(Align8([0; 328]));
pub static default_grid: SyncCell<Align8<96>> = SyncCell::new(Align8([
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0,
]));
#[repr(C, align(8))]
pub struct DefaultGridView(pub MutPtr, pub [u8; 8]);
pub static default_gridview: SyncCell<DefaultGridView> = SyncCell::new(DefaultGridView(
    MutPtr(default_grid.get().cast()),
    [0, 0, 0, 0, 0, 0, 0, 0],
));
pub static deferred_events: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
// The real `disptick_T` storage, exported for plugin `ffi.cdef` readers (statuscol.nvim).
#[unsafe(no_mangle)]
pub static display_tick: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static dy_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static empty_string_option: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static fdo_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static first_tabpage: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static firstbuf: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static firstwin: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static g_stats: SyncCell<Align8<24>> = SyncCell::new(Align8([0; 24]));
pub static global_alist: SyncCell<Align8<32>> = SyncCell::new(Align8([0; 32]));
pub static grid_line_buf_attr: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static grid_line_buf_char: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static highlight_attr: SyncCell<Align8<304>> = SyncCell::new(Align8([0; 304]));
pub static highlight_attr_last: SyncCell<Align8<304>> = SyncCell::new(Align8([0; 304]));
pub static hl_attr_active: SyncCell<MutPtr> = SyncCell::new(MutPtr(highlight_attr.get().cast()));
pub static jop_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static last_cursormoved_win: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static lastbuf: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static lastused_tabpage: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static lastwin: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static main_loop: SyncCell<Align8<1928>> = SyncCell::new(Align8([0; 1928]));
pub static msg_buf: SyncCell<Align8<480>> = SyncCell::new(Align8([0; 480]));
pub static msg_grid: SyncCell<Align8<96>> = SyncCell::new(Align8([
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0,
]));
pub static msg_grid_adj: SyncCell<Align8<16>> = SyncCell::new(Align8([0; 16]));
pub static msg_list: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static namedfm: SyncCell<Align8<1728>> = SyncCell::new(Align8([0; 1728]));
pub static namespace_ids: SyncCell<Align8<48>> = SyncCell::new(Align8([0; 48]));
pub static namespace_localscope: SyncCell<Align8<40>> = SyncCell::new(Align8([0; 40]));
// The real `handle_T` storage, exported for plugin `ffi.cdef` readers (statuscol.nvim).
#[unsafe(no_mangle)]
pub static next_namespace_id: SyncCell<Align8<4>> = SyncCell::new(Align8([1, 0, 0, 0]));
pub static nlua_global_refs: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
#[unsafe(no_mangle)]
pub static no_mapping: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static on_print: SyncCell<Align8<16>> = SyncCell::new(Align8([0; 16]));
pub static os_buf: SyncCell<Align8<4096>> = SyncCell::new(Align8([0; 4096]));
pub static p_ac: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_acd: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_acl: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_act: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ai: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_ambw: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ar: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_ari: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_arshape: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_aw: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_awa: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_bdir: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_bex: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_bg: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_bh: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_bin: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_bk: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_bkc: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_bl: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_bo: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_bomb: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_breakat: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_bs: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_bsk: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_bt: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_busy: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_cb: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ccv: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_cdh: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_cdpath: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_cedit: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_cfu: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ch: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_channel: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_chi: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ci: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_cia: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_cin: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_cink: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_cino: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_cinsd: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_cinw: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_cmp: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_cms: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_columns: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_com: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_confirm: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_cot: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_cpo: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_cpt: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_cto: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_cwh: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_debug: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_deco: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_def: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_dex: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_dg: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_dia: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_dict: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_dip: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_dir: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_dy: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ea: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_ead: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_eb: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_ef: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_efm: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ei: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_emoji: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_enc: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_eof: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_eol: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_ep: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_et: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_exrc: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_fcl: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_fcs: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_fdls: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_fdo: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_fenc: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_fencs: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_fex: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ff: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ffs: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ffu: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_fic: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_fixeol: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_flp: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_fo: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_fp: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_fs: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_ft: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_gd: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_gefm: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_gp: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_guicursor: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_guifont: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_guifontwide: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_hf: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_hh: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_hi: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_hid: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_hl: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_hlg: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_hls: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_ic: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_icm: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_icon: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_iconstring: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_iminsert: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_imsearch: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_inc: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_inde: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_indk: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_inex: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_inf: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_is: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_isf: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_isi: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_isk: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_isp: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_jop: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_js: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_keymap: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_km: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_kp: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_langmap: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_lcs: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_lines: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_linespace: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_lisp: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_lispwords: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_lm: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_lnr: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_lop: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_lpl: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_lrm: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_ls: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_lz: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_ma: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_magic: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_mat: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_mco: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_mef: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_menc: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_mfd: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_mh: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_mis: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ml: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_mle: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_mls: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_mmd: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_mmp: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_mod: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_mopt: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_more: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_mouse: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_mousef: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_mousem: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_mousemev: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_mousescroll: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_mousescroll_hor: SyncCell<Align8<8>> = SyncCell::new(Align8([6, 0, 0, 0, 0, 0, 0, 0]));
pub static p_mousescroll_vert: SyncCell<Align8<8>> =
    SyncCell::new(Align8([3, 0, 0, 0, 0, 0, 0, 0]));
pub static p_mouset: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_mp: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_mps: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_msc: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_msm: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_nf: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ofu: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_opfunc: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_para: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_paste: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_path: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_pb: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_pex: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ph: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_pi: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_pm: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_pmw: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_pp: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_pumborder: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_pvh: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_pw: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_pyx: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_qe: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_qftf: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_rdb: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_rdt: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_re: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_report: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ri: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_ro: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_rtp: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ru: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_ruf: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_sb: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_sbo: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_sbr: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_sc: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_scbk: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_scs: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_sections: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_secure: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_sel: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_sft: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_sh: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_shada: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_shadafile: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_shcf: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_shm: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_shq: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_si: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_siso: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_sj: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_slm: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_sloc: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_sm: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_smc: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_smd: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_so: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_sol: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_sp: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_spc: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_spf: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_spk: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_spl: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_spo: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_spr: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_sps: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_sr: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_srr: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ss: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ssop: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_sta: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_stal: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_stl: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_stmp: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_sts: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_su: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_sua: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_sw: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_swb: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_swf: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_sxe: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_sxq: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_syn: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_tags: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_tal: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_tbidi: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_tbs: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_tc: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_tcl: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_termsync: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_tf: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_tfu: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_tgc: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_tgst: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_timeout: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_title: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_titlelen: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_titleold: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_titlestring: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_tl: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_tm: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_to: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_tpf: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_tpm: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_tr: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_ts: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_tsr: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_tsrfu: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ttimeout: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_ttm: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_tw: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_uc: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_udf: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_udir: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ul: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ur: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ut: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_vb: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_vdir: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_ve: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_verbose: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_vop: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_vsts: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_vts: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_wa: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_wak: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_warn: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_wb: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_wbr: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_wc: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_wcm: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_wd: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_wh: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_wic: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_wig: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_wim: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_winborder: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_window: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_wiw: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_wm: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_wmh: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_wmnu: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_wmw: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_wop: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static p_write: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_ws: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static p_ww: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static prevwin: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static pum_grid: SyncCell<Align8<96>> = SyncCell::new(Align8([
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0,
]));
pub static rdb_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static redir_fd: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static resize_events: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static root_menu: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static screen_search_hl: SyncCell<Align8<232>> = SyncCell::new(Align8([0; 232]));
pub static scriptout: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
#[unsafe(no_mangle)]
pub static search_match_endcol: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
#[unsafe(no_mangle)]
pub static search_match_lines: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static spo_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static ssop_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static swb_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static sys_menu: Align8<8> = Align8([0; 8]);
pub static tab_page_click_defs: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static tabpage_handles: SyncCell<Align8<48>> = SyncCell::new(Align8([0; 48]));
pub static tc_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static tcl_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
#[unsafe(no_mangle)]
pub static textlock: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static time_fd: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static topframe: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static tpf_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static typebuf: SyncCell<Align8<48>> = SyncCell::new(Align8([0; 48]));
pub static ve_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static vop_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static wim_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static window_handles: SyncCell<Align8<48>> = SyncCell::new(Align8([0; 48]));
pub static windowsVersion: Align8<22> = Align8([0; 22]);
pub static wop_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));

#[cfg(windows)]
pub static p_ssl: SyncCell<i32> = SyncCell::new(0);

#[cfg(windows)]
pub static p_csl: SyncCell<*mut u8> = SyncCell::new(ptr::null_mut());

#[cfg(windows)]
pub static psepc: SyncCell<core::ffi::c_char> = SyncCell::new(b'\\' as core::ffi::c_char);

#[cfg(windows)]
pub static psepcN: SyncCell<core::ffi::c_char> = SyncCell::new(b'/' as core::ffi::c_char);

/// Live regex compile options key `(regexpengine, cpo_contains_l)` shared by
/// file-pattern and autocmd regex caches.
///
/// # Safety
/// Must be called on the main editor thread after option initialization.
#[inline]
pub unsafe fn regex_compile_options_key() -> RegexCompileKey {
    // SAFETY: Caller guarantees main-thread access to initialized option globals.
    unsafe {
        let cpo_ptr = *p_cpo.get().cast_const().cast::<*const u8>();
        RegexCompileKey {
            engine: *p_re.get().cast::<i64>() as i32,
            cpo_literal: !cpo_ptr.is_null()
                && core::ffi::CStr::from_ptr(cpo_ptr.cast())
                    .to_bytes()
                    .contains(&b'l'),
            arabic: *p_arshape.get().cast::<i32>() != 0 && *p_tbidi.get().cast::<i32>() == 0,
        }
    }
}

/// Options the regex compiler reads for every pattern. Two compiles of one pattern with equal
/// keys give equal programs, unless [`regex_program_embeds_state`] says otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct RegexCompileKey {
    /// `'regexpengine'`.
    pub engine: i32,
    /// `'cpoptions'` contains `l`.
    pub cpo_literal: bool,
    /// `'arabicshape'` without `'termbidi'`: lam and alef parse as one character.
    pub arabic: bool,
}

static REGEX_PROGRAM_EMBEDS_STATE: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(false);

/// Whether the program the last `vim_regcomp` returned contains editor state outside
/// [`RegexCompileKey`]: the cursor (`\%.l`), the last substitute string (`~`), or members of an
/// option-defined class (`[[:keyword:]]` in the backtracking engine). Such a program is right
/// only for the call that compiled it, so nothing may keep it for reuse.
#[inline]
pub fn regex_program_embeds_state() -> bool {
    REGEX_PROGRAM_EMBEDS_STATE.load(core::sync::atomic::Ordering::Relaxed)
}

/// Called by the regex compiler only.
#[inline]
pub fn set_regex_program_embeds_state(embeds: bool) {
    REGEX_PROGRAM_EMBEDS_STATE.store(embeds, core::sync::atomic::Ordering::Relaxed);
}
