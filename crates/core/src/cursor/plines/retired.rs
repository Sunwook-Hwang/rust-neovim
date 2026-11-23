//! Retired `plines.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its entry
//! points and the `reovim_plines_host` table live here. Every scalar host field is the
//! value of the original C initializer on the build target (checked by
//! `tests/display_retired_plines_move_verify.py`).
#![allow(non_upper_case_globals)]
use super::*;

// Declarations mirror the C prototypes; other modules spell some of the same symbols
// with other pointee types or a different unwind marker.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_cursor_host: u8;
    static reovim_window_host: u8;
    static reovim_decoration_host: u8;
    static reovim_text_host: u8;
    static breakat_flags: [bool; 256];
    fn reovim_width_options() -> crate::unicode::WidthOptions;
    fn reovim_unicode_property(c: i32) -> u32;
    fn get_showbreak_value(window: *mut c_void) -> *mut u8;
    fn get_breakindent_win(window: *mut c_void, line: *mut u8) -> i32;
    fn virtual_active(window: *mut c_void) -> bool;
    fn vim_isprintc(c: i32) -> bool;
    fn diffopt_filler() -> bool;
    fn diff_check_fill(window: *mut c_void, line: i32) -> i32;
}

// `win_T` and `buf_T` field offsets of the original initializer.
const W_P_LIST: usize = 948;
const W_P_LCS_TAB1: usize = 220;
const W_P_LCS_EOL: usize = 200;
const W_P_LBR: usize = 944;
const W_P_BRI: usize = 812;
const B_P_TS: usize = 10696;
const B_P_VTS_ARRAY: usize = 10784;

/// Port of the static `reovim_plines_fold` callback: `hasFoldingWin(w, n, first, last,
/// cache, NULL)`. The other static callbacks of `plines.c` only forwarded to a C
/// function of the same type; their fields now name that function.
unsafe extern "C" fn reovim_plines_native_fold(
    w: *mut c_void,
    n: i32,
    first: *mut i32,
    last: *mut i32,
    cache: bool,
) -> bool {
    unsafe { has_fold(w, n, first, last, cache) }
}

/// The ported static callback, for the retirement test.
#[repr(transparent)]
pub struct Callback(*const ());
// SAFETY: function addresses are immutable.
unsafe impl Sync for Callback {}
#[unsafe(no_mangle)]
pub static reovim_plines_native_callbacks: [Callback; 1] =
    [Callback(reovim_plines_native_fold as *const ())];

// SAFETY: the table is immutable; its pointers name process-lifetime objects.
unsafe impl Sync for Host {}
#[unsafe(no_mangle)]
pub static reovim_plines_host: Host = Host {
    cursor: (&raw const reovim_cursor_host).cast(),
    windows: (&raw const reovim_window_host).cast(),
    decorations: (&raw const reovim_decoration_host).cast(),
    text: (&raw const reovim_text_host).cast(),
    width_options: reovim_width_options,
    property: reovim_unicode_property,
    showbreak: get_showbreak_value,
    breakindent: get_breakindent_win,
    virtual_active,
    printable: vim_isprintc,
    diff_filler: diffopt_filler,
    diff_fill: diff_check_fill,
    fold: reovim_plines_native_fold,
    breakat: (&raw const breakat_flags).cast(),
    win_list: W_P_LIST,
    win_tab1: W_P_LCS_TAB1,
    win_eol: W_P_LCS_EOL,
    win_linebreak: W_P_LBR,
    win_breakindent: W_P_BRI,
    buf_tabstop: B_P_TS,
    buf_vartabs: B_P_VTS_ARRAY,
};

