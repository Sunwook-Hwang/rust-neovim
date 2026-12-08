//! The static C callbacks `normal.c` defined for `reovim_normal_mode_host`, ported
//! one to one. Each keeps the C body; macros (`LANGMAP_ADJUST`, `win_hl_attr`,
//! `TIME_MSG`, `MODIFIABLE`, `LINEEMPTY`, the temporary API arrays) are expanded
//! inline. Struct offsets the bodies need are listed by `reovim_normal_native_layout`
//! and checked against `offsetof` by `tests/normal_retired_normal_verify.py`.
#![allow(non_upper_case_globals)]
use super::super::Pos;
// The C declarations live in the parent module.
use super::*;
use crate::decoration::{ApiArray, ApiData, ApiObject, ApiString};
use core::ffi::{CStr, c_char, c_void};
use core::mem::{offset_of, size_of};
use core::ptr;

/// Typed layout of Neovim's `searchit_arg_T`, replacing untyped `[0u64; 3]` + raw byte offset reads.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SearchitArgBuf {
    prefix: [u8; SEARCHIT_ARG_WRAPPED],
    wrapped: i32,
}

impl SearchitArgBuf {
    const fn zeroed() -> Self {
        Self {
            prefix: [0; SEARCHIT_ARG_WRAPPED],
            wrapped: 0,
        }
    }
}

const _: () = {
    assert!(size_of::<SearchitArgBuf>() == SEARCHIT_ARG_SIZE);
    assert!(offset_of!(SearchitArgBuf, wrapped) == SEARCHIT_ARG_WRAPPED);
};

/// Unwind-safe RAII guard that increments `no_mapping` on entry and decrements it on drop.
struct NoMappingGuard;

impl NoMappingGuard {
    unsafe fn enter() -> Self {
        // SAFETY: Single-threaded editor runtime; `no_mapping` is a live `i32` global.
        unsafe {
            *globals::no_mapping.get().cast::<i32>() += 1;
        }
        Self
    }
}

impl Drop for NoMappingGuard {
    fn drop(&mut self) {
        // SAFETY: Paired with `NoMappingGuard::enter`; `no_mapping` is a live `i32` global.
        unsafe {
            *globals::no_mapping.get().cast::<i32>() -= 1;
        }
    }
}

/// Pure Safe Rust ASCII langmap lookup for `LANGMAP_ADJUST` when `0 <= reg < 256`.
fn adjust_langmap_ascii(reg: i32, mapchar: &[u8; 256]) -> i32 {
    if (0..256).contains(&reg) {
        i32::from(mapchar[reg as usize])
    } else {
        reg
    }
}

/// Pure Safe Rust normalization for Visual-Select register names (`"` maps to unnamed `0`).
const fn normalize_select_register(reg: i32, valid: bool) -> i32 {
    let reg = if reg == b'"' as i32 { 0 } else { reg };
    if valid { reg } else { 0 }
}

/// Pure Safe Rust byte-membership check for ASCII option strings (`'whichwrap'`, `'cpoptions'`, `'selectmode'`).
fn option_contains_byte(opt: &[u8], ch: i32) -> bool {
    u8::try_from(ch).is_ok_and(|b| opt.contains(&b))
}

/// Pure Safe Rust error selector for `g;` / `g,` changelist boundary errors.
const fn changelist_error_message(change_count: i32, count1: i32) -> &'static CStr {
    if change_count == 0 {
        c"E664: Changelist is empty"
    } else if count1 < 0 {
        c"E662: At start of changelist"
    } else {
        c"E663: At end of changelist"
    }
}

/// Pure Safe Rust message selector for the Ctrl-C exit hint.
const fn exit_hint_message(any_changed: bool) -> &'static CStr {
    if any_changed {
        c"Type  :qa!  and press <Enter> to abandon all changes and exit Nvim"
    } else {
        c"Type  :qa  and press <Enter> to exit Nvim"
    }
}

/// `curwin` and `curbuf` (globals.h), read at every use like the C globals.
unsafe fn curwin() -> *mut c_void {
    unsafe { *globals::curwin.get().cast_const().cast() }
}
unsafe fn curbuf() -> *mut c_void {
    unsafe { *globals::curbuf.get().cast_const().cast() }
}

// Layout of the C structs the bodies touch (macOS/Linux LP64), verified by the test.
const W_S: usize = 16;
const W_NEXT: usize = 112;
const W_NS_HL_ATTR: usize = 40;
const W_VALID: usize = 540;
const W_VIRTCOL: usize = 596;
const W_REDR_TYPE: usize = 684;
const W_OLD_CURSOR_LNUM: usize = 168;
const W_OLD_VISUAL_LNUM: usize = 180;
const SYN_SLOW: usize = 593;
const B_CHANGELISTLEN: usize = 5584;
const B_P_MA: usize = 10584;
const B_TERMINAL: usize = 12480;
const B_LAST_CHANGEDTICK_I: usize = 256;
const B_CHANGEDTICK: usize = 224;
const SEARCHIT_ARG_SIZE: usize = 24;
const SEARCHIT_ARG_WRAPPED: usize = 20;

