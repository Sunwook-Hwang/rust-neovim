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
use core::ffi::{c_char, c_void};
use core::ptr;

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
const E_CHANGELIST_IS_EMPTY: &[u8] = b"E664: Changelist is empty\0";
pub(super) const E_CMDLINE_WINDOW_ALREADY_OPEN: &[u8] =
    b"E1292: Command-line window is already open\0";

unsafe fn at<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
}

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

pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn simplify(
    key: i32,
    modifiers: *mut i32,
) -> i32 {
    unsafe { simplify_key(key, modifiers) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn help() {
    unsafe { ex_help(ptr::null_mut()) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn prompt_not_editable() -> bool {
    unsafe { bt_prompt(curbuf()) && !prompt_curpos_editable() }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn page_scroll(dir: i32, count: i32) {
    unsafe {
        pagescroll(dir, count, false);
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn exec_recorded() -> bool {
    unsafe {
        do_execreg(
            *globals::reg_recorded.get().cast_const().cast::<i32>(),
            0,
            0,
            0,
        ) != 0
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn show_mode() {
    unsafe {
        showmode();
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn file_info(fullname: i32) {
    unsafe { fileinfo(fullname, 0, true) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn clear_syntax_and_redraw() {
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
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn edit_alternate(n: i32) {
    unsafe {
        buflist_getfile(n, 0, GETF_SETMARK_ALT, 0);
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn tag_pop(count: i32) {
    unsafe { do_tag(c"".as_ptr().cast_mut().cast(), DT_POP, count, 0, true) }
}
pub(crate) unsafe extern "C-unwind" fn cursor_up_cb(n: i32, upd_topline: bool) -> bool {
    unsafe { cursor_up(n, upd_topline) != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn beginline_white_fix() {
    unsafe { beginline(BL_WHITE_FIX) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn set_mark(c: i32) -> bool {
    unsafe { setmark(c) != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn find_par(
    pincl: *mut bool,
    dir: i32,
    count: i32,
) -> bool {
    unsafe { findpar(pincl, dir, count, 0, false) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn fdo_block_typed() -> bool {
    unsafe {
        (*globals::fdo_flags.get().cast_const().cast::<u32>() & FDO_FLAG_BLOCK) != 0
            && *globals::KeyTyped.get().cast_const().cast::<bool>()
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn mark_move(
    fm: *mut c_void,
    flags: i32,
) -> i32 {
    unsafe { mark_move_to(fm.cast(), flags) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn fdo_has(flag: i32) -> bool {
    unsafe { (*globals::fdo_flags.get().cast_const().cast::<u32>() & flag as u32) != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn key_typed() -> bool {
    unsafe { *globals::KeyTyped.get().cast_const().cast::<bool>() }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn buf_quickfix() -> bool {
    unsafe { bt_quickfix(curbuf()) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn view_result() {
    unsafe { qf_view_result(false) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn buf_prompt() -> bool {
    unsafe { bt_prompt(curbuf()) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn curpos_editable() -> bool {
    unsafe { prompt_curpos_editable() }
}
pub(crate) unsafe extern "C-unwind" fn cursor_down_cb(n: i32, upd_topline: bool) -> bool {
    unsafe { cursor_down(n, upd_topline) != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn get_cmdline(
    firstc: i32,
    count: i32,
) -> *mut c_char {
    unsafe { getcmdline(firstc, count, 0, true).cast() }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn search(
    oap: *mut c_void,
    dir: i32,
    pat: *mut c_char,
    patlen: usize,
    count: i32,
    opt: i32,
    wrapped: *mut i32,
) -> i32 {
    unsafe {
        let mut sia = [0u64; SEARCHIT_ARG_SIZE / 8];
        let sia = sia.as_mut_ptr().cast::<c_void>();
        let i = do_search(
            oap,
            dir,
            dir,
            pat.cast(),
            patlen,
            count,
            opt | SEARCH_OPT_ECHO_MSG,
            sia.cast(),
        );
        if !wrapped.is_null() {
            *wrapped = *at::<i32>(sia, SEARCHIT_ARG_WRAPPED);
        }
        i
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn redraw_for_hlsearch() {
    unsafe {
        if *globals::p_hls.get().cast_const().cast::<i32>() != 0
            && !*globals::no_hlsearch.get().cast_const().cast::<bool>()
            && win_hl_attr(curwin(), HLF_LC) != win_hl_attr(curwin(), HLF_L)
        {
            redraw_later(curwin(), UPD_SOME_VALID);
        }
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn check_cursor_cb() {
    unsafe { check_cursor(curwin()) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn search_char(
    cap: *mut c_void,
    t_cmd: bool,
) -> bool {
    unsafe { searchc(cap, t_cmd) != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn find_match(
    oap: *mut c_void,
) -> *mut Pos {
    unsafe { findmatch(oap, 0) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn find_sent(
    dir: i32,
    count: i32,
) -> bool {
    unsafe { findsent(dir, count) != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn modifiable() -> bool {
    unsafe {
        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(curbuf())
            .field(reovim_state::typed_refs::buf::MODIFIABLE)
            != 0
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn emsg_modifiable() {
    unsafe {
        crate::message::emsg((&raw const globals::e_modifiable).cast());
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn coladvance_viscol() {
    unsafe {
        coladvance(curwin(), getviscol());
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn literal() -> i32 {
    unsafe { get_literal(false) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn jop_view() -> bool {
    unsafe { (*globals::jop_flags.get().cast_const().cast::<u32>() & OPT_JOP_FLAG_VIEW) != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn get_mark(name: i32) -> *mut c_void {
    unsafe { mark_get(curbuf(), curwin(), ptr::null_mut(), K_MARK_ALL, name).cast() }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn changelist(
    count: i32,
) -> *mut c_void {
    unsafe { get_changelist(curbuf(), curwin(), count).cast() }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn jumplist(count: i32) -> *mut c_void {
    unsafe { get_jumplist(curwin(), count).cast() }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn changelist_error(count1: i32) {
    unsafe {
        if *reovim_state::typed_refs::BufferRef::from_raw_unchecked(curbuf())
            .field(reovim_state::typed_refs::buf::CHANGE_COUNT)
            == 0
        {
            crate::message::emsg(text(E_CHANGELIST_IS_EMPTY).cast());
        } else if count1 < 0 {
            crate::message::emsg(c"E662: At start of changelist".as_ptr().cast());
        } else {
            crate::message::emsg(c"E663: At end of changelist".as_ptr().cast());
        }
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn suspend() {
    unsafe {
        do_cmdline_cmd(c"st".as_ptr().cast());
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn redo(
    count: i32,
    old_redo: bool,
) -> bool {
    unsafe { start_redo(count, old_redo) != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn read_select_register() {
    unsafe {
        *globals::no_mapping.get().cast::<i32>() += 1;
        let mut reg = plain_vgetc();
        // LANGMAP_ADJUST(reg, true)
        if **globals::p_langmap.get().cast_const().cast::<*const u8>() != NUL
            && (*globals::p_lrm.get().cast_const().cast::<i32>() != 0
                || if *globals::vgetc_busy.get().cast_const().cast::<i32>() != 0 {
                    typebuf_maplen() == 0
                } else {
                    *globals::KeyTyped.get().cast_const().cast::<bool>()
                })
            && *globals::KeyStuffed.get().cast_const().cast::<i32>() == 0
            && reg >= 0
        {
            reg = if reg < 256 {
                i32::from(
                    (*globals::langmap_mapchar
                        .get()
                        .cast_const()
                        .cast::<[u8; 256]>())[reg as usize],
                )
            } else {
                langmap_adjust_mb(reg)
            };
        }
        *globals::no_mapping.get().cast::<i32>() -= 1;
        if reg == i32::from(b'"') {
            // the unnamed register is 0
            reg = 0;
        }
        *globals::VIsual_select_reg.get().cast::<i32>() =
            if valid_yank_reg(reg, true) { reg } else { 0 };
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn tildeop() -> bool {
    unsafe { *globals::p_to.get().cast_const().cast::<i32>() != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn is_change(op: i32) -> bool {
    unsafe { op_is_change(op) != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn set_op_string(
    s: *const c_char,
    len: isize,
) {
    unsafe { set_vim_var_string(VV_OP, s.cast(), len) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn col_advance(col: i32) {
    unsafe {
        coladvance(curwin(), col);
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn back_word(
    count: i32,
    bigword: bool,
) -> bool {
    unsafe { bck_word(count, bigword, false) != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn ve_onemore() -> bool {
    unsafe { (crate::cursor::retired::get_ve_flags(curwin()) & VE_FLAG_ONEMORE) != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn one_left() -> bool {
    unsafe { oneleft() != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn one_right() -> bool {
    unsafe { oneright() != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn whichwrap_has(c: i32) -> bool {
    unsafe {
        !vim_strchr(
            (*globals::p_ww.get().cast_const().cast::<*const c_char>()).cast(),
            c,
        )
        .is_null()
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn line_empty(lnum: i32) -> bool {
    unsafe { *ml_get(lnum) == 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn char_len(p: *const c_char) -> i32 {
    unsafe { utfc_ptr2len(p.cast()) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn halfpage(dir: i32, count: i32) {
    unsafe {
        pagescroll(dir, count, true);
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn join(
    count: usize,
    insert_space: bool,
) {
    unsafe {
        do_join(count, insert_space, true, true, true);
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn prompt_before_start() -> bool {
    unsafe {
        bt_prompt(curbuf())
            && (*at::<Pos>(curwin(), 136_usize)).line < (*at::<Pos>(curbuf(), 11224_usize)).line
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn exec_register(regname: i32) -> bool {
    unsafe { do_execreg(regname, 0, 0, 0) != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn emsg_cmdwin_open() {
    unsafe {
        crate::message::emsg(text(E_CMDLINE_WINDOW_ALREADY_OPEN).cast());
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn record(c: i32) -> bool {
    unsafe { do_record(c) != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn handle_k_event() {
    unsafe {
        state_handle_k_event();
        *globals::finish_op.get().cast::<bool>() = false;
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn ve_all() -> bool {
    unsafe { crate::cursor::retired::get_ve_flags(curwin()) == VE_FLAG_ALL }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn save_changedtick_i() {
    unsafe {
        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(curbuf())
            .field(reovim_state::typed_refs::buf::LAST_INSERT_TICK) =
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(curbuf())
                .field(reovim_state::typed_refs::buf::CHANGEDTICK)
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn move_to_fold_edge(first: bool) {
    unsafe {
        let lnum = &raw mut (*at::<Pos>(curwin(), 136_usize)).line;
        if first {
            hasFolding(curwin(), *lnum, lnum, ptr::null_mut());
        } else {
            hasFolding(curwin(), *lnum, ptr::null_mut(), lnum);
        }
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn save(top: i32, bot: i32) -> bool {
    unsafe { u_save(top, bot) != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn open(dir: i32) -> bool {
    unsafe {
        let flags = if has_format_option(FO_OPEN_COMS) {
            OPENLINE_DO_COM
        } else {
            0
        };
        open_line(dir, flags, 0, ptr::null_mut())
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn invalidate_cursorline_row() {
    unsafe {
        if win_cursorline_standout(curwin()) {
            // force redraw of cursorline
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(curwin())
                .field(reovim_state::typed_refs::win::VALID) &= !VALID_CROW;
        }
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn check_lnum() {
    unsafe { check_cursor_lnum(curwin()) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn cpo_changew() -> bool {
    unsafe {
        !vim_strchr(
            (*globals::p_cpo.get().cast_const().cast::<*const c_char>()).cast(),
            CPO_CHANGEW,
        )
        .is_null()
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn word_end(
    count: i32,
    bigword: bool,
    stop: bool,
) -> bool {
    unsafe { end_word(count, bigword, stop, false) != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn word_forward(
    count: i32,
    bigword: bool,
    eol: bool,
) -> bool {
    unsafe { fwd_word(count, bigword, eol) != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn vcols(
    pos1: *mut Pos,
    pos2: *mut Pos,
    left: *mut i32,
    right: *mut i32,
) {
    unsafe { getvcols(curwin(), pos1, pos2, left, right) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn save_cursor() -> bool {
    unsafe { u_save_cursor() != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn save_sub(lnum: i32) -> bool {
    unsafe { u_savesub(lnum) != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn clear_line() {
    unsafe { u_clearline(curbuf()) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn lines_changed(
    lnum: i32,
    col: i32,
    lnume: i32,
) {
    unsafe { changed_lines(curbuf(), lnum, col, lnume, 0, true) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn exit_hint() {
    unsafe {
        if anyBufIsChanged() {
            crate::message::reovim_msg(
                c"Type  :qa!  and press <Enter> to abandon all changes and exit Nvim"
                    .as_ptr()
                    .cast(),
                0,
            );
        } else {
            crate::message::reovim_msg(
                c"Type  :qa  and press <Enter> to exit Nvim".as_ptr().cast(),
                0,
            );
        }
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn ex_normal_typebuf_empty() -> bool {
    unsafe {
        *globals::ex_normal_busy.get().cast_const().cast::<i32>() != 0
            && *globals::typebuf_was_empty.get().cast_const().cast::<bool>()
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn check_col() {
    unsafe { check_cursor_col(curwin()) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn beep_esc() {
    unsafe { vim_beep(BO_FLAG_ESC) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn can_insert() -> bool {
    unsafe {
        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(curbuf())
            .field(reovim_state::typed_refs::buf::MODIFIABLE)
            != 0
            || !(*reovim_state::typed_refs::BufferRef::from_raw_unchecked(curbuf())
                .field(reovim_state::typed_refs::buf::TERMINAL))
            .is_null()
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn ve_block() -> bool {
    unsafe { (crate::cursor::retired::get_ve_flags(curwin()) & VE_FLAG_BLOCK) != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn coladvance_virtcol() {
    unsafe {
        validate_virtcol(curwin());
        coladvance(
            curwin(),
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(curwin())
                .field(reovim_state::typed_refs::win::VIRTUAL_COLUMN),
        );
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn visual_start_redraw() {
    unsafe {
        if *globals::p_smd.get().cast_const().cast::<i32>() != 0
            && *globals::msg_silent.get().cast_const().cast::<i32>() == 0
        {
            *globals::redraw_cmdline.get().cast::<bool>() = true; // show visual mode later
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
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn topline() {
    unsafe { update_topline(curwin()) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn end_visual_save() {
    unsafe {
        setmouse();
        // Don't leave the cursor past the end of the line
        *globals::mouse_dragging.get().cast::<i32>() = 0;
        // Save the current VIsual area for '< and '> marks, and "gv"
        *at::<i32>(curbuf(), 1448_usize) = *globals::VIsual_mode.get().cast_const().cast::<i32>();
        *at::<Pos>(curbuf(), 1424_usize) = *globals::VIsual.get().cast_const().cast::<Pos>();
        *at::<Pos>(curbuf(), 1436_usize) = *at::<Pos>(curwin(), 136_usize);
        *at::<i32>(curbuf(), 1452_usize) = *at::<i32>(curwin(), 148_usize);
        *at::<i32>(curbuf(), 1456_usize) = *globals::VIsual_mode.get().cast_const().cast::<i32>();
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn start_visual(c: i32) {
    unsafe { super::n_start_visual_mode(c) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn stuff_is_empty() -> bool {
    unsafe { stuff_empty() }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn typed() -> bool {
    unsafe { typebuf_typed() != 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn selectmode_has(c: i32) -> bool {
    unsafe {
        !vim_strchr(
            (*globals::p_slm.get().cast_const().cast::<*const c_char>()).cast(),
            c,
        )
        .is_null()
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn adjust_pos(pos: *mut Pos) {
    unsafe { crate::value::marks::retired::entry_mark_mb_adjustpos(curbuf(), pos) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn virtual_is_active() -> bool {
    unsafe { crate::foundations::state_retired::entry_virtual_active(curwin()) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn char_cells_minus_one(
    pos: *mut Pos,
) -> i32 {
    unsafe {
        let (mut cs, mut ce) = (0, 0);
        getvcol(curwin(), pos, &raw mut cs, ptr::null_mut(), &raw mut ce);
        ce - cs
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn line_len(lnum: i32) -> i32 {
    unsafe { ml_get_len(lnum) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn redo_number(n: i32) {
    unsafe { AppendNumberToRedobuff(n) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn redraw_inverted() {
    unsafe { redraw_curbuf_later(UPD_INVERTED) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn showcmd_message(command: *const u8) {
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
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn ident_missing(string: bool) {
    unsafe {
        if string {
            crate::message::emsg(c"E348: No string under cursor".as_ptr().cast());
        } else {
            crate::message::emsg((&raw const globals::e_noident).cast());
        }
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn ex_input(
    key: bool,
    keep: bool,
) -> bool {
    unsafe {
        let getline: LineGetter = if key { getcmdkeycmd } else { getexline };
        let flags = if keep { DOCMD_KEEPLINE } else { 0 };
        do_cmdline(ptr::null_mut(), Some(getline), ptr::null_mut(), flags) != 0
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn comment_leader(
    line: *mut u8,
) -> bool {
    unsafe { get_leader_len(line.cast(), ptr::null_mut(), false, true) > 0 }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn show_search_count() -> bool {
    unsafe {
        crate::message::reovim_messaging()
            && *globals::msg_silent.get().cast_const().cast::<i32>() == 0
            && !crate::options::reovim_shortmess(SHM_SEARCHCOUNT)
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn keyword_terminal_map() {
    unsafe {
        add_map(
            c"<esc>".as_ptr().cast_mut().cast(),
            c"<Cmd>bdelete!<CR>".as_ptr().cast_mut().cast(),
            MODE_TERMINAL,
            true,
        )
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn update_diffs() {
    unsafe { ex_diffupdate(ptr::null_mut()) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn finish_startup_timing() {
    unsafe {
        if !(*globals::time_fd.get().cast_const().cast::<*mut c_void>()).is_null() {
            // TIME_MSG("first screen update"); its own NULL check is already satisfied.
            time_msg(c"first screen update".as_ptr().cast(), ptr::null());
            time_finish();
        }
    }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn ascii_info() {
    unsafe { do_ascii(ptr::null_mut()) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn undo_timeline(step: i32) {
    unsafe { undo_time(step, false, false, false) }
}
pub(in crate::value::normal_mode) unsafe extern "C-unwind" fn fold_erase_error() {
    unsafe {
        crate::message::emsg(
            c"E352: Cannot erase folds with current 'foldmethod'"
                .as_ptr()
                .cast(),
        );
    }
}
