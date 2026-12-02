//! Retired `plines.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its entry
//! points and the `reovim_plines_host` table live here. Every scalar host field is the
//! value of the original C initializer on the build target (checked by
//! `tests/display_retired_plines_move_verify.py`).
#![allow(non_upper_case_globals)]
use super::*;

pub(super) use crate::options::option_retired::c_get_showbreak_value as get_showbreak_value;
pub(super) use crate::upcalls_l4_display::{
    reovim_upcall_l4d_diff_check_fill as diff_check_fill,
    reovim_upcall_l4d_diffopt_filler as diffopt_filler,
};
pub(super) use crate::value::expression::text::retired::entry_vim_isprintc as vim_isprintc;
pub(super) use crate::value::indent::retired::entry_get_breakindent_win as get_breakindent_win;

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
pub static reovim_plines_native_callbacks: [Callback; 1] =
    [Callback(reovim_plines_native_fold as *const ())];

#[unsafe(no_mangle)]
pub static reovim_plines_host: Host = Host(0);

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
