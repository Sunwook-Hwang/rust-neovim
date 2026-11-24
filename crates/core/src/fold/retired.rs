//! Retired `fold.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its entry
//! points, the eight fold host tables, its file-scope state and the static C callbacks
//! the tables named live here. Every scalar host field is the value of the original C
//! initializer on the build target (checked by `tests/deco_retired_fold_verify.py`).
#![allow(non_upper_case_globals, non_snake_case)]
use super::{text::TextState, *};
use crate::{
    decoration::{NativeVec, VirtChunk},
    value::{Value, expression::evaluator::parser::ScriptContext},
};
use core::ffi::c_char;

// Declarations mirror the C prototypes; other modules spell some of the same symbols
// with other pointee types or a different unwind marker.
#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    pub(super) fn syn_get_foldlevel(window: *mut c_void, line: i32) -> i32;
    pub(super) fn eval_foldexpr(window: *mut c_void, character: *mut i32) -> i32;
}
use crate::cursor::plines::retired::entry_plines_win_nofold as plines_win_nofold;
use crate::cursor::retired::entry_check_cursor_col as check_cursor_col;
use crate::cursor::viewport::retired::entry_changed_window_setting as changed_window_setting;
pub(super) use crate::diff::retired::diff_infold;
use crate::diff::retired::diff_lnum_win;
pub(super) use crate::extmark::native::extmark_splice_cols;
pub(super) use crate::input::os::retired::line_breakcheck;
use crate::message::emsg;
pub(super) use crate::screen::retired::redraw_win_range_later;
use crate::screen::retired::{redraw_buf_later, redraw_curbuf_later, redraw_later};
use crate::storage::change::retired::changed_lines;
pub(super) use crate::storage::memline::native::{
    ml_get_buf, ml_get_buf_len, ml_get_len, ml_replace_buf,
};
pub(super) use crate::storage::undo::retired::entry_u_save as u_save;
use crate::storage::updates::buf_updates_send_changes;
pub(super) use crate::text_unicode::entry_vim_strchr as vim_strchr;
use crate::value::expression::evaluator::vars::retired::{
    entry_get_vim_var_nr as get_vim_var_nr, entry_get_vim_var_str as get_vim_var_str,
};
use crate::value::expression::evaluator::vars::set_vim_var_nr;
pub(super) use crate::value::expression::text::retired::entry_vim_isprintc as vim_isprintc;
pub(super) use crate::value::indent::retired::{
    entry_get_indent_buf as get_indent_buf, entry_get_sw_value as get_sw_value,
};
use crate::value::marks::retired::entry_setpcmark as setpcmark;
pub(super) use crate::value::mbyte::retired::{mb_adjust_cursor, utfc_ptr2len};
pub(super) use crate::value::operators::retired::skip_comment;

// C globals, and functions other modules declare with the plain C ABI; the host fields
// take those function addresses as `C-unwind` pointers (see `unwind`).
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_array_host: u8;
    pub(super) static reovim_evaluator_host: u8;
    pub(super) static reovim_decoration_host: u8;
    pub(super) static reovim_text_host: u8;
    pub(super) static reovim_expression_host: u8;
    pub(super) static mut current_sctx: ScriptContext;
    pub(super) static mut did_emsg: i32;
    pub(super) static mut emsg_off: i32;
    pub(super) static VIsual_active: bool;
    pub(super) static mut VIsual: Position;
    pub(super) static p_sel: *const u8;
    pub(super) static mut curbuf: *mut c_void;
    pub(super) static mut KeyTyped: bool;
    pub(super) static diff_context: i32;
    static disable_fold_update: i32;
    static need_diff_redraw: bool;
    static mut got_int: bool;
    static firstwin: *mut c_void;
    static curwin: *mut c_void;
    static p_fcl: *const u8;
    static State: i32;
    static e_modifiable: c_char;
}
/// The same function address typed as a `C-unwind` host field (identical call ABI).
macro_rules! unwind {($f:expr,fn($($a:ty),*)$(->$r:ty)?)=>{
    unsafe{core::mem::transmute::<unsafe extern "C" fn($($a),*)$(->$r)?,unsafe extern "C-unwind" fn($($a),*)$(->$r)?>($f)}
}}