// C entry points of the retired file.
const HOST: *const Host = &raw const reovim_plines_host;
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `plines.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
type Window = *mut c_void;
entry!("win_chartabsize",entry_win_chartabsize,(w:Window,p:*mut u8,col:i32)->i32,reovim_win_chartabsize(w,p,col,HOST));
entry!("linetabsize_col",entry_linetabsize_col,(col:i32,s:*mut u8)->i32,reovim_linetabsize_col(col,s,HOST));
entry!("linetabsize",entry_linetabsize,(w:Window,n:i32)->i32,reovim_linetabsize(w,n,HOST));
entry!("linetabsize_eol",entry_linetabsize_eol,(w:Window,n:i32)->i32,reovim_linetabsize_eol(w,n,HOST));
// `CSType`: kCharsizeRegular = 0, kCharsizeFast = 1.
entry!("init_charsize_arg",entry_init_charsize_arg,(ctx:*mut Context,w:Window,n:i32,line:*mut u8)->i32,
    i32::from(reovim_init_charsize_arg(ctx,w,n,line,HOST)));
entry!("charsize_regular",entry_charsize_regular,(ctx:*mut Context,cur:*const u8,col:i32,ch:i32)->CharSize,
    reovim_charsize_regular(ctx,cur,col,ch,HOST));
entry!("charsize_fast",entry_charsize_fast,(ctx:*mut Context,cur:*const u8,col:i32,ch:i32)->CharSize,
    reovim_charsize_fast(ctx,cur,col,ch,HOST));
entry!("charsize_nowrap",entry_charsize_nowrap,(b:*mut c_void,cur:*const u8,use_tab:bool,col:i32,ch:i32)->i32,
    reovim_charsize_nowrap(b,cur,use_tab,col,ch,HOST));
entry!("linesize_regular",entry_linesize_regular,(ctx:*mut Context,col:i32,len:i32)->i32,reovim_linesize_regular(ctx,col,len,HOST));
entry!("linesize_fast",entry_linesize_fast,(ctx:*const Context,col:i32,len:i32)->i32,
    reovim_linesize_fast_full(ctx.cast_mut(),col,len,HOST));
entry!("getvcol",entry_getvcol,(w:Window,pos:*mut Position,start:*mut i32,cursor:*mut i32,end:*mut i32)->(),
    reovim_getvcol(w,pos,start,cursor,end,HOST));
entry!("getvcol_nolist",entry_getvcol_nolist,(pos:*mut Position)->i32,reovim_getvcol_nolist(pos,HOST));
entry!("getvvcol",entry_getvvcol,(w:Window,pos:*mut Position,start:*mut i32,cursor:*mut i32,end:*mut i32)->(),
    reovim_getvvcol(w,pos,start,cursor,end,HOST));
entry!("getvcols",entry_getvcols,(w:Window,p1:*mut Position,p2:*mut Position,left:*mut i32,right:*mut i32)->(),
    reovim_getvcols(w,p1,p2,left,right,HOST));
entry!("win_may_fill",entry_win_may_fill,(w:Window)->bool,reovim_win_may_fill(w,HOST));
entry!("win_get_fill",entry_win_get_fill,(w:Window,n:i32)->i32,reovim_win_get_fill(w,n,HOST));
entry!("plines_win",entry_plines_win,(w:Window,n:i32,limit:bool)->i32,reovim_plines_win(w,n,limit,HOST));
entry!("plines_win_nofill",entry_plines_win_nofill,(w:Window,n:i32,limit:bool)->i32,reovim_plines_win_nofill(w,n,limit,HOST));
entry!("plines_win_nofold",entry_plines_win_nofold,(w:Window,n:i32)->i32,reovim_plines_win_nofold(w,n,HOST));
entry!("plines_win_col",entry_plines_win_col,(w:Window,n:i32,column:isize)->i32,reovim_plines_win_col(w,n,column,HOST));
entry!("plines_win_full",entry_plines_win_full,(w:Window,n:i32,next:*mut i32,folded:*mut bool,cache:bool,limit:bool)->i32,
    reovim_plines_win_full(w,n,next,folded,cache,limit,HOST));
entry!("plines_m_win",entry_plines_m_win,(w:Window,first:i32,last:i32,max:i32)->i32,reovim_plines_m_win(w,first,last,max,HOST));
entry!("plines_m_win_fill",entry_plines_m_win_fill,(w:Window,first:i32,last:i32)->i32,reovim_plines_m_win_fill(w,first,last,HOST));
entry!("win_text_height",entry_win_text_height,(w:Window,start:i32,start_col:i64,end:*mut i32,end_col:*mut i64,fill:*mut i64,max:i64)->i64,
    reovim_win_text_height(w,start,start_col,end,end_col,fill,max,HOST));
