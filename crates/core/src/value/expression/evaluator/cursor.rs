//! Position builtin state handling uses Rust position conversion directly.
use super::*;
#[repr(C)]
pub struct CursorHost(pub u8);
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
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  unsafe fn $name($h:&CursorHost,$($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Native window layouts, values and mutable cursor state obey builtin contracts.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(host:*const CursorHost,$($arg:$ty),*)->$ret{unsafe{$name(&*host,$($arg),*)}}
 };
}
unsafe fn values(_h: &CursorHost) -> &ValueHost {
    &crate::value::typval_retired::reovim_value_host
}
unsafe fn field<T>(_h: &CursorHost, w: *mut u8, i: usize) -> *mut T {
    unsafe { w.add(WIN_CURSOR_OFFSETS[i]).cast() }
}
cursor!(getpos_both,reovim_getpos_both,(h,args:*mut Value,ret:*mut Value,current:bool,charcol:bool)->(),{
 unsafe{
  let v=values(h);let mut fp=ptr::null_mut();let mut pos=core::mem::MaybeUninit::<Position>::uninit();let mut window=*h.current();let mut number=-1;
  if current{if (*args).kind!=UNKNOWN{window=funcs_retired::native::find_win_by_nr_or_id(args);if !window.is_null(){fp=field::<Position>(h,window,0);}}else{fp=field::<Position>(h,*h.current(),0);}
   if !fp.is_null() && charcol{ptr::copy_nonoverlapping(fp,pos.as_mut_ptr(),1);let buffer=*window.add(position::OFFSETS[0]).cast::<*mut c_void>();(*pos.as_mut_ptr()).column=parser::reovim_buf_byteidx_to_charidx(h.evaluator(),buffer,(*fp).line,(*fp).column);fp=pos.as_mut_ptr();}}
  else{fp=position::reovim_var2fpos(h.position(),args,true,&mut number,charcol,*h.current());}
  let list=crate::value::reovim_tv_list_alloc_ret(v,ret,4+isize::from(current));crate::value::reovim_tv_list_append_number(v,list,if number!=-1{i64::from(number)}else{0});
  crate::value::reovim_tv_list_append_number(v,list,if fp.is_null(){0}else{i64::from((*fp).line)});crate::value::reovim_tv_list_append_number(v,list,if fp.is_null(){0}else{i64::from(if (*fp).column==i32::MAX{i32::MAX}else{(*fp).column+1})});crate::value::reovim_tv_list_append_number(v,list,if fp.is_null(){0}else{i64::from((*fp).added)});
  if current{let cw=*h.current();let saved_set=*field::<bool>(h,cw,2);let saved_wanted=*field::<i32>(h,cw,1);let saved_virtual=*field::<i32>(h,cw,3);if window==*h.current(){h.update_wanted();}
   crate::value::reovim_tv_list_append_number(v,list,if window.is_null(){0}else{let wanted=*field::<i32>(h,window,1);i64::from(if wanted==i32::MAX{wanted}else{wanted+1})});
   if window==*h.current() && saved_set{let cw=*h.current();*field::<bool>(h,cw,2)=saved_set;*field::<i32>(h,cw,1)=saved_wanted;*field::<i32>(h,cw,3)=saved_virtual;*field::<i32>(h,cw,4)&=!VALID_VIRTCOL;}
  }
 }
});
cursor!(set_position,reovim_set_position,(h,args:*mut Value,ret:*mut Value,charpos:bool)->(),{
 unsafe{
  let v=values(h);let mut wanted=-1;(*ret).data.number= -1;let mut buf=[0u8;65];let name=crate::value::reovim_tv_get_string_buf_chk(v,args,buf.as_mut_ptr());if name.is_null(){return;}
  let mut pos=core::mem::MaybeUninit::<Position>::uninit();let mut number=0;if reovim_list2fpos(h.evaluator(),args.add(1),pos.as_mut_ptr(),&mut number,&mut wanted,charpos)!=1{return;}let mut pos=pos.assume_init();if pos.column!=i32::MAX{pos.column-=1;if pos.column<0{pos.column=0;}}
  if *name==b'.' && *name.add(1)==0{let cw=*h.current();field::<Position>(h,cw,0).write(pos);if wanted>=0{*field::<i32>(h,*h.current(),1)=wanted-1;*field::<bool>(h,*h.current(),2)=false;}h.check_cursor((*h.current()).cast());(*ret).data.number=0;}
  else if *name==b'\'' && *name.add(1)!=0 && *name.add(2)==0{if cursor_funcs_retired::reovim_cursor_set_mark(i32::from(*name.add(1)),&mut pos,number)==1{(*ret).data.number=0;}}
  else{(crate::value::typval_retired::reovim_value_message)(c"E474: Invalid argument".as_ptr().cast());}
 }
});
cursor!(f_getcharpos,reovim_f_getcharpos,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{getpos_both(h,args,ret,false,true)}});
cursor!(f_getcurpos,reovim_f_getcurpos,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{getpos_both(h,args,ret,true,false)}});
cursor!(f_getcursorcharpos,reovim_f_getcursorcharpos,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{getpos_both(h,args,ret,true,true)}});
cursor!(f_getpos,reovim_f_getpos,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{getpos_both(h,args,ret,false,false)}});
cursor!(f_setcharpos,reovim_f_setcharpos,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{set_position(h,args,ret,true)}});
cursor!(f_setpos,reovim_f_setpos,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{set_position(h,args,ret,false)}});