// File-scope state of the retired C file.
/// Set when redrawing is needed.
static mut fold_changed: bool = false;
/// Lines between `invalid_top` and `invalid_bot` have an undefined fold level while the
/// folds of the window being updated are rebuilt.
pub(super) static mut invalid_top: i32 = 0;
pub(super) static mut invalid_bot: i32 = 0;
/// Line whose fold level is cached in `prev_lnum_lvl`; zero when none is.
pub(super) static mut prev_lnum: i32 = 0;
pub(super) static mut prev_lnum_lvl: i32 = -1;
pub(super) static mut foldstartmarkerlen: usize = 0;
pub(super) static mut foldendmarker: *mut u8 = ptr::null_mut();
pub(super) static mut foldendmarkerlen: usize = 0;
pub(super) static mut reovim_fold_text_state: TextState = TextState {
    error: false,
    window: ptr::null_mut(),
    line: 0,
    entered: false,
};

/// `MODE_INSERT` (state_defs.h).
const MODE_INSERT: i32 = 0x10;
/// `kExtmarkUndo` (extmark_defs.h).
pub(super) const EXTMARK_UNDO: i32 = 1;
/// `UPD_NOT_VALID` and `UPD_INVERTED` (drawscreen.h).
const UPD_NOT_VALID: i32 = 40;
const UPD_INVERTED: i32 = 20;
/// `FORWARD` (vim_defs.h).
const FORWARD: i32 = 1;
/// `VV_LNUM`, `VV_FOLDSTART`, `VV_FOLDEND`, `VV_FOLDDASHES` and `VV_FOLDLEVEL` (eval.h).
pub(super) const VV_LNUM: i32 = 9;
pub(super) const VV_FOLDSTART: i32 = 23;
pub(super) const VV_FOLDEND: i32 = 24;
pub(super) const VV_FOLDDASHES: i32 = 25;
pub(super) const VV_FOLDLEVEL: i32 = 26;

// `win_T`, `buf_T` and `typval_T` field offsets of the original initializers.
const W_BUFFER: usize = 8;
const W_NEXT: usize = 112;
pub(super) const W_CURSOR: usize = 136;
const W_LINES_VALID: usize = 620;
const W_LINES: usize = 624;
const W_FOLDS: usize = 640;
const W_FOLD_MANUAL: usize = 664;
const W_FOLDINVALID: usize = 665;
const W_P_FEN: usize = 856;
pub(super) const W_P_FDI: usize = 864;
const W_P_FDL: usize = 872;
const W_P_FDM: usize = 888;
const W_P_FML: usize = 904;
pub(super) const W_P_FDN: usize = 912;
pub(super) const W_P_FDT: usize = 928;
pub(super) const W_P_FMR: usize = 936;
const W_P_SCB: usize = 1096;
/// `w_p_script_ctx[kWinOptFoldtext]`.
pub(super) const W_P_SCRIPT_CTX_FOLDTEXT: usize = 1752;
const B_ML_LINE_COUNT: usize = 8;
pub(super) const B_P_CMS: usize = 10232;
pub(super) const B_P_MA: usize = 10584;
const B_TERMINAL: usize = 12480;
pub(super) const TV_NUMBER: usize = 8;

const fn s(text: &CStr) -> *const c_char {
    text.as_ptr()
}
use core::ffi::CStr;

// Static C callbacks of the retired file, ported. `reovim_fold_native_callbacks` lists
// them so the retirement test can compare the host fields against them. `_()` and
// `NGETTEXT()` do not translate in this build (`ENABLE_LIBINTL=OFF`).

