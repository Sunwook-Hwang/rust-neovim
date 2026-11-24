//! Cursor motion owns byte/line decisions; folding and viewport services retain their owner.
use super::{Position, cursor, movement::MovementHost};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct MotionHost {
    pub movement: *const MovementHost,
    pub text: *const crate::value::expression::text::TextHost,
    pub start_of_line: *const i32,
    pub window_buffer: usize,
    pub all_folds: u32,
    pub onemore: u32,
    pub options: *const crate::options::lifecycle::LifecycleHost,
}
impl MotionHost {
    #[inline]
    pub(crate) unsafe fn fold(
        &self,
        window: *mut c_void,
        line: i32,
        first: *mut i32,
        last: *mut i32,
    ) -> bool {
        unsafe {
            crate::fold::reovim_fold_has(
                window,
                line,
                first,
                last,
                &raw const super::reovim_fold_query_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn fold_window(
        &self,
        window: *mut c_void,
        line: i32,
        first: *mut i32,
        last: *mut i32,
        cache: bool,
        info: *mut c_void,
    ) -> bool {
        unsafe {
            crate::fold::reovim_fold_has_window(
                window,
                line,
                first,
                last,
                cache,
                info.cast(),
                &raw const super::reovim_fold_query_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn virtual_flags(&self, window: *mut c_void) -> u32 {
        unsafe { crate::options::lifecycle::reovim_get_ve_flags(window, self.options) }
    }
    #[inline]
    pub(crate) unsafe fn concealed(&self, window: *mut c_void) -> bool {
        unsafe {
            let e = &*(*(*(*self.movement).lifecycle).arrow).edit;
            let m = super::messages(e);
            crate::decoration_lifecycle::reovim_win_lines_concealed(
                window,
                (*(*m).screen).lifecycle,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn conceal_line(
        &self,
        window: *mut c_void,
        row: i32,
        check_cursor: bool,
    ) -> bool {
        unsafe {
            let e = &*(*(*(*self.movement).lifecycle).arrow).edit;
            let m = super::messages(e);
            crate::decoration::reovim_decor_conceal_line(
                window,
                row,
                check_cursor,
                (*(*m).screen).decorations,
            )
        }
    }
}

unsafe fn window(h: &MotionHost) -> *mut u8 {
    unsafe { *(*(*(*(*(*h.movement).lifecycle).arrow).edit).buffers).current_window as *mut u8 }
}
unsafe fn position(h: &MotionHost, win: *mut c_void) -> *mut Position {
    unsafe {
        let e = &*(*(*(*h.movement).lifecycle).arrow).edit;
        win.cast::<u8>().add((*e.buffers).window_cursor).cast()
    }
}
unsafe fn line_count(h: &MotionHost, win: *mut c_void) -> i32 {
    unsafe {
        let a = &*(*(*h.movement).lifecycle).arrow;
        let buf = *win.cast::<u8>().add(h.window_buffer).cast::<*mut u8>();
        *buf.add(a.line_count_offset).cast::<i32>()
    }
}
macro_rules! motion {
 ($name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$h:ident,$body:block)=>{
 /// # Safety
 /// Native window, line storage and folding services obey their original motion contracts.
 #[unsafe(no_mangle)]
 pub unsafe extern "C" fn $name($($arg:$typ,)*host:*const MotionHost)->$ret{unsafe{let $h=&*host;$body}}
 };
}
motion!(reovim_beginline,(flags:i32)->(),h,{
 let m=&*h.movement;let l=&*m.lifecycle;let a=&*l.arrow;let e=&*a.edit;
 if flags&2!=0&&*super::retired::p_sol()==0{l.advance(window(h).cast(),*window(h).add(m.want_offset).cast::<i32>());}else{
  (*cursor(e)).col=0;(*cursor(e)).extra=0;
  if flags&3!=0{let mut p=super::arrow::current_line(a);while matches!(*p,b' '|b'\t')&&!(flags&4!=0&&*p.add(1)==0){(*cursor(e)).col+=1;p=p.add(1);}}
  *window(h).add(m.set_want_offset).cast::<bool>()=true;
 }h.adjust_skip();
});
motion!(reovim_oneright,()->i32,h,{
 let m=&*h.movement;let l=&*m.lifecycle;let e=&*(*l.arrow).edit;
 if super::lifecycle::virtual_active(l,window(h).cast()){
  let saved= *cursor(e);let p=super::lifecycle::cursor_text(l);let width=if *p!=9&&crate::unicode::reovim_isprint(crate::utf8::reovim_utf_ptr2char(p),(*h.text).chartab){crate::value::expression::text::reovim_ptr2cells(h.text,p)}else{1};
  l.advance(window(h).cast(),l.visual_column()+width);*window(h).add(m.set_want_offset).cast::<bool>()=true;
  return i32::from(saved.col!=(*cursor(e)).col||saved.extra!=(*cursor(e)).extra);
 }
 // Resolve the window and viewport once: the per-step stores below would otherwise force the host chains to be reloaded.
 let win=window(h);let v=super::viewport(e);
 let p=super::lifecycle::cursor_text(l);if *p==0{return 0;}let length=crate::grapheme::reovim_utfc_ptr2len(p,(*e.mbyte).compose);
 if *p.add(length as usize)==0&&h.virtual_flags(win.cast())&h.onemore==0{return 0;}
 (*cursor(e)).col+=length;*win.add(m.set_want_offset).cast::<bool>()=true;crate::cursor::viewport::reovim_adjust_skipcol(v);1
});
motion!(reovim_oneleft,()->i32,h,{
 let m=&*h.movement;let l=&*m.lifecycle;let e=&*(*l.arrow).edit;
 if super::lifecycle::virtual_active(l,window(h).cast()){
  let v=l.visual_column();if v==0{return 0;}let mut width=1;
  loop{l.advance(window(h).cast(),v-width);if l.visual_column()<v{break;}width+=1;}
  if (*cursor(e)).extra==1{let p=super::lifecycle::cursor_text(l);if *p!=9&&crate::unicode::reovim_isprint(crate::utf8::reovim_utf_ptr2char(p),(*h.text).chartab)&&crate::value::expression::text::reovim_ptr2cells(h.text,p)>1{(*cursor(e)).extra=0;}}
  *window(h).add(m.set_want_offset).cast::<bool>()=true;h.adjust_skip();return 1;
 }
 if (*cursor(e)).col==0{return 0;}
 // Resolve the viewport once: the per-step stores below would otherwise force the host chain to be reloaded.
 let v=super::viewport(e);
 *window(h).add(m.set_want_offset).cast::<bool>()=true;(*cursor(e)).col-=1;if (*cursor(e)).col>0||(*cursor(e)).extra>1{super::lifecycle::adjust_cursor(l);}crate::cursor::viewport::reovim_adjust_skipcol(v);1
});
motion!(reovim_cursor_up_inner,(win:*mut c_void,count:i32,skip_conceal:bool)->(),h,{
 let m=&*h.movement;let l=&*m.lifecycle;let e=&*(*l.arrow).edit;let mut n=count;let mut line=(*position(h,win)).line;
 if n>=line{line=1;}else if h.concealed(win){
  h.fold(win,line,&mut line,ptr::null_mut());
  loop{let old=n;n-=1;if old==0{break;}line-=1;if line<=1{break;}n+=i32::from(skip_conceal&&h.conceal_line(win,line-1,true));
   if n>0||!(*(*(*e.buffers).state).mode&16!=0||*m.fold_flags&h.all_folds!=0){h.fold(win,line,&mut line,ptr::null_mut());}
  }line=line.max(1);
 }else{line-=n;}(*position(h,win)).line=line;
});
motion!(reovim_cursor_up,(count:i32,update:bool)->i32,h,{
 let m=&*h.movement;let l=&*m.lifecycle;let e=&*(*l.arrow).edit;
 if count>0&&(*cursor(e)).line<=1{return 0;}reovim_cursor_up_inner(window(h).cast(),count,false,h);
 l.advance(window(h).cast(),*window(h).add(m.want_offset).cast::<i32>());if update{h.update_top(window(h).cast());}1
});
motion!(reovim_cursor_down_inner,(win:*mut c_void,count:i32,skip_conceal:bool)->(),h,{
 let mut n=count;let mut line=(*position(h,win)).line;let lines=line_count(h,win);
 if line+n>=lines{line=lines;}else if h.concealed(win){
  loop{let old=n;n-=1;if old==0{break;}let mut last=0;if h.fold_window(win,line,ptr::null_mut(),&mut last,true,ptr::null_mut()){line=last+1;}else{line+=1;}
 if line>=lines{break;}n+=i32::from(skip_conceal&&h.conceal_line(win,line-1,true));}line=line.min(lines);
 }else{line+=n;}(*position(h,win)).line=line;
});
motion!(reovim_cursor_down,(count:i32,update:bool)->i32,h,{
 let m=&*h.movement;let l=&*m.lifecycle;let e=&*(*l.arrow).edit;let mut line=(*cursor(e)).line;
 h.fold_window(window(h).cast(),line,ptr::null_mut(),&mut line,true,ptr::null_mut());if count>0&&line>=line_count(h,window(h).cast()){return 0;}
 reovim_cursor_down_inner(window(h).cast(),count,false,h);l.advance(window(h).cast(),*window(h).add(m.want_offset).cast::<i32>());if update{h.update_top(window(h).cast());}1
});

impl MotionHost {
    #[inline]
    pub(crate) unsafe fn adjust_skip(&self) {
        unsafe {
            let e = &*(*(*(*self.movement).lifecycle).arrow).edit;
            let v = super::viewport(e);
            crate::cursor::viewport::reovim_adjust_skipcol(v)
        }
    }
    #[inline]
    pub(crate) unsafe fn update_top(&self, a0: *mut c_void) {
        unsafe {
            let e = &*(*(*(*self.movement).lifecycle).arrow).edit;
            let v = super::viewport(e);
            crate::cursor::viewport::scroll::reovim_update_topline(a0, (*v).scroll)
        }
    }
}
