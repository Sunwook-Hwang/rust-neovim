//! Retired `plines.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its entry
//! points and the `reovim_plines_host` table live here. Every scalar host field is the
//! value of the original C initializer on the build target (checked by
//! `tests/display_retired_plines_move_verify.py`).
#![allow(non_upper_case_globals)]
use super::*;
use core::ffi::c_void;
use reovim_base::cstr_arg::CStrArg;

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
 #[unsafe(export_name = $c)] pub extern "C" fn $name($($arg:$ty),*)->$ret{
     $body
 }
}}
type Window = *mut c_void;
/// The live window a C entry point is called with.
#[inline]
fn window<'a>(w: Window) -> LiveWindow<'a> {
    LiveWindow::from_raw(w).expect("live window pointer")
}
entry!("win_chartabsize",entry_win_chartabsize,(w:Window,p:CStrArg<'_>,col:i32)->i32,chartabsize(window(w),p.text().to_bytes(),col));
entry!("linetabsize",entry_linetabsize,(w:Window,n:i32)->i32,linetabsize(window(w),n));
entry!("linetabsize_col",entry_linetabsize_col,(col:i32,text:CStrArg<'_>)->i32,linetabsize_col(col,text.text()));
entry!("linetabsize_eol",entry_linetabsize_eol,(w:Window,n:i32)->i32,linetabsize_eol(window(w),n));
entry!("charsize_nowrap",entry_charsize_nowrap,(b:*mut c_void,cur:CStrArg<'_>,use_tab:bool,col:i32,ch:i32)->i32,
    charsize_nowrap(LiveBuffer::from_raw(b).expect("live buffer pointer"),cur.text().to_bytes(),use_tab,col,ch));
entry!("getvcol",entry_getvcol,(w:Window,pos:&mut Position,start:Option<&mut i32>,cursor:Option<&mut i32>,end:Option<&mut i32>)->(),
    vcol(window(w),pos,start,cursor,end));
entry!("getvcol_nolist",entry_getvcol_nolist,(pos:&mut Position)->i32,getvcol_nolist(pos));
entry!("getvvcol",entry_getvvcol,(w:Window,pos:&mut Position,start:Option<&mut i32>,cursor:Option<&mut i32>,end:Option<&mut i32>)->(),
    vvcol(window(w),pos,start,cursor,end));
entry!("getvcols",entry_getvcols,(w:Window,p1:&mut Position,p2:&mut Position,left:&mut i32,right:&mut i32)->(),{
    (*left,*right)=vcols(window(w),p1,p2);
});
entry!("win_may_fill",entry_win_may_fill,(w:Window)->bool,may_fill(window(w)));
entry!("win_get_fill",entry_win_get_fill,(w:Window,n:i32)->i32,fill(window(w),n));
entry!("plines_win",entry_plines_win,(w:Window,n:i32,limit:bool)->i32,plines_win(window(w),n,limit));
entry!("plines_win_nofill",entry_plines_win_nofill,(w:Window,n:i32,limit:bool)->i32,nofill(window(w),n,limit));
entry!("plines_win_nofold",entry_plines_win_nofold,(w:Window,n:i32)->i32,nofold_limited(window(w),n,None));
entry!("plines_win_col",entry_plines_win_col,(w:Window,n:i32,column:isize)->i32,plines_col(window(w),n,column));
entry!("plines_win_full",entry_plines_win_full,(w:Window,n:i32,next:Option<&mut i32>,folded:Option<&mut bool>,cache:bool,limit:bool)->i32,
    full(window(w),n,next,folded,cache,limit));
entry!("plines_m_win",entry_plines_m_win,(w:Window,first:i32,last:i32,max:i32)->i32,plines_range(window(w),first,last,max));
entry!("plines_m_win_fill",entry_plines_m_win_fill,(w:Window,first:i32,last:i32)->i32,plines_range_fill(window(w),first,last));
entry!("win_text_height",entry_win_text_height,(w:Window,start:i32,start_col:i64,end:&mut i32,end_col:&mut i64,fill:Option<&mut i64>,max:i64)->i64,{
    let measured=text_height(window(w),start,start_col,*end,*end_col,max);
    *end=measured.last_line;
    *end_col=measured.last_col;
    if let Some(fill)=fill {*fill=measured.fill;}
    measured.height
});
