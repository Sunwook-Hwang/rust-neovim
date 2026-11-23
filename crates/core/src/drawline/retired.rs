//! Retired `drawline.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state
//! (`extra_buf`, `extra_buf_size`, the margin cache), its two `static` callbacks and the
//! `reovim_line_host` / `reovim_winline_host` tables now live here. Every scalar is the value
//! of the original C initializer and every pointer names the same object or function
//! (checked by `tests/ui_retired_drawline_verify.py`).
#![allow(non_upper_case_globals)]
use super::{LineHost, MarginCache, winline::Host as WinlineHost};
use crate::screen::{FoldInfo, SpellVars};
use core::{ffi::c_void, mem::MaybeUninit, ptr};

unsafe extern "C" {
    static reovim_window_host: u8;
    static reovim_screen_host: u8;
    static reovim_grid_host: u8;
    static reovim_highlight_core_host: u8;
    static reovim_cursor_host: u8;
    static reovim_indent_edit_host: u8;
    static reovim_text_host: u8;
    static reovim_decor_provider_host: u8;
    static reovim_memline_host: u8;
    static reovim_complete_host: u8;
    static reovim_syntax_host: u8;
    static reovim_highlight_group_boundary_host: u8;

    static mut linebuf_char: *mut u32;
    static mut linebuf_attr: *mut i32;
    static mut linebuf_vcol: *mut i32;
    static p_cpo: *mut u8;
    static mut decor_state: u8;
    static highlight_match: bool;
    static search_match_lines: i32;
    static search_match_endcol: i32;
    static hl_attr_active: *mut i32;
    static ns_hl_fast: i32;
    static mut did_emsg: i32;
    static mut spell_redraw_lnum: i32;
    static cmdwin_win: *mut c_void;
    static highlight_attr: [i32; 0];
    static mut screen_search_hl: u8;
    static mut win_extmark_arr: crate::decoration::NativeVec<WinExtmark>;

    fn snprintf(buffer: *mut u8, size: usize, format: *const u8, ...) -> i32;
    fn xrealloc(pointer: *mut c_void, size: usize) -> *mut c_void;
    fn diff_check_with_linestatus(window: *mut c_void, line: i32, status: *mut i32) -> i32;
    fn diff_find_change(
        window: *mut c_void,
        line: i32,
        diffline: *mut super::winline::DiffLine,
    ) -> bool;
    fn diff_change_parse(
        diffline: *mut super::winline::DiffLine,
        change: *mut super::winline::DiffChange,
        start: *mut i32,
        end: *mut i32,
    ) -> bool;
    fn terminal_get_line_attributes(
        terminal: *mut c_void,
        window: *mut c_void,
        line: i32,
        attributes: *mut i32,
    );
}

/// `typedef struct { NS ns_id; uint64_t mark_id; int win_row; int win_col; } WinExtmark;`
#[repr(C)]
pub struct WinExtmark {
    ns_id: i32,
    mark_id: u64,
    win_row: i32,
    win_col: i32,
}

// File-scope state of the retired file.
/// `static char *extra_buf = NULL;`
static mut extra_buf: *mut u8 = ptr::null_mut();
/// `static size_t extra_buf_size = 0;`
static mut extra_buf_size: usize = 0;
/// `static ReovimMarginCache reovim_line_margin_cache;`
static mut MARGIN_CACHE: MarginCache = MarginCache {
    virtual_column: 0,
    window: ptr::null_mut(),
    width1: 0,
    width2: 0,
    left: 0,
    right: 0,
};

/// `CharsizeArg` scratch `win_line()` kept on its stack (`sizeof` 256, `_Alignof` 8).
#[repr(C, align(8))]
struct CharsizeScratch([u8; CHARSIZE_ARG_SIZE]);
const CHARSIZE_ARG_SIZE: usize = 256;

// `static` C callbacks of the retired file, ported one to one.
/// `snprintf(buffer, size, left ? "%-*" PRIdLINENR " " : "%*" PRIdLINENR " ", width, value);`
unsafe extern "C" fn reovim_line_format_number(
    buffer: *mut u8,
    size: usize,
    left: bool,
    width: i32,
    value: i32,
) {
    let format: &[u8] = if left { b"%-*d \0" } else { b"%*d \0" };
    unsafe {
        snprintf(buffer, size, format.as_ptr(), width, value);
    }
}
/// `WinExtmark item = { (NS)ns, mark, row, col }; kv_push(win_extmark_arr, item);`
unsafe extern "C" fn reovim_line_push_watched(ns: u32, mark: u32, row: i32, col: i32) {
    unsafe {
        let v = &raw mut win_extmark_arr;
        if (*v).size == (*v).capacity {
            (*v).capacity = if (*v).capacity != 0 {
                (*v).capacity << 1
            } else {
                8
            };
            (*v).items =
                xrealloc((*v).items.cast(), size_of::<WinExtmark>() * (*v).capacity).cast();
        }
        (*v).items.add((*v).size).write(WinExtmark {
            ns_id: ns as i32,
            mark_id: u64::from(mark),
            win_row: row,
            win_col: col,
        });
        (*v).size += 1;
    }
}

