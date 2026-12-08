//! Cursor motion owns byte/line decisions; folding and viewport services retain their owner.
use super::{Position, cursor};
use core::{ffi::c_void, ptr};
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
 if flags&2!=0&&*super::retired::p_sol()==0{crate::input::edit::lifecycle::advance(reovim_state::typed_refs::WindowRef::from_raw_unchecked(window().cast()),*window().add(crate::input::edit::movement::WANT_OFFSET).cast::<i32>());}else{
  (*cursor()).col=0;(*cursor()).extra=0;
  if flags&3!=0{let mut p=super::arrow::current_line();while matches!(*p,b' '|b'\t')&&!(flags&4!=0&&*p.add(1)==0){(*cursor()).col+=1;p=p.add(1);}}
  *window().add(crate::input::edit::movement::SET_WANT_OFFSET).cast::<bool>()=true;
 }adjust_skip();
});
motion!(safe reovim_oneright,()->i32,_h,{
 if super::lifecycle::virtual_active(reovim_state::typed_refs::WindowRef::from_raw_unchecked(window().cast())){
  let saved= *cursor();let p=super::lifecycle::cursor_text();let width=if *p!=9&&crate::unicode::reovim_isprint(crate::utf8::reovim_utf_ptr2char(p),crate::value::expression::text::chartab()){crate::value::expression::text::reovim_ptr2cells(p)}else{1};
  crate::input::edit::lifecycle::advance(reovim_state::typed_refs::WindowRef::from_raw_unchecked(window().cast()),crate::input::edit::lifecycle::visual_column()+width);*window().add(crate::input::edit::movement::SET_WANT_OFFSET).cast::<bool>()=true;
  return i32::from(saved.col!=(*cursor()).col||saved.extra!=(*cursor()).extra);
 }
 // Resolve the window and viewport once: the per-step stores below would otherwise force the host chains to be reloaded.
 let win=window();
 let p=super::lifecycle::cursor_text();if *p==0{return 0;}let length=crate::grapheme::reovim_utfc_ptr2len(p,crate::value::mbyte::retired::utf_composinglike);
 if *p.add(length as usize)==0&&virtual_flags(win.cast())&ONEMORE==0{return 0;}
 (*cursor()).col+=length;*win.add(crate::input::edit::movement::SET_WANT_OFFSET).cast::<bool>()=true;crate::cursor::viewport::reovim_adjust_skipcol();1
});
motion!(safe reovim_oneleft,()->i32,_h,{
 if super::lifecycle::virtual_active(reovim_state::typed_refs::WindowRef::from_raw_unchecked(window().cast())){
  let v=crate::input::edit::lifecycle::visual_column();if v==0{return 0;}let mut width=1;
  loop{crate::input::edit::lifecycle::advance(reovim_state::typed_refs::WindowRef::from_raw_unchecked(window().cast()),v-width);if crate::input::edit::lifecycle::visual_column()<v{break;}width+=1;}
  if (*cursor()).extra==1{let p=super::lifecycle::cursor_text();if *p!=9&&crate::unicode::reovim_isprint(crate::utf8::reovim_utf_ptr2char(p),crate::value::expression::text::chartab())&&crate::value::expression::text::reovim_ptr2cells(p)>1{(*cursor()).extra=0;}}
  *window().add(crate::input::edit::movement::SET_WANT_OFFSET).cast::<bool>()=true;adjust_skip();return 1;
 }
 if (*cursor()).col==0{return 0;}
 // Resolve the viewport once: the per-step stores below would otherwise force the host chain to be reloaded.
*window().add(crate::input::edit::movement::SET_WANT_OFFSET).cast::<bool>()=true;(*cursor()).col-=1;if (*cursor()).col>0||(*cursor()).extra>1{super::lifecycle::adjust_cursor();}crate::cursor::viewport::reovim_adjust_skipcol();1
});
motion!(reovim_cursor_up_inner,(win:*mut c_void,count:i32,skip_conceal:bool)->(),_h,{
 let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win);
 let mut n=count;let mut line=(*win_ref.field(reovim_state::typed_refs::win::CURSOR)).line;
 if n>=line{line=1;}else if concealed(win){
  fold(win,line,&mut line,ptr::null_mut());
  loop{let old=n;n-=1;if old==0{break;}line-=1;if line<=1{break;}n+=i32::from(skip_conceal&&conceal_line(win,line-1,true));
   if n>0||!(*crate::input::state::state_hf::mode()&16!=0||*crate::startup::globals_retired::fdo_flags.get().cast_const().cast::<u32>()&ALL_FOLDS!=0){fold(win,line,&mut line,ptr::null_mut());}
  }line=line.max(1);
 }else{line-=n;}(*win_ref.field(reovim_state::typed_refs::win::CURSOR)).line=line;
});
motion!(safe reovim_cursor_up,(count:i32,update:bool)->i32,h,{
 if count>0&&(*cursor()).line<=1{return 0;}reovim_cursor_up_inner(window().cast(),count,false);
 crate::input::edit::lifecycle::advance(reovim_state::typed_refs::WindowRef::from_raw_unchecked(window().cast()),*window().add(crate::input::edit::movement::WANT_OFFSET).cast::<i32>());if update{update_top(window().cast());}1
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
let mut line=(*cursor()).line;
 fold_window(reovim_state::typed_refs::WindowRef::from_raw_unchecked(window().cast()),line,None,Some(&mut line),true);if count>0&&line>=buf_ref.read(reovim_state::typed_refs::buf::LINES){return 0;}
 reovim_cursor_down_inner(window().cast(),count,false);crate::input::edit::lifecycle::advance(win_ref,*window().add(crate::input::edit::movement::WANT_OFFSET).cast::<i32>());if update{update_top(window().cast());}1
});

pub(crate) use crate::cursor::viewport::reovim_adjust_skipcol as adjust_skip;
pub(crate) use crate::cursor::viewport::scroll::reovim_update_topline as update_top;