pub(super) unsafe extern "C-unwind" fn reovim_fold_native_text_number(index: i32) -> i64 {
    unsafe { get_vim_var_nr(index) }
}
pub(super) unsafe extern "C-unwind" fn reovim_fold_native_text_string(index: i32) -> *mut u8 {
    unsafe { get_vim_var_str(index) }
}
pub(super) unsafe extern "C-unwind" fn reovim_fold_native_text_plural(
    builtin: bool,
    count: i32,
) -> *const u8 {
    let text: &CStr = match (builtin, count == 1) {
        (true, true) => c"+-%s%3d line: ",
        (true, false) => c"+-%s%3d lines: ",
        (false, true) => c"+--%3d line folded",
        (false, false) => c"+--%3d lines folded ",
    };
    text.as_ptr().cast()
}
pub(super) unsafe extern "C-unwind" fn reovim_fold_native_set_number(index: i32, value: i64) {
    unsafe { set_vim_var_nr(index, value) }
}
pub(super) unsafe extern "C-unwind" fn reovim_fold_native_marker_error() {
    unsafe {
        emsg((&raw const e_modifiable).cast());
    }
}
unsafe extern "C-unwind" fn reovim_fold_native_manual_error(create: bool) {
    unsafe {
        emsg(
            if create {
                s(c"E350: Cannot create fold with current 'foldmethod'")
            } else {
                s(c"E351: Cannot delete fold with current 'foldmethod'")
            }
            .cast(),
        );
    }
}
unsafe extern "C-unwind" fn reovim_fold_native_nofold_error() {
    unsafe {
        emsg(s(c"E490: No fold found").cast());
    }
}
// The `foldlevel*` level getters: `foldUpdateIEMSRecurse` callers identify the method by
// these addresses.
pub(super) unsafe extern "C-unwind" fn reovim_fold_native_indent_getter(info: *mut FoldLine) {
    unsafe { engine::reovim_fold_indent_level(info) }
}
pub(super) unsafe extern "C-unwind" fn reovim_fold_native_expr_getter(info: *mut FoldLine) {
    unsafe { engine::reovim_fold_expr_level(info) }
}
pub(super) unsafe extern "C-unwind" fn reovim_fold_native_marker_getter(info: *mut FoldLine) {
    unsafe { reovim_fold_marker_level(info) }
}
pub(super) unsafe extern "C-unwind" fn reovim_fold_native_syntax_getter(info: *mut FoldLine) {
    unsafe { engine::reovim_fold_syntax_level(info) }
}
pub(super) unsafe extern "C-unwind" fn reovim_fold_native_diff_getter(info: *mut FoldLine) {
    unsafe { engine::reovim_fold_diff_level(info) }
}

/// A callback address; immutable and process-lifetime.
#[repr(transparent)]
pub struct Callback(*const ());
// SAFETY: function addresses are immutable.
unsafe impl Sync for Callback {}
/// The ported static callbacks, in this order, for `tests/deco_retired_fold_verify.py`.
#[unsafe(no_mangle)]
pub static reovim_fold_native_callbacks: [Callback; 12] = [
    Callback(reovim_fold_native_text_number as *const ()),
    Callback(reovim_fold_native_text_string as *const ()),
    Callback(reovim_fold_native_text_plural as *const ()),
    Callback(reovim_fold_native_set_number as *const ()),
    Callback(reovim_fold_native_marker_error as *const ()),
    Callback(reovim_fold_native_manual_error as *const ()),
    Callback(reovim_fold_native_nofold_error as *const ()),
    Callback(reovim_fold_native_indent_getter as *const ()),
    Callback(reovim_fold_native_expr_getter as *const ()),
    Callback(reovim_fold_native_marker_getter as *const ()),
    Callback(reovim_fold_native_syntax_getter as *const ()),
    Callback(reovim_fold_native_diff_getter as *const ()),
];

// Host tables of the retired file.
// SAFETY: the tables are immutable; their pointers name process-lifetime objects.
unsafe impl Sync for MutationHost {}
unsafe impl Sync for QueryHost {}
unsafe impl Sync for ControlHost {}
unsafe impl Sync for Host {}

#[unsafe(no_mangle)]
pub static reovim_fold_finish_host: u8 = 0;
#[unsafe(no_mangle)]
pub static reovim_fold_mutation_host: MutationHost = MutationHost {
    query: &raw const reovim_fold_query_host,
    disabled: &raw const disable_fold_update,
    diff_redraw: &raw const need_diff_redraw,
    interrupted: &raw mut got_int,
    create_markers: boundary::reovim_fold_native_create_markers,
    parse_markers: boundary::reovim_fold_native_parse_markers,
    delete_markers: boundary::reovim_fold_native_delete_markers,
    update_engine: boundary::reovim_fold_native_engine,
    redraw_window: unwind!(redraw_later, fn(*mut c_void, i32)),
    redraw_buffer: unwind!(redraw_buf_later, fn(*mut c_void, i32)),
    cursor_column: unwind!(check_cursor_col, fn(*mut c_void)),
    changed_lines,
    notify_lines: buf_updates_send_changes,
    manual_error: reovim_fold_native_manual_error,
    mark_cursor: unwind!(setpcmark, fn()),
    not_valid: UPD_NOT_VALID,
    forward: FORWARD,
};
#[unsafe(no_mangle)]
pub static reovim_fold_query_host: QueryHost = QueryHost {
    control: &raw const reovim_fold_control_host,
    first_window: &raw const firstwin,
    lines: W_LINES,
    lines_valid: W_LINES_VALID,
    line_count: B_ML_LINE_COUNT,
    next_window: W_NEXT,
    scrollbind: W_P_SCB,
    diff_line: unwind!(diff_lnum_win, fn(i32, *mut c_void) -> i32),
    redraw: unwind!(redraw_curbuf_later, fn(i32)),
    inverted: UPD_INVERTED,
};
#[unsafe(no_mangle)]
pub static reovim_fold_control_host: ControlHost = ControlHost {
    tree: &raw const reovim_fold_host,
    current: &raw const curwin,
    foldclose: &raw const p_fcl,
    invalid_top: &raw const invalid_top,
    invalid_bottom: &raw const invalid_bot,
    previous_line: &raw const prev_lnum,
    previous_level: &raw const prev_lnum_lvl,
    foldlevel: W_P_FDL,
    minimum: W_P_FML,
    cursor_line: W_CURSOR,
    update: boundary::reovim_fold_native_update,
    changed_window: unwind!(changed_window_setting, fn(*mut c_void)),
    screen_lines: unwind!(plines_win_nofold, fn(*mut c_void, i32) -> i32),
    nofold_error: reovim_fold_native_nofold_error,
};
#[unsafe(no_mangle)]
pub static reovim_fold_host: Host = Host {
    arrays: (&raw const reovim_array_host).cast(),
    changed: &raw mut fold_changed,
    state: &raw const State,
    insert_mode: MODE_INSERT,
    folds: W_FOLDS,
    manual: W_FOLD_MANUAL,
    invalid: W_FOLDINVALID,
    method: W_P_FDM,
    enabled: W_P_FEN,
    buffer: W_BUFFER,
    terminal: B_TERMINAL,
};

