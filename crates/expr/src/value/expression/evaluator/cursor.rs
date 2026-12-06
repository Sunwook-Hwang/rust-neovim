//! Position builtin state handling uses Rust position conversion directly.
use super::*;
/// `offsetof(win_T, w_cursor / w_curswant / w_set_curswant / w_virtcol / w_valid)`.
const WIN_CURSOR_OFFSETS: [usize; 5] = [136, 148, 152, 596, 540];
/// `offsetof(tabpage_T, tp_firstwin)`, `offsetof(win_T, w_next)`.
const TAB_WIN_LIST_OFFSETS: [usize; 2] = [40, 112];
/// `VALID_VIRTCOL` bit of `win_T.w_valid` (formerly `CursorHost::virtual_valid`).
const VALID_VIRTCOL: i32 = 4;
/// `offsetof(buf_T, b_visual_mode_eval)` (formerly `CursorHost::visual_mode`).
const BUFFER_VISUAL_MODE_EVAL: usize = 1456;
use crate::value::window::{BUF_NUMBER, WIN_DIFF};
macro_rules! cursor{
 ($name:ident,$symbol:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
  unsafe fn $name($($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Native window layouts, values and mutable cursor state obey builtin contracts.
  pub unsafe extern "C" fn $symbol($($arg:$ty),*)->$ret{unsafe{$name($($arg),*)}}
 };
}
unsafe fn field<T>(w: *mut u8, i: usize) -> *mut T {
    // SAFETY: `w` is a valid `win_T*` and `i < WIN_CURSOR_OFFSETS.len()`.
    unsafe { w.add(WIN_CURSOR_OFFSETS[i]).cast() }
}
#[inline(always)]
fn position() -> *const position::PositionHost {
    &raw const funcs_retired::native::reovim_position_host
}
#[inline(always)]
fn current() -> *const *mut u8 {
    funcs_retired::native::curwin.get().cast_const().cast()
}
#[inline(always)]
fn current_buffer() -> *const *mut c_void {
    funcs_retired::native::curbuf.get().cast_const().cast()
}
#[inline(always)]
fn split_keep() -> *const *const u8 {
    funcs_retired::native::p_spk.get().cast_const().cast()
}
#[inline(always)]
fn skip_top() -> *mut bool {
    funcs_retired::native::skip_update_topline.get().cast()
}
#[inline(always)]
fn current_tab() -> *const *mut c_void {
    funcs_retired::native::curtab.get().cast_const().cast()
}
#[inline(always)]
fn first_window() -> *const *mut u8 {
    funcs_retired::native::firstwin.get().cast_const().cast()
}
#[inline]
pub(crate) unsafe fn update_wanted() {
    // SAFETY: Main-thread cursor state update via L5 upcall.
    unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_update_curswant() }
}
#[inline]
pub(crate) unsafe fn check_cursor(a0: *mut c_void) {
    // SAFETY: Caller passes a valid `win_T*`.
    unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(a0) }
}
#[inline]
pub(crate) unsafe fn chartab_size(a0: *mut u8, a1: *mut u8, a2: i32) -> i32 {
    // SAFETY: Caller obeys L5 plines win_chartabsize ABI contract.
    unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_win_chartabsize(a0.cast(), a1, a2) }
}
#[inline]
pub(crate) unsafe fn find_tab(a0: i32) -> *mut u8 {
    // SAFETY: Main-thread tabpage lookup via window host.
    unsafe { crate::value::window::reovim_find_tabpage(a0).cast() }
}
cursor!(getpos_both,reovim_getpos_both,(args:*mut Value,ret:*mut Value,current_only:bool,charcol:bool)->(),{
 unsafe{
  let mut fp=ptr::null_mut();let mut pos=core::mem::MaybeUninit::<Position>::uninit();let mut window=*current();let mut number=-1;
  if current_only{if (*args).kind!=UNKNOWN{window=funcs_retired::native::find_win_by_nr_or_id(args);if !window.is_null(){fp=field::<Position>(window,0);}}else{fp=field::<Position>(*current(),0);}
   if !fp.is_null() && charcol{ptr::copy_nonoverlapping(fp,pos.as_mut_ptr(),1);let buffer=*window.add(position::OFFSETS[0]).cast::<*mut c_void>();(*pos.as_mut_ptr()).column=parser::reovim_buf_byteidx_to_charidx(buffer,(*fp).line,(*fp).column);fp=pos.as_mut_ptr();}}
  else{fp=position::reovim_var2fpos(position(),args,true,&mut number,charcol,*current());}
  let list=crate::value::reovim_tv_list_alloc_ret(ret,4+isize::from(current_only));crate::value::reovim_tv_list_append_number(list,if number!=-1{i64::from(number)}else{0});
  crate::value::reovim_tv_list_append_number(list,if fp.is_null(){0}else{i64::from((*fp).line)});crate::value::reovim_tv_list_append_number(list,if fp.is_null(){0}else{i64::from(if (*fp).column==i32::MAX{i32::MAX}else{(*fp).column+1})});crate::value::reovim_tv_list_append_number(list,if fp.is_null(){0}else{i64::from((*fp).added)});
  if current_only{let cw=*current();let saved_set=*field::<bool>(cw,2);let saved_wanted=*field::<i32>(cw,1);let saved_virtual=*field::<i32>(cw,3);if window==*current(){update_wanted();}
   crate::value::reovim_tv_list_append_number(list,if window.is_null(){0}else{let wanted=*field::<i32>(window,1);i64::from(if wanted==i32::MAX{wanted}else{wanted+1})});
   if window==*current() && saved_set{let cw=*current();*field::<bool>(cw,2)=saved_set;*field::<i32>(cw,1)=saved_wanted;*field::<i32>(cw,3)=saved_virtual;*field::<i32>(cw,4)&=!VALID_VIRTCOL;}
  }
 }
});
cursor!(set_position,reovim_set_position,(args:*mut Value,ret:*mut Value,charpos:bool)->(),{
 unsafe{
  let mut wanted=-1;(*ret).data.number= -1;let mut buf=[0u8;65];let name=crate::value::reovim_tv_get_string_buf_chk(args,buf.as_mut_ptr());if name.is_null(){return;}
  let mut pos=core::mem::MaybeUninit::<Position>::uninit();let mut number=0;if reovim_list2fpos(args.add(1),pos.as_mut_ptr(),&mut number,&mut wanted,charpos)!=1{return;}let mut pos=pos.assume_init();if pos.column!=i32::MAX{pos.column-=1;if pos.column<0{pos.column=0;}}
  if *name==b'.' && *name.add(1)==0{let cw=*current();field::<Position>(cw,0).write(pos);if wanted>=0{*field::<i32>(*current(),1)=wanted-1;*field::<bool>(*current(),2)=false;}check_cursor((*current()).cast());(*ret).data.number=0;}
  else if *name==b'\'' && *name.add(1)!=0 && *name.add(2)==0{if cursor_funcs_retired::reovim_cursor_set_mark(i32::from(*name.add(1)),&mut pos,number)==1{(*ret).data.number=0;}}
  else{(crate::value::typval_retired::reovim_value_message)(c"E474: Invalid argument".as_ptr().cast());}
 }
});
// SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
cursor!(f_getcharpos,reovim_f_getcharpos,(args:*mut Value,ret:*mut Value)->(),{unsafe{getpos_both(args,ret,false,true)}});
// SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
cursor!(f_getcurpos,reovim_f_getcurpos,(args:*mut Value,ret:*mut Value)->(),{unsafe{getpos_both(args,ret,true,false)}});
// SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
cursor!(f_getcursorcharpos,reovim_f_getcursorcharpos,(args:*mut Value,ret:*mut Value)->(),{unsafe{getpos_both(args,ret,true,true)}});
// SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
cursor!(f_getpos,reovim_f_getpos,(args:*mut Value,ret:*mut Value)->(),{unsafe{getpos_both(args,ret,false,false)}});
// SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
cursor!(f_setcharpos,reovim_f_setcharpos,(args:*mut Value,ret:*mut Value)->(),{unsafe{set_position(args,ret,true)}});
// SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
cursor!(f_setpos,reovim_f_setpos,(args:*mut Value,ret:*mut Value)->(),{unsafe{set_position(args,ret,false)}});

