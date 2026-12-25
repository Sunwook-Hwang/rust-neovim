//! Retired `plines.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its entry
//! points and the `reovim_plines_host` table live here. Every scalar host field is the
//! value of the original C initializer on the build target (checked by
//! `tests/display_retired_plines_move_verify.py`).
#![allow(non_upper_case_globals)]
use super::*;

pub(super) use crate::value::expression::text::retired::vim_isprintc;
pub(super) use crate::value::indent::retired::entry_get_breakindent_win as get_breakindent_win;
pub(super) use reovim_display::diff::retired::{
    diff_check_fill, diff_fill_between, diffopt_filler,
};

/// Port of the static `reovim_plines_fold` callback: `hasFoldingWin(w, n, first, last,
/// cache, NULL)`. The other static callbacks of `plines.c` only forwarded to a C
/// function of the same type; their fields now name that function.
use has_fold as reovim_plines_native_fold;

/// The ported static callback, for the retirement test.
#[repr(transparent)]
pub struct Callback(*const ());
// SAFETY: function addresses are immutable.
unsafe impl Sync for Callback {}
pub static reovim_plines_native_callbacks: [Callback; 1] =
    [Callback(reovim_plines_native_fold as *const ())];

// C entry points of the retired file.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `plines.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{
     // SAFETY: Caller upholds the C entry-point contract of the retired `plines.c`.
     unsafe{$body}
 }
}}
type Window = *mut c_void;
/// The live window a C entry point is called with.
///
/// # Safety
/// `w` points at a live window.
#[inline]
unsafe fn window<'a>(w: Window) -> LiveWindow<'a> {
    // SAFETY: the caller gives a live window.
    unsafe { LiveWindow::from_raw(w) }.expect("live window pointer")
}
entry!("win_chartabsize",entry_win_chartabsize,(w:Window,p:*mut u8,col:i32)->i32,chartabsize(window(w),p,col));
entry!("linetabsize_col",entry_linetabsize_col,(col:i32,s:*mut u8)->i32,linetabsize_col(col,s));
entry!("linetabsize",entry_linetabsize,(w:Window,n:i32)->i32,linetabsize(window(w),n));
entry!("linetabsize_eol",entry_linetabsize_eol,(w:Window,n:i32)->i32,linetabsize_eol(window(w),n));
// `CSType`: kCharsizeRegular = 0, kCharsizeFast = 1.
entry!("init_charsize_arg",entry_init_charsize_arg,(ctx:*mut Context,w:Window,n:i32,line:*mut u8)->i32,
    i32::from(init(&mut *ctx,window(w),n,line)));
entry!("charsize_regular",entry_charsize_regular,(ctx:*mut Context,cur:*const u8,col:i32,ch:i32)->CharSize,
    size(&mut *ctx,false,cur,col,ch));
entry!("charsize_fast",entry_charsize_fast,(ctx:*mut Context,cur:*const u8,col:i32,ch:i32)->CharSize,
    size(&mut *ctx,true,cur,col,ch));
entry!("charsize_nowrap",entry_charsize_nowrap,(b:*mut c_void,cur:*const u8,use_tab:bool,col:i32,ch:i32)->i32,
    charsize_nowrap(LiveBuffer::from_raw(b).expect("live buffer pointer"),cur,use_tab,col,ch));
entry!("linesize_regular",entry_linesize_regular,(ctx:*mut Context,col:i32,len:i32)->i32,linesize(&mut *ctx,false,col,len));
entry!("linesize_fast",entry_linesize_fast,(ctx:*const Context,col:i32,len:i32)->i32,
    linesize(&mut *ctx.cast_mut(),true,col,len));
entry!("getvcol",entry_getvcol,(w:Window,pos:*mut Position,start:*mut i32,cursor:*mut i32,end:*mut i32)->(),
    vcol(window(w),&mut *pos,start.as_mut(),cursor.as_mut(),end.as_mut()));
entry!("getvcol_nolist",entry_getvcol_nolist,(pos:*mut Position)->i32,getvcol_nolist(&mut *pos));
entry!("getvvcol",entry_getvvcol,(w:Window,pos:*mut Position,start:*mut i32,cursor:*mut i32,end:*mut i32)->(),
    vvcol(window(w),&mut *pos,start.as_mut(),cursor.as_mut(),end.as_mut()));
entry!("getvcols",entry_getvcols,(w:Window,p1:*mut Position,p2:*mut Position,left:*mut i32,right:*mut i32)->(),{
    (*left,*right)=vcols(window(w),&mut *p1,&mut *p2);
});
entry!("win_may_fill",entry_win_may_fill,(w:Window)->bool,may_fill(window(w)));
entry!("win_get_fill",entry_win_get_fill,(w:Window,n:i32)->i32,fill(window(w),n));
entry!("plines_win",entry_plines_win,(w:Window,n:i32,limit:bool)->i32,plines_win(window(w),n,limit));
entry!("plines_win_nofill",entry_plines_win_nofill,(w:Window,n:i32,limit:bool)->i32,nofill(window(w),n,limit));
entry!("plines_win_nofold",entry_plines_win_nofold,(w:Window,n:i32)->i32,nofold_limited(window(w),n,None));
entry!("plines_win_col",entry_plines_win_col,(w:Window,n:i32,column:isize)->i32,plines_col(window(w),n,column));
entry!("plines_win_full",entry_plines_win_full,(w:Window,n:i32,next:*mut i32,folded:*mut bool,cache:bool,limit:bool)->i32,
    full(window(w),n,next.as_mut(),folded.as_mut(),cache,limit));
entry!("plines_m_win",entry_plines_m_win,(w:Window,first:i32,last:i32,max:i32)->i32,plines_range(window(w),first,last,max));
entry!("plines_m_win_fill",entry_plines_m_win_fill,(w:Window,first:i32,last:i32)->i32,plines_range_fill(window(w),first,last));
entry!("win_text_height",entry_win_text_height,(w:Window,start:i32,start_col:i64,end:*mut i32,end_col:*mut i64,fill:*mut i64,max:i64)->i64,{
    let measured=text_height(window(w),start,start_col,*end,*end_col,max);
    *end=measured.last_line;
    *end_col=measured.last_col;
    if let Some(fill)=fill.as_mut() {*fill=measured.fill;}
    measured.height
});