cursor!(set_cursorpos,reovim_set_cursorpos,(h,args:*mut Value,ret:*mut Value,charcol:bool)->(),{
 unsafe{
  let v=values(h);let mut added=0;let mut set_wanted=true;(*ret).data.number= -1;let mut line;let mut column;
  if (*args).kind==LIST{let mut pos=core::mem::MaybeUninit::<Position>::uninit();let mut wanted=-1;if reovim_list2fpos(h.evaluator(),args,pos.as_mut_ptr(),ptr::null_mut(),&mut wanted,charcol)==0{(crate::value::typval_retired::reovim_value_message)(c"E474: Invalid argument".as_ptr().cast());return;}let pos=pos.assume_init();line=pos.line;column=pos.column;added=pos.added;if wanted>=0{*field::<i32>(h,*h.current(),1)=wanted-1;set_wanted=false;}}
  else if matches!((*args).kind,NUMBER|STRING) && matches!((*args.add(1)).kind,NUMBER|STRING){line=crate::value::expression::reovim_tv_get_lnum((*h.evaluator()).expression(),args);if line<0{let mut buf=[0u8;65];let p=crate::value::reovim_tv_get_string_buf_chk(v,args,buf.as_mut_ptr());(crate::value::typval_retired::reovim_value_string_error)(c"E475: Invalid argument: %s".as_ptr().cast(),if p.is_null(){v.empty()}else{p});}else if line==0{line=(*field::<Position>(h,*h.current(),0)).line;}
   column=crate::value::reovim_tv_get_number_chk(v,args.add(1),ptr::null_mut()) as i32;if charcol{column=parser::reovim_buf_charidx_to_byteidx(h.evaluator(),*h.current_buffer(),line,column)+1;}
if (*args.add(2)).kind!=UNKNOWN{added=crate::value::reovim_tv_get_number_chk(v,args.add(2),ptr::null_mut()) as i32;}}
  else{(crate::value::typval_retired::reovim_value_message)(c"E474: Invalid argument".as_ptr().cast());return;}
  if line<0 || column<0 || added<0{return;}
if line>0{(*field::<Position>(h,*h.current(),0)).line=line;}
if column!=i32::MAX{column-=1;if column<0{column=0;}}
  (*field::<Position>(h,*h.current(),0)).column=column;(*field::<Position>(h,*h.current(),0)).added=added;h.check_cursor((*h.current()).cast());funcs_retired::native::mb_adjust_cursor();*field::<bool>(h,*h.current(),2)=set_wanted;(*ret).data.number=0;
 }
});
cursor!(f_cursor,reovim_f_cursor,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{set_cursorpos(h,args,ret,false)}});
cursor!(f_setcursorcharpos,reovim_f_setcursorcharpos,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{set_cursorpos(h,args,ret,true)}});