cursor!(set_cursorpos,reovim_set_cursorpos,(args:*mut Value,ret:*mut Value,charcol:bool)->(),{
 unsafe{
  let mut added=0;let mut set_wanted=true;(*ret).data.number= -1;let mut line;let mut column;
  if (*args).kind==LIST{let mut pos=core::mem::MaybeUninit::<Position>::uninit();let mut wanted=-1;if reovim_list2fpos(args,pos.as_mut_ptr(),ptr::null_mut(),&mut wanted,charcol)==0{(crate::value::typval_retired::reovim_value_message)(c"E474: Invalid argument".as_ptr().cast());return;}let pos=pos.assume_init();line=pos.line;column=pos.column;added=pos.added;if wanted>=0{*field::<i32>(*current(),1)=wanted-1;set_wanted=false;}}
  else if matches!((*args).kind,NUMBER|STRING) && matches!((*args.add(1)).kind,NUMBER|STRING){line=crate::value::expression::reovim_tv_get_lnum(args);if line<0{let mut buf=[0u8;65];let p=crate::value::reovim_tv_get_string_buf_chk(args,buf.as_mut_ptr());(crate::value::typval_retired::reovim_value_string_error)(c"E475: Invalid argument: %s".as_ptr().cast(),if p.is_null(){crate::value::host::empty()}else{p});}else if line==0{line=(*field::<Position>(*current(),0)).line;}
   column=crate::value::reovim_tv_get_number_chk(args.add(1),ptr::null_mut()) as i32;if charcol{column=parser::reovim_buf_charidx_to_byteidx(*current_buffer(),line,column)+1;}
if (*args.add(2)).kind!=UNKNOWN{added=crate::value::reovim_tv_get_number_chk(args.add(2),ptr::null_mut()) as i32;}}
  else{(crate::value::typval_retired::reovim_value_message)(c"E474: Invalid argument".as_ptr().cast());return;}
  if line<0 || column<0 || added<0{return;}
if line>0{(*field::<Position>(*current(),0)).line=line;}
if column!=i32::MAX{column-=1;if column<0{column=0;}}
  (*field::<Position>(*current(),0)).column=column;(*field::<Position>(*current(),0)).added=added;check_cursor((*current()).cast());funcs_retired::native::mb_adjust_cursor();*field::<bool>(*current(),2)=set_wanted;(*ret).data.number=0;
 }
});
// SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
cursor!(f_cursor,reovim_f_cursor,(args:*mut Value,ret:*mut Value)->(),{unsafe{set_cursorpos(args,ret,false)}});
// SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
cursor!(f_setcursorcharpos,reovim_f_setcursorcharpos,(args:*mut Value,ret:*mut Value)->(),{unsafe{set_cursorpos(args,ret,true)}});

