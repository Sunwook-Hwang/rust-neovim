//! Retired `main.c` `EXTERN` globals (`REOVIM_RUST_CORE`) that still have Rust
//! readers (incl. build-generated option/ex/eval tables), with exact size, alignment, initial bytes, and pointer relocations.
#![allow(non_upper_case_globals, non_snake_case, dead_code)]

use core::ptr;

use crate::SyncCell;

#[repr(C, align(8))]
pub struct Align8<const N: usize>(pub [u8; N]);

#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct Ptr(pub *const u8);
unsafe impl Sync for Ptr {}

#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct MutPtr(pub *mut u8);
unsafe impl Sync for MutPtr {}

const fn cstr(b: &'static [u8]) -> Ptr {
    Ptr(b.as_ptr())
}

const fn cstr_mut(b: &'static [u8]) -> MutPtr {
    MutPtr(b.as_ptr().cast_mut())
}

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
pub static autocmd_fname: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static autocmd_match: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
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
pub static default_lib_dir: MutPtr = cstr_mut(b"/usr/local/lib/nvim\0");
pub static default_vim_dir: SyncCell<MutPtr> = SyncCell::new(cstr_mut(b"/usr/local/share/nvim\0"));
pub static default_vimruntime_dir: SyncCell<MutPtr> = SyncCell::new(cstr_mut(b"\0"));
pub static deferred_events: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
// The real `disptick_T` storage, exported for plugin `ffi.cdef` readers (statuscol.nvim).
#[unsafe(no_mangle)]
pub static display_tick: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static dy_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static e_api_error: Align8<20> = Align8([
    69, 53, 53, 53, 53, 58, 32, 65, 80, 73, 32, 99, 97, 108, 108, 58, 32, 37, 115, 0,
]);
pub static e_api_spawn_failed: Align8<30> = Align8([
    69, 57, 48, 51, 58, 32, 67, 111, 117, 108, 100, 32, 110, 111, 116, 32, 115, 112, 97, 119, 110,
    32, 65, 80, 73, 32, 106, 111, 98, 0,
]);
pub static e_argreq: Align8<24> = Align8([
    69, 52, 55, 49, 58, 32, 65, 114, 103, 117, 109, 101, 110, 116, 32, 114, 101, 113, 117, 105,
    114, 101, 100, 0,
]);
pub static e_autocmd_close: Align8<34> = Align8([
    69, 56, 49, 51, 58, 32, 67, 97, 110, 110, 111, 116, 32, 99, 108, 111, 115, 101, 32, 97, 117,
    116, 111, 99, 109, 100, 32, 119, 105, 110, 100, 111, 119, 0,
]);
pub static e_buffer_is_not_loaded: Align8<27> = Align8([
    69, 54, 56, 49, 58, 32, 66, 117, 102, 102, 101, 114, 32, 105, 115, 32, 110, 111, 116, 32, 108,
    111, 97, 100, 101, 100, 0,
]);
pub static e_cannot_change_menus_while_listing: Align8<41> = Align8([
    69, 49, 51, 49, 48, 58, 32, 67, 97, 110, 110, 111, 116, 32, 99, 104, 97, 110, 103, 101, 32,
    109, 101, 110, 117, 115, 32, 119, 104, 105, 108, 101, 32, 108, 105, 115, 116, 105, 110, 103, 0,
]);
pub static e_cannot_define_autocommands_for_all_events: Align8<49> = Align8([
    69, 49, 49, 53, 53, 58, 32, 67, 97, 110, 110, 111, 116, 32, 100, 101, 102, 105, 110, 101, 32,
    97, 117, 116, 111, 99, 111, 109, 109, 97, 110, 100, 115, 32, 102, 111, 114, 32, 65, 76, 76, 32,
    101, 118, 101, 110, 116, 115, 0,
]);
pub static e_cannot_mod: Align8<38> = Align8([
    69, 57, 57, 53, 58, 32, 67, 97, 110, 110, 111, 116, 32, 109, 111, 100, 105, 102, 121, 32, 101,
    120, 105, 115, 116, 105, 110, 103, 32, 118, 97, 114, 105, 97, 98, 108, 101, 0,
]);
pub static e_cannot_read_from_str_2: Align8<28> = Align8([
    69, 50, 56, 50, 58, 32, 67, 97, 110, 110, 111, 116, 32, 114, 101, 97, 100, 32, 102, 114, 111,
    109, 32, 34, 37, 115, 34, 0,
]);
pub static e_cant_read_file_str: Align8<25> = Align8([
    69, 52, 56, 53, 58, 32, 67, 97, 110, 39, 116, 32, 114, 101, 97, 100, 32, 102, 105, 108, 101,
    32, 37, 115, 0,
]);
pub static e_cmdwin: Align8<65> = Align8([
    69, 49, 49, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 105, 110, 32, 99, 111, 109, 109, 97,
    110, 100, 45, 108, 105, 110, 101, 32, 119, 105, 110, 100, 111, 119, 59, 32, 60, 67, 82, 62, 32,
    101, 120, 101, 99, 117, 116, 101, 115, 44, 32, 67, 84, 82, 76, 45, 67, 32, 113, 117, 105, 116,
    115, 0,
]);
pub static e_dictkey: Align8<42> = Align8([
    69, 55, 49, 54, 58, 32, 75, 101, 121, 32, 110, 111, 116, 32, 112, 114, 101, 115, 101, 110, 116,
    32, 105, 110, 32, 68, 105, 99, 116, 105, 111, 110, 97, 114, 121, 58, 32, 34, 37, 115, 34, 0,
]);
pub static e_dictreq: Align8<26> = Align8([
    69, 55, 49, 53, 58, 32, 68, 105, 99, 116, 105, 111, 110, 97, 114, 121, 32, 114, 101, 113, 117,
    105, 114, 101, 100, 0,
]);
pub static e_empty_buffer: Align8<19> = Align8([
    69, 55, 52, 57, 58, 32, 69, 109, 112, 116, 121, 32, 98, 117, 102, 102, 101, 114, 0,
]);
pub static e_fast_api_disabled: Align8<53> = Align8([
    69, 53, 53, 54, 48, 58, 32, 37, 115, 32, 109, 117, 115, 116, 32, 110, 111, 116, 32, 98, 101,
    32, 99, 97, 108, 108, 101, 100, 32, 105, 110, 32, 97, 32, 102, 97, 115, 116, 32, 101, 118, 101,
    110, 116, 32, 99, 111, 110, 116, 101, 120, 116, 0,
]);
pub static e_highlight_group_name_invalid_char: Align8<39> = Align8([
    69, 53, 50, 52, 56, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 99, 104, 97, 114, 97, 99, 116,
    101, 114, 32, 105, 110, 32, 103, 114, 111, 117, 112, 32, 110, 97, 109, 101, 0,
]);
pub static e_highlight_group_name_too_long: Align8<37> = Align8([
    69, 49, 50, 52, 57, 58, 32, 72, 105, 103, 104, 108, 105, 103, 104, 116, 32, 103, 114, 111, 117,
    112, 32, 110, 97, 109, 101, 32, 116, 111, 111, 32, 108, 111, 110, 103, 0,
]);
pub static e_illvar: Align8<32> = Align8([
    69, 52, 54, 49, 58, 32, 73, 108, 108, 101, 103, 97, 108, 32, 118, 97, 114, 105, 97, 98, 108,
    101, 32, 110, 97, 109, 101, 58, 32, 37, 115, 0,
]);
pub static e_intern2: Align8<25> = Align8([
    69, 54, 56, 53, 58, 32, 73, 110, 116, 101, 114, 110, 97, 108, 32, 101, 114, 114, 111, 114, 58,
    32, 37, 115, 0,
]);
pub static e_interr: Align8<12> = Align8([73, 110, 116, 101, 114, 114, 117, 112, 116, 101, 100, 0]);
pub static e_invalid_buffer_name_str: Align8<30> = Align8([
    69, 49, 53, 56, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 98, 117, 102, 102, 101, 114, 32,
    110, 97, 109, 101, 58, 32, 37, 115, 0,
]);
pub static e_invalid_column_number_nr: Align8<33> = Align8([
    69, 57, 54, 52, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 99, 111, 108, 117, 109, 110, 32,
    110, 117, 109, 98, 101, 114, 58, 32, 37, 108, 100, 0,
]);
pub static e_invalid_line_number_nr: Align8<31> = Align8([
    69, 57, 54, 54, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 108, 105, 110, 101, 32, 110, 117,
    109, 98, 101, 114, 58, 32, 37, 108, 100, 0,
]);
pub static e_invalid_value_for_blob_nr: Align8<37> = Align8([
    69, 49, 50, 51, 57, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 118, 97, 108, 117, 101, 32,
    102, 111, 114, 32, 98, 108, 111, 98, 58, 32, 48, 120, 108, 108, 88, 0,
]);
pub static e_invalwindow: Align8<28> = Align8([
    69, 57, 53, 55, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 119, 105, 110, 100, 111, 119, 32,
    110, 117, 109, 98, 101, 114, 0,
]);
pub static e_invarg: Align8<23> = Align8([
    69, 52, 55, 52, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 97, 114, 103, 117, 109, 101, 110,
    116, 0,
]);
pub static e_invarg2: Align8<27> = Align8([
    69, 52, 55, 53, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 97, 114, 103, 117, 109, 101, 110,
    116, 58, 32, 37, 115, 0,
]);
pub static e_invargNval: Align8<40> = Align8([
    69, 52, 55, 53, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 118, 97, 108, 117, 101, 32, 102,
    111, 114, 32, 97, 114, 103, 117, 109, 101, 110, 116, 32, 37, 115, 58, 32, 37, 115, 0,
]);
pub static e_invargval: Align8<36> = Align8([
    69, 52, 55, 53, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 118, 97, 108, 117, 101, 32, 102,
    111, 114, 32, 97, 114, 103, 117, 109, 101, 110, 116, 32, 37, 115, 0,
]);
pub static e_invchan: Align8<25> = Align8([
    69, 57, 48, 48, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 99, 104, 97, 110, 110, 101, 108,
    32, 105, 100, 0,
]);
pub static e_invchanjob: Align8<36> = Align8([
    69, 57, 48, 48, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 99, 104, 97, 110, 110, 101, 108,
    32, 105, 100, 58, 32, 110, 111, 116, 32, 97, 32, 106, 111, 98, 0,
]);
pub static e_invcmd: Align8<22> = Align8([
    69, 52, 55, 54, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 99, 111, 109, 109, 97, 110, 100, 0,
]);
pub static e_invrange: Align8<19> = Align8([
    69, 49, 54, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 114, 97, 110, 103, 101, 0,
]);
pub static e_invstream: Align8<33> = Align8([
    69, 57, 48, 54, 58, 32, 105, 110, 118, 97, 108, 105, 100, 32, 115, 116, 114, 101, 97, 109, 32,
    102, 111, 114, 32, 99, 104, 97, 110, 110, 101, 108, 0,
]);
pub static e_invstreamrpc: Align8<48> = Align8([
    69, 57, 48, 54, 58, 32, 105, 110, 118, 97, 108, 105, 100, 32, 115, 116, 114, 101, 97, 109, 32,
    102, 111, 114, 32, 114, 112, 99, 32, 99, 104, 97, 110, 110, 101, 108, 44, 32, 117, 115, 101,
    32, 39, 114, 112, 99, 39, 0,
]);
pub static e_jobspawn: Align8<40> = Align8([
    69, 57, 48, 51, 58, 32, 80, 114, 111, 99, 101, 115, 115, 32, 102, 97, 105, 108, 101, 100, 32,
    116, 111, 32, 115, 116, 97, 114, 116, 58, 32, 37, 115, 58, 32, 34, 37, 115, 34, 0,
]);
pub static e_letwrong: Align8<34> = Align8([
    69, 55, 51, 52, 58, 32, 87, 114, 111, 110, 103, 32, 118, 97, 114, 105, 97, 98, 108, 101, 32,
    116, 121, 112, 101, 32, 102, 111, 114, 32, 37, 115, 61, 0,
]);
pub static e_listarg: Align8<36> = Align8([
    69, 54, 56, 54, 58, 32, 65, 114, 103, 117, 109, 101, 110, 116, 32, 111, 102, 32, 37, 115, 32,
    109, 117, 115, 116, 32, 98, 101, 32, 97, 32, 76, 105, 115, 116, 0,
]);
pub static e_listreq: Align8<20> = Align8([
    69, 55, 49, 52, 58, 32, 76, 105, 115, 116, 32, 114, 101, 113, 117, 105, 114, 101, 100, 0,
]);
pub static e_menu_only_exists_in_another_mode: Align8<39> = Align8([
    69, 51, 50, 56, 58, 32, 77, 101, 110, 117, 32, 111, 110, 108, 121, 32, 101, 120, 105, 115, 116,
    115, 32, 105, 110, 32, 97, 110, 111, 116, 104, 101, 114, 32, 109, 111, 100, 101, 0,
]);
pub static e_modifiable: Align8<46> = Align8([
    69, 50, 49, 58, 32, 67, 97, 110, 110, 111, 116, 32, 109, 97, 107, 101, 32, 99, 104, 97, 110,
    103, 101, 115, 44, 32, 39, 109, 111, 100, 105, 102, 105, 97, 98, 108, 101, 39, 32, 105, 115,
    32, 111, 102, 102, 0,
]);
pub static e_no_errors: Align8<15> = Align8([
    69, 52, 50, 58, 32, 78, 111, 32, 69, 114, 114, 111, 114, 115, 0,
]);
pub static e_noabbr: Align8<26> = Align8([
    69, 50, 52, 58, 32, 78, 111, 32, 115, 117, 99, 104, 32, 97, 98, 98, 114, 101, 118, 105, 97,
    116, 105, 111, 110, 0,
]);
pub static e_nobufnr: Align8<32> = Align8([
    69, 56, 54, 58, 32, 66, 117, 102, 102, 101, 114, 32, 37, 108, 108, 100, 32, 100, 111, 101, 115,
    32, 110, 111, 116, 32, 101, 120, 105, 115, 116, 0,
]);
pub static e_noident: Align8<33> = Align8([
    69, 51, 52, 57, 58, 32, 78, 111, 32, 105, 100, 101, 110, 116, 105, 102, 105, 101, 114, 32, 117,
    110, 100, 101, 114, 32, 99, 117, 114, 115, 111, 114, 0,
]);
pub static e_noinstext: Align8<26> = Align8([
    69, 50, 57, 58, 32, 78, 111, 32, 105, 110, 115, 101, 114, 116, 101, 100, 32, 116, 101, 120,
    116, 32, 121, 101, 116, 0,
]);
pub static e_nolastcmd: Align8<30> = Align8([
    69, 51, 48, 58, 32, 78, 111, 32, 112, 114, 101, 118, 105, 111, 117, 115, 32, 99, 111, 109, 109,
    97, 110, 100, 32, 108, 105, 110, 101, 0,
]);
pub static e_nomap: Align8<21> = Align8([
    69, 51, 49, 58, 32, 78, 111, 32, 115, 117, 99, 104, 32, 109, 97, 112, 112, 105, 110, 103, 0,
]);
pub static e_noname: Align8<18> = Align8([
    69, 51, 50, 58, 32, 78, 111, 32, 102, 105, 108, 101, 32, 110, 97, 109, 101, 0,
]);
pub static e_noprevre: Align8<36> = Align8([
    69, 51, 53, 58, 32, 78, 111, 32, 112, 114, 101, 118, 105, 111, 117, 115, 32, 114, 101, 103,
    117, 108, 97, 114, 32, 101, 120, 112, 114, 101, 115, 115, 105, 111, 110, 0,
]);
pub static e_norange: Align8<23> = Align8([
    69, 52, 56, 49, 58, 32, 78, 111, 32, 114, 97, 110, 103, 101, 32, 97, 108, 108, 111, 119, 101,
    100, 0,
]);
pub static e_notmp: Align8<31> = Align8([
    69, 52, 56, 51, 58, 32, 67, 97, 110, 39, 116, 32, 103, 101, 116, 32, 116, 101, 109, 112, 32,
    102, 105, 108, 101, 32, 110, 97, 109, 101, 0,
]);
pub static e_notopen: Align8<25> = Align8([
    69, 52, 56, 52, 58, 32, 67, 97, 110, 39, 116, 32, 111, 112, 101, 110, 32, 102, 105, 108, 101,
    32, 37, 115, 0,
]);
pub static e_number_exp: Align8<21> = Align8([
    69, 51, 57, 58, 32, 78, 117, 109, 98, 101, 114, 32, 101, 120, 112, 101, 99, 116, 101, 100, 0,
]);
pub static e_outofmem: Align8<20> = Align8([
    69, 52, 49, 58, 32, 79, 117, 116, 32, 111, 102, 32, 109, 101, 109, 111, 114, 121, 33, 0,
]);
pub static e_resulting_text_too_long: Align8<31> = Align8([
    69, 49, 50, 52, 48, 58, 32, 82, 101, 115, 117, 108, 116, 105, 110, 103, 32, 116, 101, 120, 116,
    32, 116, 111, 111, 32, 108, 111, 110, 103, 0,
]);
pub static e_sandbox: Align8<28> = Align8([
    69, 52, 56, 58, 32, 78, 111, 116, 32, 97, 108, 108, 111, 119, 101, 100, 32, 105, 110, 32, 115,
    97, 110, 100, 98, 111, 120, 0,
]);
pub static e_shellempty: Align8<29> = Align8([
    69, 57, 49, 58, 32, 39, 115, 104, 101, 108, 108, 39, 32, 111, 112, 116, 105, 111, 110, 32, 105,
    115, 32, 101, 109, 112, 116, 121, 0,
]);
pub static e_streamkey: Align8<69> = Align8([
    69, 53, 50, 49, 48, 58, 32, 100, 105, 99, 116, 32, 107, 101, 121, 32, 39, 37, 115, 39, 32, 97,
    108, 114, 101, 97, 100, 121, 32, 115, 101, 116, 32, 102, 111, 114, 32, 98, 117, 102, 102, 101,
    114, 101, 100, 32, 115, 116, 114, 101, 97, 109, 32, 105, 110, 32, 99, 104, 97, 110, 110, 101,
    108, 32, 37, 108, 108, 117, 0,
]);
pub static e_textlock: Align8<50> = Align8([
    69, 53, 54, 53, 58, 32, 78, 111, 116, 32, 97, 108, 108, 111, 119, 101, 100, 32, 116, 111, 32,
    99, 104, 97, 110, 103, 101, 32, 116, 101, 120, 116, 32, 111, 114, 32, 99, 104, 97, 110, 103,
    101, 32, 119, 105, 110, 100, 111, 119, 0,
]);
pub static e_trailing_arg: Align8<30> = Align8([
    69, 52, 56, 56, 58, 32, 84, 114, 97, 105, 108, 105, 110, 103, 32, 99, 104, 97, 114, 97, 99,
    116, 101, 114, 115, 58, 32, 37, 115, 0,
]);
pub static e_val_too_large: Align8<27> = Align8([
    69, 49, 53, 49, 48, 58, 32, 86, 97, 108, 117, 101, 32, 116, 111, 111, 32, 108, 97, 114, 103,
    101, 58, 32, 37, 115, 0,
]);
pub static e_wildexpand: Align8<29> = Align8([
    69, 55, 57, 58, 32, 67, 97, 110, 110, 111, 116, 32, 101, 120, 112, 97, 110, 100, 32, 119, 105,
    108, 100, 99, 97, 114, 100, 115, 0,
]);
pub static e_zerocount: Align8<30> = Align8([
    69, 57, 51, 57, 58, 32, 80, 111, 115, 105, 116, 105, 118, 101, 32, 99, 111, 117, 110, 116, 32,
    114, 101, 113, 117, 105, 114, 101, 100, 0,
]);
pub static edit_submode: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static edit_submode_extra: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static edit_submode_pre: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static empty_string_option: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static emsg_assert_fails_context: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static emsg_assert_fails_msg: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static escape_chars: SyncCell<MutPtr> = SyncCell::new(cstr_mut(b" \t\\\"|\0"));
pub static fdo_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static fenc_default: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static first_tabpage: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static firstbuf: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static firstwin: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static g_stats: SyncCell<Align8<24>> = SyncCell::new(Align8([0; 24]));
pub static global_alist: SyncCell<Align8<32>> = SyncCell::new(Align8([0; 32]));
pub static globaldir: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static grid_line_buf_attr: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static grid_line_buf_char: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static highlight_attr: SyncCell<Align8<304>> = SyncCell::new(Align8([0; 304]));
pub static highlight_attr_last: SyncCell<Align8<304>> = SyncCell::new(Align8([0; 304]));
pub static highlight_stlnc: SyncCell<Align8<36>> = SyncCell::new(Align8([0; 36]));
pub static highlight_user: SyncCell<Align8<36>> = SyncCell::new(Align8([0; 36]));
pub static hl_attr_active: SyncCell<MutPtr> = SyncCell::new(MutPtr(highlight_attr.get().cast()));
pub static hl_mode_str: [Ptr; 4] = [
    cstr(b"\0"),
    cstr(b"replace\0"),
    cstr(b"combine\0"),
    cstr(b"blend\0"),
];
pub static hlf_names: [MutPtr; 76] = [
    MutPtr(ptr::null_mut()),
    cstr_mut(b"SpecialKey\0"),
    cstr_mut(b"EndOfBuffer\0"),
    cstr_mut(b"TermCursor\0"),
    cstr_mut(b"NonText\0"),
    cstr_mut(b"Directory\0"),
    cstr_mut(b"ErrorMsg\0"),
    cstr_mut(b"IncSearch\0"),
    cstr_mut(b"Search\0"),
    cstr_mut(b"CurSearch\0"),
    cstr_mut(b"MoreMsg\0"),
    cstr_mut(b"ModeMsg\0"),
    cstr_mut(b"LineNr\0"),
    cstr_mut(b"LineNrAbove\0"),
    cstr_mut(b"LineNrBelow\0"),
    cstr_mut(b"CursorLineNr\0"),
    cstr_mut(b"CursorLineSign\0"),
    cstr_mut(b"CursorLineFold\0"),
    cstr_mut(b"Question\0"),
    cstr_mut(b"StatusLine\0"),
    cstr_mut(b"StatusLineNC\0"),
    cstr_mut(b"WinSeparator\0"),
    cstr_mut(b"VertSplit\0"),
    cstr_mut(b"Title\0"),
    cstr_mut(b"Visual\0"),
    cstr_mut(b"VisualNC\0"),
    cstr_mut(b"WarningMsg\0"),
    cstr_mut(b"WildMenu\0"),
    cstr_mut(b"Folded\0"),
    cstr_mut(b"FoldColumn\0"),
    cstr_mut(b"DiffAdd\0"),
    cstr_mut(b"DiffChange\0"),
    cstr_mut(b"DiffDelete\0"),
    cstr_mut(b"DiffText\0"),
    cstr_mut(b"DiffTextAdd\0"),
    cstr_mut(b"SignColumn\0"),
    cstr_mut(b"Conceal\0"),
    cstr_mut(b"SpellBad\0"),
    cstr_mut(b"SpellCap\0"),
    cstr_mut(b"SpellRare\0"),
    cstr_mut(b"SpellLocal\0"),
    cstr_mut(b"Pmenu\0"),
    cstr_mut(b"PmenuSel\0"),
    cstr_mut(b"PmenuMatch\0"),
    cstr_mut(b"PmenuMatchSel\0"),
    cstr_mut(b"PmenuKind\0"),
    cstr_mut(b"PmenuKindSel\0"),
    cstr_mut(b"PmenuExtra\0"),
    cstr_mut(b"PmenuExtraSel\0"),
    cstr_mut(b"PmenuSbar\0"),
    cstr_mut(b"PmenuThumb\0"),
    cstr_mut(b"PmenuBorder\0"),
    cstr_mut(b"TabLine\0"),
    cstr_mut(b"TabLineSel\0"),
    cstr_mut(b"TabLineFill\0"),
    cstr_mut(b"CursorColumn\0"),
    cstr_mut(b"CursorLine\0"),
    cstr_mut(b"ColorColumn\0"),
    cstr_mut(b"QuickFixLine\0"),
    cstr_mut(b"Whitespace\0"),
    cstr_mut(b"NormalNC\0"),
    cstr_mut(b"MsgSeparator\0"),
    cstr_mut(b"NormalFloat\0"),
    cstr_mut(b"MsgArea\0"),
    cstr_mut(b"FloatBorder\0"),
    cstr_mut(b"WinBar\0"),
    cstr_mut(b"WinBarNC\0"),
    cstr_mut(b"Cursor\0"),
    cstr_mut(b"FloatTitle\0"),
    cstr_mut(b"FloatFooter\0"),
    cstr_mut(b"StatusLineTerm\0"),
    cstr_mut(b"StatusLineTermNC\0"),
    cstr_mut(b"StderrMsg\0"),
    cstr_mut(b"StdoutMsg\0"),
    cstr_mut(b"OkMsg\0"),
    cstr_mut(b"PreInsert\0"),
];
pub static jop_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static keep_msg: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static langmap_mapchar: SyncCell<Align8<256>> = SyncCell::new(Align8([0; 256]));
pub static last_chdir_reason: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static last_cmdline: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static last_cursormoved_win: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static last_mode: SyncCell<Align8<9>> = SyncCell::new(Align8([110, 0, 0, 0, 0, 0, 0, 0, 0]));
pub static lastbuf: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static lastused_tabpage: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static lastwin: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static line_msg: Align8<7> = Align8([32, 108, 105, 110, 101, 32, 0]);
pub static main_loop: SyncCell<Align8<1928>> = SyncCell::new(Align8([0; 1928]));
pub static msg_buf: SyncCell<Align8<480>> = SyncCell::new(Align8([0; 480]));
pub static msg_grid: SyncCell<Align8<96>> = SyncCell::new(Align8([
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0,
]));
pub static msg_grid_adj: SyncCell<Align8<16>> = SyncCell::new(Align8([0; 16]));
pub static msg_grid_pos: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static msg_list: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static msg_loclist: MutPtr = cstr_mut(b"[Location List]\0");
pub static msg_qflist: MutPtr = cstr_mut(b"[Quickfix List]\0");
pub static namedfm: SyncCell<Align8<1728>> = SyncCell::new(Align8([0; 1728]));
pub static namespace_ids: SyncCell<Align8<48>> = SyncCell::new(Align8([0; 48]));
pub static namespace_localscope: SyncCell<Align8<40>> = SyncCell::new(Align8([0; 40]));
pub static new_last_cmdline: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
// The real `handle_T` storage, exported for plugin `ffi.cdef` readers (statuscol.nvim).
#[unsafe(no_mangle)]
pub static next_namespace_id: SyncCell<Align8<4>> = SyncCell::new(Align8([1, 0, 0, 0]));
pub static nlua_global_refs: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static no_lines_msg: Align8<24> = Align8([
    45, 45, 78, 111, 32, 108, 105, 110, 101, 115, 32, 105, 110, 32, 98, 117, 102, 102, 101, 114,
    45, 45, 0, 0,
]);
#[unsafe(no_mangle)]
pub static no_mapping: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static noargs: Align8<24> = Align8([0; 24]);
pub static on_print: SyncCell<Align8<16>> = SyncCell::new(Align8([0; 16]));
pub static opt_ambw_values: [MutPtr; 3] = [
    cstr_mut(b"single\0"),
    cstr_mut(b"double\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_bg_values: [MutPtr; 3] = [
    cstr_mut(b"light\0"),
    cstr_mut(b"dark\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_bh_values: [MutPtr; 6] = [
    cstr_mut(b"\0"),
    cstr_mut(b"hide\0"),
    cstr_mut(b"unload\0"),
    cstr_mut(b"delete\0"),
    cstr_mut(b"wipe\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_bkc_values: [MutPtr; 6] = [
    cstr_mut(b"yes\0"),
    cstr_mut(b"auto\0"),
    cstr_mut(b"no\0"),
    cstr_mut(b"breaksymlink\0"),
    cstr_mut(b"breakhardlink\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_bo_values: [MutPtr; 21] = [
    cstr_mut(b"all\0"),
    cstr_mut(b"backspace\0"),
    cstr_mut(b"cursor\0"),
    cstr_mut(b"complete\0"),
    cstr_mut(b"copy\0"),
    cstr_mut(b"ctrlg\0"),
    cstr_mut(b"error\0"),
    cstr_mut(b"esc\0"),
    cstr_mut(b"ex\0"),
    cstr_mut(b"hangul\0"),
    cstr_mut(b"insertmode\0"),
    cstr_mut(b"lang\0"),
    cstr_mut(b"mess\0"),
    cstr_mut(b"showmatch\0"),
    cstr_mut(b"operator\0"),
    cstr_mut(b"register\0"),
    cstr_mut(b"shell\0"),
    cstr_mut(b"spell\0"),
    cstr_mut(b"term\0"),
    cstr_mut(b"wildmode\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_briopt_values: [MutPtr; 6] = [
    cstr_mut(b"shift:\0"),
    cstr_mut(b"min:\0"),
    cstr_mut(b"sbr\0"),
    cstr_mut(b"list:\0"),
    cstr_mut(b"column:\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_bs_values: [MutPtr; 5] = [
    cstr_mut(b"indent\0"),
    cstr_mut(b"eol\0"),
    cstr_mut(b"start\0"),
    cstr_mut(b"nostop\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_bt_values: [MutPtr; 9] = [
    cstr_mut(b"\0"),
    cstr_mut(b"acwrite\0"),
    cstr_mut(b"help\0"),
    cstr_mut(b"nofile\0"),
    cstr_mut(b"nowrite\0"),
    cstr_mut(b"quickfix\0"),
    cstr_mut(b"terminal\0"),
    cstr_mut(b"prompt\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_cb_values: [MutPtr; 3] = [
    cstr_mut(b"unnamed\0"),
    cstr_mut(b"unnamedplus\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_cmp_values: [MutPtr; 3] = [
    cstr_mut(b"internal\0"),
    cstr_mut(b"keepascii\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_cot_values: [MutPtr; 12] = [
    cstr_mut(b"menu\0"),
    cstr_mut(b"menuone\0"),
    cstr_mut(b"longest\0"),
    cstr_mut(b"preview\0"),
    cstr_mut(b"popup\0"),
    cstr_mut(b"noinsert\0"),
    cstr_mut(b"noselect\0"),
    cstr_mut(b"fuzzy\0"),
    cstr_mut(b"nosort\0"),
    cstr_mut(b"preinsert\0"),
    cstr_mut(b"nearest\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_cpt_values: [MutPtr; 16] = [
    cstr_mut(b".\0"),
    cstr_mut(b"w\0"),
    cstr_mut(b"b\0"),
    cstr_mut(b"u\0"),
    cstr_mut(b"k\0"),
    cstr_mut(b"kspell\0"),
    cstr_mut(b"s\0"),
    cstr_mut(b"i\0"),
    cstr_mut(b"d\0"),
    cstr_mut(b"]\0"),
    cstr_mut(b"t\0"),
    cstr_mut(b"U\0"),
    cstr_mut(b"f\0"),
    cstr_mut(b"F\0"),
    cstr_mut(b"o\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_csl_values: [MutPtr; 4] = [
    cstr_mut(b"\0"),
    cstr_mut(b"slash\0"),
    cstr_mut(b"backslash\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_culopt_values: [MutPtr; 5] = [
    cstr_mut(b"line\0"),
    cstr_mut(b"screenline\0"),
    cstr_mut(b"number\0"),
    cstr_mut(b"both\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_debug_values: [MutPtr; 4] = [
    cstr_mut(b"msg\0"),
    cstr_mut(b"throw\0"),
    cstr_mut(b"beep\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_dip_algorithm_values: [MutPtr; 5] = [
    cstr_mut(b"myers\0"),
    cstr_mut(b"minimal\0"),
    cstr_mut(b"patience\0"),
    cstr_mut(b"histogram\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_dip_inline_values: [MutPtr; 5] = [
    cstr_mut(b"none\0"),
    cstr_mut(b"simple\0"),
    cstr_mut(b"char\0"),
    cstr_mut(b"word\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_dip_values: [MutPtr; 20] = [
    cstr_mut(b"filler\0"),
    cstr_mut(b"anchor\0"),
    cstr_mut(b"context:\0"),
    cstr_mut(b"iblank\0"),
    cstr_mut(b"icase\0"),
    cstr_mut(b"iwhite\0"),
    cstr_mut(b"iwhiteall\0"),
    cstr_mut(b"iwhiteeol\0"),
    cstr_mut(b"horizontal\0"),
    cstr_mut(b"vertical\0"),
    cstr_mut(b"closeoff\0"),
    cstr_mut(b"hiddenoff\0"),
    cstr_mut(b"foldcolumn:\0"),
    cstr_mut(b"followwrap\0"),
    cstr_mut(b"internal\0"),
    cstr_mut(b"indent-heuristic\0"),
    cstr_mut(b"algorithm:\0"),
    cstr_mut(b"inline:\0"),
    cstr_mut(b"linematch:\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_dy_values: [MutPtr; 5] = [
    cstr_mut(b"lastline\0"),
    cstr_mut(b"truncate\0"),
    cstr_mut(b"uhex\0"),
    cstr_mut(b"msgsep\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_ead_values: [MutPtr; 4] = [
    cstr_mut(b"both\0"),
    cstr_mut(b"ver\0"),
    cstr_mut(b"hor\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_fcl_values: [MutPtr; 2] = [cstr_mut(b"all\0"), MutPtr(ptr::null_mut())];
pub static opt_fdc_values: [MutPtr; 21] = [
    cstr_mut(b"auto\0"),
    cstr_mut(b"auto:1\0"),
    cstr_mut(b"auto:2\0"),
    cstr_mut(b"auto:3\0"),
    cstr_mut(b"auto:4\0"),
    cstr_mut(b"auto:5\0"),
    cstr_mut(b"auto:6\0"),
    cstr_mut(b"auto:7\0"),
    cstr_mut(b"auto:8\0"),
    cstr_mut(b"auto:9\0"),
    cstr_mut(b"0\0"),
    cstr_mut(b"1\0"),
    cstr_mut(b"2\0"),
    cstr_mut(b"3\0"),
    cstr_mut(b"4\0"),
    cstr_mut(b"5\0"),
    cstr_mut(b"6\0"),
    cstr_mut(b"7\0"),
    cstr_mut(b"8\0"),
    cstr_mut(b"9\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_fdm_values: [MutPtr; 7] = [
    cstr_mut(b"manual\0"),
    cstr_mut(b"expr\0"),
    cstr_mut(b"marker\0"),
    cstr_mut(b"indent\0"),
    cstr_mut(b"syntax\0"),
    cstr_mut(b"diff\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_fdo_values: [MutPtr; 12] = [
    cstr_mut(b"all\0"),
    cstr_mut(b"block\0"),
    cstr_mut(b"hor\0"),
    cstr_mut(b"mark\0"),
    cstr_mut(b"percent\0"),
    cstr_mut(b"quickfix\0"),
    cstr_mut(b"search\0"),
    cstr_mut(b"tag\0"),
    cstr_mut(b"insert\0"),
    cstr_mut(b"undo\0"),
    cstr_mut(b"jump\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_ff_values: [MutPtr; 4] = [
    cstr_mut(b"unix\0"),
    cstr_mut(b"dos\0"),
    cstr_mut(b"mac\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_icm_values: [MutPtr; 4] = [
    cstr_mut(b"nosplit\0"),
    cstr_mut(b"split\0"),
    cstr_mut(b"\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_jop_values: [MutPtr; 4] = [
    cstr_mut(b"stack\0"),
    cstr_mut(b"view\0"),
    cstr_mut(b"clean\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_km_values: [MutPtr; 3] = [
    cstr_mut(b"startsel\0"),
    cstr_mut(b"stopsel\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_lop_values: [MutPtr; 3] = [
    cstr_mut(b"expr:0\0"),
    cstr_mut(b"expr:1\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_mopt_values: [MutPtr; 5] = [
    cstr_mut(b"hit-enter\0"),
    cstr_mut(b"wait:\0"),
    cstr_mut(b"history:\0"),
    cstr_mut(b"progress:\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_mousem_values: [MutPtr; 4] = [
    cstr_mut(b"extend\0"),
    cstr_mut(b"popup\0"),
    cstr_mut(b"popup_setpos\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_mousescroll_values: [MutPtr; 3] = [
    cstr_mut(b"hor:\0"),
    cstr_mut(b"ver:\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_nf_values: [MutPtr; 7] = [
    cstr_mut(b"bin\0"),
    cstr_mut(b"octal\0"),
    cstr_mut(b"hex\0"),
    cstr_mut(b"alpha\0"),
    cstr_mut(b"unsigned\0"),
    cstr_mut(b"blank\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_pumborder_values: [MutPtr; 9] = [
    cstr_mut(b"\0"),
    cstr_mut(b"double\0"),
    cstr_mut(b"single\0"),
    cstr_mut(b"shadow\0"),
    cstr_mut(b"rounded\0"),
    cstr_mut(b"solid\0"),
    cstr_mut(b"bold\0"),
    cstr_mut(b"none\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_rdb_values: [MutPtr; 7] = [
    cstr_mut(b"compositor\0"),
    cstr_mut(b"nothrottle\0"),
    cstr_mut(b"invalid\0"),
    cstr_mut(b"nodelta\0"),
    cstr_mut(b"line\0"),
    cstr_mut(b"flush\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_rlc_values: [MutPtr; 2] = [cstr_mut(b"search\0"), MutPtr(ptr::null_mut())];
pub static opt_sbo_values: [MutPtr; 4] = [
    cstr_mut(b"ver\0"),
    cstr_mut(b"hor\0"),
    cstr_mut(b"jump\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_scl_values: [MutPtr; 23] = [
    cstr_mut(b"yes\0"),
    cstr_mut(b"no\0"),
    cstr_mut(b"auto\0"),
    cstr_mut(b"auto:1\0"),
    cstr_mut(b"auto:2\0"),
    cstr_mut(b"auto:3\0"),
    cstr_mut(b"auto:4\0"),
    cstr_mut(b"auto:5\0"),
    cstr_mut(b"auto:6\0"),
    cstr_mut(b"auto:7\0"),
    cstr_mut(b"auto:8\0"),
    cstr_mut(b"auto:9\0"),
    cstr_mut(b"yes:1\0"),
    cstr_mut(b"yes:2\0"),
    cstr_mut(b"yes:3\0"),
    cstr_mut(b"yes:4\0"),
    cstr_mut(b"yes:5\0"),
    cstr_mut(b"yes:6\0"),
    cstr_mut(b"yes:7\0"),
    cstr_mut(b"yes:8\0"),
    cstr_mut(b"yes:9\0"),
    cstr_mut(b"number\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_sel_values: [MutPtr; 4] = [
    cstr_mut(b"inclusive\0"),
    cstr_mut(b"exclusive\0"),
    cstr_mut(b"old\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_slm_values: [MutPtr; 4] = [
    cstr_mut(b"mouse\0"),
    cstr_mut(b"key\0"),
    cstr_mut(b"cmd\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_sloc_values: [MutPtr; 4] = [
    cstr_mut(b"last\0"),
    cstr_mut(b"statusline\0"),
    cstr_mut(b"tabline\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_spk_values: [MutPtr; 4] = [
    cstr_mut(b"cursor\0"),
    cstr_mut(b"screen\0"),
    cstr_mut(b"topline\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_spo_values: [MutPtr; 3] = [
    cstr_mut(b"camel\0"),
    cstr_mut(b"noplainbuffer\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_sps_values: [MutPtr; 7] = [
    cstr_mut(b"best\0"),
    cstr_mut(b"fast\0"),
    cstr_mut(b"double\0"),
    cstr_mut(b"expr:\0"),
    cstr_mut(b"file:\0"),
    cstr_mut(b"timeout:\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_ssop_values: [MutPtr; 19] = [
    cstr_mut(b"buffers\0"),
    cstr_mut(b"winpos\0"),
    cstr_mut(b"resize\0"),
    cstr_mut(b"winsize\0"),
    cstr_mut(b"localoptions\0"),
    cstr_mut(b"options\0"),
    cstr_mut(b"help\0"),
    cstr_mut(b"blank\0"),
    cstr_mut(b"globals\0"),
    cstr_mut(b"slash\0"),
    cstr_mut(b"unix\0"),
    cstr_mut(b"sesdir\0"),
    cstr_mut(b"curdir\0"),
    cstr_mut(b"folds\0"),
    cstr_mut(b"cursor\0"),
    cstr_mut(b"tabpages\0"),
    cstr_mut(b"terminal\0"),
    cstr_mut(b"skiprtp\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_swb_values: [MutPtr; 7] = [
    cstr_mut(b"useopen\0"),
    cstr_mut(b"usetab\0"),
    cstr_mut(b"split\0"),
    cstr_mut(b"newtab\0"),
    cstr_mut(b"vsplit\0"),
    cstr_mut(b"uselast\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_tc_values: [MutPtr; 6] = [
    cstr_mut(b"followic\0"),
    cstr_mut(b"ignore\0"),
    cstr_mut(b"match\0"),
    cstr_mut(b"followscs\0"),
    cstr_mut(b"smart\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_tcl_values: [MutPtr; 3] = [
    cstr_mut(b"left\0"),
    cstr_mut(b"uselast\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_tpf_values: [MutPtr; 8] = [
    cstr_mut(b"BS\0"),
    cstr_mut(b"HT\0"),
    cstr_mut(b"FF\0"),
    cstr_mut(b"ESC\0"),
    cstr_mut(b"DEL\0"),
    cstr_mut(b"C0\0"),
    cstr_mut(b"C1\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_ve_values: [MutPtr; 7] = [
    cstr_mut(b"block\0"),
    cstr_mut(b"insert\0"),
    cstr_mut(b"all\0"),
    cstr_mut(b"onemore\0"),
    cstr_mut(b"none\0"),
    cstr_mut(b"NONE\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_wak_values: [MutPtr; 4] = [
    cstr_mut(b"yes\0"),
    cstr_mut(b"menu\0"),
    cstr_mut(b"no\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_wim_values: [MutPtr; 6] = [
    cstr_mut(b"full\0"),
    cstr_mut(b"longest\0"),
    cstr_mut(b"list\0"),
    cstr_mut(b"lastused\0"),
    cstr_mut(b"noselect\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_winborder_values: [MutPtr; 9] = [
    cstr_mut(b"\0"),
    cstr_mut(b"double\0"),
    cstr_mut(b"single\0"),
    cstr_mut(b"shadow\0"),
    cstr_mut(b"rounded\0"),
    cstr_mut(b"solid\0"),
    cstr_mut(b"bold\0"),
    cstr_mut(b"none\0"),
    MutPtr(ptr::null_mut()),
];
pub static opt_wop_values: [MutPtr; 5] = [
    cstr_mut(b"fuzzy\0"),
    cstr_mut(b"tagfile\0"),
    cstr_mut(b"pum\0"),
    cstr_mut(b"exacttext\0"),
    MutPtr(ptr::null_mut()),
];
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
pub static provider_caller_scope: SyncCell<Align8<88>> = SyncCell::new(Align8([0; 88]));
pub static pum_grid: SyncCell<Align8<96>> = SyncCell::new(Align8([
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0,
]));
pub static pum_want: SyncCell<Align8<12>> = SyncCell::new(Align8([0; 12]));
pub static rdb_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static redir_fd: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static repeat_cmdline: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static resize_events: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static root_menu: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static screen_search_hl: SyncCell<Align8<232>> = SyncCell::new(Align8([0; 232]));
pub static scriptout: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
#[unsafe(no_mangle)]
pub static search_match_endcol: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
#[unsafe(no_mangle)]
pub static search_match_lines: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static showcmd_buf: SyncCell<Align8<41>> = SyncCell::new(Align8([0; 41]));
pub static spo_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static ssop_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static swb_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static sys_menu: Align8<8> = Align8([0; 8]);
pub static tab_page_click_defs: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static tabpage_handles: SyncCell<Align8<48>> = SyncCell::new(Align8([0; 48]));
pub static tc_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static tcl_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static test_disable_char_avail: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static textlock: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static time_fd: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static topframe: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
pub static tpf_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static typebuf: SyncCell<Align8<48>> = SyncCell::new(Align8([0; 48]));
pub static ui_ext_names: [MutPtr; 10] = [
    cstr_mut(b"ext_cmdline\0"),
    cstr_mut(b"ext_popupmenu\0"),
    cstr_mut(b"ext_tabline\0"),
    cstr_mut(b"ext_wildmenu\0"),
    cstr_mut(b"ext_messages\0"),
    cstr_mut(b"ext_linegrid\0"),
    cstr_mut(b"ext_multigrid\0"),
    cstr_mut(b"ext_hlstate\0"),
    cstr_mut(b"ext_termcolors\0"),
    cstr_mut(b"_debug_float\0"),
];
pub static ve_flags: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
pub static virt_text_pos_str: [Ptr; 6] = [
    cstr(b"eol\0"),
    cstr(b"eol_right_align\0"),
    cstr(b"inline\0"),
    cstr(b"overlay\0"),
    cstr(b"right_align\0"),
    cstr(b"win_col\0"),
];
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
pub unsafe fn regex_compile_options_key() -> (i32, bool) {
    // SAFETY: Caller guarantees main-thread access to initialized `p_cpo` and `p_re`.
    unsafe {
        let cpo_ptr = *p_cpo.get().cast_const().cast::<*const u8>();
        let cpo_l = !cpo_ptr.is_null()
            && core::ffi::CStr::from_ptr(cpo_ptr.cast())
                .to_bytes()
                .contains(&b'l');
        let re_engine = *p_re.get().cast::<i64>() as i32;
        (re_engine, cpo_l)
    }
}
