//! Insert-mode temporary characters and dollar markers retain grid-owner primitives.
use super::{cursor, text::InsertTextHost};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct InsertUiHost {
    pub text: *const InsertTextHost,
    pub default_characters: *const *mut u32,
    pub allocated_characters: usize,
    pub grid: usize,
    pub row: usize,
    pub column: usize,
    pub width: usize,
    pub virtual_column: usize,
    pub rightleft: usize,
    pub list: usize,
    pub window_buffer: usize,
    pub buffer_file: usize,
    pub highlight_index: i32,
    pub space: u32,
}
impl InsertUiHost {
    #[inline]
    pub(crate) unsafe fn grid_start(&self, view: *mut c_void, row: i32) {
        unsafe {
            let m = super::messages(&*(*(*(*(*self.text).controller).lifecycle).arrow).edit);
            crate::grid::controller::abi::reovim_grid_grid_line_start(view.cast(), row, (*m).grids)
        }
    }
    #[inline]
    pub(crate) unsafe fn grid_character(&self, column: i32, attribute: *mut i32) -> u32 {
        unsafe {
            let m = super::messages(&*(*(*(*(*self.text).controller).lifecycle).arrow).edit);
            crate::grid::controller::abi::reovim_grid_grid_line_getchar(
                column,
                attribute,
                (*m).grids,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn grid_put(&self, column: i32, character: u32, attribute: i32) {
        unsafe {
            let m = super::messages(&*(*(*(*(*self.text).controller).lifecycle).arrow).edit);
            crate::grid::controller::abi::reovim_grid_grid_line_put_schar(
                column,
                character,
                attribute,
                (*m).grids,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn grid_text(
        &self,
        column: i32,
        text: *const u8,
        length: i32,
        attribute: i32,
    ) -> i32 {
        unsafe {
            let m = super::messages(&*(*(*(*(*self.text).controller).lifecycle).arrow).edit);
            crate::grid::controller::abi::reovim_grid_grid_line_puts(
                column,
                text,
                length,
                attribute,
                (*m).grids,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn grid_flush(&self) {
        unsafe {
            let m = super::messages(&*(*(*(*(*self.text).controller).lifecycle).arrow).edit);
            crate::grid::controller::abi::reovim_grid_grid_line_flush((*m).grids)
        }
    }
}

unsafe fn window(h: &InsertUiHost) -> *mut u8 {
    unsafe {
        let e = &*(*(*(*(*h.text).controller).lifecycle).arrow).edit;
        *(*e.buffers).current_window as *mut u8
    }
}
macro_rules! ui {
 ($name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$h:ident,$body:block)=>{
 /// # Safety
 /// Current window, saved insert display state and grid services follow the Native contracts.
 #[unsafe(no_mangle)]
 pub unsafe extern "C" fn $name($($arg:$typ,)*host:*const InsertUiHost)->$ret{unsafe{let $h=&*host;$body}}
 };
}
ui!(reovim_edit_putchar,(character:i32,highlight:bool)->(),h,{
 if (*window(h).add(h.allocated_characters).cast::<*mut u32>()).is_null()&&(*h.default_characters).is_null(){return;}
 h.update_top(window(h).cast());h.validate_cursor(window(h).cast());let attr=if highlight{*(*(&raw const crate::startup::globals_retired::hl_attr_active).cast::<*const i32>()).add(h.highlight_index as usize)}else{0};
 *(&raw mut crate::input::edit::retired::pc_row).cast::<i32>()= *window(h).add(h.row).cast::<i32>();*(&raw mut crate::input::edit::retired::pc_status).cast::<i32>()=0;h.grid_start(window(h).add(h.grid).cast(),*(&raw mut crate::input::edit::retired::pc_row).cast::<i32>());
 if *window(h).add(h.rightleft).cast::<i32>()!=0{
  *(&raw mut crate::input::edit::retired::pc_col).cast::<i32>()= *window(h).add(h.width).cast::<i32>()-1-*window(h).add(h.column).cast::<i32>();
  if h.grid_character(*(&raw mut crate::input::edit::retired::pc_col).cast::<i32>(),ptr::null_mut())==0{h.grid_put(*(&raw mut crate::input::edit::retired::pc_col).cast::<i32>()-1,h.space,attr);*window(h).add(h.column).cast::<i32>()-=1;*(&raw mut crate::input::edit::retired::pc_status).cast::<i32>()=1;}
 }else{*(&raw mut crate::input::edit::retired::pc_col).cast::<i32>()= *window(h).add(h.column).cast::<i32>();if h.grid_character(*(&raw mut crate::input::edit::retired::pc_col).cast::<i32>()+1,ptr::null_mut())==0{*(&raw mut crate::input::edit::retired::pc_status).cast::<i32>()=2;}}
 if *(&raw mut crate::input::edit::retired::pc_status).cast::<i32>()==0{*(&raw mut crate::input::edit::retired::pc_schar).cast::<u32>()=h.grid_character(*(&raw mut crate::input::edit::retired::pc_col).cast::<i32>(),(&raw mut crate::input::edit::retired::pc_attr).cast::<i32>());*(&raw mut crate::input::edit::retired::pc_status).cast::<i32>()=3;}
 let mut bytes=[0u8;7];let len=crate::unicode::reovim_utf_char2bytes(character,bytes.as_mut_ptr());h.grid_text(*(&raw mut crate::input::edit::retired::pc_col).cast::<i32>(),bytes.as_ptr(),len,attr);h.grid_flush();
});
ui!(reovim_edit_unputchar,()->(),h,{
 let l=&*(*(*h.text).controller).lifecycle;let e=&*(*l.arrow).edit;let status= *(&raw mut crate::input::edit::retired::pc_status).cast::<i32>();
 if status!=0{if status==1{*window(h).add(h.column).cast::<i32>()+=1;}
  if status==1||status==2{(*l.arrow).redraw_line(window(h).cast(),(*cursor(e)).line);}else{
   h.grid_start(window(h).add(h.grid).cast(),*(&raw mut crate::input::edit::retired::pc_row).cast::<i32>());h.grid_put(*(&raw mut crate::input::edit::retired::pc_col).cast::<i32>(),*(&raw mut crate::input::edit::retired::pc_schar).cast::<u32>(),*(&raw mut crate::input::edit::retired::pc_attr).cast::<i32>());h.grid_flush();
  }
 }
});
ui!(reovim_display_dollar,(column:i32)->(),h,{
 let t=&*h.text;let l=&*(*t.controller).lifecycle;let a=&*l.arrow;let e=&*a.edit;let column=column.max(0);
 if !t.redrawing(){return;}let saved=(*cursor(e)).col;(*cursor(e)).col=column;
 let line=super::arrow::current_line(a);(*cursor(e)).col-=crate::value::mbyte::reovim_utf_head_off(line,line.add(column as usize),e.mbyte);
 h.columns(window(h).cast(),0);if *window(h).add(h.column).cast::<i32>()<*window(h).add(h.width).cast::<i32>(){reovim_edit_putchar(36,false,h);*(&raw mut crate::startup::globals_retired::dollar_vcol).cast::<i32>()= *window(h).add(h.virtual_column).cast::<i32>();}(*cursor(e)).col=saved;
});
ui!(reovim_undisplay_dollar,()->(),h,{
 if *(&raw mut crate::startup::globals_retired::dollar_vcol).cast::<i32>()<0{return;}*(&raw mut crate::startup::globals_retired::dollar_vcol).cast::<i32>()= -1;let a=&*(*(*h.text).controller).lifecycle;let e=&*(*a.arrow).edit;(*a.arrow).redraw_line(window(h).cast(),(*cursor(e)).line);
});
ui!(reovim_get_nolist_virtcol,()->i32,h,{
 let l=&*(*(*h.text).controller).lifecycle;let a=&*l.arrow;let e=&*a.edit;let buf= *window(h).add(h.window_buffer).cast::<*mut u8>();
 if buf.is_null()||(*buf.add(h.buffer_file).cast::<*mut c_void>()).is_null()||(*cursor(e)).line>*buf.add(a.line_count_offset).cast::<i32>(){return 0;}
 if *window(h).add(h.list).cast::<i32>()!=0{let mut p= *(&raw const crate::startup::globals_retired::p_cpo).cast::<*const u8>();let mut found=false;while *p!=0{if *p==b'L'{found=true;break;}p=p.add(1);}
 if !found{return (*(*(*h.text).controller).movement).start_column(cursor(e));}}
 h.validate_virtual(window(h).cast());*window(h).add(h.virtual_column).cast::<i32>()
});

impl InsertUiHost {
    #[inline]
    pub(crate) unsafe fn update_top(&self, a0: *mut c_void) {
        unsafe {
            let e = &*(*(*(*(*self.text).controller).lifecycle).arrow).edit;
            let v = super::viewport(e);
            crate::cursor::viewport::scroll::reovim_update_topline(a0, (*v).scroll)
        }
    }
    #[inline]
    pub(crate) unsafe fn validate_cursor(&self, a0: *mut c_void) {
        unsafe {
            let e = &*(*(*(*(*self.text).controller).lifecycle).arrow).edit;
            let v = super::viewport(e);
            crate::cursor::viewport::reovim_validate_cursor(a0, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn columns(&self, a0: *mut c_void, a1: i32) {
        unsafe {
            let e = &*(*(*(*(*self.text).controller).lifecycle).arrow).edit;
            let v = super::viewport(e);
            crate::cursor::viewport::scroll::reovim_curs_columns(a0, a1, (*v).scroll)
        }
    }
    #[inline]
    pub(crate) unsafe fn validate_virtual(&self, a0: *mut c_void) {
        unsafe {
            let e = &*(*(*(*(*self.text).controller).lifecycle).arrow).edit;
            let v = super::viewport(e);
            crate::cursor::viewport::reovim_validate_virtcol(a0, v)
        }
    }
}
