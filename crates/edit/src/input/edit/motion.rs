//! Cursor motion owns byte/line decisions; folding and viewport services retain their owner.
use super::{Position, cursor};
use core::{ffi::c_void, ptr};
use reovim_base::window_cursor::{set_cursor_col, update_cursor};
/// All of the former `MotionHost` fields are constants or direct calls now; the type is kept as an
/// address token because `cursor/viewport/scroll.rs`, `value/marks.rs`, `value/window.rs` and
/// `signs.rs` still name `reovim_insert_motion_host` and pass it to the motion kernels.
/// `kOptVeFlagOnemore`.
pub(crate) const ONEMORE: u32 = 8;
/// `kOptFdoFlagAll`.
pub(crate) const ALL_FOLDS: u32 = 1;
/// `offsetof(win_T,w_buffer)`.
pub(crate) const WINDOW_BUFFER: usize = 8;
pub(crate) use crate::fold::reovim_fold_has as fold;
#[inline]
pub(crate) fn fold_window(
    window: reovim_state::typed_refs::WindowRef,
    line: i32,
    first: Option<&mut i32>,
    last: Option<&mut i32>,
    cache: bool,
) -> bool {
    // SAFETY: `window` is a valid `WindowRef`; `first`/`last` are valid optional output slots.
    unsafe {
        crate::fold::reovim_fold_has_window(
            window.as_ptr(),
            line,
            first.map_or(ptr::null_mut(), |p| p as *mut i32),
            last.map_or(ptr::null_mut(), |p| p as *mut i32),
            cache,
            ptr::null_mut(),
        )
    }
}
pub(crate) use crate::options::lifecycle::reovim_get_ve_flags as virtual_flags;
pub(crate) use crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line as conceal_line;
pub(crate) use reovim_display::decoration_lifecycle::reovim_win_lines_concealed as concealed;