cursor!(get_col,reovim_get_col,(h,args:*mut Value,ret:*mut Value,charcol:bool)->(),{
 unsafe{
  let e=(*h.evaluator()).expression();let v=values(h);if crate::value::expression::reovim_tv_check_for_string_or_list_arg(e,args,0)==0 || ((*args.add(1)).kind!=UNKNOWN && crate::value::expression::reovim_tv_check_for_number_arg(e,args,1)==0){return;}
  let mut window=*h.current();if (*args.add(1)).kind!=UNKNOWN{let mut tab=ptr::null_mut();window=funcs_retired::native::win_id2wp_tp(crate::value::reovim_tv_get_number_chk(v,args.add(1),ptr::null_mut()) as i32,&mut tab);if window.is_null() || tab.is_null(){return;}h.check_cursor(window.cast());}
  let buffer=*window.add(position::OFFSETS[0]).cast::<*mut u8>();let mut col=0;let mut number=*buffer.add(BUF_NUMBER).cast::<i32>();let fp=position::reovim_var2fpos(h.position(),args,false,&mut number,charcol,window);
  if !fp.is_null() && number==*buffer.add(BUF_NUMBER).cast::<i32>(){if (*fp).column==i32::MAX{if (*fp).line<=*buffer.add(position::OFFSETS[4]).cast::<i32>(){col=crate::storage::memline::native::ml_get_buf_len(buffer.cast(),(*fp).line)+1;}else{col=i32::MAX;}}
   else{col=(*fp).column+1;if funcs_retired::native::virtual_active(window.cast()) && fp==field::<Position>(h,window,0){let cursor=field::<Position>(h,window,0);let text=crate::storage::memline::native::ml_get_buf(buffer.cast(),(*cursor).line).offset((*cursor).column as isize);if (*cursor).added >= h.chartab_size(window,text,*field::<i32>(h,window,3)-(*cursor).added)&& *text!=0{let length=funcs_retired::native::utfc_ptr2len(text);if *text.offset(length as isize)==0{col+=length;}}}}
  }(*ret).data.number=i64::from(col);
 }
});
cursor!(get_optional_window,reovim_get_optional_window,(h,args:*mut Value,index:i32)->*mut u8,{
 unsafe{let arg=args.offset(index as isize);if (*arg).kind==UNKNOWN{return *h.current();}let window=funcs_retired::native::find_win_by_nr_or_id(arg);if window.is_null(){(crate::value::typval_retired::reovim_value_message)(c"E957: Invalid window number".as_ptr().cast());return ptr::null_mut();}window}
});

cursor!(f_line,reovim_f_line,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{
  let v=values(h);let mut number=0;let mut fp=ptr::null_mut();if (*args.add(1)).kind!=UNKNOWN{let id=crate::value::reovim_tv_get_number_chk(v,args.add(1),ptr::null_mut()) as i32;let mut tab=ptr::null_mut();let window=funcs_retired::native::win_id2wp_tp(id,&mut tab);if !window.is_null() && !tab.is_null(){if **h.split_keep()!=b'c' || (*window.add(WIN_DIFF).cast::<i32>()!=0 && *(*h.current()).add(WIN_DIFF).cast::<i32>()!=0){*h.skip_top()=true;}h.check_cursor(window.cast());fp=position::reovim_var2fpos(h.position(),args,true,&mut number,false,window);*h.skip_top()=false;}}
  else{fp=position::reovim_var2fpos(h.position(),args,true,&mut number,false,*h.current());}(*ret).data.number=if fp.is_null(){0}else{i64::from((*fp).line)};
 }
});
cursor!(f_line2byte,reovim_f_line2byte,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let line=crate::value::expression::reovim_tv_get_lnum((*h.evaluator()).expression(),args);let buffer=(*h.current_buffer()).cast::<u8>();(*ret).data.number=if line<1 || line>*buffer.add(position::OFFSETS[4]).cast::<i32>()+1{-1}else{i64::from(funcs_retired::native::ml_find_line_or_offset(buffer.cast(),line,ptr::null_mut(),false))};if (*ret).data.number>=0{(*ret).data.number+=1;}}
});
cursor!(f_byte2line,reovim_f_byte2line,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let mut offset=(crate::value::reovim_tv_get_number_chk(values(h),args,ptr::null_mut()) as i32).wrapping_sub(1);(*ret).data.number=if offset<0{-1}else{i64::from(funcs_retired::native::ml_find_line_or_offset(*h.current_buffer(),0,&mut offset,false))};}
});
cursor!(f_charcol,reovim_f_charcol,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{get_col(h,args,ret,true)}});
cursor!(f_col,reovim_f_col,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{get_col(h,args,ret,false)}});