cursor!(get_col,reovim_get_col,(args:*mut Value,ret:*mut Value,charcol:bool)->(),{
 unsafe{
  if crate::value::expression::reovim_tv_check_for_string_or_list_arg(args,0)==0 || ((*args.add(1)).kind!=UNKNOWN && crate::value::expression::reovim_tv_check_for_number_arg(args,1)==0){return;}
  let mut window=*current();if (*args.add(1)).kind!=UNKNOWN{let mut tab=ptr::null_mut();window=funcs_retired::native::win_id2wp_tp(crate::value::reovim_tv_get_number_chk(args.add(1),ptr::null_mut()) as i32,&mut tab);if window.is_null() || tab.is_null(){return;}check_cursor(window.cast());}
  let buffer=*window.add(position::OFFSETS[0]).cast::<*mut u8>();let mut col=0;let mut number=*buffer.add(BUF_NUMBER).cast::<i32>();let fp=position::reovim_var2fpos(position(),args,false,&mut number,charcol,window);
  if !fp.is_null() && number==*buffer.add(BUF_NUMBER).cast::<i32>(){if (*fp).column==i32::MAX{if (*fp).line<=*buffer.add(position::OFFSETS[4]).cast::<i32>(){col=crate::storage::memline::native::ml_get_buf_len(buffer.cast(),(*fp).line)+1;}else{col=i32::MAX;}}
   else{col=(*fp).column+1;if funcs_retired::native::virtual_active(window.cast()) && fp==field::<Position>(window,0){let cursor=field::<Position>(window,0);let text=crate::storage::memline::native::ml_get_buf(buffer.cast(),(*cursor).line).offset((*cursor).column as isize);if (*cursor).added >= chartab_size(window,text,*field::<i32>(window,3)-(*cursor).added)&& *text!=0{let length=funcs_retired::native::utfc_ptr2len(text);if *text.offset(length as isize)==0{col+=length;}}}}
  }(*ret).data.number=i64::from(col);
 }
});
cursor!(get_optional_window,reovim_get_optional_window,(args:*mut Value,index:i32)->*mut u8,{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{let arg=args.offset(index as isize);if (*arg).kind==UNKNOWN{return *current();}let window=funcs_retired::native::find_win_by_nr_or_id(arg);if window.is_null(){(crate::value::typval_retired::reovim_value_message)(c"E957: Invalid window number".as_ptr().cast());return ptr::null_mut();}window}
});