// C entry points of the retired file.
const TREE: *const Host = &raw const reovim_fold_host;
const CONTROL: *const ControlHost = &raw const reovim_fold_control_host;
const QUERY: *const QueryHost = &raw const reovim_fold_query_host;
const MUTATION: *const MutationHost = &raw const reovim_fold_mutation_host;
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `fold.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
type Window = *mut c_void;
entry!("copyFoldingState",entry_copyFoldingState,(from:Window,to:Window)->(),reovim_fold_copy_state(from,to,TREE));
entry!("hasAnyFolding",entry_hasAnyFolding,(w:Window)->i32,reovim_fold_any(w,TREE));
entry!("hasFolding",entry_hasFolding,(w:Window,line:i32,first:*mut i32,last:*mut i32)->bool,reovim_fold_has(w,line,first,last,QUERY));
entry!("hasFoldingWin",entry_hasFoldingWin,(w:Window,line:i32,first:*mut i32,last:*mut i32,cache:bool,info:*mut FoldInfo)->bool,
    reovim_fold_has_window(w,line,first,last,cache,info,QUERY));
entry!("lineFolded",entry_lineFolded,(w:Window,line:i32)->bool,reovim_fold_line_folded(w,line,QUERY));
entry!("fold_info",entry_fold_info,(w:Window,line:i32)->FoldInfo,reovim_fold_info(w,line,QUERY));
entry!("foldmethodIsManual",entry_foldmethodIsManual,(w:Window)->bool,reovim_fold_method_manual(w,TREE));
entry!("foldmethodIsIndent",entry_foldmethodIsIndent,(w:Window)->bool,reovim_fold_method_indent(w,TREE));
entry!("foldmethodIsExpr",entry_foldmethodIsExpr,(w:Window)->bool,reovim_fold_method_expr(w,TREE));
entry!("foldmethodIsMarker",entry_foldmethodIsMarker,(w:Window)->bool,reovim_fold_method_marker(w,TREE));
entry!("foldmethodIsSyntax",entry_foldmethodIsSyntax,(w:Window)->bool,reovim_fold_method_syntax(w,TREE));
entry!("foldmethodIsDiff",entry_foldmethodIsDiff,(w:Window)->bool,reovim_fold_method_diff(w,TREE));
entry!("closeFold",entry_closeFold,(pos:Position,count:i32)->(),reovim_fold_close(pos,count,QUERY));
entry!("closeFoldRecurse",entry_closeFoldRecurse,(pos:Position)->(),reovim_fold_close_recursive(pos,QUERY));
entry!("opFoldRange",entry_opFoldRange,(first:Position,last:Position,opening:i32,recurse:i32,had_visual:bool)->(),
    reovim_fold_range(first,last,opening,recurse,had_visual,QUERY));
entry!("openFold",entry_openFold,(pos:Position,count:i32)->(),reovim_fold_open(pos,count,QUERY));
entry!("openFoldRecurse",entry_openFoldRecurse,(pos:Position)->(),reovim_fold_open_recursive(pos,QUERY));
entry!("foldOpenCursor",entry_foldOpenCursor,()->(),reovim_fold_open_cursor(QUERY));
entry!("newFoldLevel",entry_newFoldLevel,()->(),reovim_fold_new_level(QUERY));
entry!("foldCheckClose",entry_foldCheckClose,()->(),reovim_fold_check_close(CONTROL));
entry!("foldManualAllowed",entry_foldManualAllowed,(create:bool)->i32,reovim_fold_manual_allowed(create,MUTATION));
entry!("foldCreate",entry_foldCreate,(w:Window,start:Position,end:Position)->(),reovim_fold_create(w,start,end,MUTATION));
entry!("deleteFold",entry_deleteFold,(w:Window,start:i32,end:i32,recursive:i32,had_visual:bool)->(),
    reovim_fold_delete(w,start,end,recursive,had_visual,MUTATION));
entry!("clearFolding",entry_clearFolding,(w:Window)->(),reovim_fold_clear(w,TREE));
entry!("foldUpdate",entry_foldUpdate,(w:Window,top:i32,bottom:i32)->(),reovim_fold_update(w,top,bottom,MUTATION));
entry!("foldUpdateAfterInsert",entry_foldUpdateAfterInsert,()->(),reovim_fold_update_after_insert(MUTATION));
entry!("foldUpdateAll",entry_foldUpdateAll,(w:Window)->(),reovim_fold_update_all(w,MUTATION));
entry!("foldMoveTo",entry_foldMoveTo,(updown:bool,dir:i32,count:i32)->i32,reovim_fold_move_to(updown,dir,count,MUTATION));
entry!("foldInitWin",entry_foldInitWin,(w:Window)->(),reovim_fold_init(w,TREE));
entry!("find_wl_entry",entry_find_wl_entry,(w:Window,line:i32)->i32,reovim_fold_cache_entry(w,line,QUERY));
entry!("foldAdjustVisual",entry_foldAdjustVisual,()->(),finish::reovim_fold_visual());
entry!("foldAdjustCursor",entry_foldAdjustCursor,(w:Window)->(),reovim_fold_adjust_cursor(w,QUERY));
entry!("cloneFoldGrowArray",entry_cloneFoldGrowArray,(from:*mut GArray,to:*mut GArray)->(),reovim_fold_clone(from,to,TREE));
entry!("deleteFoldRecurse",entry_deleteFoldRecurse,(buffer:*mut c_void,array:*mut GArray)->(),reovim_fold_delete_tree(buffer,array,TREE));
entry!("foldMarkAdjust",entry_foldMarkAdjust,(w:Window,line1:i32,line2:i32,amount:i32,after:i32)->(),
    reovim_fold_adjust(w,line1,line2,amount,after,TREE));
entry!("getDeepestNesting",entry_getDeepestNesting,(w:Window)->i32,reovim_fold_deepest_window(w,CONTROL));
entry!("get_foldtext",entry_get_foldtext,(w:Window,line:i32,last:i32,info:FoldInfo,buf:*mut u8,vt:*mut NativeVec<VirtChunk>)->*mut u8,
    text::get_text(w,line,last,info,buf,vt));
entry!("foldMoveRange",entry_foldMoveRange,(w:Window,array:*mut GArray,line1:i32,line2:i32,dest:i32)->(),
    reovim_fold_move_range(w,array,line1,line2,dest,MUTATION));
entry!("put_folds",entry_put_folds,(file:*mut c_void,w:Window)->i32,finish::reovim_fold_put(file,w));
entry!("f_foldclosed",entry_f_foldclosed,(args:*mut c_void,result:*mut c_void,_data:*mut c_void)->(),
    finish::reovim_fold_script_closed(args,result,false));
entry!("f_foldclosedend",entry_f_foldclosedend,(args:*mut c_void,result:*mut c_void,_data:*mut c_void)->(),
    finish::reovim_fold_script_closed(args,result,true));
entry!("f_foldlevel",entry_f_foldlevel,(args:*mut c_void,result:*mut c_void,_data:*mut c_void)->(),
    finish::reovim_fold_script_level(args,result));
entry!("f_foldtext",entry_f_foldtext,(_args:*mut Value,result:*mut Value,_data:*mut c_void)->(),
    text::builtin(result));
entry!("f_foldtextresult",entry_f_foldtextresult,(args:*mut Value,result:*mut Value,_data:*mut c_void)->(),
    text::builtin_result(args,result));