/// A Rust-defined entry point whose host field type differs only in the unwind flavour
/// (`C-unwind` vs `C`): the same C ABI, so the field keeps naming the very function the C
/// initializer named. Both function pointer types are spelled out by the field and `$path`.
macro_rules! same_abi {
    ($abi:literal, $path:path, ($($arg:tt),*)) => {
        // SAFETY: identical calling convention and argument/return layouts.
        unsafe {
            let f: unsafe extern $abi fn($($arg),*) -> _ = $path;
            core::mem::transmute(f)
        }
    };
}

// SAFETY: the tables are immutable; their pointers name process-lifetime Native objects.
unsafe impl Sync for LineHost {}
unsafe impl Sync for WinlineHost {}

/// `reovim_line_host` of the retired `drawline.c`.
#[unsafe(no_mangle)]
pub static reovim_line_host: LineHost = LineHost {
    windows: (&raw const reovim_window_host).cast(),
    screen: (&raw const reovim_screen_host).cast(),
    extra_buffer: &raw mut extra_buf,
    extra_size: &raw mut extra_buf_size,
    margin_cache: &raw mut MARGIN_CACHE,
    chars: &raw mut linebuf_char,
    attrs: &raw mut linebuf_attr,
    virtual_columns: &raw mut linebuf_vcol,
    // offsetof(buf_T, b_p_ts), offsetof(buf_T, b_p_vts_array)
    buffer_tabstop: 10696,
    buffer_variable_tabstops: 10784,
    // offsetof(win_T, w_p_fcs_chars.foldsep / .foldinner / .foldclosed / .foldopen)
    window_fold_chars: [332, 336, 328, 324],
    // offsetof(win_T, w_p_culopt_flags), kOptCuloptFlagNumber
    cursorline_flags: 4096,
    cursorline_number_flag: 4,
    // HLF_FC, HLF_CLF, HLF_SC, HLF_CLS, HLF_MC
    fold_highlight: 29,
    cursor_fold_highlight: 17,
    sign_highlight: 35,
    cursor_sign_highlight: 16,
    margin_highlight: 57,
    // kOptCuloptFlagLine
    cursorline_line_flag: 1,
    // HLF_N, HLF_CLN, HLF_LNA, HLF_LNB, HLF_CUL
    number_highlight: 12,
    cursor_number_highlight: 15,
    above_number_highlight: 13,
    below_number_highlight: 14,
    cursorline_highlight: 56,
    // offsetof(win_T, w_p_bri), offsetof(win_T, w_p_rl)
    win_breakindent: 812,
    win_rightleft: 1008,
    compatibility: &raw const p_cpo,
    format_number: reovim_line_format_number,
    quickfix_line: crate::quickfix::retired::qf_current_entry,
    providers: (&raw const reovim_decor_provider_host).cast(),
    // offsetof(win_T, w_briopt_sbr), offsetof(win_T, w_p_fcs_chars.diff)
    breakindent_showbreak: 4108,
    diff_character: 340,
    // HLF_DED, HLF_AT
    deleted_highlight: 32,
    attention_highlight: 4,
    decoration_state: (&raw mut decor_state).cast(),
    push_watched: reovim_line_push_watched,
    // offsetof(win_T, w_p_lcs_chars.prec)
    list_precedes: 208,
    grid_put_line: crate::grid::controller::abi::reovim_grid_grid_put_linebuf,
    status: &raw const crate::statusline::retired::reovim_status_host,
    // offsetof(win_T, w_nrwidth), offsetof(win_T, w_redr_statuscol)
    number_width: 668,
    redraw_statuscolumn: 702,
    // MAX_STCWIDTH, VALID_WCOL
    maximum_status_width: 47,
    valid_window_column: 2,
    grid: (&raw const reovim_grid_host).cast(),
    highlight: (&raw const reovim_highlight_core_host).cast(),
    cursor: (&raw const reovim_cursor_host).cast(),
    indent: (&raw const reovim_indent_edit_host).cast(),
    text: (&raw const reovim_text_host).cast(),
};