/// Offsets used above, in this order, for the verification test.
pub static reovim_normal_native_layout: [usize; 16] = [
    W_S,
    W_NEXT,
    W_NS_HL_ATTR,
    W_VALID,
    W_VIRTCOL,
    W_REDR_TYPE,
    W_OLD_CURSOR_LNUM,
    W_OLD_VISUAL_LNUM,
    SYN_SLOW,
    B_CHANGELISTLEN,
    B_P_MA,
    B_TERMINAL,
    B_LAST_CHANGEDTICK_I,
    B_CHANGEDTICK,
    SEARCHIT_ARG_SIZE,
    SEARCHIT_ARG_WRAPPED,
];

// Scalar constants of the C bodies, verified by the test through
// `reovim_normal_native_constants`.
const GETF_SETMARK_ALT: i32 = 3;
const DT_POP: i32 = 2;
const BL_WHITE_FIX: i32 = 5;
const UPD_CLEAR: i32 = 50;
const UPD_SOME_VALID: i32 = 35;
const UPD_INVERTED: i32 = 20;
const UPD_VALID: i32 = 10;
const HLF_LC: i32 = 9;
const HLF_L: i32 = 8;
const SEARCH_OPT_ECHO_MSG: i32 = 30;
const OPT_JOP_FLAG_VIEW: u32 = 2;
const K_MARK_ALL: i32 = 1;
const VE_FLAG_ONEMORE: u32 = 8;
const VE_FLAG_ALL: u32 = 4;
const VE_FLAG_BLOCK: u32 = 5;
const VV_OP: i32 = 55;
const FO_OPEN_COMS: i32 = b'o' as i32;
const OPENLINE_DO_COM: i32 = 2;
const VALID_CROW: i32 = 16;
const CPO_CHANGEW: i32 = b'_' as i32;
const BO_FLAG_ESC: u32 = 128;
const SHM_SEARCHCOUNT: i32 = b'S' as i32;
const MODE_TERMINAL: i32 = 128;
const DOCMD_KEEPLINE: i32 = 32;
const OBJECT_INTEGER: i32 = 2;
const OBJECT_STRING: i32 = 4;
const OBJECT_ARRAY: i32 = 5;
const FDO_FLAG_BLOCK: u32 = 2;

/// Constants used above, in this order, for the verification test.
pub static reovim_normal_native_constants: [i64; 28] = [
    GETF_SETMARK_ALT as i64,
    DT_POP as i64,
    BL_WHITE_FIX as i64,
    UPD_CLEAR as i64,
    UPD_SOME_VALID as i64,
    UPD_INVERTED as i64,
    UPD_VALID as i64,
    HLF_LC as i64,
    HLF_L as i64,
    SEARCH_OPT_ECHO_MSG as i64,
    OPT_JOP_FLAG_VIEW as i64,
    K_MARK_ALL as i64,
    VE_FLAG_ONEMORE as i64,
    VE_FLAG_ALL as i64,
    VE_FLAG_BLOCK as i64,
    VV_OP as i64,
    FO_OPEN_COMS as i64,
    OPENLINE_DO_COM as i64,
    VALID_CROW as i64,
    CPO_CHANGEW as i64,
    BO_FLAG_ESC as i64,
    SHM_SEARCHCOUNT as i64,
    MODE_TERMINAL as i64,
    DOCMD_KEEPLINE as i64,
    OBJECT_INTEGER as i64,
    OBJECT_STRING as i64,
    OBJECT_ARRAY as i64,
    FDO_FLAG_BLOCK as i64,
];

const NUL: u8 = 0;
pub(super) const E_CMDLINE_WINDOW_ALREADY_OPEN: &[u8] =
    b"E1292: Command-line window is already open\0";

use crate::cursor::field as at;

fn text(s: &[u8]) -> *const c_char {
    s.as_ptr().cast()
}

// `win_hl_attr()` from highlight.h.
unsafe fn win_hl_attr(wp: *mut c_void, hlf: i32) -> i32 {
    unsafe {
        let ns = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
            .field(reovim_state::typed_refs::win::NS_HL_ATTR)
            .cast::<*const i32>();
        let table = if !ns.is_null() && *globals::ns_hl_fast.get().cast_const().cast::<i32>() < 0 {
            ns
        } else {
            *globals::hl_attr_active
                .get()
                .cast_const()
                .cast::<*const i32>()
        };
        *table.add(hlf as usize)
    }
}