cursor!(f_line,reovim_f_line,(args:*mut Value,ret:*mut Value)->(),{
 unsafe{
  let mut number=0;let mut fp=ptr::null_mut();if (*args.add(1)).kind!=UNKNOWN{let id=crate::value::reovim_tv_get_number_chk(args.add(1),ptr::null_mut()) as i32;let mut tab=ptr::null_mut();let window=funcs_retired::native::win_id2wp_tp(id,&mut tab);if !window.is_null() && !tab.is_null(){if **split_keep()!=b'c' || (*window.add(WIN_DIFF).cast::<i32>()!=0 && *(*current()).add(WIN_DIFF).cast::<i32>()!=0){*skip_top()=true;}check_cursor(window.cast());fp=position::reovim_var2fpos(position(),args,true,&mut number,false,window);*skip_top()=false;}}
  else{fp=position::reovim_var2fpos(position(),args,true,&mut number,false,*current());}(*ret).data.number=if fp.is_null(){0}else{i64::from((*fp).line)};
 }
});
cursor!(f_line2byte,reovim_f_line2byte,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{let line=crate::value::expression::reovim_tv_get_lnum(args);let buffer=(*current_buffer()).cast::<u8>();(*ret).data.number=if line<1 || line>*buffer.add(position::OFFSETS[4]).cast::<i32>()+1{-1}else{i64::from(funcs_retired::native::ml_find_line_or_offset(buffer.cast(),line,ptr::null_mut(),false))};if (*ret).data.number>=0{(*ret).data.number+=1;}}
});
cursor!(f_byte2line,reovim_f_byte2line,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{let mut offset=(crate::value::reovim_tv_get_number_chk(args,ptr::null_mut()) as i32).wrapping_sub(1);(*ret).data.number=if offset<0{-1}else{i64::from(funcs_retired::native::ml_find_line_or_offset(*current_buffer(),0,&mut offset,false))};}
});
// SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
cursor!(f_charcol,reovim_f_charcol,(args:*mut Value,ret:*mut Value)->(),{unsafe{get_col(args,ret,true)}});
// SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
cursor!(f_col,reovim_f_col,(args:*mut Value,ret:*mut Value)->(),{unsafe{get_col(args,ret,false)}});