/// `reovim_winline_host` of the retired `drawline.c`.
#[unsafe(no_mangle)]
#[allow(clippy::missing_transmute_annotations)] // see `same_abi!`
pub static reovim_winline_host: WinlineHost = WinlineHost {
    lines: &raw const reovim_line_host,
    cursor: (&raw const reovim_cursor_host).cast(),
    memline: (&raw const reovim_memline_host).cast(),
    highlight_match: &raw const highlight_match,
    search_lines: &raw const search_match_lines,
    search_end: &raw const search_match_endcol,
    // offsetof(win_T, w_old_cursor_fcol / w_old_cursor_lcol / w_ns_hl_attr)
    window_old_first: 172,
    window_old_last: 176,
    window_namespace_attrs: 40,
    global_attrs: (&raw const hl_attr_active).cast(),
    namespace_fast: &raw const ns_hl_fast,
    // HLF_V, HLF_I
    visual_attr: 24,
    search_attr: 7,
    // offsetof(win_T, w_p_lcs_chars) + offsetof(lcs_chars_T, space / multispace /
    // leadmultispace / trail / lead / nbsp / leadtab1 / eol / prec)
    list_offsets: [216, 256, 264, 248, 244, 212, 232, 200, 208],
    need_cap: same_abi!(
        "C-unwind",
        crate::spell::incoming::reovim_spell_need_cap_direct,
        (_, _, _)
    ),
    spell_cat: same_abi!(
        "C-unwind",
        crate::spell::incoming::reovim_spell_cat_line_direct,
        (_, _, _)
    ),
    // offsetof(win_T, w_grid), kVLLeftcol, kVLScroll, kHlModeReplace, SLF_WRAP
    window_grid: 10304,
    leftcol_flag: 1,
    scroll_flag: 2,
    replace_mode: 1,
    wrap_flag: 2,
    // offsetof(CharsizeArg, max_head_vcol)
    size_max_head: 36,
    spell_move: same_abi!(
        "C-unwind",
        crate::spell::incoming::reovim_spell_navigation_move_direct,
        (_, _, _, _, _)
    ),
    spell_word_end: same_abi!(
        "C-unwind",
        crate::spell::incoming::reovim_spell_word_end_direct,
        (_, _)
    ),
    syntax_start: crate::syntax::reovim_syntax_start,
    spell_attributes: (&raw const highlight_attr).cast(),
    // HLF_COUNT, FORWARD, SMT_ALL
    spell_count: 76,
    forward: 1,
    spell_all: 0,
    command_window: &raw const cmdwin_win,
    // kOptCuloptFlagScreenline, HLF_QFL
    cursorline_screen_flag: 2,
    quickfix_attr: 58,
    groups: (&raw const reovim_highlight_group_boundary_host).cast(),
    highlight: (&raw const reovim_highlight_core_host).cast(),
    // HL_UNDERLINE_MASK | HL_STRIKETHROUGH | HL_OVERLINE
    line_deco_mask: 131256,
    grid: (&raw const reovim_grid_host).cast(),
    diff_check: diff_check_with_linestatus,
    diff_find: diff_find_change,
    diff_parse: diff_change_parse,
    // HLF_ADD, HLF_TXA, HLF_TXD, HLF_CHD
    diff_flags: [30, 34, 33, 31],
    // HLF_8
    nontext_attribute: 1,
    // offsetof(win_T, w_s), offsetof(synblock_T, b_p_spo_flags / b_syn_error / b_syn_slow)
    window_syntax: 16,
    syntax_options: 1120,
    syntax_error: 592,
    syntax_slow: 593,
    // kOptSpoFlagNoplainbuffer
    no_plain_spell: 2,
    did_error: &raw mut did_emsg,
    syntax_attribute: crate::syntax::reovim_get_syntax_attr,
    syntax_info: crate::syntax::reovim_get_syntax_info,
    spell_check: same_abi!(
        "C-unwind",
        crate::spell::incoming::reovim_spell_lookup_check_direct,
        (_, _, _, _, _)
    ),
    spell_redraw: &raw mut spell_redraw_lnum,
    // offsetof(win_T, w_p_lbr), HLF_0
    window_linebreak: 944,
    whitespace_attribute: 59,
    // offsetof(win_T, w_p_lcs_chars.tab1 / tab2 / tab3 / leadtab2 / leadtab3)
    tab_offsets: [220, 224, 228, 236, 240],
    // kOptDyFlagUhex, EOL_MAC
    uhex_flag: 4,
    mac_format: 2,
    syntax: (&raw const reovim_syntax_host).cast(),
    // offsetof(win_T, w_p_cole), offsetof(win_T, w_p_lcs_chars.conceal), HL_CONCEAL
    window_conceal_level: 1128,
    list_conceal: 272,
    syntax_conceal_flag: 131072,
    // offsetof(win_T, w_p_wrap_flags), offsetof(win_T, w_p_lcs_chars.ext),
    // kOptFlagInsecure, HLF_CUC, VALID_WCOL | VALID_WROW | VALID_VIRTCOL
    window_wrap_flags: 1200,
    list_ext: 204,
    insecure_wrap: 262144,
    cursorcolumn_attribute: 55,
    cursor_valid: 7,
    fold_text: same_abi!(
        "C-unwind",
        crate::fold::retired::entry_get_foldtext,
        (_, _, _, _, _, _)
    ),
    // offsetof(win_T, w_p_fcs_chars.fold)
    list_fold: 320,
    matches: &raw const crate::matches::retired::reovim_match_host,
    screen_search: (&raw mut screen_search_hl).cast(),
    // offsetof(win_T, w_cline_row / w_cline_height / w_cline_folded)
    current_line_offsets: [592, 584, 588],
    // VALID_CHEIGHT | VALID_CROW, kHlModeCombine, SLF_INC_VCOL
    current_line_valid: 24,
    combine_mode: 2,
    increasing_vcol: 4,
    // offsetof(win_T, w_p_cc_cols)
    window_color_columns: 4088,
    completion: (&raw const reovim_complete_host).cast(),
    terminal_attributes: terminal_get_line_attributes,
    // offsetof(buf_T, b_marktree), kMTMetaInline, HLF_CONCEAL, HLF_FL
    buffer_marktree: 12504,
    inline_meta: 0,
    conceal_attribute: 36,
    folded_attribute: 28,
};