pub(in crate::value::normal_mode) use crate::keycodes::retired::entry_simplify_key as simplify;
pub(in crate::value::normal_mode) unsafe fn help() {
    unsafe { ex_help(ptr::null_mut()) }
}
pub(in crate::value::normal_mode) unsafe fn prompt_not_editable() -> bool {
    unsafe { bt_prompt(curbuf()) && !prompt_curpos_editable() }
}
pub(in crate::value::normal_mode) unsafe fn page_scroll(dir: i32, count: i32) {
    unsafe {
        pagescroll(dir, count, false);
    }
}
pub(in crate::value::normal_mode) unsafe fn exec_recorded() -> bool {
    unsafe {
        do_execreg(
            *globals::reg_recorded.get().cast_const().cast::<i32>(),
            0,
            0,
            0,
        ) != 0
    }
}
pub(in crate::value::normal_mode) use crate::upcalls_l6_screen::reovim_upcall_l6s_showmode as show_mode;
pub(in crate::value::normal_mode) unsafe fn file_info(fullname: i32) {
    unsafe { fileinfo(fullname, 0, true) }
}
pub(in crate::value::normal_mode) unsafe fn clear_syntax_and_redraw() {
    unsafe {
        syn_stack_free_all(
            (*reovim_state::typed_refs::WindowRef::from_raw_unchecked(curwin())
                .field(reovim_state::typed_refs::win::SYNTAX))
            .cast(),
        );
        // FOR_ALL_WINDOWS_IN_TAB(wp, curtab) starts at firstwin for the current tab.
        let mut wp = *globals::firstwin.get().cast_const().cast::<*mut c_void>();
        while !wp.is_null() {
            *at::<bool>(
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                    .field(reovim_state::typed_refs::win::SYNTAX),
                SYN_SLOW,
            ) = false;
            wp = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                .field(reovim_state::typed_refs::win::NEXT);
        }
        redraw_later(curwin(), UPD_CLEAR);
    }
}
pub(in crate::value::normal_mode) unsafe fn edit_alternate(n: i32) {
    unsafe {
        buflist_getfile(n, 0, GETF_SETMARK_ALT, 0);
    }
}
pub(in crate::value::normal_mode) unsafe fn tag_pop(count: i32) {
    unsafe { do_tag(c"".as_ptr().cast_mut().cast(), DT_POP, count, 0, true) }
}
pub(crate) unsafe fn cursor_up_cb(n: i32, upd_topline: bool) -> bool {
    unsafe { cursor_up(n, upd_topline) != 0 }
}
pub(in crate::value::normal_mode) unsafe fn beginline_white_fix() {
    unsafe { beginline(BL_WHITE_FIX) }
}
pub(in crate::value::normal_mode) unsafe fn set_mark(c: i32) -> bool {
    unsafe { setmark(c) != 0 }
}
pub(in crate::value::normal_mode) unsafe fn find_par(
    pincl: *mut bool,
    dir: i32,
    count: i32,
) -> bool {
    unsafe { findpar(pincl, dir, count, 0, false) }
}
pub(in crate::value::normal_mode) unsafe fn fdo_block_typed() -> bool {
    unsafe {
        (*globals::fdo_flags.get().cast_const().cast::<u32>() & FDO_FLAG_BLOCK) != 0
            && *globals::KeyTyped.get().cast_const().cast::<bool>()
    }
}
pub(in crate::value::normal_mode) unsafe fn mark_move(fm: *mut c_void, flags: i32) -> i32 {
    unsafe { mark_move_to(fm.cast(), flags) }
}
pub(in crate::value::normal_mode) unsafe fn fdo_has(flag: i32) -> bool {
    unsafe { (*globals::fdo_flags.get().cast_const().cast::<u32>() & flag as u32) != 0 }
}
pub(in crate::value::normal_mode) unsafe fn key_typed() -> bool {
    unsafe { *globals::KeyTyped.get().cast_const().cast::<bool>() }
}
pub(in crate::value::normal_mode) unsafe fn buf_quickfix() -> bool {
    unsafe { bt_quickfix(curbuf()) }
}
pub(in crate::value::normal_mode) unsafe fn view_result() {
    unsafe { qf_view_result(false) }
}
pub(in crate::value::normal_mode) unsafe fn buf_prompt() -> bool {
    unsafe { bt_prompt(curbuf()) }
}
pub(in crate::value::normal_mode) use crate::input::edit::retired::entry_prompt_curpos_editable as curpos_editable;
pub(crate) unsafe fn cursor_down_cb(n: i32, upd_topline: bool) -> bool {
    unsafe { cursor_down(n, upd_topline) != 0 }
}
pub(in crate::value::normal_mode) unsafe fn get_cmdline(firstc: i32, count: i32) -> *mut c_char {
    unsafe { getcmdline(firstc, count, 0, true).cast() }
}
pub(in crate::value::normal_mode) unsafe fn search(
    oap: *mut c_void,
    dir: i32,
    pat: *mut c_char,
    patlen: usize,
    count: i32,
    opt: i32,
    wrapped: *mut i32,
) -> i32 {
    let mut sia = SearchitArgBuf::zeroed();
    // SAFETY: Caller passes valid `oap`/`pat`/`wrapped` pointers; `sia` matches `searchit_arg_T` layout.
    unsafe {
        let i = do_search(
            oap,
            dir,
            dir,
            pat.cast(),
            patlen,
            count,
            opt | SEARCH_OPT_ECHO_MSG,
            (&raw mut sia).cast(),
        );
        if !wrapped.is_null() {
            *wrapped = sia.wrapped;
        }
        i
    }
}
pub(in crate::value::normal_mode) unsafe fn redraw_for_hlsearch() {
    unsafe {
        if *globals::p_hls.get().cast_const().cast::<i32>() != 0
            && !reovim_base::editor_globals::no_hlsearch()
            && win_hl_attr(curwin(), HLF_LC) != win_hl_attr(curwin(), HLF_L)
        {
            redraw_later(curwin(), UPD_SOME_VALID);
        }
    }
}
pub(in crate::value::normal_mode) unsafe fn check_cursor_cb() {
    unsafe { check_cursor(curwin()) }
}
pub(in crate::value::normal_mode) unsafe fn search_char(
    cap: *mut crate::cursor::mouse::control::Command,
    t_cmd: bool,
) -> bool {
    // SAFETY: Caller passes a valid `Command` (`cmdarg_T`) pointer.
    unsafe { searchc(cap.cast(), t_cmd) != 0 }
}
pub(in crate::value::normal_mode) unsafe fn find_match(oap: *mut c_void) -> *mut Pos {
    unsafe { findmatch(oap, 0) }
}
pub(in crate::value::normal_mode) unsafe fn find_sent(dir: i32, count: i32) -> bool {
    unsafe { findsent(dir, count) != 0 }
}
pub(in crate::value::normal_mode) unsafe fn modifiable() -> bool {
    unsafe {
        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(curbuf())
            .field(reovim_state::typed_refs::buf::MODIFIABLE)
            != 0
    }
}
pub(in crate::value::normal_mode) unsafe fn emsg_modifiable() {
    unsafe {
        crate::message::emsg((&raw const globals::e_modifiable).cast());
    }
}
pub(in crate::value::normal_mode) unsafe fn coladvance_viscol() {
    unsafe {
        coladvance(curwin(), getviscol());
    }
}
pub(in crate::value::normal_mode) unsafe fn literal() -> i32 {
    unsafe { get_literal(false) }
}
pub(in crate::value::normal_mode) unsafe fn jop_view() -> bool {
    unsafe { (*globals::jop_flags.get().cast_const().cast::<u32>() & OPT_JOP_FLAG_VIEW) != 0 }
}
pub(in crate::value::normal_mode) unsafe fn get_mark(name: i32) -> *mut c_void {
    unsafe { mark_get(curbuf(), curwin(), ptr::null_mut(), K_MARK_ALL, name).cast() }
}
pub(in crate::value::normal_mode) unsafe fn changelist(count: i32) -> *mut c_void {
    unsafe { get_changelist(curbuf(), curwin(), count).cast() }
}
pub(in crate::value::normal_mode) unsafe fn jumplist(count: i32) -> *mut c_void {
    unsafe { get_jumplist(curwin(), count).cast() }
}
pub(in crate::value::normal_mode) unsafe fn changelist_error(count1: i32) {
    // SAFETY: `curbuf` is initialized and `emsg` accepts a static NUL-terminated C string.
    unsafe {
        let change_count = *reovim_state::typed_refs::BufferRef::from_raw_unchecked(curbuf())
            .field(reovim_state::typed_refs::buf::CHANGE_COUNT);
        crate::message::emsg(
            changelist_error_message(change_count, count1)
                .as_ptr()
                .cast(),
        );
    }
}
pub(in crate::value::normal_mode) unsafe fn suspend() {
    unsafe {
        do_cmdline_cmd(c"st".as_ptr().cast());
    }
}
pub(in crate::value::normal_mode) unsafe fn redo(count: i32, old_redo: bool) -> bool {
    unsafe { start_redo(count, old_redo) != 0 }
}
pub(in crate::value::normal_mode) unsafe fn read_select_register() {
    // SAFETY: Single-threaded editor runtime; `globals` and `langmap_mapchar` are initialized.
    unsafe {
        let _no_mapping = NoMappingGuard::enter();
        let mut reg = plain_vgetc();
        // LANGMAP_ADJUST(reg, true)
        if **globals::p_langmap.get().cast_const().cast::<*const u8>() != NUL
            && (*globals::p_lrm.get().cast_const().cast::<i32>() != 0
                || if reovim_base::editor_globals::vgetc_busy() != 0 {
                    typebuf_maplen() == 0
                } else {
                    *globals::KeyTyped.get().cast_const().cast::<bool>()
                })
            && !reovim_base::editor_globals::key_stuffed()
            && reg >= 0
        {
            reg = if reg < 256 {
                let mapchar = &*globals::langmap_mapchar
                    .get()
                    .cast_const()
                    .cast::<[u8; 256]>();
                adjust_langmap_ascii(reg, mapchar)
            } else {
                langmap_adjust_mb(reg)
            };
        }
        drop(_no_mapping);
        let reg = if reg == i32::from(b'"') { 0 } else { reg };
        reovim_base::editor_globals::set_visual_select_reg(normalize_select_register(
            reg,
            valid_yank_reg(reg, true),
        ));
    }
}
pub(in crate::value::normal_mode) unsafe fn tildeop() -> bool {
    // SAFETY: `p_to` is an initialized global option.
    unsafe { *globals::p_to.get().cast_const().cast::<i32>() != 0 }
}
pub(in crate::value::normal_mode) fn is_change(op: i32) -> bool {
    op_is_change(op) != 0
}
pub(in crate::value::normal_mode) unsafe fn set_op_string(s: *const c_char, len: isize) {
    unsafe { set_vim_var_string(VV_OP, s.cast(), len) }
}
pub(in crate::value::normal_mode) unsafe fn col_advance(col: i32) {
    unsafe {
        coladvance(curwin(), col);
    }
}
pub(in crate::value::normal_mode) unsafe fn back_word(count: i32, bigword: bool) -> bool {
    unsafe { bck_word(count, bigword, false) != 0 }
}
pub(in crate::value::normal_mode) unsafe fn ve_onemore() -> bool {
    unsafe { (crate::cursor::retired::get_ve_flags(curwin()) & VE_FLAG_ONEMORE) != 0 }
}
pub(in crate::value::normal_mode) unsafe fn one_left() -> bool {
    unsafe { oneleft() != 0 }
}
pub(in crate::value::normal_mode) unsafe fn one_right() -> bool {
    unsafe { oneright() != 0 }
}
pub(in crate::value::normal_mode) unsafe fn whichwrap_has(c: i32) -> bool {
    // SAFETY: `p_ww` points to a NUL-terminated option string (or null before init).
    unsafe {
        let p = *globals::p_ww.get().cast_const().cast::<*const c_char>();
        !p.is_null() && option_contains_byte(CStr::from_ptr(p).to_bytes(), c)
    }
}
pub(in crate::value::normal_mode) unsafe fn line_empty(lnum: i32) -> bool {
    unsafe { *ml_get(lnum) == 0 }
}
pub(in crate::value::normal_mode) unsafe fn char_len(p: *const c_char) -> i32 {
    unsafe { utfc_ptr2len(p.cast()) }
}
pub(in crate::value::normal_mode) unsafe fn halfpage(dir: i32, count: i32) {
    unsafe {
        pagescroll(dir, count, true);
    }
}
pub(in crate::value::normal_mode) unsafe fn join(count: usize, insert_space: bool) {
    unsafe {
        do_join(count, insert_space, true, true, true);
    }
}
pub(in crate::value::normal_mode) unsafe fn prompt_before_start() -> bool {
    unsafe {
        bt_prompt(curbuf())
            && (*at::<Pos>(curwin(), 136_usize)).line < (*at::<Pos>(curbuf(), 11224_usize)).line
    }
}
pub(in crate::value::normal_mode) unsafe fn exec_register(regname: i32) -> bool {
    unsafe { do_execreg(regname, 0, 0, 0) != 0 }
}
pub(in crate::value::normal_mode) unsafe fn emsg_cmdwin_open() {
    unsafe {
        crate::message::emsg(text(E_CMDLINE_WINDOW_ALREADY_OPEN).cast());
    }
}
pub(in crate::value::normal_mode) unsafe fn record(c: i32) -> bool {
    unsafe { do_record(c) != 0 }
}
pub(in crate::value::normal_mode) unsafe fn handle_k_event() {
    unsafe {
        state_handle_k_event();
        *globals::finish_op.get().cast::<bool>() = false;
    }
}
pub(in crate::value::normal_mode) unsafe fn ve_all() -> bool {
    unsafe { crate::cursor::retired::get_ve_flags(curwin()) == VE_FLAG_ALL }
}
pub(in crate::value::normal_mode) unsafe fn save_changedtick_i() {
    unsafe {
        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(curbuf())
            .field(reovim_state::typed_refs::buf::LAST_INSERT_TICK) =
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(curbuf())
                .field(reovim_state::typed_refs::buf::CHANGEDTICK)
    }
}
pub(in crate::value::normal_mode) unsafe fn move_to_fold_edge(first: bool) {
    unsafe {
        let lnum = &raw mut (*at::<Pos>(curwin(), 136_usize)).line;
        if first {
            hasFolding(curwin(), *lnum, lnum, ptr::null_mut());
        } else {
            hasFolding(curwin(), *lnum, ptr::null_mut(), lnum);
        }
    }
}
pub(in crate::value::normal_mode) unsafe fn save(top: i32, bot: i32) -> bool {
    unsafe { u_save(top, bot) != 0 }
}
pub(in crate::value::normal_mode) unsafe fn open(dir: i32) -> bool {
    unsafe {
        let flags = if has_format_option(FO_OPEN_COMS) {
            OPENLINE_DO_COM
        } else {
            0
        };
        open_line(dir, flags, 0, ptr::null_mut())
    }
}
pub(in crate::value::normal_mode) unsafe fn invalidate_cursorline_row() {
    unsafe {
        if win_cursorline_standout(curwin()) {
            // force redraw of cursorline
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(curwin())
                .field(reovim_state::typed_refs::win::VALID) &= !VALID_CROW;
        }
    }
}
pub(in crate::value::normal_mode) unsafe fn check_lnum() {
    unsafe { check_cursor_lnum(curwin()) }
}
pub(in crate::value::normal_mode) unsafe fn cpo_changew() -> bool {
    // SAFETY: `p_cpo` points to a NUL-terminated option string (or null before init).
    unsafe {
        let p = *globals::p_cpo.get().cast_const().cast::<*const c_char>();
        !p.is_null() && option_contains_byte(CStr::from_ptr(p).to_bytes(), CPO_CHANGEW)
    }
}
pub(in crate::value::normal_mode) unsafe fn word_end(
    count: i32,
    bigword: bool,
    stop: bool,
) -> bool {
    unsafe { end_word(count, bigword, stop, false) != 0 }
}
pub(in crate::value::normal_mode) unsafe fn word_forward(
    count: i32,
    bigword: bool,
    eol: bool,
) -> bool {
    unsafe { fwd_word(count, bigword, eol) != 0 }
}
pub(in crate::value::normal_mode) unsafe fn vcols(
    pos1: *mut Pos,
    pos2: *mut Pos,
    left: *mut i32,
    right: *mut i32,
) {
    unsafe { getvcols(curwin(), pos1, pos2, left, right) }
}
pub(in crate::value::normal_mode) unsafe fn save_cursor() -> bool {
    unsafe { u_save_cursor() != 0 }
}
pub(in crate::value::normal_mode) unsafe fn save_sub(lnum: i32) -> bool {
    unsafe { u_savesub(lnum) != 0 }
}
pub(in crate::value::normal_mode) unsafe fn clear_line() {
    unsafe { u_clearline(curbuf()) }
}
pub(in crate::value::normal_mode) unsafe fn lines_changed(lnum: i32, col: i32, lnume: i32) {
    unsafe { changed_lines(curbuf(), lnum, col, lnume, 0, true) }
}
pub(in crate::value::normal_mode) unsafe fn exit_hint() {
    // SAFETY: `anyBufIsChanged` and `reovim_msg` operate on live editor state and static CStr.
    unsafe {
        crate::message::reovim_msg(exit_hint_message(anyBufIsChanged()).as_ptr().cast(), 0);
    }
}
pub(in crate::value::normal_mode) fn ex_normal_typebuf_empty() -> bool {
    reovim_base::editor_globals::ex_normal_busy() != 0
        && reovim_base::editor_globals::typebuf_was_empty() != 0
}
pub(in crate::value::normal_mode) unsafe fn check_col() {
    unsafe { check_cursor_col(curwin()) }
}
pub(in crate::value::normal_mode) unsafe fn beep_esc() {
    unsafe { vim_beep(BO_FLAG_ESC) }
}
pub(in crate::value::normal_mode) unsafe fn can_insert() -> bool {
    unsafe {
        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(curbuf())
            .field(reovim_state::typed_refs::buf::MODIFIABLE)
            != 0
            || !(*reovim_state::typed_refs::BufferRef::from_raw_unchecked(curbuf())
                .field(reovim_state::typed_refs::buf::TERMINAL))
            .is_null()
    }
}
pub(in crate::value::normal_mode) unsafe fn ve_block() -> bool {
    unsafe { (crate::cursor::retired::get_ve_flags(curwin()) & VE_FLAG_BLOCK) != 0 }
}
pub(in crate::value::normal_mode) unsafe fn coladvance_virtcol() {
    unsafe {
        validate_virtcol(curwin());
        coladvance(
            curwin(),
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(curwin())
                .field(reovim_state::typed_refs::win::VIRTUAL_COLUMN),
        );
    }
}
pub(in crate::value::normal_mode) unsafe fn visual_start_redraw() {
    unsafe {
        if *globals::p_smd.get().cast_const().cast::<i32>() != 0
            && reovim_base::editor_globals::msg_silent() == 0
        {
            reovim_base::editor_globals::set_redraw_cmdline(true); // show visual mode later
        }
        // Only need to redraw this line, unless still need to redraw an old
        // Visual area (when 'lazyredraw' is set).
        if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(curwin())
            .field(reovim_state::typed_refs::win::REDRAW_TYPE)
            < UPD_INVERTED
        {
            let lnum = (*at::<Pos>(curwin(), 136_usize)).line;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(curwin())
                .field(reovim_state::typed_refs::win::OLD_CURSOR_LNUM) = lnum;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(curwin())
                .field(reovim_state::typed_refs::win::OLD_VISUAL_LNUM) = lnum;
        }
        redraw_curbuf_later(UPD_VALID);
    }
}
pub(in crate::value::normal_mode) unsafe fn topline() {
    unsafe { update_topline(curwin()) }
}
pub(in crate::value::normal_mode) unsafe fn end_visual_save() {
    unsafe {
        setmouse();
        // Don't leave the cursor past the end of the line
        *globals::mouse_dragging.get().cast::<i32>() = 0;
        // Save the current VIsual area for '< and '> marks, and "gv"
        *at::<i32>(curbuf(), 1448_usize) = reovim_base::editor_globals::visual_mode();
        *at::<Pos>(curbuf(), 1424_usize) = *globals::VIsual.get().cast_const().cast::<Pos>();
        *at::<Pos>(curbuf(), 1436_usize) = *at::<Pos>(curwin(), 136_usize);
        *at::<i32>(curbuf(), 1452_usize) = *at::<i32>(curwin(), 148_usize);
        *at::<i32>(curbuf(), 1456_usize) = reovim_base::editor_globals::visual_mode();
    }
}
pub(in crate::value::normal_mode) use super::super::reovim_n_start_visual_mode as start_visual;
pub(in crate::value::normal_mode) use crate::input::buffer::retired::stuff_empty as stuff_is_empty;
pub(in crate::value::normal_mode) unsafe fn typed() -> bool {
    unsafe { typebuf_typed() != 0 }
}
pub(in crate::value::normal_mode) unsafe fn selectmode_has(c: i32) -> bool {
    // SAFETY: `p_slm` points to a NUL-terminated option string (or null before init).
    unsafe {
        let p = *globals::p_slm.get().cast_const().cast::<*const c_char>();
        !p.is_null() && option_contains_byte(CStr::from_ptr(p).to_bytes(), c)
    }
}
pub(in crate::value::normal_mode) unsafe fn adjust_pos(pos: *mut Pos) {
    unsafe { crate::value::marks::retired::entry_mark_mb_adjustpos(curbuf(), pos) }
}
pub(in crate::value::normal_mode) unsafe fn virtual_is_active() -> bool {
    unsafe { crate::foundations::state_retired::entry_virtual_active(curwin()) }
}
pub(in crate::value::normal_mode) unsafe fn char_cells_minus_one(pos: *mut Pos) -> i32 {
    unsafe {
        let (mut cs, mut ce) = (0, 0);
        getvcol(curwin(), pos, &raw mut cs, ptr::null_mut(), &raw mut ce);
        ce - cs
    }
}
pub(in crate::value::normal_mode) use crate::input::buffer::retired::AppendNumberToRedobuff as redo_number;
pub(in crate::value::normal_mode) use crate::storage::memline::native::ml_get_len as line_len;
pub(in crate::value::normal_mode) unsafe fn redraw_inverted() {
    unsafe { redraw_curbuf_later(UPD_INVERTED) }
}
pub(in crate::value::normal_mode) unsafe fn showcmd_message(command: *const u8) {
    unsafe {
        let zero = ApiObject {
            kind: OBJECT_INTEGER,
            data: ApiData { integer: 0 },
        };
        let mut chunk = [zero; 3];
        let mut content = [zero; 1];
        let mut size = 0;
        if *command != NUL {
            let len = core::ffi::CStr::from_ptr(command.cast()).count_bytes();
            chunk[1] = ApiObject {
                kind: OBJECT_STRING,
                data: ApiData {
                    string: ApiString {
                        data: command.cast_mut(),
                        size: len,
                    },
                },
            };
            let chunk = ApiArray {
                size: 3,
                capacity: 3,
                items: chunk.as_mut_ptr(),
            };
            content[0] = ApiObject {
                kind: OBJECT_ARRAY,
                data: ApiData { array: chunk },
            };
            size = 1;
        }
        let content_array = ApiArray {
            size,
            capacity: 1,
            items: content.as_mut_ptr(),
        };
        ui_call_msg_showcmd(content_array);
    }
}
pub(in crate::value::normal_mode) unsafe fn ident_missing(string: bool) {
    unsafe {
        if string {
            crate::message::emsg(c"E348: No string under cursor".as_ptr().cast());
        } else {
            crate::message::emsg((&raw const globals::e_noident).cast());
        }
    }
}
pub(in crate::value::normal_mode) unsafe fn ex_input(key: bool, keep: bool) -> bool {
    unsafe {
        let getline: LineGetter = if key { getcmdkeycmd } else { getexline };
        let flags = if keep { DOCMD_KEEPLINE } else { 0 };
        do_cmdline(ptr::null_mut(), Some(getline), ptr::null_mut(), flags) != 0
    }
}
pub(in crate::value::normal_mode) unsafe fn comment_leader(line: *mut u8) -> bool {
    unsafe { get_leader_len(line.cast(), ptr::null_mut(), false, true) > 0 }
}
pub(in crate::value::normal_mode) unsafe fn show_search_count() -> bool {
    unsafe {
        crate::message::reovim_messaging()
            && reovim_base::editor_globals::msg_silent() == 0
            && !crate::options::reovim_shortmess(SHM_SEARCHCOUNT)
    }
}
pub(in crate::value::normal_mode) unsafe fn keyword_terminal_map() {
    unsafe {
        add_map(
            c"<esc>".as_ptr().cast_mut().cast(),
            c"<Cmd>bdelete!<CR>".as_ptr().cast_mut().cast(),
            MODE_TERMINAL,
            true,
        )
    }
}
pub(in crate::value::normal_mode) unsafe fn update_diffs() {
    unsafe { ex_diffupdate(ptr::null_mut()) }
}
pub(in crate::value::normal_mode) unsafe fn finish_startup_timing() {
    unsafe {
        if !(*globals::time_fd.get().cast_const().cast::<*mut c_void>()).is_null() {
            // TIME_MSG("first screen update"); its own NULL check is already satisfied.
            time_msg(c"first screen update".as_ptr().cast(), ptr::null());
            time_finish();
        }
    }
}
pub(in crate::value::normal_mode) unsafe fn ascii_info() {
    unsafe { do_ascii(ptr::null_mut()) }
}
pub(in crate::value::normal_mode) unsafe fn undo_timeline(step: i32) {
    unsafe { undo_time(step, false, false, false) }
}
pub(in crate::value::normal_mode) unsafe fn fold_erase_error() {
    // SAFETY: Static NUL-terminated error message passed to `emsg`.
    unsafe {
        crate::message::emsg(
            c"E352: Cannot erase folds with current 'foldmethod'"
                .as_ptr()
                .cast(),
        );
    }
}