unsafe fn blank_line(h: &CursorHost, line: i32) -> bool {
    unsafe {
        let mut p = crate::storage::memline::native::ml_get_buf(*h.current_buffer(), line);
        while matches!(*p, b' ' | b'\t') {
            p = p.add(1);
        }
        *p == 0
    }
}
cursor!(f_nextnonblank,reovim_f_nextnonblank,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let mut line=crate::value::expression::reovim_tv_get_lnum((*h.evaluator()).expression(),args);loop{let count=*(*h.current_buffer()).cast::<u8>().add(position::OFFSETS[4]).cast::<i32>();if line<0 || line>count{line=0;break;}
if !blank_line(h,line){break;}line+=1;}(*ret).data.number=i64::from(line);}
});
cursor!(f_prevnonblank,reovim_f_prevnonblank,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let mut line=crate::value::expression::reovim_tv_get_lnum((*h.evaluator()).expression(),args);if line<1 || line>*(*h.current_buffer()).cast::<u8>().add(position::OFFSETS[4]).cast::<i32>(){line=0;}else{while line>=1 && blank_line(h,line){line-=1;}}(*ret).data.number=i64::from(line);}
});
cursor!(f_gettagstack,reovim_f_gettagstack,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let mut window=*h.current();crate::value::reovim_tv_dict_alloc_ret(values(h),ret);if (*args).kind!=UNKNOWN{window=funcs_retired::native::find_win_by_nr_or_id(args);if window.is_null(){return;}}funcs_retired::native::get_tagstack(window,(*ret).data.dict);}
});
cursor!(f_settagstack,reovim_f_settagstack,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let e=(*h.evaluator()).expression();let v=values(h);let mut action=b'r';(*ret).data.number= -1;let window=funcs_retired::native::find_win_by_nr_or_id(args);if window.is_null(){return;}
if crate::value::expression::reovim_tv_check_for_dict_arg(e,args,1)==0{return;}let d=(*args.add(1)).data.dict;if d.is_null(){return;}
  if (*args.add(2)).kind!=UNKNOWN{if crate::value::expression::reovim_tv_check_for_string_arg(e,args,2)==0{return;}let mut buf=[0u8;65];let text=crate::value::reovim_tv_get_string_buf_chk(v,args.add(2),buf.as_mut_ptr());if text.is_null(){return;}
if matches!(*text,b'r'|b'a'|b't') && *text.add(1)==0{action= *text;}else{(crate::value::typval_retired::reovim_value_string_error)(c"E962: Invalid action: '%s'".as_ptr().cast(),text);return;}}
  if funcs_retired::native::set_tagstack(window,d,i32::from(action))==1{(*ret).data.number=0;}
 }
});
cursor!(f_tabpagebuflist,reovim_f_tabpagebuflist,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let v=values(h);let mut window=ptr::null_mut();if (*args).kind==UNKNOWN{window= *h.first_window();}else{let tab=h.find_tab(crate::value::reovim_tv_get_number_chk(v,args,ptr::null_mut()) as i32);if !tab.is_null(){window=if tab.cast::<c_void>()==*h.current_tab(){*h.first_window()}else{*tab.add(TAB_WIN_LIST_OFFSETS[0]).cast::<*mut u8>()};}}
  if !window.is_null(){crate::value::reovim_tv_list_alloc_ret(v,ret,-3);while !window.is_null(){let buffer=*window.add(position::OFFSETS[0]).cast::<*mut u8>();crate::value::reovim_tv_list_append_number(v,(*ret).data.list,i64::from(*buffer.add(BUF_NUMBER).cast::<i32>()));window= *window.add(TAB_WIN_LIST_OFFSETS[1]).cast::<*mut u8>();}}
 }
});
cursor!(f_visualmode,reovim_f_visualmode,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let _v=values(h);let mode=*(*h.current_buffer()).cast::<u8>().add(BUFFER_VISUAL_MODE_EVAL).cast::<i32>();let buf=[mode as u8,0];(*ret).kind=STRING;let size=garray::string_len(buf.as_ptr())+1;let text=crate::allocation::xmalloc(size).cast::<u8>();ptr::copy_nonoverlapping(buf.as_ptr(),text,size);(*ret).data.string=text;if crate::value::expression::reovim_non_zero_arg((*h.evaluator()).expression(),args){*(*h.current_buffer()).cast::<u8>().add(BUFFER_VISUAL_MODE_EVAL).cast::<i32>()=0;}}
});
cursor!(f_shiftwidth,reovim_f_shiftwidth,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{(*ret).data.number=0;if (*args).kind!=UNKNOWN{let col=crate::value::reovim_tv_get_number_chk(values(h),args,ptr::null_mut()) as i32;if col<0{return;}(*ret).data.number=i64::from(funcs_retired::native::get_sw_value_col(*h.current_buffer(),col,false));return;}(*ret).data.number=i64::from(funcs_retired::native::get_sw_value(*h.current_buffer()));}
});

