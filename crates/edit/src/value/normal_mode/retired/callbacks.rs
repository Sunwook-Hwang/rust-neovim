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
use core::mem::{align_of, offset_of, size_of};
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
    assert!(offset_of!(crate::value::marks::ExtendedMark, mark) == 0);
};

/// `kOptVeFlagNone | kOptVeFlagNoneU` from `reovim-options`.
const VE_FLAG_NONE_MASK: u32 = 48;

/// Pure Safe Rust resolution of effective `'virtualedit'` flags from window-local and global masks.
const fn resolve_ve_flags(win_flags: u32, global_flags: u32) -> u32 {
    let raw = if win_flags != 0 {
        win_flags
    } else {
        global_flags
    };
    raw & !VE_FLAG_NONE_MASK
}

/// Unwind-safe RAII guard that increments `no_mapping` on entry and decrements it on drop.
struct NoMappingGuard;

fn add_no_mapping(delta: i32) {
    let prev = read_global::<i32, _>(&globals::no_mapping);
    write_global(&globals::no_mapping, prev + delta);
}

impl NoMappingGuard {
    fn enter() -> Self {
        add_no_mapping(1);
        Self
    }
}

impl Drop for NoMappingGuard {
    fn drop(&mut self) {
        add_no_mapping(-1);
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

/// Pure Safe Rust predicate for `LANGMAP_ADJUST` gating.
const fn langmap_should_adjust(
    reg: i32,
    langmap_nonempty: bool,
    p_lrm: bool,
    vgetc_busy: bool,
    typebuf_maplen_zero: bool,
    key_typed_flag: bool,
    key_stuffed: bool,
) -> bool {
    langmap_nonempty
        && (p_lrm
            || if vgetc_busy {
                typebuf_maplen_zero
            } else {
                key_typed_flag
            })
        && !key_stuffed
        && reg >= 0
}

/// Pure Safe Rust grapheme cluster byte length for `utfc_ptr2len` over a non-NUL byte slice.
pub(crate) fn grapheme_cluster_len(bytes: &[u8], arabic: bool) -> i32 {
    if bytes.is_empty() {
        return 0;
    }
    if bytes[0] < 0x80 && bytes.get(1).copied().unwrap_or(0) < 0x80 {
        return 1;
    }
    crate::grapheme::cluster_len_slice::<false>(bytes, arabic, |c1, c2, state| {
        crate::utf8proc::grapheme_break_stateful(c1, c2, Some(state))
    }) as i32
}

/// Pure Safe Rust ordering of two cursor positions for `getvcols` bounds calculation.
fn order_pos_pair<'a>(pos1: &'a mut Pos, pos2: &'a mut Pos) -> (&'a mut Pos, &'a mut Pos) {
    let before = (pos1.line, pos1.col, pos1.extra) < (pos2.line, pos2.col, pos2.extra);
    if before { (pos1, pos2) } else { (pos2, pos1) }
}

/// Pure Safe Rust left/right virtual-column range computation for `vcols`.
const fn compute_vcols_bounds(
    from1: i32,
    to1: i32,
    from2: i32,
    to2: i32,
    sel_exclusive: bool,
) -> (i32, i32) {
    let left = if from1 < from2 { from1 } else { from2 };
    let right = if to2 > to1 {
        if sel_exclusive && from2 > to1 {
            from2 - 1
        } else {
            to2
        }
    } else {
        to1
    };
    (left, right)
}

/// Pure Safe Rust pointer/length selector for `set_vim_var_string` (never passes `(&[]).as_ptr()`).
const fn vim_var_str_args(s: Option<&[u8]>) -> (*const u8, isize) {
    match s {
        Some([]) => (c"".as_ptr().cast(), 0),
        Some(bytes) => (bytes.as_ptr(), bytes.len() as isize),
        None => (ptr::null(), 0),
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

/// Classification of a Vim mark name into global, buffer-local, or invalid scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MarkScope {
    Global,
    Local,
    Invalid,
}

/// Pure Safe Rust classification of a mark character (`'A'..='Z'` / `'0'..='9'` global,
/// remaining ASCII `1..b'~'` local, anything else invalid).
const fn classify_mark_scope(name: i32) -> MarkScope {
    if (b'A' as i32 <= name && name <= b'Z' as i32) || (b'0' as i32 <= name && name <= b'9' as i32)
    {
        MarkScope::Global
    } else if name > 0 && name < b'~' as i32 {
        MarkScope::Local
    } else {
        MarkScope::Invalid
    }
}

/// Pure Safe Rust predicate for whether `'hlsearch'` is actively highlighting.
const fn hlsearch_active(p_hls: i32, no_hlsearch: bool) -> bool {
    p_hls != 0 && !no_hlsearch
}

/// Pure Safe Rust predicate for whether a buffer permits insertion.
const fn can_insert_in_buffer(modifiable: bool, is_terminal: bool) -> bool {
    modifiable || is_terminal
}

/// Pure Safe Rust predicate for whether search count messages should be shown.
fn should_show_search_count(messaging: bool, msg_silent: i32, shm_bytes: &[u8]) -> bool {
    messaging && msg_silent == 0 && !option_contains_byte(shm_bytes, SHM_SEARCHCOUNT)
}

/// Pure Safe Rust `(top, bot)` undo-save bounds for a single cursor line.
const fn cursor_save_bounds(line: i32) -> (i32, i32) {
    let top = if line > 0 { line - 1 } else { 0 };
    (top, line + 1)
}

/// Pure Safe Rust predicate for whether visual start/cursor line tracking needs invalidation.
const fn should_invalidate_visual_lnums(redraw_type: i32) -> bool {
    redraw_type < UPD_INVERTED
}

/// Pure Safe Rust builder for the `msg_showcmd` UI array payload.
fn build_showcmd_content(
    command: &CStr,
    chunk: &mut [ApiObject; 3],
    content: &mut [ApiObject; 1],
) -> ApiArray {
    let zero = ApiObject {
        kind: OBJECT_INTEGER,
        data: ApiData { integer: 0 },
    };
    *chunk = [zero; 3];
    *content = [zero; 1];
    let bytes = command.to_bytes();
    let size = if bytes.is_empty() {
        0
    } else {
        chunk[1] = ApiObject {
            kind: OBJECT_STRING,
            data: ApiData {
                string: ApiString {
                    data: command.as_ptr().cast_mut().cast(),
                    size: bytes.len(),
                },
            },
        };
        content[0] = ApiObject {
            kind: OBJECT_ARRAY,
            data: ApiData {
                array: ApiArray {
                    size: chunk.len(),
                    capacity: chunk.len(),
                    items: chunk.as_mut_ptr(),
                },
            },
        };
        1
    };
    ApiArray {
        size,
        capacity: content.len(),
        items: content.as_mut_ptr(),
    }
}

pub(in crate::value::normal_mode) fn read_global<T: Copy, const N: usize>(
    slot: &reovim_base::SyncCell<globals::Align8<N>>,
) -> T {
    assert!(N >= size_of::<T>() && align_of::<T>() <= 8);
    // SAFETY: Single-threaded editor runtime; `slot` is an 8-byte-aligned `Align8<N>` of size >= `T`.
    unsafe { *slot.get().cast_const().cast::<T>() }
}

pub(in crate::value::normal_mode) fn swap_global<T: Copy, const N: usize>(
    slot: &reovim_base::SyncCell<globals::Align8<N>>,
    value: T,
) -> T {
    assert!(N >= size_of::<T>() && align_of::<T>() <= 8);
    // SAFETY: Single-threaded editor runtime; `slot` is an 8-byte-aligned `Align8<N>` of size >= `T`.
    unsafe { slot.get().cast::<T>().replace(value) }
}

pub(in crate::value::normal_mode) fn write_global<T: Copy, const N: usize>(
    slot: &reovim_base::SyncCell<globals::Align8<N>>,
    value: T,
) {
    let _ = swap_global(slot, value);
}

pub(in crate::value::normal_mode) fn with_option_bytes<R, const N: usize>(
    slot: &reovim_base::SyncCell<globals::Align8<N>>,
    f: impl FnOnce(&[u8]) -> R,
) -> R {
    assert!(N >= size_of::<*const c_char>() && align_of::<*const c_char>() <= 8);
    let p = read_global::<*const c_char, N>(slot);
    let bytes = if p.is_null() {
        &[]
    } else {
        // SAFETY: Non-null `p` from option slot `slot` points to a valid NUL-terminated C string.
        unsafe { CStr::from_ptr(p).to_bytes() }
    };
    f(bytes)
}

fn option_has_byte<const N: usize>(
    slot: &reovim_base::SyncCell<globals::Align8<N>>,
    ch: i32,
) -> bool {
    with_option_bytes(slot, |bytes| option_contains_byte(bytes, ch))
}

fn emsg_cstr(msg: &CStr) {
    // SAFETY: Single-threaded editor runtime; `msg` is a valid NUL-terminated C string.
    unsafe {
        crate::message::emsg(msg.as_ptr().cast());
    }
}

pub(in crate::value::normal_mode) fn with_curwin<R>(
    f: impl FnOnce(reovim_state::typed_refs::LiveWindow<'_>) -> R,
) -> R {
    let live = crate::value::window::host::curwin_live().expect("curwin is live");
    f(live)
}

pub(in crate::value::normal_mode) fn with_curwin_mut<R>(
    f: impl FnOnce(&mut reovim_state::typed_refs::LiveWindowMut<'_>) -> R,
) -> R {
    let mut live = crate::value::window::host::curwin_live_mut().expect("curwin is live");
    f(&mut live)
}

pub(in crate::value::normal_mode) fn with_curbuf<R>(
    f: impl FnOnce(reovim_state::typed_refs::LiveBuffer<'_>) -> R,
) -> R {
    let live = crate::value::window::host::curbuf_live().expect("curbuf is live");
    f(live)
}

pub(in crate::value::normal_mode) fn with_curbuf_mut<R>(
    f: impl FnOnce(&mut reovim_state::typed_refs::LiveBufferMut<'_>) -> R,
) -> R {
    let mut live = crate::value::window::host::curbuf_live_mut().expect("curbuf is live");
    f(&mut live)
}

pub(in crate::value::normal_mode) fn cursor_pos() -> Pos {
    with_curwin(|w| w.read(reovim_state::typed_refs::win::CURSOR))
}

pub(in crate::value::normal_mode) fn visual_pos() -> Pos {
    read_global::<Pos, _>(&globals::VIsual)
}

pub(in crate::value::normal_mode) fn visual_active() -> bool {
    read_global::<bool, _>(&globals::VIsual_active)
}

pub(in crate::value::normal_mode) fn set_cursor() {
    // SAFETY: Single-threaded editor runtime; screen cursor state is initialized.
    unsafe {
        crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
    }
}

pub(in crate::value::normal_mode) fn show_message(msg: &CStr, hl_id: i32) -> bool {
    // SAFETY: Single-threaded editor runtime; `msg` is a valid NUL-terminated C string.
    unsafe { crate::message::reovim_msg(msg.as_ptr().cast(), hl_id) }
}

pub(in crate::value::normal_mode) fn fold_range(lnum: i32) -> (i32, i32) {
    reovim_features::fold::finish::closed_fold(lnum).unwrap_or((lnum, lnum))
}

pub(in crate::value::normal_mode) fn redraw_curbuf(kind: i32) {
    let Some(buf) = crate::value::window::host::curbuf_live() else {
        return;
    };
    let buf_ptr = buf.as_ptr();
    let mut win_opt = crate::value::window::host::firstwin_live_mut();
    while let Some(w) = win_opt {
        if w.read(reovim_state::typed_refs::win::BUFFER) == buf_ptr {
            crate::cursor::win_redraw(w.raw(), kind);
        }
        win_opt = w.into_next();
    }
}

pub(in crate::value::normal_mode) fn showmode_option() -> bool {
    read_global::<i32, _>(&globals::p_smd) != 0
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

pub(super) const E_CMDLINE_WINDOW_ALREADY_OPEN: &[u8] =
    b"E1292: Command-line window is already open\0";

/// `HLF_COUNT` from `highlight_defs.h`.
const HLF_COUNT: usize = 76;

/// Pure Safe Rust bounds-checked highlight attribute lookup.
fn lookup_hl_attr(table: &[i32], hlf: i32) -> i32 {
    usize::try_from(hlf)
        .ok()
        .and_then(|idx| table.get(idx).copied())
        .unwrap_or(0)
}

// `win_hl_attr()` from highlight.h.
fn win_hl_attr(win: reovim_state::typed_refs::LiveWindow<'_>, hlf: i32) -> i32 {
    let ns = win.read(reovim_state::typed_refs::win::NS_HL_ATTR);
    let use_ns = !ns.is_null() && read_global::<i32, _>(&globals::ns_hl_fast) < 0;
    // SAFETY: `ns` (when non-null) and `hl_attr_active` point to `HLF_COUNT`-element `i32` highlight tables.
    let table = unsafe {
        let ptr = if use_ns {
            ns.cast_const()
        } else {
            *globals::hl_attr_active
                .get()
                .cast_const()
                .cast::<*const i32>()
        };
        if ptr.is_null() {
            return 0;
        }
        core::slice::from_raw_parts(ptr, HLF_COUNT)
    };
    lookup_hl_attr(table, hlf)
}

fn curwin_ve_flags() -> u32 {
    let win_flags = with_curwin(|w| w.read(reovim_state::typed_refs::win::VIRTUAL_FLAGS));
    resolve_ve_flags(win_flags, read_global::<u32, _>(&globals::ve_flags))
}

fn curbuf_is_prompt() -> bool {
    with_curbuf(|b| {
        crate::storage::buffer::buffer_type_live(b, crate::storage::buffer::BufferTypeKind::Prompt)
    })
}

fn scroll_pages(dir: i32, count: i32, half: bool) {
    let _ = crate::cursor::viewport::scroll::pagescroll_curwin(dir, count, half);
}

fn redraw_curwin(kind: i32) {
    if let Some(win) = crate::value::window::host::curwin_live() {
        crate::cursor::win_redraw(win.raw(), kind);
    }
}

pub(in crate::value::normal_mode) use crate::keycodes::retired::entry_simplify_key as simplify;
pub(in crate::value::normal_mode) fn help() {
    // SAFETY: Single-threaded editor runtime; editor globals and current buffer/window are live.
    unsafe { ex_help(ptr::null_mut()) }
}
pub(in crate::value::normal_mode) fn prompt_not_editable() -> bool {
    curbuf_is_prompt() && !crate::input::edit::reovim_prompt_curpos_editable()
}
pub(in crate::value::normal_mode) fn page_scroll(dir: i32, count: i32) {
    scroll_pages(dir, count, false);
}
pub(in crate::value::normal_mode) fn exec_recorded() -> bool {
    do_execreg(reovim_base::editor_globals::reg_recorded(), 0, 0, 0) != 0
}
pub(in crate::value::normal_mode) fn show_mode() -> i32 {
    // SAFETY: Single-threaded editor runtime; screen/mode state is initialized.
    unsafe { showmode() }
}
pub(in crate::value::normal_mode) fn file_info(fullname: i32) {
    // SAFETY: Single-threaded editor runtime; current buffer is live.
    unsafe {
        crate::value::window::reovim_fileinfo(fullname, 0, true);
    }
}
pub(in crate::value::normal_mode) fn clear_syntax_and_redraw() {
    use reovim_state::typed_refs::{FieldOffset, SynBlockTag, win};
    const SYN_SLOW_FIELD: FieldOffset<SynBlockTag, bool> = FieldOffset::new(SYN_SLOW);
    let cur_syn = with_curwin(|w| w.read(win::SYNTAX));
    // SAFETY: `cur_syn` is `curwin`'s live syntax block.
    unsafe {
        syn_stack_free_all(cur_syn.cast());
    }
    // FOR_ALL_WINDOWS_IN_TAB(wp, curtab) starts at firstwin for the current tab.
    let mut win_opt = crate::value::window::host::firstwin_live_mut();
    while let Some(mut w) = win_opt {
        if let Some(mut syn) = w.linked_mut::<SynBlockTag>(win::SYNTAX) {
            syn.write(SYN_SLOW_FIELD, false);
        }
        win_opt = w.into_next();
    }
    redraw_curwin(UPD_CLEAR);
}
pub(in crate::value::normal_mode) fn edit_alternate(n: i32) {
    // SAFETY: Single-threaded editor runtime; `buflist_getfile` validates buffer number `n`.
    let _ = unsafe { crate::value::window::reovim_buflist_getfile(n, 0, GETF_SETMARK_ALT, 0) };
}
pub(in crate::value::normal_mode) fn tag_pop(count: i32) {
    reovim_features::upcall_exports::reovim_upcall_feat_tag_do_tag(
        c"".as_ptr().cast_mut().cast(),
        DT_POP,
        count,
        0,
        true,
    );
}
pub(crate) fn cursor_up_cb(n: i32, upd_topline: bool) -> bool {
    crate::input::edit::motion::reovim_cursor_up(n, upd_topline) != 0
}
pub(in crate::value::normal_mode) fn beginline_white_fix() {
    crate::input::edit::motion::reovim_beginline(BL_WHITE_FIX);
}
pub(in crate::value::normal_mode) fn set_mark(c: i32) -> bool {
    setmark(c) != 0
}
pub(in crate::value::normal_mode) fn find_par(pincl: &mut bool, dir: i32, count: i32) -> bool {
    crate::value::textobject::find_paragraph(pincl, dir, count, 0, false)
}
pub(in crate::value::normal_mode) fn fdo_block_typed() -> bool {
    fdo_has(FDO_FLAG_BLOCK as i32) && key_typed()
}
pub(in crate::value::normal_mode) fn mark_move(
    fm: &mut crate::value::marks::Mark,
    flags: i32,
) -> i32 {
    crate::value::marks::mark_move_to_opt(Some(*fm), flags)
}
pub(in crate::value::normal_mode) fn fdo_has(flag: i32) -> bool {
    (read_global::<u32, _>(&globals::fdo_flags) & flag as u32) != 0
}
pub(in crate::value::normal_mode) fn key_typed() -> bool {
    read_global::<bool, _>(&globals::KeyTyped)
}
pub(in crate::value::normal_mode) fn buf_quickfix() -> bool {
    with_curbuf(|b| {
        crate::storage::buffer::buffer_type_live(
            b,
            crate::storage::buffer::BufferTypeKind::Quickfix,
        )
    })
}
pub(in crate::value::normal_mode) fn view_result() {
    reovim_features::quickfix::navigation::reovim_qf_view(false);
}
pub(in crate::value::normal_mode) fn buf_prompt() -> bool {
    curbuf_is_prompt()
}
pub(in crate::value::normal_mode) use crate::input::edit::retired::entry_prompt_curpos_editable as curpos_editable;
pub(crate) fn cursor_down_cb(n: i32, upd_topline: bool) -> bool {
    crate::input::edit::motion::reovim_cursor_down(n, upd_topline) != 0
}
pub(in crate::value::normal_mode) fn get_cmdline(firstc: i32, count: i32) -> *mut c_char {
    reovim_features::completion::ex_getln_retired::c_getcmdline(firstc, count, 0, true).cast()
}
pub(in crate::value::normal_mode) fn search(
    oap: Option<&mut crate::input::buffer::OperatorArguments>,
    dir: i32,
    pat: &[u8],
    count: i32,
    opt: i32,
    wrapped: Option<&mut i32>,
) -> i32 {
    let mut sia = SearchitArgBuf::zeroed();
    let oap_ptr = oap.map_or(ptr::null_mut(), |o| ptr::from_mut(o).cast());
    let pat_ptr = if pat.is_empty() {
        ptr::null_mut()
    } else {
        pat.as_ptr().cast_mut()
    };
    // SAFETY: `oap_ptr`, `pat_ptr`, and `wrapped` are valid; `sia` matches `searchit_arg_T` layout.
    let i = unsafe {
        do_search(
            oap_ptr,
            dir,
            dir,
            pat_ptr,
            pat.len(),
            count,
            opt | SEARCH_OPT_ECHO_MSG,
            (&raw mut sia).cast(),
        )
    };
    if let Some(w) = wrapped {
        *w = sia.wrapped;
    }
    i
}
pub(in crate::value::normal_mode) fn redraw_for_hlsearch() {
    if !hlsearch_active(
        read_global::<i32, _>(&globals::p_hls),
        reovim_base::editor_globals::no_hlsearch(),
    ) {
        return;
    }
    let (hl_lc, hl_l) = with_curwin(|w| (win_hl_attr(w, HLF_LC), win_hl_attr(w, HLF_L)));
    if hl_lc != hl_l {
        redraw_curwin(UPD_SOME_VALID);
    }
}
pub(in crate::value::normal_mode) fn check_cursor_cb() {
    with_curwin_mut(|w| crate::cursor::check_cursor(w.raw()));
}
pub(in crate::value::normal_mode) fn search_char(
    cap: &mut crate::cursor::mouse::control::Command,
    t_cmd: bool,
) -> bool {
    // SAFETY: Single-threaded editor runtime; `cap` is a live `Command` (`cmdarg_T`).
    unsafe { searchc((&raw mut *cap).cast(), t_cmd) != 0 }
}
pub(in crate::value::normal_mode) fn find_match(
    oap: &mut crate::input::buffer::OperatorArguments,
) -> Option<Pos> {
    // SAFETY: Single-threaded editor runtime; `oap` is a live `OperatorArguments`
    // and `findmatch` returns null or a valid `Pos` for the current match.
    unsafe { findmatch((&raw mut *oap).cast(), 0).as_ref().copied() }
}
pub(in crate::value::normal_mode) fn find_sent(dir: i32, count: i32) -> bool {
    findsent(dir, count) != 0
}
pub(in crate::value::normal_mode) fn modifiable() -> bool {
    with_curbuf(|b| b.modifiable() != 0)
}
pub(in crate::value::normal_mode) fn emsg_modifiable() {
    let msg = CStr::from_bytes_until_nul(&globals::e_modifiable.0).unwrap_or(c"");
    emsg_cstr(msg);
}
pub(in crate::value::normal_mode) fn coladvance_viscol() {
    col_advance(crate::cursor::reovim_getviscol());
}
pub(in crate::value::normal_mode) fn literal() -> i32 {
    crate::input::edit::reovim_get_literal(false)
}
pub(in crate::value::normal_mode) fn jop_view() -> bool {
    (read_global::<u32, _>(&globals::jop_flags) & OPT_JOP_FLAG_VIEW) != 0
}
pub(in crate::value::normal_mode) fn get_mark(name: i32) -> *mut c_void {
    match classify_mark_scope(name) {
        MarkScope::Global => crate::value::marks::reovim_mark_get_global(true, name).cast(),
        MarkScope::Local => with_curbuf_mut(|b| {
            with_curwin_mut(|w| crate::value::marks::reovim_mark_get_local(b.raw(), w.raw(), name))
        })
        .cast(),
        MarkScope::Invalid => ptr::null_mut(),
    }
}
pub(in crate::value::normal_mode) fn changelist(count: i32) -> *mut c_void {
    with_curbuf_mut(|b| {
        with_curwin_mut(|w| crate::value::marks::reovim_get_changelist(b.raw(), w.raw(), count))
    })
    .cast()
}
pub(in crate::value::normal_mode) fn jumplist(count: i32) -> *mut c_void {
    with_curwin_mut(|w| crate::value::marks::reovim_get_jumplist(w.raw(), count)).cast()
}
pub(in crate::value::normal_mode) fn changelist_error(count1: i32) {
    let change_count = with_curbuf(|b| b.read(reovim_state::typed_refs::buf::CHANGE_COUNT));
    emsg_cstr(changelist_error_message(change_count, count1));
}
pub(in crate::value::normal_mode) fn suspend() {
    // SAFETY: Single-threaded editor runtime; editor globals and current buffer/window are live.
    unsafe {
        do_cmdline_cmd(c"st".as_ptr().cast());
    }
}
pub(in crate::value::normal_mode) fn redo(count: i32, old_redo: bool) -> bool {
    start_redo(count, old_redo) != 0
}
pub(in crate::value::normal_mode) fn read_select_register() {
    let _no_mapping = NoMappingGuard::enter();
    let mut reg = crate::input::buffer::reovim_plain_vgetc();
    let langmap_nonempty = with_option_bytes(&globals::p_langmap, |b| !b.is_empty());
    let vgetc_busy = reovim_base::editor_globals::vgetc_busy() != 0;
    let typebuf_maplen_zero = vgetc_busy && crate::input::buffer::reovim_typebuf_maplen() == 0;
    if langmap_should_adjust(
        reg,
        langmap_nonempty,
        read_global::<i32, _>(&globals::p_lrm) != 0,
        vgetc_busy,
        typebuf_maplen_zero,
        key_typed(),
        reovim_base::editor_globals::key_stuffed(),
    ) {
        reg = if reg < 256 {
            let mapchar = read_global::<[u8; 256], 256>(&globals::langmap_mapchar);
            adjust_langmap_ascii(reg, &mapchar)
        } else {
            langmap_adjust_mb(reg)
        };
    }
    drop(_no_mapping);
    let reg = normalize_select_register(reg, true);
    let valid = valid_yank_reg(reg, true);
    reovim_base::editor_globals::set_visual_select_reg(normalize_select_register(reg, valid));
}
pub(in crate::value::normal_mode) fn tildeop() -> bool {
    read_global::<i32, _>(&globals::p_to) != 0
}
pub(in crate::value::normal_mode) fn is_change(op: i32) -> bool {
    op_is_change(op) != 0
}
pub(in crate::value::normal_mode) fn set_op_string(s: Option<&[u8]>) {
    let (ptr, len) = vim_var_str_args(s);
    // SAFETY: Single-threaded editor runtime; `ptr`/`len` is either null/0 or a valid byte slice.
    unsafe { set_vim_var_string(VV_OP, ptr, len) }
}
pub(in crate::value::normal_mode) fn col_advance(col: i32) {
    with_curwin_mut(|w| {
        let _ = crate::cursor::reovim_coladvance(w.raw(), col);
    });
}
pub(in crate::value::normal_mode) fn back_word(count: i32, bigword: bool) -> bool {
    bck_word(count, bigword, false) != 0
}
pub(in crate::value::normal_mode) fn ve_onemore() -> bool {
    (curwin_ve_flags() & VE_FLAG_ONEMORE) != 0
}
pub(in crate::value::normal_mode) fn one_left() -> bool {
    crate::input::edit::motion::reovim_oneleft() != 0
}
pub(in crate::value::normal_mode) fn one_right() -> bool {
    crate::input::edit::motion::reovim_oneright() != 0
}
pub(in crate::value::normal_mode) fn whichwrap_has(c: i32) -> bool {
    option_has_byte(&globals::p_ww, c)
}
pub(in crate::value::normal_mode) fn line_empty(lnum: i32) -> bool {
    with_curbuf(|b| crate::cursor::buf_line_len(b.raw(), lnum) == 0)
}
pub(in crate::value::normal_mode) fn char_len(p: &core::ffi::CStr) -> i32 {
    grapheme_cluster_len(p.to_bytes(), crate::value::mbyte::arabic_shaping())
}
pub(in crate::value::normal_mode) fn halfpage(dir: i32, count: i32) {
    scroll_pages(dir, count, true);
}
pub(in crate::value::normal_mode) fn join(count: usize, insert_space: bool) {
    do_join(count, insert_space, true, true, true);
}
pub(in crate::value::normal_mode) fn prompt_before_start() -> bool {
    if !curbuf_is_prompt() {
        return false;
    }
    let cursor_line = cursor_pos().line;
    let prompt_line = with_curbuf(|b| b.read(reovim_state::typed_refs::buf::PROMPT_START_LINE));
    cursor_line < prompt_line
}
pub(in crate::value::normal_mode) fn exec_register(regname: i32) -> bool {
    do_execreg(regname, 0, 0, 0) != 0
}
pub(in crate::value::normal_mode) fn emsg_cmdwin_open() {
    emsg_cstr(CStr::from_bytes_with_nul(E_CMDLINE_WINDOW_ALREADY_OPEN).unwrap_or(c""));
}
pub(in crate::value::normal_mode) fn record(c: i32) -> bool {
    do_record(c) != 0
}
pub(in crate::value::normal_mode) fn handle_k_event() {
    crate::input::state::reovim_state_handle_k_event();
    reovim_base::editor_globals::set_finish_op(false);
}
pub(in crate::value::normal_mode) fn ve_all() -> bool {
    curwin_ve_flags() == VE_FLAG_ALL
}
pub(in crate::value::normal_mode) fn save_changedtick_i() {
    with_curbuf_mut(|b| {
        let tick = b.as_ref().changedtick();
        b.write(reovim_state::typed_refs::buf::LAST_INSERT_TICK, tick);
    });
}
pub(in crate::value::normal_mode) fn move_to_fold_edge(first: bool) {
    let lnum = cursor_pos().line;
    let (fold_first, fold_last) = fold_range(lnum);
    let target = if first { fold_first } else { fold_last };
    with_curwin_mut(|w| {
        let mut pos = w.read(reovim_state::typed_refs::win::CURSOR);
        pos.line = target;
        w.write(reovim_state::typed_refs::win::CURSOR, pos);
    });
}
pub(in crate::value::normal_mode) fn save(top: i32, bot: i32) -> bool {
    // SAFETY: Single-threaded editor runtime; editor globals and current buffer/window are live.
    unsafe { u_save(top, bot) != 0 }
}
pub(in crate::value::normal_mode) fn open(dir: i32) -> bool {
    let flags = if has_format_option(FO_OPEN_COMS) {
        OPENLINE_DO_COM
    } else {
        0
    };
    // SAFETY: Single-threaded editor runtime; editor globals and current buffer/window are live.
    unsafe { open_line(dir, flags, 0, ptr::null_mut()) }
}
pub(in crate::value::normal_mode) fn invalidate_cursorline_row() {
    let standout = crate::value::window::host::curwin_live().is_some_and(|win| {
        // SAFETY: Single-threaded editor runtime; `win` is a live window reference.
        unsafe { win_cursorline_standout(win.as_ptr()) }
    });
    if standout {
        // force redraw of cursorline
        with_curwin_mut(|w| {
            let valid = w.read(reovim_state::typed_refs::win::VALID) & !VALID_CROW;
            w.write(reovim_state::typed_refs::win::VALID, valid);
        });
    }
}
pub(in crate::value::normal_mode) fn check_lnum() {
    with_curwin_mut(|w| crate::cursor::check_cursor_lnum(w.raw()));
}
pub(in crate::value::normal_mode) fn cpo_changew() -> bool {
    option_has_byte(&globals::p_cpo, CPO_CHANGEW)
}
pub(in crate::value::normal_mode) fn word_end(count: i32, bigword: bool, stop: bool) -> bool {
    end_word(count, bigword, stop, false) != 0
}
pub(in crate::value::normal_mode) fn word_forward(count: i32, bigword: bool, eol: bool) -> bool {
    fwd_word(count, bigword, eol) != 0
}
pub(in crate::value::normal_mode) fn vcols(
    pos1: &mut Pos,
    pos2: &mut Pos,
    left: &mut i32,
    right: &mut i32,
) {
    let (first, second) = order_pos_pair(pos1, pos2);
    let (mut from1, mut from2, mut to1, mut to2) = (0, 0, 0, 0);
    with_curwin_mut(|w| {
        crate::cursor::plines::vvcol(w.raw(), first, Some(&mut from1), None, Some(&mut to1));
        crate::cursor::plines::vvcol(w.raw(), second, Some(&mut from2), None, Some(&mut to2));
    });
    let sel_exclusive = with_option_bytes(&globals::p_sel, |b| b.first() == Some(&b'e'));
    (*left, *right) = compute_vcols_bounds(from1, to1, from2, to2, sel_exclusive);
}
pub(in crate::value::normal_mode) fn save_cursor() -> bool {
    let (top, bot) = cursor_save_bounds(cursor_pos().line);
    save(top, bot)
}
pub(in crate::value::normal_mode) fn save_sub(lnum: i32) -> bool {
    // SAFETY: Single-threaded editor runtime; editor globals and current buffer/window are live.
    unsafe { u_savesub(lnum) != 0 }
}
pub(in crate::value::normal_mode) fn clear_line() {
    if let Some(buf) = crate::value::window::host::curbuf_live() {
        // SAFETY: Single-threaded editor runtime; `buf` is a live buffer reference.
        unsafe { u_clearline(buf.as_ptr()) }
    }
}
pub(in crate::value::normal_mode) fn lines_changed(lnum: i32, col: i32, lnume: i32) {
    if crate::value::window::host::curbuf_live().is_some() {
        crate::value::operators::retired::reovim_ops_changed_lines_col(lnum, col, lnume);
    }
}
pub(in crate::value::normal_mode) fn exit_hint() {
    let any_changed = crate::value::window::host::buffers_live_iter()
        .any(crate::value::window::host::is_buffer_changed);
    show_message(exit_hint_message(any_changed), 0);
}
pub(in crate::value::normal_mode) fn ex_normal_typebuf_empty() -> bool {
    reovim_base::editor_globals::ex_normal_busy() != 0
        && reovim_base::editor_globals::typebuf_was_empty() != 0
}
pub(in crate::value::normal_mode) fn check_col() {
    with_curwin_mut(|w| crate::cursor::check_cursor_col(w.raw()));
}
pub(in crate::value::normal_mode) fn beep_esc() {
    // SAFETY: Single-threaded editor runtime; editor globals and current buffer/window are live.
    unsafe { vim_beep(BO_FLAG_ESC) }
}
pub(in crate::value::normal_mode) fn can_insert() -> bool {
    with_curbuf(|b| {
        can_insert_in_buffer(
            b.modifiable() != 0,
            !b.read(reovim_state::typed_refs::buf::TERMINAL).is_null(),
        )
    })
}
pub(in crate::value::normal_mode) fn ve_block() -> bool {
    (curwin_ve_flags() & VE_FLAG_BLOCK) != 0
}
pub(in crate::value::normal_mode) fn coladvance_virtcol() {
    let virtcol = with_curwin_mut(|w| {
        crate::cursor::viewport::validate_vcol(w.raw());
        w.read(reovim_state::typed_refs::win::VIRTUAL_COLUMN)
    });
    col_advance(virtcol);
}
pub(in crate::value::normal_mode) fn visual_start_redraw() {
    if showmode_option() && reovim_base::editor_globals::msg_silent() == 0 {
        reovim_base::editor_globals::set_redraw_cmdline(true); // show visual mode later
    }
    // Only need to redraw this line, unless still need to redraw an old
    // Visual area (when 'lazyredraw' is set).
    with_curwin_mut(|w| {
        if should_invalidate_visual_lnums(w.read(reovim_state::typed_refs::win::REDRAW_TYPE)) {
            let lnum = w.read(reovim_state::typed_refs::win::CURSOR).line;
            w.write(reovim_state::typed_refs::win::OLD_CURSOR_LNUM, lnum);
            w.write(reovim_state::typed_refs::win::OLD_VISUAL_LNUM, lnum);
        }
    });
    redraw_curbuf(UPD_VALID);
}
pub(in crate::value::normal_mode) fn topline() {
    if let Some(win) = crate::value::window::host::curwin_live() {
        crate::cursor::viewport::scroll::update_topline_win(win.raw());
    }
}
pub(in crate::value::normal_mode) fn end_visual_save() {
    use reovim_state::typed_refs::{BufferTag, FieldOffset, buf, win};
    const BUF_VISUAL: FieldOffset<BufferTag, Pos> = FieldOffset::new(buf::VISUAL.offset());
    const BUF_VISUAL_END: FieldOffset<BufferTag, reovim_base::Position> = FieldOffset::new(1436);
    const BUF_VISUAL_MODE: FieldOffset<BufferTag, i32> = FieldOffset::new(1448);
    const BUF_VISUAL_MODE_EVAL: FieldOffset<BufferTag, i32> = FieldOffset::new(1456);
    crate::cursor::mouse::reovim_setmouse();
    // Don't leave the cursor past the end of the line.
    reovim_base::editor_globals::set_mouse_dragging(0);
    // Save the current VIsual area for '< and '> marks, and "gv".
    let visual = visual_pos();
    let (cursor, curswant) = with_curwin(|w| (w.read(win::CURSOR), w.read(win::CURSWANT)));
    let mode = reovim_base::editor_globals::visual_mode();
    with_curbuf_mut(|b| {
        b.write(BUF_VISUAL_MODE, mode);
        b.write(BUF_VISUAL, visual);
        b.write(BUF_VISUAL_END, cursor);
        b.write(buf::VISUAL_CURSWANT, curswant);
        b.write(BUF_VISUAL_MODE_EVAL, mode);
    });
}
pub(in crate::value::normal_mode) use super::super::reovim_n_start_visual_mode as start_visual;
pub(in crate::value::normal_mode) use crate::input::buffer::retired::stuff_empty as stuff_is_empty;
pub(in crate::value::normal_mode) fn typed() -> bool {
    typebuf_typed() != 0
}
pub(in crate::value::normal_mode) fn selectmode_has(c: i32) -> bool {
    option_has_byte(&globals::p_slm, c)
}
pub(in crate::value::normal_mode) fn adjust_pos(pos: &mut Pos) {
    with_curbuf_mut(|b| crate::value::marks::adjust_mb_pos(b.raw(), pos));
}
pub(in crate::value::normal_mode) fn virtual_is_active() -> bool {
    with_curwin_mut(|w| crate::input::state::reovim_virtual_active(w.raw()))
}
pub(in crate::value::normal_mode) fn char_cells_minus_one(pos: &mut Pos) -> i32 {
    let (mut cs, mut ce) = (0, 0);
    with_curwin_mut(|w| {
        crate::cursor::plines::vcol(w.raw(), pos, Some(&mut cs), None, Some(&mut ce));
    });
    ce - cs
}
pub(in crate::value::normal_mode) use crate::input::buffer::retired::AppendNumberToRedobuff as redo_number;
pub(in crate::value::normal_mode) use crate::storage::memline::native::ml_get_len as line_len;
pub(in crate::value::normal_mode) fn redraw_inverted() {
    redraw_curbuf(UPD_INVERTED);
}
pub(in crate::value::normal_mode) fn showcmd_message(command: &CStr) {
    let zero = ApiObject {
        kind: OBJECT_INTEGER,
        data: ApiData { integer: 0 },
    };
    let mut chunk = [zero; 3];
    let mut content = [zero; 1];
    let content_array = build_showcmd_content(command, &mut chunk, &mut content);
    // SAFETY: Single-threaded editor runtime; `content_array` borrows live stack buffers (`chunk`, `content`) for the call.
    unsafe { ui_call_msg_showcmd(content_array) };
}
pub(in crate::value::normal_mode) fn ident_missing(string: bool) {
    let msg = if string {
        c"E348: No string under cursor"
    } else {
        CStr::from_bytes_until_nul(&globals::e_noident.0).unwrap_or(c"")
    };
    emsg_cstr(msg);
}
pub(in crate::value::normal_mode) fn ex_input(key: bool, keep: bool) -> bool {
    let getline: LineGetter = if key { getcmdkeycmd } else { getexline };
    let flags = if keep { DOCMD_KEEPLINE } else { 0 };
    // SAFETY: Single-threaded editor runtime; `getline` and ex-command state are initialized.
    unsafe { do_cmdline(ptr::null_mut(), Some(getline), ptr::null_mut(), flags) != 0 }
}
pub(in crate::value::normal_mode) fn comment_leader(line: &core::ffi::CStr) -> bool {
    // SAFETY: `line` is a valid NUL-terminated buffer line and `curbuf` comment options are live.
    unsafe {
        get_leader_len(
            line.as_ptr().cast_mut().cast(),
            ptr::null_mut(),
            false,
            true,
        ) > 0
    }
}
pub(in crate::value::normal_mode) fn show_search_count() -> bool {
    // SAFETY: Single-threaded editor runtime; messaging state is initialized.
    let messaging = unsafe { crate::message::reovim_messaging() };
    with_option_bytes(&globals::p_shm, |shm| {
        should_show_search_count(messaging, reovim_base::editor_globals::msg_silent(), shm)
    })
}
pub(in crate::value::normal_mode) fn keyword_terminal_map() {
    // SAFETY: Single-threaded editor runtime; editor globals and current buffer/window are live.
    unsafe {
        add_map(
            c"<esc>".as_ptr().cast_mut().cast(),
            c"<Cmd>bdelete!<CR>".as_ptr().cast_mut().cast(),
            MODE_TERMINAL,
            true,
        )
    }
}
pub(in crate::value::normal_mode) fn update_diffs() {
    // SAFETY: Single-threaded editor runtime; editor globals and current buffer/window are live.
    unsafe { ex_diffupdate(ptr::null_mut()) }
}
pub(in crate::value::normal_mode) fn finish_startup_timing() {
    let has_timer = !read_global::<*mut c_void, _>(&globals::time_fd).is_null();
    if has_timer {
        // TIME_MSG("first screen update"); its own NULL check is already satisfied.
        time_msg(c"first screen update".as_ptr().cast(), ptr::null());
        time_finish();
    }
}
pub(in crate::value::normal_mode) fn ascii_info() {
    // SAFETY: Single-threaded editor runtime; editor globals and current buffer/window are live.
    unsafe { do_ascii(ptr::null_mut()) }
}
pub(in crate::value::normal_mode) fn undo_timeline(step: i32) {
    // SAFETY: Single-threaded editor runtime; editor globals and current buffer/window are live.
    unsafe { undo_time(step, false, false, false) }
}
pub(in crate::value::normal_mode) fn fold_erase_error() {
    emsg_cstr(c"E352: Cannot erase folds with current 'foldmethod'");
}

#[cfg(test)]
mod callbacks_safe_tests {
    use super::{
        ApiData, ApiObject, MarkScope, OBJECT_ARRAY, OBJECT_INTEGER, OBJECT_STRING, Pos,
        SEARCHIT_ARG_SIZE, SEARCHIT_ARG_WRAPPED, SearchitArgBuf, UPD_INVERTED, UPD_VALID,
        adjust_langmap_ascii, build_showcmd_content, can_insert_in_buffer,
        changelist_error_message, classify_mark_scope, compute_vcols_bounds, cursor_save_bounds,
        exit_hint_message, grapheme_cluster_len, hlsearch_active, langmap_should_adjust,
        lookup_hl_attr, normalize_select_register, option_contains_byte, order_pos_pair,
        resolve_ve_flags, should_invalidate_visual_lnums, should_show_search_count,
        vim_var_str_args,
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

        assert!(langmap_should_adjust(
            b'a' as i32,
            true,
            true,
            false,
            false,
            false,
            false
        ));
        assert!(langmap_should_adjust(
            b'a' as i32,
            true,
            false,
            true,
            true,
            false,
            false
        ));
        assert!(!langmap_should_adjust(
            b'a' as i32,
            true,
            false,
            true,
            false,
            true,
            false
        ));
        assert!(langmap_should_adjust(
            b'a' as i32,
            true,
            false,
            false,
            false,
            true,
            false
        ));
        assert!(!langmap_should_adjust(
            -1, true, true, false, false, true, false
        ));
        assert!(!langmap_should_adjust(
            b'a' as i32,
            true,
            true,
            false,
            false,
            true,
            true
        ));
        assert!(!langmap_should_adjust(
            b'a' as i32,
            false,
            true,
            false,
            false,
            true,
            false
        ));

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

        assert_eq!(grapheme_cluster_len(b"", false), 0);
        assert_eq!(grapheme_cluster_len(b"a", false), 1);
        assert_eq!(grapheme_cluster_len(b"ab", false), 1);
        assert_eq!(grapheme_cluster_len("\u{00e9}x".as_bytes(), false), 2);
        assert_eq!(grapheme_cluster_len("a\u{0301}b".as_bytes(), false), 3);
        assert_eq!(grapheme_cluster_len("\u{0644}\u{0627}".as_bytes(), true), 4);
        assert_eq!(
            grapheme_cluster_len("\u{0644}\u{0627}".as_bytes(), false),
            2
        );

        let mut p1 = Pos {
            line: 5,
            col: 3,
            extra: 0,
        };
        let mut p2 = Pos {
            line: 5,
            col: 1,
            extra: 2,
        };
        let (first, second) = order_pos_pair(&mut p1, &mut p2);
        assert_eq!((first.line, first.col), (5, 1));
        assert_eq!((second.line, second.col), (5, 3));
        assert_eq!(compute_vcols_bounds(4, 5, 10, 11, false), (4, 11));
        assert_eq!(compute_vcols_bounds(4, 5, 10, 11, true), (4, 9));
        assert_eq!(compute_vcols_bounds(4, 8, 6, 7, true), (4, 8));

        let (empty_ptr, empty_len) = vim_var_str_args(Some(b""));
        assert!(!empty_ptr.is_null());
        assert_eq!(empty_len, 0);
        let (none_ptr, none_len) = vim_var_str_args(None);
        assert!(none_ptr.is_null());
        assert_eq!(none_len, 0);
        let (op_ptr, op_len) = vim_var_str_args(Some(b"d"));
        assert!(!op_ptr.is_null());
        assert_eq!(op_len, 1);

        assert_eq!(resolve_ve_flags(0, 0), 0);
        assert_eq!(resolve_ve_flags(0, 48 | 4), 4);
        assert_eq!(resolve_ve_flags(48 | 8, 4), 8);
        assert_eq!(resolve_ve_flags(16, 8), 0);

        let attrs = [10, 20, 30];
        assert_eq!(lookup_hl_attr(&attrs, 0), 10);
        assert_eq!(lookup_hl_attr(&attrs, 2), 30);
        assert_eq!(lookup_hl_attr(&attrs, -1), 0);
        assert_eq!(lookup_hl_attr(&attrs, 3), 0);
        assert_eq!(lookup_hl_attr(&[], 0), 0);

        assert_eq!(classify_mark_scope(b'A' as i32), MarkScope::Global);
        assert_eq!(classify_mark_scope(b'Z' as i32), MarkScope::Global);
        assert_eq!(classify_mark_scope(b'0' as i32), MarkScope::Global);
        assert_eq!(classify_mark_scope(b'9' as i32), MarkScope::Global);
        assert_eq!(classify_mark_scope(b'a' as i32), MarkScope::Local);
        assert_eq!(classify_mark_scope(b'\'' as i32), MarkScope::Local);
        assert_eq!(classify_mark_scope(0), MarkScope::Invalid);
        assert_eq!(classify_mark_scope(-1), MarkScope::Invalid);
        assert_eq!(classify_mark_scope(b'~' as i32), MarkScope::Invalid);
        assert_eq!(classify_mark_scope(127), MarkScope::Invalid);

        assert!(hlsearch_active(1, false));
        assert!(!hlsearch_active(0, false));
        assert!(!hlsearch_active(1, true));

        assert!(can_insert_in_buffer(true, false));
        assert!(can_insert_in_buffer(false, true));
        assert!(!can_insert_in_buffer(false, false));

        assert!(should_show_search_count(true, 0, b"filnxtToO"));
        assert!(!should_show_search_count(true, 0, b"filnxtToOS"));
        assert!(!should_show_search_count(false, 0, b""));
        assert!(!should_show_search_count(true, 1, b""));

        assert!(should_invalidate_visual_lnums(UPD_VALID));
        assert!(!should_invalidate_visual_lnums(UPD_INVERTED));

        assert_eq!(cursor_save_bounds(0), (0, 1));
        assert_eq!(cursor_save_bounds(1), (0, 2));
        assert_eq!(cursor_save_bounds(10), (9, 11));

        let zero = ApiObject {
            kind: OBJECT_INTEGER,
            data: ApiData { integer: 0 },
        };
        let mut chunk = [zero; 3];
        let mut content = [zero; 1];
        let empty = build_showcmd_content(c"", &mut chunk, &mut content);
        assert_eq!(empty.size, 0);
        assert_eq!(empty.capacity, 1);

        let non_empty = build_showcmd_content(c"dd", &mut chunk, &mut content);
        assert_eq!(non_empty.size, 1);
        assert_eq!(non_empty.capacity, 1);
        assert_eq!(chunk[0].kind, OBJECT_INTEGER);
        assert_eq!(chunk[1].kind, OBJECT_STRING);
        assert_eq!(chunk[2].kind, OBJECT_INTEGER);
        assert_eq!(content[0].kind, OBJECT_ARRAY);
    }
}