#[cfg(test)]
mod callbacks_safe_tests {
    use super::{
        SEARCHIT_ARG_SIZE, SEARCHIT_ARG_WRAPPED, SearchitArgBuf, adjust_langmap_ascii,
        changelist_error_message, exit_hint_message, normalize_select_register,
        option_contains_byte,
    };

    #[test]
    fn callbacks_safe_helpers_and_searchit_arg_layout() {
        let sia = SearchitArgBuf::zeroed();
        assert_eq!(core::mem::size_of_val(&sia), SEARCHIT_ARG_SIZE);
        assert_eq!(
            core::mem::offset_of!(SearchitArgBuf, wrapped),
            SEARCHIT_ARG_WRAPPED
        );
        assert_eq!(sia.wrapped, 0);

        let mut map = [0u8; 256];
        for (i, slot) in map.iter_mut().enumerate() {
            *slot = i as u8;
        }
        map[b'a' as usize] = b'z';
        assert_eq!(adjust_langmap_ascii(b'a' as i32, &map), b'z' as i32);
        assert_eq!(adjust_langmap_ascii(b'b' as i32, &map), b'b' as i32);
        assert_eq!(adjust_langmap_ascii(300, &map), 300);
        assert_eq!(adjust_langmap_ascii(-1, &map), -1);

        assert_eq!(normalize_select_register(b'"' as i32, true), 0);
        assert_eq!(normalize_select_register(b'a' as i32, true), b'a' as i32);
        assert_eq!(normalize_select_register(b'a' as i32, false), 0);

        assert!(option_contains_byte(b"b,s,<,>", b'b' as i32));
        assert!(!option_contains_byte(b"b,s,<,>", b'h' as i32));
        assert!(!option_contains_byte(b"b,s,<,>", -1));
        assert!(!option_contains_byte(b"b,s,<,>", 300));

        assert_eq!(changelist_error_message(0, 1), c"E664: Changelist is empty");
        assert_eq!(
            changelist_error_message(3, -1),
            c"E662: At start of changelist"
        );
        assert_eq!(
            changelist_error_message(3, 1),
            c"E663: At end of changelist"
        );

        assert_eq!(
            exit_hint_message(true),
            c"Type  :qa!  and press <Enter> to abandon all changes and exit Nvim"
        );
        assert_eq!(
            exit_hint_message(false),
            c"Type  :qa  and press <Enter> to exit Nvim"
        );
    }
}