pub(crate) fn window() -> *mut u8 {
    // SAFETY: Single-threaded editor runtime; `curwin` is a live global window pointer.
    unsafe { *crate::input::buffer::buffer_hf::current_window() as *mut u8 }
}
macro_rules! motion {
    (safe $name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$h:ident,$body:block)=>{
        pub fn $name($($arg:$typ),*)->$ret{
            // SAFETY: Single-threaded editor runtime; current window, buffer, and folding state are live.
            unsafe{$body}
        }
    };
    ($name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$h:ident,$body:block)=>{
        /// # Safety
        /// Native window, line storage and folding services obey their original motion contracts.
        pub unsafe fn $name($($arg:$typ),*)->$ret{
            // SAFETY: Caller upholds the enclosing unsafe fn and Native window motion contract.
            unsafe{$body}
        }
    };
}
motion!(safe reovim_beginline,(flags:i32)->(),_h,{
 use reovim_state::typed_refs::{WindowRef, win};
 let win_ref = WindowRef::from_raw_unchecked(window().cast());
 if flags&2!=0&&!reovim_base::option_values::STARTOFLINE.get(){crate::input::edit::lifecycle::advance(win_ref,win_ref.read(win::CURSWANT));}else{
  set_cursor_col(0);update_cursor(|pos| pos.extra = 0);
  if flags&3!=0{let mut p=super::arrow::current_line();while matches!(*p,b' '|b'\t')&&!(flags&4!=0&&*p.add(1)==0){update_cursor(|pos| pos.col += 1);p=p.add(1);}}
  win_ref.write(win::SET_CURSWANT, 1);
 }adjust_skip();
});
motion!(safe reovim_oneright,()->i32,_h,{
 use reovim_state::typed_refs::{WindowRef, win};
 let win_ref = WindowRef::from_raw_unchecked(window().cast());
 if super::lifecycle::virtual_active(win_ref){
  let saved= cursor();let p=super::lifecycle::cursor_text();let width=if *p!=9&&crate::unicode::reovim_isprint(crate::utf8::reovim_utf_ptr2char(p),crate::value::expression::text::chartab()){crate::value::expression::text::reovim_ptr2cells(p)}else{1};
  crate::input::edit::lifecycle::advance(win_ref,crate::input::edit::lifecycle::visual_column()+width);win_ref.write(win::SET_CURSWANT, 1);
  return i32::from(saved.col!=cursor().col||saved.extra!=cursor().extra);
 }
 let p=super::lifecycle::cursor_text();if *p==0{return 0;}let length=crate::grapheme::reovim_utfc_ptr2len(p,crate::value::mbyte::retired::utf_composinglike);
 if *p.add(length as usize)==0&&virtual_flags(win_ref.as_ptr())&ONEMORE==0{return 0;}
 update_cursor(|pos| pos.col += length);win_ref.write(win::SET_CURSWANT, 1);crate::cursor::viewport::reovim_adjust_skipcol();1
});
motion!(safe reovim_oneleft,()->i32,_h,{
 use reovim_state::typed_refs::{WindowRef, win};
 let win_ref = WindowRef::from_raw_unchecked(window().cast());
 if super::lifecycle::virtual_active(win_ref){
  let v=crate::input::edit::lifecycle::visual_column();if v==0{return 0;}let mut width=1;
  loop{crate::input::edit::lifecycle::advance(win_ref,v-width);if crate::input::edit::lifecycle::visual_column()<v{break;}width+=1;}
  if cursor().extra==1{let p=super::lifecycle::cursor_text();if *p!=9&&crate::unicode::reovim_isprint(crate::utf8::reovim_utf_ptr2char(p),crate::value::expression::text::chartab())&&crate::value::expression::text::reovim_ptr2cells(p)>1{update_cursor(|pos| pos.extra = 0);}}
  win_ref.write(win::SET_CURSWANT, 1);adjust_skip();return 1;
 }
 if cursor().col==0{return 0;}
 win_ref.write(win::SET_CURSWANT, 1);update_cursor(|pos| pos.col -= 1);if cursor().col>0||cursor().extra>1{super::lifecycle::adjust_cursor();}crate::cursor::viewport::reovim_adjust_skipcol();1
});
motion!(reovim_cursor_up_inner,(win:*mut c_void,count:i32,skip_conceal:bool)->(),_h,{
 let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win);
 let mut n=count;let mut line=(*win_ref.field(reovim_state::typed_refs::win::CURSOR)).line;
 if n>=line{line=1;}else if concealed(win){
  fold(win,line,&mut line,ptr::null_mut());
  loop{let old=n;n-=1;if old==0{break;}line-=1;if line<=1{break;}n+=i32::from(skip_conceal&&conceal_line(win,line-1,true));
   if n>0||!(*crate::input::state::state_hf::mode()&16!=0||reovim_base::editor_globals::FDO_FLAGS.get()&ALL_FOLDS!=0){fold(win,line,&mut line,ptr::null_mut());}
  }line=line.max(1);
 }else{line-=n;}(*win_ref.field(reovim_state::typed_refs::win::CURSOR)).line=line;
});
motion!(safe reovim_cursor_up,(count:i32,update:bool)->i32,h,{
 use reovim_state::typed_refs::{WindowRef, win};
 if count>0&&cursor().line<=1{return 0;}reovim_cursor_up_inner(window().cast(),count,false);
 let win_ref = WindowRef::from_raw_unchecked(window().cast());
 crate::input::edit::lifecycle::advance(win_ref,win_ref.read(win::CURSWANT));if update{update_top(window().cast());}1
});
motion!(reovim_cursor_down_inner,(win:*mut c_void,count:i32,skip_conceal:bool)->(),_h,{
 let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win);
 let buf_ref = reovim_state::typed_refs::BufferRef::from_raw_unchecked(win_ref.read(reovim_state::typed_refs::win::BUFFER));
 let mut n=count;let mut line=(*win_ref.field(reovim_state::typed_refs::win::CURSOR)).line;let lines=buf_ref.read(reovim_state::typed_refs::buf::LINES);
 if line+n>=lines{line=lines;}else if concealed(win){
  loop{let old=n;n-=1;if old==0{break;}let mut last=0;if fold_window(reovim_state::typed_refs::WindowRef::from_raw_unchecked(win),line,None,Some(&mut last),true){line=last+1;}else{line+=1;}
 if line>=lines{break;}n+=i32::from(skip_conceal&&conceal_line(win,line-1,true));}line=line.min(lines);
 }else{line+=n;}(*win_ref.field(reovim_state::typed_refs::win::CURSOR)).line=line;
});
motion!(safe reovim_cursor_down,(count:i32,update:bool)->i32,h,{
let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window().cast());
let buf_ref = reovim_state::typed_refs::BufferRef::from_raw_unchecked(win_ref.read(reovim_state::typed_refs::win::BUFFER));
let mut line=cursor().line;
 fold_window(reovim_state::typed_refs::WindowRef::from_raw_unchecked(window().cast()),line,None,Some(&mut line),true);if count>0&&line>=buf_ref.read(reovim_state::typed_refs::buf::LINES){return 0;}
 reovim_cursor_down_inner(window().cast(),count,false);crate::input::edit::lifecycle::advance(win_ref,win_ref.read(reovim_state::typed_refs::win::CURSWANT));if update{update_top(window().cast());}1
});

pub(crate) use crate::cursor::viewport::reovim_adjust_skipcol as adjust_skip;
pub(crate) use crate::cursor::viewport::scroll::reovim_update_topline as update_top;