const LINE: *const LineHost = &raw const reovim_line_host;

/// `int win_line(win_T *wp, linenr_T lnum, int startrow, int endrow, int col_rows,
///   bool concealed, spellvars_T *spv, foldinfo_T foldinfo)`
///
/// # Safety
/// Retains the C entry point of the retired `drawline.c`; Native editor state is live.
#[unsafe(export_name = "win_line")]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn win_line(
    wp: *mut c_void,
    lnum: i32,
    startrow: i32,
    endrow: i32,
    col_rows: i32,
    concealed: bool,
    spv: *mut SpellVars,
    foldinfo: FoldInfo,
) -> i32 {
    let mut viewport_size = MaybeUninit::<CharsizeScratch>::uninit();
    let mut check_size = MaybeUninit::<CharsizeScratch>::uninit();
    unsafe {
        super::winline::controller::reovim_win_line(
            wp,
            lnum,
            startrow,
            endrow,
            col_rows,
            concealed,
            spv,
            foldinfo,
            viewport_size.as_mut_ptr().cast(),
            check_size.as_mut_ptr().cast(),
            &raw const reovim_winline_host,
        )
    }
}

/// `bool use_cursor_line_highlight(win_T *wp, linenr_T lnum)`
///
/// # Safety
/// Retains the C entry point of the retired `drawline.c`; Native editor state is live.
#[unsafe(export_name = "use_cursor_line_highlight")]
pub unsafe extern "C" fn use_cursor_line_highlight(wp: *mut c_void, lnum: i32) -> bool {
    unsafe { super::reovim_use_cursor_line_highlight(wp, lnum, LINE) }
}

/// `void fill_foldcolumn(win_T *wp, foldinfo_T foldinfo, linenr_T lnum, int attr, int fdc,
///   bool is_virt, int *wlv_off, colnr_T *out_vcol, schar_T *out_buffer)`
///
/// # Safety
/// Retains the C entry point of the retired `drawline.c`; Native editor state is live.
#[unsafe(export_name = "fill_foldcolumn")]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn fill_foldcolumn(
    wp: *mut c_void,
    foldinfo: FoldInfo,
    lnum: i32,
    attr: i32,
    fdc: i32,
    is_virt: bool,
    wlv_off: *mut i32,
    out_vcol: *mut i32,
    out_buffer: *mut u32,
) {
    unsafe {
        super::reovim_fill_foldcolumn(
            wp, foldinfo, lnum, attr, fdc, is_virt, wlv_off, out_vcol, out_buffer, LINE,
        )
    }
}

/// `void drawline_free_all_mem(void)`: `#ifdef EXITFREE` in C; exported unconditionally
/// (only `foundations/memory_retired.rs` calls it, under the `exitfree` feature).
///
/// # Safety
/// Retains the C entry point of the retired `drawline.c`; called once at exit.
#[unsafe(export_name = "drawline_free_all_mem")]
pub unsafe extern "C" fn drawline_free_all_mem() {
    unsafe { super::reovim_drawline_free_all_mem(LINE) }
}