impl CursorHost {
    #[inline(always)]
    pub(crate) fn viewport(&self) -> *const crate::cursor::viewport::Host {
        &raw const funcs_retired::native::reovim_viewport_host
    }
    #[inline(always)]
    fn evaluator(&self) -> *const EvaluatorHost {
        &raw const funcs_retired::native::reovim_evaluator_host
    }
    #[inline(always)]
    fn position(&self) -> *const position::PositionHost {
        &raw const funcs_retired::native::reovim_position_host
    }
    #[inline(always)]
    fn current(&self) -> *const *mut u8 {
        (&raw const funcs_retired::native::curwin).cast()
    }
    #[inline(always)]
    fn current_buffer(&self) -> *const *mut c_void {
        (&raw const funcs_retired::native::curbuf).cast()
    }
    #[inline(always)]
    fn split_keep(&self) -> *const *const u8 {
        (&raw const funcs_retired::native::p_spk).cast()
    }
    #[inline(always)]
    fn skip_top(&self) -> *mut bool {
        (&raw mut funcs_retired::native::skip_update_topline).cast()
    }
    #[inline(always)]
    fn current_tab(&self) -> *const *mut c_void {
        (&raw const funcs_retired::native::curtab).cast()
    }
    #[inline(always)]
    fn first_window(&self) -> *const *mut u8 {
        (&raw const funcs_retired::native::firstwin).cast()
    }
    #[inline]
    pub(crate) unsafe fn update_wanted(&self) {
        unsafe { crate::cursor::viewport::reovim_update_curswant(self.viewport()) }
    }
    #[inline]
    pub(crate) unsafe fn check_cursor(&self, a0: *mut c_void) {
        unsafe { crate::cursor::reovim_check_cursor(a0, crate::host_tables::cursor()) }
    }
    #[inline]
    pub(crate) unsafe fn chartab_size(&self, a0: *mut u8, a1: *mut u8, a2: i32) -> i32 {
        unsafe {
            crate::cursor::plines::reovim_win_chartabsize(
                a0.cast(),
                a1,
                a2,
                crate::host_tables::plines(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn find_tab(&self, a0: i32) -> *mut u8 {
        unsafe {
            crate::value::window::reovim_find_tabpage(a0, crate::host_tables::window()).cast()
        }
    }
}

#[path = "cursor_funcs_retired.rs"]
pub(crate) mod cursor_funcs_retired;
