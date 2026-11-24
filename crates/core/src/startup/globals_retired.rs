//! Retired `main.c` `EXTERN` globals (`REOVIM_RUST_CORE`): all 975 data symbols
//! with exact size, alignment, initial bytes, and pointer relocations.
#![allow(non_upper_case_globals, non_snake_case, dead_code)]

use core::ptr;

#[repr(C, align(8))]
pub struct Align8<const N: usize>(pub [u8; N]);

#[repr(C, align(16))]
pub struct Align16<const N: usize>(pub [u8; N]);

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
pub static mut Columns: Align8<4> = Align8([80, 0, 0, 0]);
#[unsafe(no_mangle)]
pub static mut EVALARG_EVALUATE: Align8<32> = Align8([
    1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
]);
#[unsafe(no_mangle)]
pub static mut IObuff: Align8<1025> = Align8([0; 1025]);
#[unsafe(no_mangle)]
pub static mut Insstart: Align8<12> = Align8([0; 12]);
#[unsafe(no_mangle)]
pub static mut Insstart_orig: Align8<12> = Align8([0; 12]);
#[unsafe(no_mangle)]
pub static mut KeyStuffed: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut KeyTyped: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut NameBuff: Align8<4096> = Align8([0; 4096]);
#[unsafe(no_mangle)]
pub static mut RedrawingDisabled: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut Rows: Align8<4> = Align8([24, 0, 0, 0]);
#[unsafe(no_mangle)]
pub static mut State: Align8<4> = Align8([1, 0, 0, 0]);
#[unsafe(no_mangle)]
pub static mut VIsual: Align8<12> = Align8([0; 12]);
#[unsafe(no_mangle)]
pub static mut VIsual_active: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut VIsual_mode: Align8<4> = Align8([118, 0, 0, 0]);
#[unsafe(no_mangle)]
pub static mut VIsual_reselect: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut VIsual_select: Align8<2> = Align8([0; 2]);
#[unsafe(no_mangle)]
pub static mut VIsual_select_exclu_adj: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut VIsual_select_reg: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut ai_col: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut allbuf_lock: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut allow_keys: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut arena_alloc_count: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut arg_had_last: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut arrow_used: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut au_new_curbuf: Align8<16> = Align8([0; 16]);
#[unsafe(no_mangle)]
pub static mut au_pending_free_buf: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut au_pending_free_win: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut aucmd_win_vec: Align8<24> = Align8([0; 24]);
#[unsafe(no_mangle)]
pub static mut autocmd_bufnr: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut autocmd_busy: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut autocmd_fname: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut autocmd_fname_full: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut autocmd_match: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut autocmd_no_enter: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut autocmd_no_leave: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut bangredo: Align8<3> = Align8([0; 3]);
#[unsafe(no_mangle)]
pub static mut bkc_flags: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut bo_flags: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static bot_top_msg: Align8<37> = Align8([
    115, 101, 97, 114, 99, 104, 32, 104, 105, 116, 32, 66, 79, 84, 84, 79, 77, 44, 32, 99, 111,
    110, 116, 105, 110, 117, 105, 110, 103, 32, 97, 116, 32, 84, 79, 80, 0,
]);
#[unsafe(no_mangle)]
pub static mut breakat_flags: Align8<256> = Align8([0; 256]);
#[unsafe(no_mangle)]
pub static buf_opt_idx: Align8<368> = Align8([
    6, 0, 0, 0, 9, 0, 0, 0, 10, 0, 0, 0, 16, 0, 0, 0, 21, 0, 0, 0, 22, 0, 0, 0, 27, 0, 0, 0, 28, 0,
    0, 0, 29, 0, 0, 0, 30, 0, 0, 0, 35, 0, 0, 0, 38, 0, 0, 0, 39, 0, 0, 0, 40, 0, 0, 0, 41, 0, 0,
    0, 42, 0, 0, 0, 48, 0, 0, 0, 49, 0, 0, 0, 51, 0, 0, 0, 52, 0, 0, 0, 54, 0, 0, 0, 55, 0, 0, 0,
    60, 0, 0, 0, 67, 0, 0, 0, 69, 0, 0, 0, 71, 0, 0, 0, 81, 0, 0, 0, 82, 0, 0, 0, 84, 0, 0, 0, 87,
    0, 0, 0, 90, 0, 0, 0, 92, 0, 0, 0, 94, 0, 0, 0, 97, 0, 0, 0, 99, 0, 0, 0, 100, 0, 0, 0, 114, 0,
    0, 0, 115, 0, 0, 0, 116, 0, 0, 0, 117, 0, 0, 0, 118, 0, 0, 0, 120, 0, 0, 0, 121, 0, 0, 0, 142,
    0, 0, 0, 143, 0, 0, 0, 145, 0, 0, 0, 146, 0, 0, 0, 148, 0, 0, 0, 149, 0, 0, 0, 150, 0, 0, 0,
    154, 0, 0, 0, 158, 0, 0, 0, 160, 0, 0, 0, 171, 0, 0, 0, 172, 0, 0, 0, 173, 0, 0, 0, 179, 0, 0,
    0, 180, 0, 0, 0, 181, 0, 0, 0, 191, 0, 0, 0, 194, 0, 0, 0, 195, 0, 0, 0, 205, 0, 0, 0, 208, 0,
    0, 0, 217, 0, 0, 0, 218, 0, 0, 0, 229, 0, 0, 0, 230, 0, 0, 0, 244, 0, 0, 0, 10, 1, 0, 0, 23, 1,
    0, 0, 26, 1, 0, 0, 28, 1, 0, 0, 29, 1, 0, 0, 30, 1, 0, 0, 31, 1, 0, 0, 40, 1, 0, 0, 41, 1, 0,
    0, 43, 1, 0, 0, 44, 1, 0, 0, 48, 1, 0, 0, 50, 1, 0, 0, 51, 1, 0, 0, 54, 1, 0, 0, 62, 1, 0, 0,
    63, 1, 0, 0, 64, 1, 0, 0, 76, 1, 0, 0, 77, 1, 0, 0, 81, 1, 0, 0, 82, 1, 0, 0, 112, 1, 0, 0,
]);
#[unsafe(no_mangle)]
pub static mut buffer_handles: Align8<48> = Align8([0; 48]);
#[unsafe(no_mangle)]
pub static mut called_emsg: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut called_vim_beep: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut can_si: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut can_si_back: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut capture_ga: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut caught_stack: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut cb_flags: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut ch_before_blocking_events: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut channels: Align8<48> = Align8([0; 48]);
#[unsafe(no_mangle)]
pub static mut check_cstack: Align8<2> = Align8([0; 2]);
#[unsafe(no_mangle)]
pub static mut cia_flags: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut clear_cmdline: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut cmd_silent: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut cmdline_row: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut cmdline_star: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut cmdline_was_last_drawn: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut cmdline_win: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut cmdmod: Align8<248> = Align8([0; 248]);
#[unsafe(no_mangle)]
pub static mut cmdmsg_rl: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut cmdpreview: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut cmdwin_buf: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut cmdwin_level: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut cmdwin_old_curwin: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut cmdwin_result: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut cmdwin_type: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut cmdwin_win: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut cmp_flags: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut cot_flags: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut cterm_normal_bg_color: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut cterm_normal_fg_color: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut ctrl_c_interrupts: Align8<1> = Align8([1]);
#[unsafe(no_mangle)]
pub static mut curbuf: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut curbuf_splice_pending: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut current_exception: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut current_sctx: Align8<24> = Align8([0; 24]);
#[unsafe(no_mangle)]
pub static mut current_ui: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut curtab: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut curwin: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut debug_backtrace_level: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut debug_break_level: Align8<4> = Align8([255, 255, 255, 255]);
#[unsafe(no_mangle)]
pub static mut debug_did_msg: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut debug_mode: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut debug_tick: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut decor_items: Align8<24> = Align8([0; 24]);
#[unsafe(no_mangle)]
pub static mut decor_state: Align8<328> = Align8([0; 328]);
#[unsafe(no_mangle)]
pub static mut default_grid: Align8<96> = Align8([
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0,
]);
#[repr(C, align(8))]
pub struct DefaultGridView(pub MutPtr, pub [u8; 8]);
#[unsafe(no_mangle)]
pub static mut default_gridview: DefaultGridView = DefaultGridView(
    MutPtr((&raw mut default_grid).cast()),
    [0, 0, 0, 0, 0, 0, 0, 0],
);
#[unsafe(no_mangle)]
pub static mut default_lib_dir: MutPtr = cstr_mut(b"/usr/local/lib/nvim\0");
#[unsafe(no_mangle)]
pub static mut default_vim_dir: MutPtr = cstr_mut(b"/usr/local/share/nvim\0");
#[unsafe(no_mangle)]
pub static mut default_vimruntime_dir: MutPtr = cstr_mut(b"\0");
#[unsafe(no_mangle)]
pub static mut deferred_events: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut did_ai: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut did_check_timestamps: Align8<2> = Align8([0; 2]);
#[unsafe(no_mangle)]
pub static mut did_cursorhold: Align8<8> = Align8([1, 0, 0, 0, 0, 0, 0, 0]);
#[unsafe(no_mangle)]
pub static mut did_emsg: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut did_emsg_syntax: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut did_endif: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut did_outofmem_msg: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut did_si: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut did_source_packages: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut did_swapwrite_msg: Align8<3> = Align8([0; 3]);
#[unsafe(no_mangle)]
pub static mut did_syncbind: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut did_throw: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut did_wait_return: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut didset_vim: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut didset_vimruntime: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut diff_context: Align8<4> = Align8([6, 0, 0, 0]);
#[unsafe(no_mangle)]
pub static mut diff_foldcolumn: Align8<4> = Align8([2, 0, 0, 0]);
#[unsafe(no_mangle)]
pub static mut diff_need_scrollbind: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut disable_fold_update: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut display_tick: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut do_profiling: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut do_redraw: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut dollar_vcol: Align8<4> = Align8([255, 255, 255, 255]);
#[unsafe(no_mangle)]
pub static mut dy_flags: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static e_abort: Align8<22> = Align8([
    69, 52, 55, 48, 58, 32, 67, 111, 109, 109, 97, 110, 100, 32, 97, 98, 111, 114, 116, 101, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_afterinit: Align8<43> = Align8([
    69, 57, 48, 53, 58, 32, 67, 97, 110, 110, 111, 116, 32, 115, 101, 116, 32, 116, 104, 105, 115,
    32, 111, 112, 116, 105, 111, 110, 32, 97, 102, 116, 101, 114, 32, 115, 116, 97, 114, 116, 117,
    112, 0,
]);
#[unsafe(no_mangle)]
pub static e_api_error: Align8<20> = Align8([
    69, 53, 53, 53, 53, 58, 32, 65, 80, 73, 32, 99, 97, 108, 108, 58, 32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_api_spawn_failed: Align8<30> = Align8([
    69, 57, 48, 51, 58, 32, 67, 111, 117, 108, 100, 32, 110, 111, 116, 32, 115, 112, 97, 119, 110,
    32, 65, 80, 73, 32, 106, 111, 98, 0,
]);
#[unsafe(no_mangle)]
pub static e_argreq: Align8<24> = Align8([
    69, 52, 55, 49, 58, 32, 65, 114, 103, 117, 109, 101, 110, 116, 32, 114, 101, 113, 117, 105,
    114, 101, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_au_recursive: Align8<44> = Align8([
    69, 57, 53, 50, 58, 32, 65, 117, 116, 111, 99, 111, 109, 109, 97, 110, 100, 32, 99, 97, 117,
    115, 101, 100, 32, 114, 101, 99, 117, 114, 115, 105, 118, 101, 32, 98, 101, 104, 97, 118, 105,
    111, 114, 0,
]);
#[unsafe(no_mangle)]
pub static e_auabort: Align8<43> = Align8([
    69, 56, 53, 53, 58, 32, 65, 117, 116, 111, 99, 111, 109, 109, 97, 110, 100, 115, 32, 99, 97,
    117, 115, 101, 100, 32, 99, 111, 109, 109, 97, 110, 100, 32, 116, 111, 32, 97, 98, 111, 114,
    116, 0,
]);
#[unsafe(no_mangle)]
pub static e_autocmd_close: Align8<34> = Align8([
    69, 56, 49, 51, 58, 32, 67, 97, 110, 110, 111, 116, 32, 99, 108, 111, 115, 101, 32, 97, 117,
    116, 111, 99, 109, 100, 32, 119, 105, 110, 100, 111, 119, 0,
]);
#[unsafe(no_mangle)]
pub static e_backslash: Align8<39> = Align8([
    69, 49, 48, 58, 32, 92, 32, 115, 104, 111, 117, 108, 100, 32, 98, 101, 32, 102, 111, 108, 108,
    111, 119, 101, 100, 32, 98, 121, 32, 47, 44, 32, 63, 32, 111, 114, 32, 38, 0,
]);
#[unsafe(no_mangle)]
pub static e_blobidx: Align8<36> = Align8([
    69, 57, 55, 57, 58, 32, 66, 108, 111, 98, 32, 105, 110, 100, 101, 120, 32, 111, 117, 116, 32,
    111, 102, 32, 114, 97, 110, 103, 101, 58, 32, 37, 108, 108, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_buffer_is_not_loaded: Align8<27> = Align8([
    69, 54, 56, 49, 58, 32, 66, 117, 102, 102, 101, 114, 32, 105, 115, 32, 110, 111, 116, 32, 108,
    111, 97, 100, 101, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_buffer_nr_not_found: Align8<25> = Align8([
    69, 57, 50, 58, 32, 66, 117, 102, 102, 101, 114, 32, 37, 100, 32, 110, 111, 116, 32, 102, 111,
    117, 110, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_bufloaded: Align8<39> = Align8([
    69, 49, 51, 57, 58, 32, 70, 105, 108, 101, 32, 105, 115, 32, 108, 111, 97, 100, 101, 100, 32,
    105, 110, 32, 97, 110, 111, 116, 104, 101, 114, 32, 98, 117, 102, 102, 101, 114, 0,
]);
#[unsafe(no_mangle)]
pub static e_cannot_change_arglist_recursively: Align8<51> = Align8([
    69, 49, 49, 53, 54, 58, 32, 67, 97, 110, 110, 111, 116, 32, 99, 104, 97, 110, 103, 101, 32,
    116, 104, 101, 32, 97, 114, 103, 117, 109, 101, 110, 116, 32, 108, 105, 115, 116, 32, 114, 101,
    99, 117, 114, 115, 105, 118, 101, 108, 121, 0,
]);
#[unsafe(no_mangle)]
pub static e_cannot_change_menus_while_listing: Align8<41> = Align8([
    69, 49, 51, 49, 48, 58, 32, 67, 97, 110, 110, 111, 116, 32, 99, 104, 97, 110, 103, 101, 32,
    109, 101, 110, 117, 115, 32, 119, 104, 105, 108, 101, 32, 108, 105, 115, 116, 105, 110, 103, 0,
]);
#[unsafe(no_mangle)]
pub static e_cannot_change_readonly_variable_str: Align8<45> = Align8([
    69, 52, 54, 58, 32, 67, 97, 110, 110, 111, 116, 32, 99, 104, 97, 110, 103, 101, 32, 114, 101,
    97, 100, 45, 111, 110, 108, 121, 32, 118, 97, 114, 105, 97, 98, 108, 101, 32, 34, 37, 46, 42,
    115, 34, 0,
]);
#[unsafe(no_mangle)]
pub static e_cannot_change_value: Align8<26> = Align8([
    69, 55, 52, 50, 58, 32, 67, 97, 110, 110, 111, 116, 32, 99, 104, 97, 110, 103, 101, 32, 118,
    97, 108, 117, 101, 0,
]);
#[unsafe(no_mangle)]
pub static e_cannot_change_value_of_str: Align8<34> = Align8([
    69, 55, 52, 50, 58, 32, 67, 97, 110, 110, 111, 116, 32, 99, 104, 97, 110, 103, 101, 32, 118,
    97, 108, 117, 101, 32, 111, 102, 32, 37, 46, 42, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_cannot_define_autocommands_for_all_events: Align8<49> = Align8([
    69, 49, 49, 53, 53, 58, 32, 67, 97, 110, 110, 111, 116, 32, 100, 101, 102, 105, 110, 101, 32,
    97, 117, 116, 111, 99, 111, 109, 109, 97, 110, 100, 115, 32, 102, 111, 114, 32, 65, 76, 76, 32,
    101, 118, 101, 110, 116, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_cannot_delete_variable_str: Align8<34> = Align8([
    69, 55, 57, 53, 58, 32, 67, 97, 110, 110, 111, 116, 32, 100, 101, 108, 101, 116, 101, 32, 118,
    97, 114, 105, 97, 98, 108, 101, 32, 37, 46, 42, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_cannot_edit_other_buf: Align8<45> = Align8([
    69, 55, 56, 56, 58, 32, 78, 111, 116, 32, 97, 108, 108, 111, 119, 101, 100, 32, 116, 111, 32,
    101, 100, 105, 116, 32, 97, 110, 111, 116, 104, 101, 114, 32, 98, 117, 102, 102, 101, 114, 32,
    110, 111, 119, 0,
]);
#[unsafe(no_mangle)]
pub static e_cannot_have_more_than_nr_diff_anchors: Align8<45> = Align8([
    69, 49, 53, 52, 57, 58, 32, 67, 97, 110, 110, 111, 116, 32, 104, 97, 118, 101, 32, 109, 111,
    114, 101, 32, 116, 104, 97, 110, 32, 37, 100, 32, 100, 105, 102, 102, 32, 97, 110, 99, 104,
    111, 114, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_cannot_mod: Align8<38> = Align8([
    69, 57, 57, 53, 58, 32, 67, 97, 110, 110, 111, 116, 32, 109, 111, 100, 105, 102, 121, 32, 101,
    120, 105, 115, 116, 105, 110, 103, 32, 118, 97, 114, 105, 97, 98, 108, 101, 0,
]);
#[unsafe(no_mangle)]
pub static e_cannot_read_from_str_2: Align8<28> = Align8([
    69, 50, 56, 50, 58, 32, 67, 97, 110, 110, 111, 116, 32, 114, 101, 97, 100, 32, 102, 114, 111,
    109, 32, 34, 37, 115, 34, 0,
]);
#[unsafe(no_mangle)]
pub static e_cannot_set_variable_in_sandbox_str: Align8<49> = Align8([
    69, 55, 57, 52, 58, 32, 67, 97, 110, 110, 111, 116, 32, 115, 101, 116, 32, 118, 97, 114, 105,
    97, 98, 108, 101, 32, 105, 110, 32, 116, 104, 101, 32, 115, 97, 110, 100, 98, 111, 120, 58, 32,
    34, 37, 46, 42, 115, 34, 0,
]);
#[unsafe(no_mangle)]
pub static e_cannot_switch_to_a_closing_buffer: Align8<41> = Align8([
    69, 49, 53, 52, 54, 58, 32, 67, 97, 110, 110, 111, 116, 32, 115, 119, 105, 116, 99, 104, 32,
    116, 111, 32, 97, 32, 99, 108, 111, 115, 105, 110, 103, 32, 98, 117, 102, 102, 101, 114, 0,
]);
#[unsafe(no_mangle)]
pub static e_cant_find_directory_str_in_cdpath: Align8<42> = Align8([
    69, 51, 52, 52, 58, 32, 67, 97, 110, 39, 116, 32, 102, 105, 110, 100, 32, 100, 105, 114, 101,
    99, 116, 111, 114, 121, 32, 34, 37, 115, 34, 32, 105, 110, 32, 99, 100, 112, 97, 116, 104, 0,
]);
#[unsafe(no_mangle)]
pub static e_cant_find_file_str_in_path: Align8<35> = Align8([
    69, 51, 52, 53, 58, 32, 67, 97, 110, 39, 116, 32, 102, 105, 110, 100, 32, 102, 105, 108, 101,
    32, 34, 37, 115, 34, 32, 105, 110, 32, 112, 97, 116, 104, 0,
]);
#[unsafe(no_mangle)]
pub static e_cant_read_file_str: Align8<25> = Align8([
    69, 52, 56, 53, 58, 32, 67, 97, 110, 39, 116, 32, 114, 101, 97, 100, 32, 102, 105, 108, 101,
    32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_channotpty: Align8<27> = Align8([
    69, 57, 48, 52, 58, 32, 99, 104, 97, 110, 110, 101, 108, 32, 105, 115, 32, 110, 111, 116, 32,
    97, 32, 112, 116, 121, 0,
]);
#[unsafe(no_mangle)]
pub static e_cmdwin: Align8<65> = Align8([
    69, 49, 49, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 105, 110, 32, 99, 111, 109, 109, 97,
    110, 100, 45, 108, 105, 110, 101, 32, 119, 105, 110, 100, 111, 119, 59, 32, 60, 67, 82, 62, 32,
    101, 120, 101, 99, 117, 116, 101, 115, 44, 32, 67, 84, 82, 76, 45, 67, 32, 113, 117, 105, 116,
    115, 0,
]);
#[unsafe(no_mangle)]
pub static e_command_too_recursive: Align8<28> = Align8([
    69, 49, 54, 57, 58, 32, 67, 111, 109, 109, 97, 110, 100, 32, 116, 111, 111, 32, 114, 101, 99,
    117, 114, 115, 105, 118, 101, 0,
]);
#[unsafe(no_mangle)]
pub static e_conflicting_configs: Align8<38> = Align8([
    69, 53, 52, 50, 50, 58, 32, 67, 111, 110, 102, 108, 105, 99, 116, 105, 110, 103, 32, 99, 111,
    110, 102, 105, 103, 115, 58, 32, 34, 37, 115, 34, 32, 34, 37, 115, 34, 0,
]);
#[unsafe(no_mangle)]
pub static e_curdir: Align8<69> = Align8([
    69, 49, 50, 58, 32, 67, 111, 109, 109, 97, 110, 100, 32, 110, 111, 116, 32, 97, 108, 108, 111,
    119, 101, 100, 32, 105, 110, 32, 115, 101, 99, 117, 114, 101, 32, 109, 111, 100, 101, 32, 105,
    110, 32, 99, 117, 114, 114, 101, 110, 116, 32, 100, 105, 114, 32, 111, 114, 32, 116, 97, 103,
    32, 115, 101, 97, 114, 99, 104, 0,
]);
#[unsafe(no_mangle)]
pub static e_dictkey: Align8<42> = Align8([
    69, 55, 49, 54, 58, 32, 75, 101, 121, 32, 110, 111, 116, 32, 112, 114, 101, 115, 101, 110, 116,
    32, 105, 110, 32, 68, 105, 99, 116, 105, 111, 110, 97, 114, 121, 58, 32, 34, 37, 115, 34, 0,
]);
#[unsafe(no_mangle)]
pub static e_dictkey_len: Align8<44> = Align8([
    69, 55, 49, 54, 58, 32, 75, 101, 121, 32, 110, 111, 116, 32, 112, 114, 101, 115, 101, 110, 116,
    32, 105, 110, 32, 68, 105, 99, 116, 105, 111, 110, 97, 114, 121, 58, 32, 34, 37, 46, 42, 115,
    34, 0,
]);
#[unsafe(no_mangle)]
pub static e_dictreq: Align8<26> = Align8([
    69, 55, 49, 53, 58, 32, 68, 105, 99, 116, 105, 111, 110, 97, 114, 121, 32, 114, 101, 113, 117,
    105, 114, 101, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_diff_anchors_with_hidden_windows: Align8<60> = Align8([
    69, 49, 53, 54, 50, 58, 32, 68, 105, 102, 102, 32, 97, 110, 99, 104, 111, 114, 115, 32, 99, 97,
    110, 110, 111, 116, 32, 98, 101, 32, 117, 115, 101, 100, 32, 119, 105, 116, 104, 32, 104, 105,
    100, 100, 101, 110, 32, 100, 105, 102, 102, 32, 119, 105, 110, 100, 111, 119, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_dirnotf: Align8<40> = Align8([
    69, 57, 49, 57, 58, 32, 68, 105, 114, 101, 99, 116, 111, 114, 121, 32, 110, 111, 116, 32, 102,
    111, 117, 110, 100, 32, 105, 110, 32, 39, 37, 115, 39, 58, 32, 34, 37, 115, 34, 0,
]);
#[unsafe(no_mangle)]
pub static e_duparg2: Align8<29> = Align8([
    69, 57, 56, 51, 58, 32, 68, 117, 112, 108, 105, 99, 97, 116, 101, 32, 97, 114, 103, 117, 109,
    101, 110, 116, 58, 32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_empty_buffer: Align8<19> = Align8([
    69, 55, 52, 57, 58, 32, 69, 109, 112, 116, 121, 32, 98, 117, 102, 102, 101, 114, 0,
]);
#[unsafe(no_mangle)]
pub static e_endfor: Align8<22> = Align8([
    69, 49, 55, 48, 58, 32, 77, 105, 115, 115, 105, 110, 103, 32, 58, 101, 110, 100, 102, 111, 114,
    0,
]);
#[unsafe(no_mangle)]
pub static e_endif: Align8<21> = Align8([
    69, 49, 55, 49, 58, 32, 77, 105, 115, 115, 105, 110, 103, 32, 58, 101, 110, 100, 105, 102, 0,
]);
#[unsafe(no_mangle)]
pub static e_endtry: Align8<22> = Align8([
    69, 54, 48, 48, 58, 32, 77, 105, 115, 115, 105, 110, 103, 32, 58, 101, 110, 100, 116, 114, 121,
    0,
]);
#[unsafe(no_mangle)]
pub static e_endwhile: Align8<24> = Align8([
    69, 49, 55, 48, 58, 32, 77, 105, 115, 115, 105, 110, 103, 32, 58, 101, 110, 100, 119, 104, 105,
    108, 101, 0,
]);
#[unsafe(no_mangle)]
pub static e_exists: Align8<37> = Align8([
    69, 49, 51, 58, 32, 70, 105, 108, 101, 32, 101, 120, 105, 115, 116, 115, 32, 40, 97, 100, 100,
    32, 33, 32, 116, 111, 32, 111, 118, 101, 114, 114, 105, 100, 101, 41, 0,
]);
#[unsafe(no_mangle)]
pub static e_failed: Align8<21> = Align8([
    69, 52, 55, 50, 58, 32, 67, 111, 109, 109, 97, 110, 100, 32, 102, 97, 105, 108, 101, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_failed_to_find_all_diff_anchors: Align8<39> = Align8([
    69, 49, 53, 53, 48, 58, 32, 70, 97, 105, 108, 101, 100, 32, 116, 111, 32, 102, 105, 110, 100,
    32, 97, 108, 108, 32, 100, 105, 102, 102, 32, 97, 110, 99, 104, 111, 114, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_fast_api_disabled: Align8<53> = Align8([
    69, 53, 53, 54, 48, 58, 32, 37, 115, 32, 109, 117, 115, 116, 32, 110, 111, 116, 32, 98, 101,
    32, 99, 97, 108, 108, 101, 100, 32, 105, 110, 32, 97, 32, 102, 97, 115, 116, 32, 101, 118, 101,
    110, 116, 32, 99, 111, 110, 116, 101, 120, 116, 0,
]);
#[unsafe(no_mangle)]
pub static e_floatexchange: Align8<39> = Align8([
    69, 53, 54, 48, 50, 58, 32, 67, 97, 110, 110, 111, 116, 32, 101, 120, 99, 104, 97, 110, 103,
    101, 32, 111, 114, 32, 114, 111, 116, 97, 116, 101, 32, 102, 108, 111, 97, 116, 0,
]);
#[unsafe(no_mangle)]
pub static e_floatonly: Align8<62> = Align8([
    69, 53, 54, 48, 49, 58, 32, 67, 97, 110, 110, 111, 116, 32, 99, 108, 111, 115, 101, 32, 119,
    105, 110, 100, 111, 119, 44, 32, 111, 110, 108, 121, 32, 102, 108, 111, 97, 116, 105, 110, 103,
    32, 119, 105, 110, 100, 111, 119, 32, 119, 111, 117, 108, 100, 32, 114, 101, 109, 97, 105, 110,
    0,
]);
#[unsafe(no_mangle)]
pub static e_fnametoolong: Align8<24> = Align8([
    69, 56, 53, 54, 58, 32, 70, 105, 108, 101, 110, 97, 109, 101, 32, 116, 111, 111, 32, 108, 111,
    110, 103, 0,
]);
#[unsafe(no_mangle)]
pub static e_for: Align8<27> = Align8([
    69, 53, 56, 56, 58, 32, 58, 101, 110, 100, 102, 111, 114, 32, 119, 105, 116, 104, 111, 117,
    116, 32, 58, 102, 111, 114, 0,
]);
#[unsafe(no_mangle)]
pub static e_fsync: Align8<23> = Align8([
    69, 54, 54, 55, 58, 32, 70, 115, 121, 110, 99, 32, 102, 97, 105, 108, 101, 100, 58, 32, 37,
    115, 0,
]);
#[unsafe(no_mangle)]
pub static e_highlight_group_name_invalid_char: Align8<39> = Align8([
    69, 53, 50, 52, 56, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 99, 104, 97, 114, 97, 99, 116,
    101, 114, 32, 105, 110, 32, 103, 114, 111, 117, 112, 32, 110, 97, 109, 101, 0,
]);
#[unsafe(no_mangle)]
pub static e_highlight_group_name_too_long: Align8<37> = Align8([
    69, 49, 50, 52, 57, 58, 32, 72, 105, 103, 104, 108, 105, 103, 104, 116, 32, 103, 114, 111, 117,
    112, 32, 110, 97, 109, 101, 32, 116, 111, 111, 32, 108, 111, 110, 103, 0,
]);
#[unsafe(no_mangle)]
pub static e_illvar: Align8<32> = Align8([
    69, 52, 54, 49, 58, 32, 73, 108, 108, 101, 103, 97, 108, 32, 118, 97, 114, 105, 97, 98, 108,
    101, 32, 110, 97, 109, 101, 58, 32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_intern2: Align8<25> = Align8([
    69, 54, 56, 53, 58, 32, 73, 110, 116, 101, 114, 110, 97, 108, 32, 101, 114, 114, 111, 114, 58,
    32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_internal_error_in_regexp: Align8<31> = Align8([
    69, 52, 55, 51, 58, 32, 73, 110, 116, 101, 114, 110, 97, 108, 32, 101, 114, 114, 111, 114, 32,
    105, 110, 32, 114, 101, 103, 101, 120, 112, 0,
]);
#[unsafe(no_mangle)]
pub static e_interr: Align8<12> = Align8([73, 110, 116, 101, 114, 114, 117, 112, 116, 101, 100, 0]);
#[unsafe(no_mangle)]
pub static e_invalblob: Align8<33> = Align8([
    69, 57, 55, 56, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 111, 112, 101, 114, 97, 116, 105,
    111, 110, 32, 102, 111, 114, 32, 66, 108, 111, 98, 0,
]);
#[unsafe(no_mangle)]
pub static e_invalid_buffer_name_str: Align8<30> = Align8([
    69, 49, 53, 56, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 98, 117, 102, 102, 101, 114, 32,
    110, 97, 109, 101, 58, 32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_invalid_column_number_nr: Align8<33> = Align8([
    69, 57, 54, 52, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 99, 111, 108, 117, 109, 110, 32,
    110, 117, 109, 98, 101, 114, 58, 32, 37, 108, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_invalid_format_string_single_percent_s: Align8<55> = Align8([
    69, 49, 53, 55, 55, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 102, 111, 114, 109, 97, 116,
    32, 115, 116, 114, 105, 110, 103, 44, 32, 111, 110, 108, 121, 32, 111, 110, 101, 32, 34, 37,
    115, 34, 32, 105, 115, 32, 97, 108, 108, 111, 119, 101, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_invalid_line_number_nr: Align8<31> = Align8([
    69, 57, 54, 54, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 108, 105, 110, 101, 32, 110, 117,
    109, 98, 101, 114, 58, 32, 37, 108, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_invalid_return_type_from_findfunc: Align8<45> = Align8([
    69, 49, 53, 49, 52, 58, 32, 39, 102, 105, 110, 100, 102, 117, 110, 99, 39, 32, 100, 105, 100,
    32, 110, 111, 116, 32, 114, 101, 116, 117, 114, 110, 32, 97, 32, 76, 105, 115, 116, 32, 116,
    121, 112, 101, 0,
]);
#[unsafe(no_mangle)]
pub static e_invalid_value_for_blob_nr: Align8<37> = Align8([
    69, 49, 50, 51, 57, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 118, 97, 108, 117, 101, 32,
    102, 111, 114, 32, 98, 108, 111, 98, 58, 32, 48, 120, 108, 108, 88, 0,
]);
#[unsafe(no_mangle)]
pub static e_invalidreg: Align8<28> = Align8([
    69, 56, 53, 48, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 114, 101, 103, 105, 115, 116, 101,
    114, 32, 110, 97, 109, 101, 0,
]);
#[unsafe(no_mangle)]
pub static e_invalpat: Align8<42> = Align8([
    69, 54, 56, 50, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 115, 101, 97, 114, 99, 104, 32,
    112, 97, 116, 116, 101, 114, 110, 32, 111, 114, 32, 100, 101, 108, 105, 109, 105, 116, 101,
    114, 0,
]);
#[unsafe(no_mangle)]
pub static e_invalwindow: Align8<28> = Align8([
    69, 57, 53, 55, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 119, 105, 110, 100, 111, 119, 32,
    110, 117, 109, 98, 101, 114, 0,
]);
#[unsafe(no_mangle)]
pub static e_invarg: Align8<23> = Align8([
    69, 52, 55, 52, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 97, 114, 103, 117, 109, 101, 110,
    116, 0,
]);
#[unsafe(no_mangle)]
pub static e_invarg2: Align8<27> = Align8([
    69, 52, 55, 53, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 97, 114, 103, 117, 109, 101, 110,
    116, 58, 32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_invargNval: Align8<40> = Align8([
    69, 52, 55, 53, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 118, 97, 108, 117, 101, 32, 102,
    111, 114, 32, 97, 114, 103, 117, 109, 101, 110, 116, 32, 37, 115, 58, 32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_invargval: Align8<36> = Align8([
    69, 52, 55, 53, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 118, 97, 108, 117, 101, 32, 102,
    111, 114, 32, 97, 114, 103, 117, 109, 101, 110, 116, 32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_invchan: Align8<25> = Align8([
    69, 57, 48, 48, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 99, 104, 97, 110, 110, 101, 108,
    32, 105, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_invchanjob: Align8<36> = Align8([
    69, 57, 48, 48, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 99, 104, 97, 110, 110, 101, 108,
    32, 105, 100, 58, 32, 110, 111, 116, 32, 97, 32, 106, 111, 98, 0,
]);
#[unsafe(no_mangle)]
pub static e_invcmd: Align8<22> = Align8([
    69, 52, 55, 54, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 99, 111, 109, 109, 97, 110, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_invexpr2: Align8<30> = Align8([
    69, 49, 53, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 101, 120, 112, 114, 101, 115, 115,
    105, 111, 110, 58, 32, 34, 37, 115, 34, 0,
]);
#[unsafe(no_mangle)]
pub static e_invrange: Align8<19> = Align8([
    69, 49, 54, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 114, 97, 110, 103, 101, 0,
]);
#[unsafe(no_mangle)]
pub static e_invstream: Align8<33> = Align8([
    69, 57, 48, 54, 58, 32, 105, 110, 118, 97, 108, 105, 100, 32, 115, 116, 114, 101, 97, 109, 32,
    102, 111, 114, 32, 99, 104, 97, 110, 110, 101, 108, 0,
]);
#[unsafe(no_mangle)]
pub static e_invstreamrpc: Align8<48> = Align8([
    69, 57, 48, 54, 58, 32, 105, 110, 118, 97, 108, 105, 100, 32, 115, 116, 114, 101, 97, 109, 32,
    102, 111, 114, 32, 114, 112, 99, 32, 99, 104, 97, 110, 110, 101, 108, 44, 32, 117, 115, 101,
    32, 39, 114, 112, 99, 39, 0,
]);
#[unsafe(no_mangle)]
pub static e_isadir2: Align8<25> = Align8([
    69, 49, 55, 58, 32, 34, 37, 115, 34, 32, 105, 115, 32, 97, 32, 100, 105, 114, 101, 99, 116,
    111, 114, 121, 0,
]);
#[unsafe(no_mangle)]
pub static e_job_still_running: Align8<24> = Align8([
    69, 57, 52, 56, 58, 32, 74, 111, 98, 32, 115, 116, 105, 108, 108, 32, 114, 117, 110, 110, 105,
    110, 103, 0,
]);
#[unsafe(no_mangle)]
pub static e_job_still_running_add_bang_to_end_the_job: Align8<47> = Align8([
    69, 57, 52, 56, 58, 32, 74, 111, 98, 32, 115, 116, 105, 108, 108, 32, 114, 117, 110, 110, 105,
    110, 103, 32, 40, 97, 100, 100, 32, 33, 32, 116, 111, 32, 101, 110, 100, 32, 116, 104, 101, 32,
    106, 111, 98, 41, 0,
]);
#[unsafe(no_mangle)]
pub static e_jobspawn: Align8<40> = Align8([
    69, 57, 48, 51, 58, 32, 80, 114, 111, 99, 101, 115, 115, 32, 102, 97, 105, 108, 101, 100, 32,
    116, 111, 32, 115, 116, 97, 114, 116, 58, 32, 37, 115, 58, 32, 34, 37, 115, 34, 0,
]);
#[unsafe(no_mangle)]
pub static e_jobtblfull: Align8<24> = Align8([
    69, 57, 48, 49, 58, 32, 74, 111, 98, 32, 116, 97, 98, 108, 101, 32, 105, 115, 32, 102, 117,
    108, 108, 0,
]);
#[unsafe(no_mangle)]
pub static e_leadtab_requires_tab: Align8<66> = Align8([
    69, 49, 53, 55, 50, 58, 32, 39, 108, 105, 115, 116, 99, 104, 97, 114, 115, 39, 32, 102, 105,
    101, 108, 100, 32, 34, 108, 101, 97, 100, 116, 97, 98, 34, 32, 114, 101, 113, 117, 105, 114,
    101, 115, 32, 34, 116, 97, 98, 34, 32, 116, 111, 32, 98, 101, 32, 115, 112, 101, 99, 105, 102,
    105, 101, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_letwrong: Align8<34> = Align8([
    69, 55, 51, 52, 58, 32, 87, 114, 111, 110, 103, 32, 118, 97, 114, 105, 97, 98, 108, 101, 32,
    116, 121, 112, 101, 32, 102, 111, 114, 32, 37, 115, 61, 0,
]);
#[unsafe(no_mangle)]
pub static e_libcall: Align8<37> = Align8([
    69, 51, 54, 52, 58, 32, 76, 105, 98, 114, 97, 114, 121, 32, 99, 97, 108, 108, 32, 102, 97, 105,
    108, 101, 100, 32, 102, 111, 114, 32, 34, 37, 115, 40, 41, 34, 0,
]);
#[unsafe(no_mangle)]
pub static e_line_number_out_of_range: Align8<32> = Align8([
    69, 49, 50, 52, 55, 58, 32, 76, 105, 110, 101, 32, 110, 117, 109, 98, 101, 114, 32, 111, 117,
    116, 32, 111, 102, 32, 114, 97, 110, 103, 101, 0,
]);
#[unsafe(no_mangle)]
pub static e_list_index_out_of_range_nr: Align8<36> = Align8([
    69, 54, 56, 52, 58, 32, 76, 105, 115, 116, 32, 105, 110, 100, 101, 120, 32, 111, 117, 116, 32,
    111, 102, 32, 114, 97, 110, 103, 101, 58, 32, 37, 108, 108, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_listarg: Align8<36> = Align8([
    69, 54, 56, 54, 58, 32, 65, 114, 103, 117, 109, 101, 110, 116, 32, 111, 102, 32, 37, 115, 32,
    109, 117, 115, 116, 32, 98, 101, 32, 97, 32, 76, 105, 115, 116, 0,
]);
#[unsafe(no_mangle)]
pub static e_listblobarg: Align8<44> = Align8([
    69, 56, 57, 57, 58, 32, 65, 114, 103, 117, 109, 101, 110, 116, 32, 111, 102, 32, 37, 115, 32,
    109, 117, 115, 116, 32, 98, 101, 32, 97, 32, 76, 105, 115, 116, 32, 111, 114, 32, 66, 108, 111,
    98, 0,
]);
#[unsafe(no_mangle)]
pub static e_listblobreq: Align8<28> = Align8([
    69, 56, 57, 55, 58, 32, 76, 105, 115, 116, 32, 111, 114, 32, 66, 108, 111, 98, 32, 114, 101,
    113, 117, 105, 114, 101, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_listdictarg: Align8<50> = Align8([
    69, 55, 49, 50, 58, 32, 65, 114, 103, 117, 109, 101, 110, 116, 32, 111, 102, 32, 37, 115, 32,
    109, 117, 115, 116, 32, 98, 101, 32, 97, 32, 76, 105, 115, 116, 32, 111, 114, 32, 68, 105, 99,
    116, 105, 111, 110, 97, 114, 121, 0,
]);
#[unsafe(no_mangle)]
pub static e_listdictblobarg: Align8<56> = Align8([
    69, 56, 57, 54, 58, 32, 65, 114, 103, 117, 109, 101, 110, 116, 32, 111, 102, 32, 37, 115, 32,
    109, 117, 115, 116, 32, 98, 101, 32, 97, 32, 76, 105, 115, 116, 44, 32, 68, 105, 99, 116, 105,
    111, 110, 97, 114, 121, 32, 111, 114, 32, 66, 108, 111, 98, 0,
]);
#[unsafe(no_mangle)]
pub static e_listreq: Align8<20> = Align8([
    69, 55, 49, 52, 58, 32, 76, 105, 115, 116, 32, 114, 101, 113, 117, 105, 114, 101, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_loclist: Align8<23> = Align8([
    69, 55, 55, 54, 58, 32, 78, 111, 32, 108, 111, 99, 97, 116, 105, 111, 110, 32, 108, 105, 115,
    116, 0,
]);
#[unsafe(no_mangle)]
pub static e_longname: Align8<19> = Align8([
    69, 55, 53, 58, 32, 78, 97, 109, 101, 32, 116, 111, 111, 32, 108, 111, 110, 103, 0,
]);
#[unsafe(no_mangle)]
pub static e_markinval: Align8<34> = Align8([
    69, 49, 57, 58, 32, 77, 97, 114, 107, 32, 104, 97, 115, 32, 105, 110, 118, 97, 108, 105, 100,
    32, 108, 105, 110, 101, 32, 110, 117, 109, 98, 101, 114, 0,
]);
#[unsafe(no_mangle)]
pub static e_marknotset: Align8<18> = Align8([
    69, 50, 48, 58, 32, 77, 97, 114, 107, 32, 110, 111, 116, 32, 115, 101, 116, 0,
]);
#[unsafe(no_mangle)]
pub static e_menu_only_exists_in_another_mode: Align8<39> = Align8([
    69, 51, 50, 56, 58, 32, 77, 101, 110, 117, 32, 111, 110, 108, 121, 32, 101, 120, 105, 115, 116,
    115, 32, 105, 110, 32, 97, 110, 111, 116, 104, 101, 114, 32, 109, 111, 100, 101, 0,
]);
#[unsafe(no_mangle)]
pub static e_missing_close_curly_str: Align8<23> = Align8([
    69, 49, 50, 55, 57, 58, 32, 77, 105, 115, 115, 105, 110, 103, 32, 39, 125, 39, 58, 32, 37, 115,
    0,
]);
#[unsafe(no_mangle)]
pub static e_missingparen: Align8<30> = Align8([
    69, 49, 48, 55, 58, 32, 77, 105, 115, 115, 105, 110, 103, 32, 112, 97, 114, 101, 110, 116, 104,
    101, 115, 101, 115, 58, 32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_mkdir: Align8<37> = Align8([
    69, 55, 51, 57, 58, 32, 67, 97, 110, 110, 111, 116, 32, 99, 114, 101, 97, 116, 101, 32, 100,
    105, 114, 101, 99, 116, 111, 114, 121, 32, 37, 115, 58, 32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_modifiable: Align8<46> = Align8([
    69, 50, 49, 58, 32, 67, 97, 110, 110, 111, 116, 32, 109, 97, 107, 101, 32, 99, 104, 97, 110,
    103, 101, 115, 44, 32, 39, 109, 111, 100, 105, 102, 105, 97, 98, 108, 101, 39, 32, 105, 115,
    32, 111, 102, 102, 0,
]);
#[unsafe(no_mangle)]
pub static e_nesting: Align8<29> = Align8([
    69, 50, 50, 58, 32, 83, 99, 114, 105, 112, 116, 115, 32, 110, 101, 115, 116, 101, 100, 32, 116,
    111, 111, 32, 100, 101, 101, 112, 0,
]);
#[unsafe(no_mangle)]
pub static e_no_errors: Align8<15> = Align8([
    69, 52, 50, 58, 32, 78, 111, 32, 69, 114, 114, 111, 114, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_no_more_directory_str_found_in_cdpath: Align8<45> = Align8([
    69, 51, 52, 54, 58, 32, 78, 111, 32, 109, 111, 114, 101, 32, 100, 105, 114, 101, 99, 116, 111,
    114, 121, 32, 34, 37, 115, 34, 32, 102, 111, 117, 110, 100, 32, 105, 110, 32, 99, 100, 112, 97,
    116, 104, 0,
]);
#[unsafe(no_mangle)]
pub static e_no_more_file_str_found_in_path: Align8<38> = Align8([
    69, 51, 52, 55, 58, 32, 78, 111, 32, 109, 111, 114, 101, 32, 102, 105, 108, 101, 32, 34, 37,
    115, 34, 32, 102, 111, 117, 110, 100, 32, 105, 110, 32, 112, 97, 116, 104, 0,
]);
#[unsafe(no_mangle)]
pub static e_no_spell: Align8<37> = Align8([
    69, 55, 53, 54, 58, 32, 83, 112, 101, 108, 108, 32, 99, 104, 101, 99, 107, 105, 110, 103, 32,
    105, 115, 32, 110, 111, 116, 32, 112, 111, 115, 115, 105, 98, 108, 101, 0,
]);
#[unsafe(no_mangle)]
pub static e_no_write_since_last_change: Align8<32> = Align8([
    69, 51, 55, 58, 32, 78, 111, 32, 119, 114, 105, 116, 101, 32, 115, 105, 110, 99, 101, 32, 108,
    97, 115, 116, 32, 99, 104, 97, 110, 103, 101, 0,
]);
#[unsafe(no_mangle)]
pub static e_no_write_since_last_change_add_bang_to_override: Align8<52> = Align8([
    69, 51, 55, 58, 32, 78, 111, 32, 119, 114, 105, 116, 101, 32, 115, 105, 110, 99, 101, 32, 108,
    97, 115, 116, 32, 99, 104, 97, 110, 103, 101, 32, 40, 97, 100, 100, 32, 33, 32, 116, 111, 32,
    111, 118, 101, 114, 114, 105, 100, 101, 41, 0,
]);
#[unsafe(no_mangle)]
pub static e_no_write_since_last_change_for_buffer_nr_add_bang_to_override: Align8<66> = Align8([
    69, 56, 57, 58, 32, 78, 111, 32, 119, 114, 105, 116, 101, 32, 115, 105, 110, 99, 101, 32, 108,
    97, 115, 116, 32, 99, 104, 97, 110, 103, 101, 32, 102, 111, 114, 32, 98, 117, 102, 102, 101,
    114, 32, 37, 100, 32, 40, 97, 100, 100, 32, 33, 32, 116, 111, 32, 111, 118, 101, 114, 114, 105,
    100, 101, 41, 0,
]);
#[unsafe(no_mangle)]
pub static e_noabbr: Align8<26> = Align8([
    69, 50, 52, 58, 32, 78, 111, 32, 115, 117, 99, 104, 32, 97, 98, 98, 114, 101, 118, 105, 97,
    116, 105, 111, 110, 0,
]);
#[unsafe(no_mangle)]
pub static e_noalt: Align8<23> = Align8([
    69, 50, 51, 58, 32, 78, 111, 32, 97, 108, 116, 101, 114, 110, 97, 116, 101, 32, 102, 105, 108,
    101, 0,
]);
#[unsafe(no_mangle)]
pub static e_nobang: Align8<19> = Align8([
    69, 52, 55, 55, 58, 32, 78, 111, 32, 33, 32, 97, 108, 108, 111, 119, 101, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_nobufnr: Align8<32> = Align8([
    69, 56, 54, 58, 32, 66, 117, 102, 102, 101, 114, 32, 37, 108, 108, 100, 32, 100, 111, 101, 115,
    32, 110, 111, 116, 32, 101, 120, 105, 115, 116, 0,
]);
#[unsafe(no_mangle)]
pub static e_nogroup: Align8<38> = Align8([
    69, 50, 56, 58, 32, 78, 111, 32, 115, 117, 99, 104, 32, 104, 105, 103, 104, 108, 105, 103, 104,
    116, 32, 103, 114, 111, 117, 112, 32, 110, 97, 109, 101, 58, 32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_noident: Align8<33> = Align8([
    69, 51, 52, 57, 58, 32, 78, 111, 32, 105, 100, 101, 110, 116, 105, 102, 105, 101, 114, 32, 117,
    110, 100, 101, 114, 32, 99, 117, 114, 115, 111, 114, 0,
]);
#[unsafe(no_mangle)]
pub static e_noinstext: Align8<26> = Align8([
    69, 50, 57, 58, 32, 78, 111, 32, 105, 110, 115, 101, 114, 116, 101, 100, 32, 116, 101, 120,
    116, 32, 121, 101, 116, 0,
]);
#[unsafe(no_mangle)]
pub static e_nolastcmd: Align8<30> = Align8([
    69, 51, 48, 58, 32, 78, 111, 32, 112, 114, 101, 118, 105, 111, 117, 115, 32, 99, 111, 109, 109,
    97, 110, 100, 32, 108, 105, 110, 101, 0,
]);
#[unsafe(no_mangle)]
pub static e_nomap: Align8<21> = Align8([
    69, 51, 49, 58, 32, 78, 111, 32, 115, 117, 99, 104, 32, 109, 97, 112, 112, 105, 110, 103, 0,
]);
#[unsafe(no_mangle)]
pub static e_nomatch: Align8<15> = Align8([
    69, 52, 55, 57, 58, 32, 78, 111, 32, 109, 97, 116, 99, 104, 0,
]);
#[unsafe(no_mangle)]
pub static e_nomatch2: Align8<19> = Align8([
    69, 52, 56, 48, 58, 32, 78, 111, 32, 109, 97, 116, 99, 104, 58, 32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_noname: Align8<18> = Align8([
    69, 51, 50, 58, 32, 78, 111, 32, 102, 105, 108, 101, 32, 110, 97, 109, 101, 0,
]);
#[unsafe(no_mangle)]
pub static e_nopresub: Align8<47> = Align8([
    69, 51, 51, 58, 32, 78, 111, 32, 112, 114, 101, 118, 105, 111, 117, 115, 32, 115, 117, 98, 115,
    116, 105, 116, 117, 116, 101, 32, 114, 101, 103, 117, 108, 97, 114, 32, 101, 120, 112, 114,
    101, 115, 115, 105, 111, 110, 0,
]);
#[unsafe(no_mangle)]
pub static e_noprev: Align8<25> = Align8([
    69, 51, 52, 58, 32, 78, 111, 32, 112, 114, 101, 118, 105, 111, 117, 115, 32, 99, 111, 109, 109,
    97, 110, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_noprevre: Align8<36> = Align8([
    69, 51, 53, 58, 32, 78, 111, 32, 112, 114, 101, 118, 105, 111, 117, 115, 32, 114, 101, 103,
    117, 108, 97, 114, 32, 101, 120, 112, 114, 101, 115, 115, 105, 111, 110, 0,
]);
#[unsafe(no_mangle)]
pub static e_norange: Align8<23> = Align8([
    69, 52, 56, 49, 58, 32, 78, 111, 32, 114, 97, 110, 103, 101, 32, 97, 108, 108, 111, 119, 101,
    100, 0,
]);
#[unsafe(no_mangle)]
pub static e_noroom: Align8<21> = Align8([
    69, 51, 54, 58, 32, 78, 111, 116, 32, 101, 110, 111, 117, 103, 104, 32, 114, 111, 111, 109, 0,
]);
#[unsafe(no_mangle)]
pub static e_not_allowed_to_change_window_layout_in_this_autocmd: Align8<63> = Align8([
    69, 49, 51, 49, 50, 58, 32, 78, 111, 116, 32, 97, 108, 108, 111, 119, 101, 100, 32, 116, 111,
    32, 99, 104, 97, 110, 103, 101, 32, 116, 104, 101, 32, 119, 105, 110, 100, 111, 119, 32, 108,
    97, 121, 111, 117, 116, 32, 105, 110, 32, 116, 104, 105, 115, 32, 97, 117, 116, 111, 99, 109,
    100, 0,
]);
#[unsafe(no_mangle)]
pub static e_not_callable_type_str: Align8<31> = Align8([
    69, 49, 48, 56, 53, 58, 32, 78, 111, 116, 32, 97, 32, 99, 97, 108, 108, 97, 98, 108, 101, 32,
    116, 121, 112, 101, 58, 32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_notmp: Align8<31> = Align8([
    69, 52, 56, 51, 58, 32, 67, 97, 110, 39, 116, 32, 103, 101, 116, 32, 116, 101, 109, 112, 32,
    102, 105, 108, 101, 32, 110, 97, 109, 101, 0,
]);
#[unsafe(no_mangle)]
pub static e_notopen: Align8<25> = Align8([
    69, 52, 56, 52, 58, 32, 67, 97, 110, 39, 116, 32, 111, 112, 101, 110, 32, 102, 105, 108, 101,
    32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_notopen_2: Align8<29> = Align8([
    69, 52, 56, 52, 58, 32, 67, 97, 110, 39, 116, 32, 111, 112, 101, 110, 32, 102, 105, 108, 101,
    32, 37, 115, 58, 32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_notset: Align8<29> = Align8([
    69, 55, 54, 52, 58, 32, 79, 112, 116, 105, 111, 110, 32, 39, 37, 115, 39, 32, 105, 115, 32,
    110, 111, 116, 32, 115, 101, 116, 0,
]);
#[unsafe(no_mangle)]
pub static e_null: Align8<19> = Align8([
    69, 51, 56, 58, 32, 78, 117, 108, 108, 32, 97, 114, 103, 117, 109, 101, 110, 116, 0,
]);
#[unsafe(no_mangle)]
pub static e_number_exp: Align8<21> = Align8([
    69, 51, 57, 58, 32, 78, 117, 109, 98, 101, 114, 32, 101, 120, 112, 101, 99, 116, 101, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_openerrf: Align8<29> = Align8([
    69, 52, 48, 58, 32, 67, 97, 110, 39, 116, 32, 111, 112, 101, 110, 32, 101, 114, 114, 111, 114,
    102, 105, 108, 101, 32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_outofmem: Align8<20> = Align8([
    69, 52, 49, 58, 32, 79, 117, 116, 32, 111, 102, 32, 109, 101, 109, 111, 114, 121, 33, 0,
]);
#[unsafe(no_mangle)]
pub static e_patnotf: Align8<18> = Align8([
    80, 97, 116, 116, 101, 114, 110, 32, 110, 111, 116, 32, 102, 111, 117, 110, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_patnotf2: Align8<28> = Align8([
    69, 52, 56, 54, 58, 32, 80, 97, 116, 116, 101, 114, 110, 32, 110, 111, 116, 32, 102, 111, 117,
    110, 100, 58, 32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_positive: Align8<32> = Align8([
    69, 52, 56, 55, 58, 32, 65, 114, 103, 117, 109, 101, 110, 116, 32, 109, 117, 115, 116, 32, 98,
    101, 32, 112, 111, 115, 105, 116, 105, 118, 101, 0,
]);
#[unsafe(no_mangle)]
pub static e_prev_dir: Align8<43> = Align8([
    69, 52, 53, 57, 58, 32, 67, 97, 110, 110, 111, 116, 32, 103, 111, 32, 98, 97, 99, 107, 32, 116,
    111, 32, 112, 114, 101, 118, 105, 111, 117, 115, 32, 100, 105, 114, 101, 99, 116, 111, 114,
    121, 0,
]);
#[unsafe(no_mangle)]
pub static e_problem_creating_internal_diff: Align8<41> = Align8([
    69, 57, 54, 48, 58, 32, 80, 114, 111, 98, 108, 101, 109, 32, 99, 114, 101, 97, 116, 105, 110,
    103, 32, 116, 104, 101, 32, 105, 110, 116, 101, 114, 110, 97, 108, 32, 100, 105, 102, 102, 0,
]);
#[unsafe(no_mangle)]
pub static e_re_corr: Align8<30> = Align8([
    69, 52, 52, 58, 32, 67, 111, 114, 114, 117, 112, 116, 101, 100, 32, 114, 101, 103, 101, 120,
    112, 32, 112, 114, 111, 103, 114, 97, 109, 0,
]);
#[unsafe(no_mangle)]
pub static e_re_damg: Align8<26> = Align8([
    69, 52, 51, 58, 32, 68, 97, 109, 97, 103, 101, 100, 32, 109, 97, 116, 99, 104, 32, 115, 116,
    114, 105, 110, 103, 0,
]);
#[unsafe(no_mangle)]
pub static e_readerrf: Align8<35> = Align8([
    69, 52, 55, 58, 32, 69, 114, 114, 111, 114, 32, 119, 104, 105, 108, 101, 32, 114, 101, 97, 100,
    105, 110, 103, 32, 101, 114, 114, 111, 114, 102, 105, 108, 101, 0,
]);
#[unsafe(no_mangle)]
pub static e_readonly: Align8<50> = Align8([
    69, 52, 53, 58, 32, 39, 114, 101, 97, 100, 111, 110, 108, 121, 39, 32, 111, 112, 116, 105, 111,
    110, 32, 105, 115, 32, 115, 101, 116, 32, 40, 97, 100, 100, 32, 33, 32, 116, 111, 32, 111, 118,
    101, 114, 114, 105, 100, 101, 41, 0,
]);
#[unsafe(no_mangle)]
pub static e_reduce_of_an_empty_str_with_no_initial_value: Align8<50> = Align8([
    69, 57, 57, 56, 58, 32, 82, 101, 100, 117, 99, 101, 32, 111, 102, 32, 97, 110, 32, 101, 109,
    112, 116, 121, 32, 37, 115, 32, 119, 105, 116, 104, 32, 110, 111, 32, 105, 110, 105, 116, 105,
    97, 108, 32, 118, 97, 108, 117, 101, 0,
]);
#[unsafe(no_mangle)]
pub static e_restart_failed_cmd_no_quit: Align8<52> = Align8([
    69, 53, 50, 48, 49, 58, 32, 82, 101, 115, 116, 97, 114, 116, 32, 102, 97, 105, 108, 101, 100,
    58, 32, 43, 99, 109, 100, 32, 100, 105, 100, 32, 110, 111, 116, 32, 113, 117, 105, 116, 32,
    115, 101, 114, 118, 101, 114, 58, 32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_resulting_text_too_long: Align8<31> = Align8([
    69, 49, 50, 52, 48, 58, 32, 82, 101, 115, 117, 108, 116, 105, 110, 103, 32, 116, 101, 120, 116,
    32, 116, 111, 111, 32, 108, 111, 110, 103, 0,
]);
#[unsafe(no_mangle)]
pub static e_sandbox: Align8<28> = Align8([
    69, 52, 56, 58, 32, 78, 111, 116, 32, 97, 108, 108, 111, 119, 101, 100, 32, 105, 110, 32, 115,
    97, 110, 100, 98, 111, 120, 0,
]);
#[unsafe(no_mangle)]
pub static e_screenmode: Align8<40> = Align8([
    69, 51, 53, 57, 58, 32, 83, 99, 114, 101, 101, 110, 32, 109, 111, 100, 101, 32, 115, 101, 116,
    116, 105, 110, 103, 32, 110, 111, 116, 32, 115, 117, 112, 112, 111, 114, 116, 101, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_scroll: Align8<25> = Align8([
    69, 52, 57, 58, 32, 73, 110, 118, 97, 108, 105, 100, 32, 115, 99, 114, 111, 108, 108, 32, 115,
    105, 122, 101, 0,
]);
#[unsafe(no_mangle)]
pub static e_secure: Align8<23> = Align8([
    69, 53, 50, 51, 58, 32, 78, 111, 116, 32, 97, 108, 108, 111, 119, 101, 100, 32, 104, 101, 114,
    101, 0,
]);
#[unsafe(no_mangle)]
pub static e_shellempty: Align8<29> = Align8([
    69, 57, 49, 58, 32, 39, 115, 104, 101, 108, 108, 39, 32, 111, 112, 116, 105, 111, 110, 32, 105,
    115, 32, 101, 109, 112, 116, 121, 0,
]);
#[unsafe(no_mangle)]
pub static e_signdata: Align8<34> = Align8([
    69, 50, 53, 53, 58, 32, 67, 111, 117, 108, 100, 110, 39, 116, 32, 114, 101, 97, 100, 32, 105,
    110, 32, 115, 105, 103, 110, 32, 100, 97, 116, 97, 33, 0,
]);
#[unsafe(no_mangle)]
pub static e_stdiochan2: Align8<38> = Align8([
    69, 57, 48, 53, 58, 32, 67, 111, 117, 108, 100, 110, 39, 116, 32, 111, 112, 101, 110, 32, 115,
    116, 100, 105, 111, 32, 99, 104, 97, 110, 110, 101, 108, 58, 32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_str_not_inside_function: Align8<31> = Align8([
    69, 49, 57, 51, 58, 32, 37, 115, 32, 110, 111, 116, 32, 105, 110, 115, 105, 100, 101, 32, 97,
    32, 102, 117, 110, 99, 116, 105, 111, 110, 0,
]);
#[unsafe(no_mangle)]
pub static e_stray_closing_curly_str: Align8<44> = Align8([
    69, 49, 50, 55, 56, 58, 32, 83, 116, 114, 97, 121, 32, 39, 125, 39, 32, 119, 105, 116, 104,
    111, 117, 116, 32, 97, 32, 109, 97, 116, 99, 104, 105, 110, 103, 32, 39, 123, 39, 58, 32, 37,
    115, 0,
]);
#[unsafe(no_mangle)]
pub static e_streamkey: Align8<69> = Align8([
    69, 53, 50, 49, 48, 58, 32, 100, 105, 99, 116, 32, 107, 101, 121, 32, 39, 37, 115, 39, 32, 97,
    108, 114, 101, 97, 100, 121, 32, 115, 101, 116, 32, 102, 111, 114, 32, 98, 117, 102, 102, 101,
    114, 101, 100, 32, 115, 116, 114, 101, 97, 109, 32, 105, 110, 32, 99, 104, 97, 110, 110, 101,
    108, 32, 37, 108, 108, 117, 0,
]);
#[unsafe(no_mangle)]
pub static e_string_required: Align8<22> = Align8([
    69, 57, 50, 56, 58, 32, 83, 116, 114, 105, 110, 103, 32, 114, 101, 113, 117, 105, 114, 101,
    100, 0,
]);
#[unsafe(no_mangle)]
pub static e_swapclose: Align8<30> = Align8([
    69, 55, 50, 58, 32, 67, 108, 111, 115, 101, 32, 101, 114, 114, 111, 114, 32, 111, 110, 32, 115,
    119, 97, 112, 32, 102, 105, 108, 101, 0,
]);
#[unsafe(no_mangle)]
pub static e_textlock: Align8<50> = Align8([
    69, 53, 54, 53, 58, 32, 78, 111, 116, 32, 97, 108, 108, 111, 119, 101, 100, 32, 116, 111, 32,
    99, 104, 97, 110, 103, 101, 32, 116, 101, 120, 116, 32, 111, 114, 32, 99, 104, 97, 110, 103,
    101, 32, 119, 105, 110, 100, 111, 119, 0,
]);
#[unsafe(no_mangle)]
pub static e_toocompl: Align8<25> = Align8([
    69, 55, 52, 58, 32, 67, 111, 109, 109, 97, 110, 100, 32, 116, 111, 111, 32, 99, 111, 109, 112,
    108, 101, 120, 0,
]);
#[unsafe(no_mangle)]
pub static e_toofewarg: Align8<44> = Align8([
    69, 49, 49, 57, 58, 32, 78, 111, 116, 32, 101, 110, 111, 117, 103, 104, 32, 97, 114, 103, 117,
    109, 101, 110, 116, 115, 32, 102, 111, 114, 32, 102, 117, 110, 99, 116, 105, 111, 110, 58, 32,
    37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_toomany: Align8<25> = Align8([
    69, 55, 55, 58, 32, 84, 111, 111, 32, 109, 97, 110, 121, 32, 102, 105, 108, 101, 32, 110, 97,
    109, 101, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_toomanyarg: Align8<42> = Align8([
    69, 49, 49, 56, 58, 32, 84, 111, 111, 32, 109, 97, 110, 121, 32, 97, 114, 103, 117, 109, 101,
    110, 116, 115, 32, 102, 111, 114, 32, 102, 117, 110, 99, 116, 105, 111, 110, 58, 32, 37, 115,
    0,
]);
#[unsafe(no_mangle)]
pub static e_toomsbra: Align8<16> = Align8([
    69, 55, 54, 58, 32, 84, 111, 111, 32, 109, 97, 110, 121, 32, 91, 0,
]);
#[unsafe(no_mangle)]
pub static e_trailing: Align8<26> = Align8([
    69, 52, 56, 56, 58, 32, 84, 114, 97, 105, 108, 105, 110, 103, 32, 99, 104, 97, 114, 97, 99,
    116, 101, 114, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_trailing_arg: Align8<30> = Align8([
    69, 52, 56, 56, 58, 32, 84, 114, 97, 105, 108, 105, 110, 103, 32, 99, 104, 97, 114, 97, 99,
    116, 101, 114, 115, 58, 32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_trustfile: Align8<36> = Align8([
    69, 53, 53, 55, 48, 58, 32, 67, 97, 110, 110, 111, 116, 32, 117, 112, 100, 97, 116, 101, 32,
    116, 114, 117, 115, 116, 32, 102, 105, 108, 101, 58, 32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_umark: Align8<18> = Align8([
    69, 55, 56, 58, 32, 85, 110, 107, 110, 111, 119, 110, 32, 109, 97, 114, 107, 0,
]);
#[unsafe(no_mangle)]
pub static e_undobang_cannot_redo_or_move_branch: Align8<68> = Align8([
    69, 53, 55, 54, 55, 58, 32, 67, 97, 110, 110, 111, 116, 32, 117, 115, 101, 32, 58, 117, 110,
    100, 111, 33, 32, 116, 111, 32, 114, 101, 100, 111, 32, 111, 114, 32, 109, 111, 118, 101, 32,
    116, 111, 32, 97, 32, 100, 105, 102, 102, 101, 114, 101, 110, 116, 32, 117, 110, 100, 111, 32,
    98, 114, 97, 110, 99, 104, 0,
]);
#[unsafe(no_mangle)]
pub static e_unknown_function_str: Align8<27> = Align8([
    69, 49, 49, 55, 58, 32, 85, 110, 107, 110, 111, 119, 110, 32, 102, 117, 110, 99, 116, 105, 111,
    110, 58, 32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_unknown_option2: Align8<25> = Align8([
    69, 51, 53, 53, 58, 32, 85, 110, 107, 110, 111, 119, 110, 32, 111, 112, 116, 105, 111, 110, 58,
    32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_unsupportedoption: Align8<27> = Align8([
    69, 53, 49, 57, 58, 32, 79, 112, 116, 105, 111, 110, 32, 110, 111, 116, 32, 115, 117, 112, 112,
    111, 114, 116, 101, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_using_float_as_string: Align8<32> = Align8([
    69, 56, 48, 54, 58, 32, 85, 115, 105, 110, 103, 32, 97, 32, 70, 108, 111, 97, 116, 32, 97, 115,
    32, 97, 32, 83, 116, 114, 105, 110, 103, 0,
]);
#[unsafe(no_mangle)]
pub static e_using_number_as_bool_nr: Align8<36> = Align8([
    69, 49, 48, 50, 51, 58, 32, 85, 115, 105, 110, 103, 32, 97, 32, 78, 117, 109, 98, 101, 114, 32,
    97, 115, 32, 97, 32, 66, 111, 111, 108, 58, 32, 37, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_usingsid: Align8<41> = Align8([
    69, 56, 49, 58, 32, 85, 115, 105, 110, 103, 32, 60, 83, 73, 68, 62, 32, 110, 111, 116, 32, 105,
    110, 32, 97, 32, 115, 99, 114, 105, 112, 116, 32, 99, 111, 110, 116, 101, 120, 116, 0,
]);
#[unsafe(no_mangle)]
pub static e_val_too_large: Align8<27> = Align8([
    69, 49, 53, 49, 48, 58, 32, 86, 97, 108, 117, 101, 32, 116, 111, 111, 32, 108, 97, 114, 103,
    101, 58, 32, 37, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_val_too_large_len: Align8<29> = Align8([
    69, 49, 53, 49, 48, 58, 32, 86, 97, 108, 117, 101, 32, 116, 111, 111, 32, 108, 97, 114, 103,
    101, 58, 32, 37, 46, 42, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_value_is_locked: Align8<22> = Align8([
    69, 55, 52, 49, 58, 32, 86, 97, 108, 117, 101, 32, 105, 115, 32, 108, 111, 99, 107, 101, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_value_is_locked_str: Align8<28> = Align8([
    69, 55, 52, 49, 58, 32, 86, 97, 108, 117, 101, 32, 105, 115, 32, 108, 111, 99, 107, 101, 100,
    58, 32, 37, 46, 42, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_while: Align8<31> = Align8([
    69, 53, 56, 56, 58, 32, 58, 101, 110, 100, 119, 104, 105, 108, 101, 32, 119, 105, 116, 104,
    111, 117, 116, 32, 58, 119, 104, 105, 108, 101, 0,
]);
#[unsafe(no_mangle)]
pub static e_wildexpand: Align8<29> = Align8([
    69, 55, 57, 58, 32, 67, 97, 110, 110, 111, 116, 32, 101, 120, 112, 97, 110, 100, 32, 119, 105,
    108, 100, 99, 97, 114, 100, 115, 0,
]);
#[unsafe(no_mangle)]
pub static e_winfixbuf_cannot_go_to_buffer: Align8<52> = Align8([
    69, 49, 53, 49, 51, 58, 32, 67, 97, 110, 110, 111, 116, 32, 115, 119, 105, 116, 99, 104, 32,
    98, 117, 102, 102, 101, 114, 46, 32, 39, 119, 105, 110, 102, 105, 120, 98, 117, 102, 39, 32,
    105, 115, 32, 101, 110, 97, 98, 108, 101, 100, 0,
]);
#[unsafe(no_mangle)]
pub static e_winheight: Align8<56> = Align8([
    69, 53, 57, 49, 58, 32, 39, 119, 105, 110, 104, 101, 105, 103, 104, 116, 39, 32, 99, 97, 110,
    110, 111, 116, 32, 98, 101, 32, 115, 109, 97, 108, 108, 101, 114, 32, 116, 104, 97, 110, 32,
    39, 119, 105, 110, 109, 105, 110, 104, 101, 105, 103, 104, 116, 39, 0,
]);
#[unsafe(no_mangle)]
pub static e_winwidth: Align8<54> = Align8([
    69, 53, 57, 50, 58, 32, 39, 119, 105, 110, 119, 105, 100, 116, 104, 39, 32, 99, 97, 110, 110,
    111, 116, 32, 98, 101, 32, 115, 109, 97, 108, 108, 101, 114, 32, 116, 104, 97, 110, 32, 39,
    119, 105, 110, 109, 105, 110, 119, 105, 100, 116, 104, 39, 0,
]);
#[unsafe(no_mangle)]
pub static e_write: Align8<25> = Align8([
    69, 56, 48, 58, 32, 69, 114, 114, 111, 114, 32, 119, 104, 105, 108, 101, 32, 119, 114, 105,
    116, 105, 110, 103, 0,
]);
#[unsafe(no_mangle)]
pub static e_zerocount: Align8<30> = Align8([
    69, 57, 51, 57, 58, 32, 80, 111, 115, 105, 116, 105, 118, 101, 32, 99, 111, 117, 110, 116, 32,
    114, 101, 113, 117, 105, 114, 101, 100, 0,
]);
#[unsafe(no_mangle)]
pub static mut edit_submode: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut edit_submode_extra: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut edit_submode_highl: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut edit_submode_pre: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut embedded_mode: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut empty_string_option: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut emsg_assert_fails_context: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut emsg_assert_fails_lnum: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut emsg_assert_fails_msg: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut emsg_noredir: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut emsg_off: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut emsg_on_display: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut emsg_severe: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut emsg_silent: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut emsg_skip: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut end_comment_pending: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut escape_chars: MutPtr = cstr_mut(b" \t\\\"|\0");
#[unsafe(no_mangle)]
pub static mut ex_exitval: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut ex_nesting_level: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut ex_no_reprint: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut ex_normal_busy: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut exec_from_reg: Align8<2> = Align8([0; 2]);
#[unsafe(no_mangle)]
pub static mut exiting: Align8<3> = Align8([0; 3]);
#[unsafe(no_mangle)]
pub static mut exmode_active: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut expr_map_lock: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut fdo_flags: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut fenc_default: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut finish_op: Align8<3> = Align8([0; 3]);
#[unsafe(no_mangle)]
pub static mut first_tabpage: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut firstbuf: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut firstwin: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static float_anchor_str: [Ptr; 4] =
    [cstr(b"NW\0"), cstr(b"NE\0"), cstr(b"SW\0"), cstr(b"SE\0")];
#[unsafe(no_mangle)]
pub static mut force_abort: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut force_restart_edit: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut full_screen: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut g_do_tagpreview: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut g_min_log_level: Align8<4> = Align8([3, 0, 0, 0]);
#[unsafe(no_mangle)]
pub static mut g_stats: Align8<24> = Align8([0; 24]);
#[unsafe(no_mangle)]
pub static mut g_tag_at_cursor: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut garbage_collect_at_exit: Align8<6> = Align8([0; 6]);
#[unsafe(no_mangle)]
pub static mut global_alist: Align8<32> = Align8([0; 32]);
#[unsafe(no_mangle)]
pub static mut global_busy: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static global_opt_idx: Align8<1056> = Align8([
    0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 4, 0, 0, 0, 5, 0, 0, 0, 6, 0, 0, 0, 7, 0, 0, 0, 8, 0, 0, 0,
    10, 0, 0, 0, 11, 0, 0, 0, 12, 0, 0, 0, 13, 0, 0, 0, 14, 0, 0, 0, 15, 0, 0, 0, 16, 0, 0, 0, 17,
    0, 0, 0, 18, 0, 0, 0, 19, 0, 0, 0, 20, 0, 0, 0, 23, 0, 0, 0, 26, 0, 0, 0, 31, 0, 0, 0, 32, 0,
    0, 0, 33, 0, 0, 0, 34, 0, 0, 0, 36, 0, 0, 0, 37, 0, 0, 0, 43, 0, 0, 0, 44, 0, 0, 0, 45, 0, 0,
    0, 47, 0, 0, 0, 50, 0, 0, 0, 53, 0, 0, 0, 54, 0, 0, 0, 56, 0, 0, 0, 59, 0, 0, 0, 61, 0, 0, 0,
    66, 0, 0, 0, 67, 0, 0, 0, 68, 0, 0, 0, 69, 0, 0, 0, 71, 0, 0, 0, 72, 0, 0, 0, 73, 0, 0, 0, 74,
    0, 0, 0, 75, 0, 0, 0, 76, 0, 0, 0, 77, 0, 0, 0, 78, 0, 0, 0, 79, 0, 0, 0, 80, 0, 0, 0, 83, 0,
    0, 0, 84, 0, 0, 0, 85, 0, 0, 0, 86, 0, 0, 0, 87, 0, 0, 0, 88, 0, 0, 0, 91, 0, 0, 0, 93, 0, 0,
    0, 95, 0, 0, 0, 96, 0, 0, 0, 98, 0, 0, 0, 99, 0, 0, 0, 101, 0, 0, 0, 107, 0, 0, 0, 112, 0, 0,
    0, 117, 0, 0, 0, 118, 0, 0, 0, 119, 0, 0, 0, 120, 0, 0, 0, 121, 0, 0, 0, 122, 0, 0, 0, 123, 0,
    0, 0, 124, 0, 0, 0, 125, 0, 0, 0, 126, 0, 0, 0, 127, 0, 0, 0, 128, 0, 0, 0, 129, 0, 0, 0, 130,
    0, 0, 0, 131, 0, 0, 0, 132, 0, 0, 0, 133, 0, 0, 0, 134, 0, 0, 0, 135, 0, 0, 0, 136, 0, 0, 0,
    137, 0, 0, 0, 138, 0, 0, 0, 139, 0, 0, 0, 140, 0, 0, 0, 141, 0, 0, 0, 144, 0, 0, 0, 145, 0, 0,
    0, 147, 0, 0, 0, 151, 0, 0, 0, 152, 0, 0, 0, 153, 0, 0, 0, 155, 0, 0, 0, 156, 0, 0, 0, 157, 0,
    0, 0, 159, 0, 0, 0, 160, 0, 0, 0, 161, 0, 0, 0, 162, 0, 0, 0, 163, 0, 0, 0, 164, 0, 0, 0, 165,
    0, 0, 0, 166, 0, 0, 0, 169, 0, 0, 0, 170, 0, 0, 0, 173, 0, 0, 0, 175, 0, 0, 0, 176, 0, 0, 0,
    177, 0, 0, 0, 178, 0, 0, 0, 179, 0, 0, 0, 180, 0, 0, 0, 182, 0, 0, 0, 183, 0, 0, 0, 184, 0, 0,
    0, 185, 0, 0, 0, 186, 0, 0, 0, 187, 0, 0, 0, 188, 0, 0, 0, 189, 0, 0, 0, 190, 0, 0, 0, 192, 0,
    0, 0, 193, 0, 0, 0, 196, 0, 0, 0, 197, 0, 0, 0, 198, 0, 0, 0, 199, 0, 0, 0, 200, 0, 0, 0, 201,
    0, 0, 0, 202, 0, 0, 0, 203, 0, 0, 0, 204, 0, 0, 0, 209, 0, 0, 0, 210, 0, 0, 0, 211, 0, 0, 0,
    212, 0, 0, 0, 213, 0, 0, 0, 214, 0, 0, 0, 215, 0, 0, 0, 216, 0, 0, 0, 217, 0, 0, 0, 219, 0, 0,
    0, 221, 0, 0, 0, 222, 0, 0, 0, 223, 0, 0, 0, 224, 0, 0, 0, 225, 0, 0, 0, 226, 0, 0, 0, 227, 0,
    0, 0, 228, 0, 0, 0, 231, 0, 0, 0, 232, 0, 0, 0, 233, 0, 0, 0, 235, 0, 0, 0, 236, 0, 0, 0, 237,
    0, 0, 0, 240, 0, 0, 0, 241, 0, 0, 0, 242, 0, 0, 0, 246, 0, 0, 0, 247, 0, 0, 0, 248, 0, 0, 0,
    249, 0, 0, 0, 250, 0, 0, 0, 251, 0, 0, 0, 252, 0, 0, 0, 253, 0, 0, 0, 254, 0, 0, 0, 255, 0, 0,
    0, 0, 1, 0, 0, 1, 1, 0, 0, 2, 1, 0, 0, 3, 1, 0, 0, 4, 1, 0, 0, 5, 1, 0, 0, 6, 1, 0, 0, 7, 1, 0,
    0, 8, 1, 0, 0, 9, 1, 0, 0, 11, 1, 0, 0, 12, 1, 0, 0, 13, 1, 0, 0, 14, 1, 0, 0, 15, 1, 0, 0, 16,
    1, 0, 0, 17, 1, 0, 0, 18, 1, 0, 0, 19, 1, 0, 0, 20, 1, 0, 0, 22, 1, 0, 0, 24, 1, 0, 0, 32, 1,
    0, 0, 33, 1, 0, 0, 34, 1, 0, 0, 35, 1, 0, 0, 36, 1, 0, 0, 38, 1, 0, 0, 39, 1, 0, 0, 42, 1, 0,
    0, 45, 1, 0, 0, 46, 1, 0, 0, 47, 1, 0, 0, 49, 1, 0, 0, 50, 1, 0, 0, 52, 1, 0, 0, 53, 1, 0, 0,
    54, 1, 0, 0, 55, 1, 0, 0, 56, 1, 0, 0, 57, 1, 0, 0, 58, 1, 0, 0, 59, 1, 0, 0, 60, 1, 0, 0, 61,
    1, 0, 0, 63, 1, 0, 0, 64, 1, 0, 0, 65, 1, 0, 0, 66, 1, 0, 0, 67, 1, 0, 0, 68, 1, 0, 0, 69, 1,
    0, 0, 70, 1, 0, 0, 71, 1, 0, 0, 72, 1, 0, 0, 73, 1, 0, 0, 74, 1, 0, 0, 75, 1, 0, 0, 77, 1, 0,
    0, 78, 1, 0, 0, 79, 1, 0, 0, 80, 1, 0, 0, 83, 1, 0, 0, 84, 1, 0, 0, 85, 1, 0, 0, 86, 1, 0, 0,
    87, 1, 0, 0, 88, 1, 0, 0, 89, 1, 0, 0, 90, 1, 0, 0, 91, 1, 0, 0, 92, 1, 0, 0, 93, 1, 0, 0, 94,
    1, 0, 0, 95, 1, 0, 0, 96, 1, 0, 0, 97, 1, 0, 0, 98, 1, 0, 0, 99, 1, 0, 0, 101, 1, 0, 0, 102, 1,
    0, 0, 106, 1, 0, 0, 108, 1, 0, 0, 109, 1, 0, 0, 110, 1, 0, 0, 113, 1, 0, 0, 114, 1, 0, 0, 115,
    1, 0, 0, 116, 1, 0, 0, 117, 1, 0, 0,
]);
#[unsafe(no_mangle)]
pub static mut globaldir: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut got_int: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut grid_line_buf_attr: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut grid_line_buf_char: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut grid_line_buf_size: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut headless_mode: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut highlight_attr: Align8<304> = Align8([0; 304]);
#[unsafe(no_mangle)]
pub static mut highlight_attr_last: Align8<304> = Align8([0; 304]);
#[unsafe(no_mangle)]
pub static mut highlight_match: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut highlight_stlnc: Align8<36> = Align8([0; 36]);
#[unsafe(no_mangle)]
pub static mut highlight_user: Align8<36> = Align8([0; 36]);
#[unsafe(no_mangle)]
pub static mut hl_attr_active: MutPtr = MutPtr((&raw mut highlight_attr).cast());
#[unsafe(no_mangle)]
pub static hl_mode_str: [Ptr; 4] = [
    cstr(b"\0"),
    cstr(b"replace\0"),
    cstr(b"combine\0"),
    cstr(b"blend\0"),
];
#[unsafe(no_mangle)]
pub static mut hlf_names: [MutPtr; 76] = [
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
#[unsafe(no_mangle)]
pub static mut ignore_script: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut in_assert_fails: Align8<2> = Align8([0; 2]);
#[unsafe(no_mangle)]
pub static mut include_default: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut include_link: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut include_none: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut info_message: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut inhibit_delete_count: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut ins_at_eol: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut jop_flags: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static kTVCstring: Align8<8> = Align8([254, 255, 255, 255, 255, 255, 255, 255]);
#[unsafe(no_mangle)]
pub static kTVTranslate: Align8<8> = Align8([255, 255, 255, 255, 255, 255, 255, 255]);
#[unsafe(no_mangle)]
pub static mut keep_help_flag: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut keep_msg: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut keep_msg_hl_id: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut km_startsel: Align8<3> = Align8([0; 3]);
#[unsafe(no_mangle)]
pub static mut km_stopsel: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut langmap_mapchar: Align8<256> = Align8([0; 256]);
#[unsafe(no_mangle)]
pub static mut last_chdir_reason: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut last_cmdline: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut last_cursormoved: Align8<12> = Align8([0; 12]);
#[unsafe(no_mangle)]
pub static mut last_cursormoved_win: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut last_mode: Align8<9> = Align8([110, 0, 0, 0, 0, 0, 0, 0, 0]);
#[unsafe(no_mangle)]
pub static mut lastbuf: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut lastused_tabpage: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut lastwin: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static line_msg: Align8<7> = Align8([32, 108, 105, 110, 101, 32, 0]);
#[unsafe(no_mangle)]
pub static mut linebuf_attr: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut linebuf_char: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut linebuf_scratch: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut linebuf_vcol: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut lines_left: Align8<4> = Align8([255, 255, 255, 255]);
#[unsafe(no_mangle)]
pub static mut listcmd_busy: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut magic_overruled: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut main_loop: Align8<1928> = Align8([0; 1928]);
#[unsafe(no_mangle)]
pub static mut mapped_ctrl_c: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut maptick: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut max_alist_id: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut may_garbage_collect: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut mod_mask: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut mode_displayed: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut motion_force: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut mouse_col: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut mouse_dragging: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut mouse_grid: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut mouse_past_bottom: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut mouse_past_eol: Align8<3> = Align8([0; 3]);
#[unsafe(no_mangle)]
pub static mut mouse_row: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut msg_buf: Align8<480> = Align8([0; 480]);
#[unsafe(no_mangle)]
pub static mut msg_col: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut msg_did_scroll: Align8<6> = Align8([0; 6]);
#[unsafe(no_mangle)]
pub static mut msg_didany: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut msg_didout: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut msg_ext_need_clear: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut msg_ext_overwrite: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut msg_ext_skip_flush: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut msg_ext_skip_verbose: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut msg_grid: Align8<96> = Align8([
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0,
]);
#[unsafe(no_mangle)]
pub static mut msg_grid_adj: Align8<16> = Align8([0; 16]);
#[unsafe(no_mangle)]
pub static mut msg_grid_pos: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut msg_grid_scroll_discount: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut msg_hist_off: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut msg_list: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut msg_listdo_overwrite: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut msg_loclist: MutPtr = cstr_mut(b"[Location List]\0");
#[unsafe(no_mangle)]
pub static mut msg_no_more: Align8<2> = Align8([0; 2]);
#[unsafe(no_mangle)]
pub static mut msg_nowait: Align8<2> = Align8([0; 2]);
#[unsafe(no_mangle)]
pub static mut msg_qflist: MutPtr = cstr_mut(b"[Quickfix List]\0");
#[unsafe(no_mangle)]
pub static mut msg_row: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut msg_scroll: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut msg_scrolled: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut msg_scrolled_at_flush: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut msg_scrolled_ign: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut msg_silent: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut must_redraw: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut must_redraw_pum: Align8<6> = Align8([0; 6]);
#[unsafe(no_mangle)]
pub static mut namedfm: Align8<1728> = Align8([0; 1728]);
#[unsafe(no_mangle)]
pub static mut namespace_ids: Align8<48> = Align8([0; 48]);
#[unsafe(no_mangle)]
pub static mut namespace_localscope: Align8<40> = Align8([0; 40]);
#[unsafe(no_mangle)]
pub static mut need_check_timestamps: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut need_clr_eos: Align8<2> = Align8([0; 2]);
#[unsafe(no_mangle)]
pub static mut need_diff_redraw: Align8<7> = Align8([0; 7]);
#[unsafe(no_mangle)]
pub static mut need_fileinfo: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut need_highlight_changed: Align8<1> = Align8([1]);
#[unsafe(no_mangle)]
pub static mut need_maketitle: Align8<4> = Align8([1, 0, 0, 0]);
#[unsafe(no_mangle)]
pub static mut need_rethrow: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut need_start_insertmode: Align8<7> = Align8([0; 7]);
#[unsafe(no_mangle)]
pub static mut need_wait_return: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut new_last_cmdline: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut next_namespace_id: Align8<4> = Align8([1, 0, 0, 0]);
#[unsafe(no_mangle)]
pub static mut nlua_disable_preload: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut nlua_global_refs: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut no_abbr: Align8<1> = Align8([1]);
#[unsafe(no_mangle)]
pub static mut no_check_timestamps: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut no_hlsearch: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut no_lines_msg: Align8<24> = Align8([
    45, 45, 78, 111, 32, 108, 105, 110, 101, 115, 32, 105, 110, 32, 98, 117, 102, 102, 101, 114,
    45, 45, 0, 0,
]);
#[unsafe(no_mangle)]
pub static mut no_mapping: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut no_smartcase: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut no_u_sync: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut no_wait_return: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut no_zero_mapping: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut noargs: Align8<24> = Align8([0; 24]);
#[unsafe(no_mangle)]
pub static mut normal_bg: Align8<4> = Align8([255, 255, 255, 255]);
#[unsafe(no_mangle)]
pub static mut normal_fg: Align8<4> = Align8([255, 255, 255, 255]);
#[unsafe(no_mangle)]
pub static mut normal_sp: Align8<4> = Align8([255, 255, 255, 255]);
#[unsafe(no_mangle)]
pub static mut ns_hl_active: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut ns_hl_fast: Align8<8> = Align8([255, 255, 255, 255, 0, 0, 0, 0]);
#[unsafe(no_mangle)]
pub static mut ns_hl_global: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut ns_hl_win: Align8<4> = Align8([255, 255, 255, 255]);
#[unsafe(no_mangle)]
pub static mut nvim_testing: Align8<7> = Align8([0; 7]);
#[unsafe(no_mangle)]
pub static mut old_indent: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut on_print: Align8<16> = Align8([0; 16]);
#[unsafe(no_mangle)]
pub static mut opcount: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut opt_ambw_values: [MutPtr; 3] = [
    cstr_mut(b"single\0"),
    cstr_mut(b"double\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_bg_values: [MutPtr; 3] = [
    cstr_mut(b"light\0"),
    cstr_mut(b"dark\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_bh_values: [MutPtr; 6] = [
    cstr_mut(b"\0"),
    cstr_mut(b"hide\0"),
    cstr_mut(b"unload\0"),
    cstr_mut(b"delete\0"),
    cstr_mut(b"wipe\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_bkc_values: [MutPtr; 6] = [
    cstr_mut(b"yes\0"),
    cstr_mut(b"auto\0"),
    cstr_mut(b"no\0"),
    cstr_mut(b"breaksymlink\0"),
    cstr_mut(b"breakhardlink\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_bo_values: [MutPtr; 21] = [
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
#[unsafe(no_mangle)]
pub static mut opt_briopt_values: [MutPtr; 6] = [
    cstr_mut(b"shift:\0"),
    cstr_mut(b"min:\0"),
    cstr_mut(b"sbr\0"),
    cstr_mut(b"list:\0"),
    cstr_mut(b"column:\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_bs_values: [MutPtr; 5] = [
    cstr_mut(b"indent\0"),
    cstr_mut(b"eol\0"),
    cstr_mut(b"start\0"),
    cstr_mut(b"nostop\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_bt_values: [MutPtr; 9] = [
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
#[unsafe(no_mangle)]
pub static mut opt_cb_values: [MutPtr; 3] = [
    cstr_mut(b"unnamed\0"),
    cstr_mut(b"unnamedplus\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_cmp_values: [MutPtr; 3] = [
    cstr_mut(b"internal\0"),
    cstr_mut(b"keepascii\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_cot_values: [MutPtr; 12] = [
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
#[unsafe(no_mangle)]
pub static mut opt_cpt_values: [MutPtr; 16] = [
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
#[unsafe(no_mangle)]
pub static mut opt_csl_values: [MutPtr; 4] = [
    cstr_mut(b"\0"),
    cstr_mut(b"slash\0"),
    cstr_mut(b"backslash\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_culopt_values: [MutPtr; 5] = [
    cstr_mut(b"line\0"),
    cstr_mut(b"screenline\0"),
    cstr_mut(b"number\0"),
    cstr_mut(b"both\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_debug_values: [MutPtr; 4] = [
    cstr_mut(b"msg\0"),
    cstr_mut(b"throw\0"),
    cstr_mut(b"beep\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_dip_algorithm_values: [MutPtr; 5] = [
    cstr_mut(b"myers\0"),
    cstr_mut(b"minimal\0"),
    cstr_mut(b"patience\0"),
    cstr_mut(b"histogram\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_dip_inline_values: [MutPtr; 5] = [
    cstr_mut(b"none\0"),
    cstr_mut(b"simple\0"),
    cstr_mut(b"char\0"),
    cstr_mut(b"word\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_dip_values: [MutPtr; 20] = [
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
#[unsafe(no_mangle)]
pub static mut opt_dy_values: [MutPtr; 5] = [
    cstr_mut(b"lastline\0"),
    cstr_mut(b"truncate\0"),
    cstr_mut(b"uhex\0"),
    cstr_mut(b"msgsep\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_ead_values: [MutPtr; 4] = [
    cstr_mut(b"both\0"),
    cstr_mut(b"ver\0"),
    cstr_mut(b"hor\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_fcl_values: [MutPtr; 2] = [cstr_mut(b"all\0"), MutPtr(ptr::null_mut())];
#[unsafe(no_mangle)]
pub static mut opt_fdc_values: [MutPtr; 21] = [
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
#[unsafe(no_mangle)]
pub static mut opt_fdm_values: [MutPtr; 7] = [
    cstr_mut(b"manual\0"),
    cstr_mut(b"expr\0"),
    cstr_mut(b"marker\0"),
    cstr_mut(b"indent\0"),
    cstr_mut(b"syntax\0"),
    cstr_mut(b"diff\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_fdo_values: [MutPtr; 12] = [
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
#[unsafe(no_mangle)]
pub static mut opt_ff_values: [MutPtr; 4] = [
    cstr_mut(b"unix\0"),
    cstr_mut(b"dos\0"),
    cstr_mut(b"mac\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_icm_values: [MutPtr; 4] = [
    cstr_mut(b"nosplit\0"),
    cstr_mut(b"split\0"),
    cstr_mut(b"\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_jop_values: [MutPtr; 4] = [
    cstr_mut(b"stack\0"),
    cstr_mut(b"view\0"),
    cstr_mut(b"clean\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_km_values: [MutPtr; 3] = [
    cstr_mut(b"startsel\0"),
    cstr_mut(b"stopsel\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_lop_values: [MutPtr; 3] = [
    cstr_mut(b"expr:0\0"),
    cstr_mut(b"expr:1\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_mopt_values: [MutPtr; 5] = [
    cstr_mut(b"hit-enter\0"),
    cstr_mut(b"wait:\0"),
    cstr_mut(b"history:\0"),
    cstr_mut(b"progress:\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_mousem_values: [MutPtr; 4] = [
    cstr_mut(b"extend\0"),
    cstr_mut(b"popup\0"),
    cstr_mut(b"popup_setpos\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_mousescroll_values: [MutPtr; 3] = [
    cstr_mut(b"hor:\0"),
    cstr_mut(b"ver:\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_nf_values: [MutPtr; 7] = [
    cstr_mut(b"bin\0"),
    cstr_mut(b"octal\0"),
    cstr_mut(b"hex\0"),
    cstr_mut(b"alpha\0"),
    cstr_mut(b"unsigned\0"),
    cstr_mut(b"blank\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_pumborder_values: [MutPtr; 9] = [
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
#[unsafe(no_mangle)]
pub static mut opt_rdb_values: [MutPtr; 7] = [
    cstr_mut(b"compositor\0"),
    cstr_mut(b"nothrottle\0"),
    cstr_mut(b"invalid\0"),
    cstr_mut(b"nodelta\0"),
    cstr_mut(b"line\0"),
    cstr_mut(b"flush\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_rlc_values: [MutPtr; 2] = [cstr_mut(b"search\0"), MutPtr(ptr::null_mut())];
#[unsafe(no_mangle)]
pub static mut opt_sbo_values: [MutPtr; 4] = [
    cstr_mut(b"ver\0"),
    cstr_mut(b"hor\0"),
    cstr_mut(b"jump\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_scl_values: [MutPtr; 23] = [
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
#[unsafe(no_mangle)]
pub static mut opt_sel_values: [MutPtr; 4] = [
    cstr_mut(b"inclusive\0"),
    cstr_mut(b"exclusive\0"),
    cstr_mut(b"old\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_slm_values: [MutPtr; 4] = [
    cstr_mut(b"mouse\0"),
    cstr_mut(b"key\0"),
    cstr_mut(b"cmd\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_sloc_values: [MutPtr; 4] = [
    cstr_mut(b"last\0"),
    cstr_mut(b"statusline\0"),
    cstr_mut(b"tabline\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_spk_values: [MutPtr; 4] = [
    cstr_mut(b"cursor\0"),
    cstr_mut(b"screen\0"),
    cstr_mut(b"topline\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_spo_values: [MutPtr; 3] = [
    cstr_mut(b"camel\0"),
    cstr_mut(b"noplainbuffer\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_sps_values: [MutPtr; 7] = [
    cstr_mut(b"best\0"),
    cstr_mut(b"fast\0"),
    cstr_mut(b"double\0"),
    cstr_mut(b"expr:\0"),
    cstr_mut(b"file:\0"),
    cstr_mut(b"timeout:\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_ssop_values: [MutPtr; 19] = [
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
#[unsafe(no_mangle)]
pub static mut opt_swb_values: [MutPtr; 7] = [
    cstr_mut(b"useopen\0"),
    cstr_mut(b"usetab\0"),
    cstr_mut(b"split\0"),
    cstr_mut(b"newtab\0"),
    cstr_mut(b"vsplit\0"),
    cstr_mut(b"uselast\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_tc_values: [MutPtr; 6] = [
    cstr_mut(b"followic\0"),
    cstr_mut(b"ignore\0"),
    cstr_mut(b"match\0"),
    cstr_mut(b"followscs\0"),
    cstr_mut(b"smart\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_tcl_values: [MutPtr; 3] = [
    cstr_mut(b"left\0"),
    cstr_mut(b"uselast\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_tpf_values: [MutPtr; 8] = [
    cstr_mut(b"BS\0"),
    cstr_mut(b"HT\0"),
    cstr_mut(b"FF\0"),
    cstr_mut(b"ESC\0"),
    cstr_mut(b"DEL\0"),
    cstr_mut(b"C0\0"),
    cstr_mut(b"C1\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_ve_values: [MutPtr; 7] = [
    cstr_mut(b"block\0"),
    cstr_mut(b"insert\0"),
    cstr_mut(b"all\0"),
    cstr_mut(b"onemore\0"),
    cstr_mut(b"none\0"),
    cstr_mut(b"NONE\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_wak_values: [MutPtr; 4] = [
    cstr_mut(b"yes\0"),
    cstr_mut(b"menu\0"),
    cstr_mut(b"no\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_wim_values: [MutPtr; 6] = [
    cstr_mut(b"full\0"),
    cstr_mut(b"longest\0"),
    cstr_mut(b"list\0"),
    cstr_mut(b"lastused\0"),
    cstr_mut(b"noselect\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut opt_winborder_values: [MutPtr; 9] = [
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
#[unsafe(no_mangle)]
pub static mut opt_wop_values: [MutPtr; 5] = [
    cstr_mut(b"fuzzy\0"),
    cstr_mut(b"tagfile\0"),
    cstr_mut(b"pum\0"),
    cstr_mut(b"exacttext\0"),
    MutPtr(ptr::null_mut()),
];
#[unsafe(no_mangle)]
pub static mut orig_line_count: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut os_buf: Align8<4096> = Align8([0; 4096]);
#[unsafe(no_mangle)]
pub static mut p_ac: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_acd: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_acl: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_act: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ai: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_ambw: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ar: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_ari: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_arshape: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_aw: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_awa: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_bdir: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_bex: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_bg: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_bh: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_bin: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_bk: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_bkc: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_bl: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_bo: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_bomb: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_breakat: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_bs: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_bsk: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_bt: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_busy: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_cb: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ccv: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_cdh: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_cdpath: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_cedit: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_cfu: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ch: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_channel: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_chi: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ci: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_cia: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_cin: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_cink: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_cino: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_cinsd: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_cinw: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_cmp: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_cms: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_columns: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_com: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_confirm: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_cot: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_cpo: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_cpt: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_cto: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_cwh: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_debug: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_deco: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_def: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_dex: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_dg: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_dia: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_dict: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_dip: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_dir: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_dy: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ea: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_ead: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_eb: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_ef: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_efm: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ei: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_emoji: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_enc: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_eof: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_eol: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_ep: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_et: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_exrc: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_fcl: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_fcs: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_fdls: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_fdo: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_fenc: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_fencs: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_fex: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ff: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ffs: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ffu: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_fic: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_fixeol: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_flp: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_fo: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_fp: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_fs: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_ft: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_gd: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_gefm: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_gp: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_guicursor: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_guifont: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_guifontwide: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_hf: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_hh: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_hi: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_hid: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_hl: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_hlg: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_hls: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_ic: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_icm: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_icon: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_iconstring: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_iminsert: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_imsearch: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_inc: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_inde: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_indk: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_inex: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_inf: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_is: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_isf: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_isi: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_isk: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_isp: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_jop: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_js: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_keymap: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_km: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_kp: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_langmap: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_lcs: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_lines: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_linespace: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_lisp: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_lispwords: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_lm: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_lnr: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_lop: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_lpl: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_lrm: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_ls: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_lz: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_ma: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_magic: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_mat: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_mco: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_mef: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_menc: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_mfd: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_mh: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_mis: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ml: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_mle: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_mls: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_mmd: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_mmp: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_mod: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_mopt: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_more: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_mouse: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_mousef: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_mousem: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_mousemev: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_mousescroll: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_mousescroll_hor: Align8<8> = Align8([6, 0, 0, 0, 0, 0, 0, 0]);
#[unsafe(no_mangle)]
pub static mut p_mousescroll_vert: Align8<8> = Align8([3, 0, 0, 0, 0, 0, 0, 0]);
#[unsafe(no_mangle)]
pub static mut p_mouset: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_mp: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_mps: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_msc: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_msm: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_nf: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ofu: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_opfunc: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_para: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_paste: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_path: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_pb: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_pex: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ph: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_pi: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_pm: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_pmw: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_pp: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_pumborder: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_pvh: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_pw: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_pyx: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_qe: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_qftf: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_rdb: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_rdt: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_re: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_report: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ri: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_ro: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_rtp: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ru: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_ruf: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_sb: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_sbo: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_sbr: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_sc: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_scbk: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_scs: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_sections: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_secure: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_sel: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_sft: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_sh: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_shada: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_shadafile: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_shcf: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_shm: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_shq: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_si: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_siso: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_sj: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_slm: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_sloc: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_sm: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_smc: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_smd: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_so: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_sol: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_sp: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_spc: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_spf: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_spk: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_spl: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_spo: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_spr: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_sps: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_sr: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_srr: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ss: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ssop: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_sta: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_stal: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_stl: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_stmp: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_sts: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_su: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_sua: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_sw: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_swb: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_swf: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_sxe: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_sxq: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_syn: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_tags: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_tal: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_tbidi: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_tbs: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_tc: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_tcl: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_termsync: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_tf: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_tfu: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_tgc: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_tgst: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_timeout: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_title: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_titlelen: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_titleold: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_titlestring: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_tl: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_tm: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_to: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_tpf: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_tpm: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_tr: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_ts: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_tsr: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_tsrfu: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ttimeout: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_ttm: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_tw: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_uc: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_udf: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_udir: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ul: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ur: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ut: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_vb: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_vdir: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_ve: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_verbose: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_vop: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_vsts: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_vts: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_wa: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_wak: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_warn: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_wb: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_wbr: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_wc: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_wcm: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_wd: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_wh: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_wic: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_wig: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_wim: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_winborder: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_window: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_wiw: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_wm: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_wmh: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_wmnu: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_wmw: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_wop: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut p_write: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_ws: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut p_ww: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut pending_end_reg_executing: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut pending_exmode_active: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut postponed_split: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut postponed_split_flags: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut postponed_split_tab: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut prevwin: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut provider_call_nesting: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut provider_caller_scope: Align8<88> = Align8([0; 88]);
#[unsafe(no_mangle)]
pub static mut pum_grid: Align8<96> = Align8([
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0,
]);
#[unsafe(no_mangle)]
pub static mut pum_want: Align8<12> = Align8([0; 12]);
#[unsafe(no_mangle)]
pub static mut quit_more: Align8<2> = Align8([0; 2]);
#[unsafe(no_mangle)]
pub static mut rc_did_emsg: Align8<3> = Align8([0; 3]);
#[unsafe(no_mangle)]
pub static mut rdb_flags: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut re_extmatch_in: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut re_extmatch_out: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut readonlymode: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut recoverymode: Align8<3> = Align8([0; 3]);
#[unsafe(no_mangle)]
pub static mut redir_fd: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut redir_off: Align8<7> = Align8([0; 7]);
#[unsafe(no_mangle)]
pub static mut redir_reg: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut redir_vname: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut redo_VIsual_busy: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut redraw_cmdline: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut redraw_mode: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut redraw_not_allowed: Align8<7> = Align8([0; 7]);
#[unsafe(no_mangle)]
pub static mut redraw_tabline: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut redrawing_cmdline: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut reg_do_extmatch: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut reg_executing: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut reg_recorded: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut reg_recording: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut repeat_cmdline: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut repeat_luaref: Align8<8> = Align8([254, 255, 255, 255, 0, 0, 0, 0]);
#[unsafe(no_mangle)]
pub static mut replace_offset: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut resel_VIsual_line_count: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut resel_VIsual_mode: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut resel_VIsual_vcol: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut resize_events: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut resizing_screen: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut restart_VIsual_select: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut restart_edit: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut root_menu: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut ru_col: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut ru_wid: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut sandbox: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut save_p_ls: Align8<4> = Align8([255, 255, 255, 255]);
#[unsafe(no_mangle)]
pub static mut save_p_wmh: Align8<4> = Align8([255, 255, 255, 255]);
#[unsafe(no_mangle)]
pub static mut saved_cursor: Align8<12> = Align8([0; 12]);
#[unsafe(no_mangle)]
pub static mut sc_col: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut screen_search_hl: Align8<232> = Align8([0; 232]);
#[unsafe(no_mangle)]
pub static mut scriptout: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut search_first_line: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut search_hl_has_cursor_lnum: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut search_last_line: Align8<4> = Align8([255, 255, 255, 127]);
#[unsafe(no_mangle)]
pub static mut search_match_endcol: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut search_match_lines: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut searchcmdlen: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut secure: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut showcmd_buf: Align8<41> = Align8([0; 41]);
#[unsafe(no_mangle)]
pub static mut silent_mode: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut skip_redraw: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut skip_update_topline: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut skip_win_fix_cursor: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut skip_win_fix_scroll: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut spell_redraw_lnum: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut spo_flags: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut ssop_flags: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut starting: Align8<4> = Align8([2, 0, 0, 0]);
#[unsafe(no_mangle)]
pub static mut stderr_isatty: Align8<2> = Align8([1, 0]);
#[unsafe(no_mangle)]
pub static mut stdin_fd: Align8<4> = Align8([255, 255, 255, 255]);
#[unsafe(no_mangle)]
pub static mut stdin_isatty: Align8<1> = Align8([1]);
#[unsafe(no_mangle)]
pub static mut stdout_isatty: Align8<1> = Align8([1]);
#[unsafe(no_mangle)]
pub static mut stl_syntax: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut stop_insert_mode: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut sub_nlines: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut sub_nsubs: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut suppress_errthrow: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut swap_exists_action: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut swap_exists_did_quit: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut swb_flags: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut sys_menu: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut t_colors: Align8<4> = Align8([0, 1, 0, 0]);
#[unsafe(no_mangle)]
pub static mut tab_page_click_defs: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut tab_page_click_defs_size: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut tabpage_handles: Align8<48> = Align8([0; 48]);
#[unsafe(no_mangle)]
pub static mut tabpage_move_disallowed: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut tc_flags: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut tcl_flags: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut test_disable_char_avail: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut textlock: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut time_fd: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static top_bot_msg: Align8<37> = Align8([
    115, 101, 97, 114, 99, 104, 32, 104, 105, 116, 32, 84, 79, 80, 44, 32, 99, 111, 110, 116, 105,
    110, 117, 105, 110, 103, 32, 97, 116, 32, 66, 79, 84, 84, 79, 77, 0,
]);
#[unsafe(no_mangle)]
pub static mut topframe: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut tpf_flags: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut trylevel: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut tslua_query_parse_count: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut typebuf: Align8<48> = Align8([0; 48]);
#[unsafe(no_mangle)]
pub static mut typebuf_was_empty: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut typebuf_was_filled: Align8<3> = Align8([0; 3]);
#[unsafe(no_mangle)]
pub static mut u_sync_once: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut ui_client_attached: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut ui_client_channel_id: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut ui_client_error_exit: Align8<4> = Align8([255, 255, 255, 255]);
#[unsafe(no_mangle)]
pub static mut ui_client_exit_status: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut ui_client_forward_stdin: Align8<3> = Align8([0; 3]);
#[unsafe(no_mangle)]
pub static mut ui_event_ns_id: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut ui_ext_names: [MutPtr; 10] = [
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
#[unsafe(no_mangle)]
pub static mut ui_refresh_cmdheight: Align8<4> = Align8([1, 0, 0, 0]);
#[unsafe(no_mangle)]
pub static mut updating_screen: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut used_stdin: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut v_dying: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut ve_flags: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut vgetc_busy: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut vgetc_char: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut vgetc_mod_mask: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut vim_ignored: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static virt_text_pos_str: [Ptr; 6] = [
    cstr(b"eol\0"),
    cstr(b"eol_right_align\0"),
    cstr(b"inline\0"),
    cstr(b"overlay\0"),
    cstr(b"right_align\0"),
    cstr(b"win_col\0"),
];
#[unsafe(no_mangle)]
pub static mut virtual_op: Align8<8> = Align8([255, 255, 255, 255, 0, 0, 0, 0]);
#[unsafe(no_mangle)]
pub static mut vop_flags: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut vr_lines_changed: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut want_garbage_collect: Align8<1> = Align8([0; 1]);
#[unsafe(no_mangle)]
pub static mut where_paste_started: Align8<12> = Align8([0; 12]);
#[unsafe(no_mangle)]
pub static mut wild_menu_showing: Align8<8> = Align8([0; 8]);
#[unsafe(no_mangle)]
pub static mut wim_flags: Align8<4> = Align8([0; 4]);
#[unsafe(no_mangle)]
pub static mut win_extmark_arr: Align8<24> = Align8([0; 24]);
#[unsafe(no_mangle)]
pub static win_opt_idx: Align8<204> = Align8([
    3, 0, 0, 0, 24, 0, 0, 0, 25, 0, 0, 0, 46, 0, 0, 0, 57, 0, 0, 0, 58, 0, 0, 0, 62, 0, 0, 0, 63,
    0, 0, 0, 64, 0, 0, 0, 65, 0, 0, 0, 70, 0, 0, 0, 89, 0, 0, 0, 98, 0, 0, 0, 102, 0, 0, 0, 103, 0,
    0, 0, 104, 0, 0, 0, 105, 0, 0, 0, 106, 0, 0, 0, 108, 0, 0, 0, 109, 0, 0, 0, 110, 0, 0, 0, 111,
    0, 0, 0, 113, 0, 0, 0, 167, 0, 0, 0, 168, 0, 0, 0, 174, 0, 0, 0, 175, 0, 0, 0, 206, 0, 0, 0,
    207, 0, 0, 0, 220, 0, 0, 0, 234, 0, 0, 0, 238, 0, 0, 0, 239, 0, 0, 0, 243, 0, 0, 0, 245, 0, 0,
    0, 247, 0, 0, 0, 12, 1, 0, 0, 20, 1, 0, 0, 21, 1, 0, 0, 25, 1, 0, 0, 27, 1, 0, 0, 37, 1, 0, 0,
    38, 1, 0, 0, 87, 1, 0, 0, 99, 1, 0, 0, 100, 1, 0, 0, 103, 1, 0, 0, 104, 1, 0, 0, 105, 1, 0, 0,
    107, 1, 0, 0, 111, 1, 0, 0,
]);
#[unsafe(no_mangle)]
pub static mut window_handles: Align8<48> = Align8([0; 48]);
#[unsafe(no_mangle)]
pub static mut windowsVersion: Align8<22> = Align8([0; 22]);
#[unsafe(no_mangle)]
pub static mut wop_flags: Align8<4> = Align8([0; 4]);