unsafe fn blank_line(line: i32) -> bool {
    // SAFETY: `line` is within the current buffer's line range.
    unsafe {
        let mut p = crate::storage::memline::native::ml_get_buf(*current_buffer(), line);
        while matches!(*p, b' ' | b'\t') {
            p = p.add(1);
        }
        *p == 0
    }
}
cursor!(f_nextnonblank,reovim_f_nextnonblank,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{let mut line=crate::value::expression::reovim_tv_get_lnum(args);loop{let count=*(*current_buffer()).cast::<u8>().add(position::OFFSETS[4]).cast::<i32>();if line<0 || line>count{line=0;break;}
if !blank_line(line){break;}line+=1;}(*ret).data.number=i64::from(line);}
});
cursor!(f_prevnonblank,reovim_f_prevnonblank,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{let mut line=crate::value::expression::reovim_tv_get_lnum(args);if line<1 || line>*(*current_buffer()).cast::<u8>().add(position::OFFSETS[4]).cast::<i32>(){line=0;}else{while line>=1 && blank_line(line){line-=1;}}(*ret).data.number=i64::from(line);}
});
cursor!(f_gettagstack,reovim_f_gettagstack,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{let mut window=*current();crate::value::reovim_tv_dict_alloc_ret(ret);if (*args).kind!=UNKNOWN{window=funcs_retired::native::find_win_by_nr_or_id(args);if window.is_null(){return;}}funcs_retired::native::get_tagstack(window.cast(),(*ret).data.dict.cast());}
});
cursor!(f_settagstack,reovim_f_settagstack,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{let mut action=b'r';(*ret).data.number= -1;let window=funcs_retired::native::find_win_by_nr_or_id(args);if window.is_null(){return;}
if crate::value::expression::reovim_tv_check_for_dict_arg(args,1)==0{return;}let d=(*args.add(1)).data.dict;if d.is_null(){return;}
  if (*args.add(2)).kind!=UNKNOWN{if crate::value::expression::reovim_tv_check_for_string_arg(args,2)==0{return;}let mut buf=[0u8;65];let text=crate::value::reovim_tv_get_string_buf_chk(args.add(2),buf.as_mut_ptr());if text.is_null(){return;}
if matches!(*text,b'r'|b'a'|b't') && *text.add(1)==0{action= *text;}else{(crate::value::typval_retired::reovim_value_string_error)(c"E962: Invalid action: '%s'".as_ptr().cast(),text);return;}}
  if funcs_retired::native::set_tagstack(window.cast(),d.cast(),i32::from(action))==1{(*ret).data.number=0;}
 }
});
cursor!(f_tabpagebuflist,reovim_f_tabpagebuflist,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{let mut window=ptr::null_mut();if (*args).kind==UNKNOWN{window= *first_window();}else{let tab=find_tab(crate::value::reovim_tv_get_number_chk(args,ptr::null_mut()) as i32);if !tab.is_null(){window=if tab.cast::<c_void>()==*current_tab(){*first_window()}else{*tab.add(TAB_WIN_LIST_OFFSETS[0]).cast::<*mut u8>()};}}
  if !window.is_null(){crate::value::reovim_tv_list_alloc_ret(ret,-3);while !window.is_null(){let buffer=*window.add(position::OFFSETS[0]).cast::<*mut u8>();crate::value::reovim_tv_list_append_number((*ret).data.list,i64::from(*buffer.add(BUF_NUMBER).cast::<i32>()));window= *window.add(TAB_WIN_LIST_OFFSETS[1]).cast::<*mut u8>();}}
 }
});
cursor!(f_visualmode,reovim_f_visualmode,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{let mode=*(*current_buffer()).cast::<u8>().add(BUFFER_VISUAL_MODE_EVAL).cast::<i32>();let buf=[mode as u8,0];(*ret).kind=STRING;let size=garray::string_len(buf.as_ptr())+1;let text=crate::allocation::xmalloc(size).cast::<u8>();ptr::copy_nonoverlapping(buf.as_ptr(),text,size);(*ret).data.string=text;if crate::value::expression::reovim_non_zero_arg(args){*(*current_buffer()).cast::<u8>().add(BUFFER_VISUAL_MODE_EVAL).cast::<i32>()=0;}}
});
cursor!(f_shiftwidth,reovim_f_shiftwidth,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{(*ret).data.number=0;if (*args).kind!=UNKNOWN{let col=crate::value::reovim_tv_get_number_chk(args,ptr::null_mut()) as i32;if col<0{return;}(*ret).data.number=i64::from(funcs_retired::native::get_sw_value_col(*current_buffer(),col,false));return;}(*ret).data.number=i64::from(funcs_retired::native::get_sw_value(*current_buffer()));}
});

#[path = "cursor_funcs_retired.rs"]
pub mod cursor_funcs_retired;
