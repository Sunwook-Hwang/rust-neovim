//! Insert-mode temporary characters and dollar markers retain grid-owner primitives.
use super::cursor;
use core::{ffi::c_void, ptr};
/// Every former `InsertUiHost` field is a constant or a direct reference now; the type stays as an
/// address token because exports and other hosts still pass `&InsertUiHost` pointers.
pub type InsertUiHost = u8;
/// `schar_from_ascii(' ')`.
pub(crate) const SPACE: u32 = 32;
/// `HLF_8`.
pub(crate) const HIGHLIGHT_INDEX: i32 = 1;
/// `offsetof(buf_T,b_ml.ml_mfp)`.
pub(crate) const BUFFER_FILE: usize = 16;
/// `offsetof(win_T,w_buffer)`.
pub(crate) const WINDOW_BUFFER: usize = 8;
/// `offsetof(win_T,w_p_list)`.
pub(crate) const LIST: usize = 948;
/// `offsetof(win_T,w_p_rl)`.
pub(crate) const RIGHTLEFT: usize = 1008;
/// `offsetof(win_T,w_virtcol)`.
pub(crate) const VIRTUAL_COLUMN: usize = 596;
/// `offsetof(win_T,w_view_width)`.
pub(crate) const WIDTH: usize = 504;
/// `offsetof(win_T,w_wcol)`.
pub(crate) const COLUMN: usize = 604;
/// `offsetof(win_T,w_wrow)`.
pub(crate) const ROW: usize = 600;
/// `offsetof(win_T,w_grid)`.
pub(crate) const GRID: usize = 10304;
/// `offsetof(win_T,w_grid_alloc.chars)`.
pub(crate) const ALLOCATED_CHARACTERS: usize = 10328;
#[inline]
pub(crate) unsafe fn grid_start(view: *mut c_void, row: i32) {
    unsafe {
        let m = super::messages(&crate::input::edit::retired::reovim_edit_host);
        crate::grid::controller::abi::reovim_grid_grid_line_start(view.cast(), row, (*m).grids())
    }
}
#[inline]
pub(crate) unsafe fn grid_character(column: i32, attribute: *mut i32) -> u32 {
    unsafe {
        let m = super::messages(&crate::input::edit::retired::reovim_edit_host);
        crate::grid::controller::abi::reovim_grid_grid_line_getchar(column, attribute, (*m).grids())
    }
}
#[inline]
pub(crate) unsafe fn grid_put(column: i32, character: u32, attribute: i32) {
    unsafe {
        let m = super::messages(&crate::input::edit::retired::reovim_edit_host);
        crate::grid::controller::abi::reovim_grid_grid_line_put_schar(
            column,
            character,
            attribute,
            (*m).grids(),
        )
    }
}
#[inline]
pub(crate) unsafe fn grid_text(column: i32, text: *const u8, length: i32, attribute: i32) -> i32 {
    unsafe {
        let m = super::messages(&crate::input::edit::retired::reovim_edit_host);
        crate::grid::controller::abi::reovim_grid_grid_line_puts(
            column,
            text,
            length,
            attribute,
            (*m).grids(),
        )
    }
}
#[inline]
pub(crate) unsafe fn grid_flush() {
    unsafe {
        let m = super::messages(&crate::input::edit::retired::reovim_edit_host);
        crate::grid::controller::abi::reovim_grid_grid_line_flush((*m).grids())
    }
}

unsafe fn window() -> *mut u8 {
    unsafe { *crate::input::buffer::buffer_hf::current_window() as *mut u8 }
}
macro_rules! ui {
 ($name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$h:ident,$body:block)=>{
 /// # Safety
 /// Current window, saved insert display state and grid services follow the Native contracts.
 #[unsafe(no_mangle)]
 pub unsafe extern "C" fn $name($($arg:$typ,)*host:*const InsertUiHost)->$ret{unsafe{let $h=&*host;$body}}
 };
}
ui!(reovim_edit_putchar,(character:i32,highlight:bool)->(),_h,{
 if (*window().add(ALLOCATED_CHARACTERS).cast::<*mut u32>()).is_null()&&(*(&raw const crate::startup::globals_retired::default_grid).cast::<crate::compositor::Grid>()).chars.is_null(){return;}
 update_top(window().cast());validate_cursor(window().cast());let attr=if highlight{*(*(&raw const crate::startup::globals_retired::hl_attr_active).cast::<*const i32>()).add(HIGHLIGHT_INDEX as usize)}else{0};
 *(&raw mut crate::input::edit::retired::pc_row).cast::<i32>()= *window().add(ROW).cast::<i32>();*(&raw mut crate::input::edit::retired::pc_status).cast::<i32>()=0;grid_start(window().add(GRID).cast(),*(&raw mut crate::input::edit::retired::pc_row).cast::<i32>());
 if *window().add(RIGHTLEFT).cast::<i32>()!=0{
  *(&raw mut crate::input::edit::retired::pc_col).cast::<i32>()= *window().add(WIDTH).cast::<i32>()-1-*window().add(COLUMN).cast::<i32>();
  if grid_character(*(&raw mut crate::input::edit::retired::pc_col).cast::<i32>(),ptr::null_mut())==0{grid_put(*(&raw mut crate::input::edit::retired::pc_col).cast::<i32>()-1,SPACE,attr);*window().add(COLUMN).cast::<i32>()-=1;*(&raw mut crate::input::edit::retired::pc_status).cast::<i32>()=1;}
 }else{*(&raw mut crate::input::edit::retired::pc_col).cast::<i32>()= *window().add(COLUMN).cast::<i32>();if grid_character(*(&raw mut crate::input::edit::retired::pc_col).cast::<i32>()+1,ptr::null_mut())==0{*(&raw mut crate::input::edit::retired::pc_status).cast::<i32>()=2;}}
 if *(&raw mut crate::input::edit::retired::pc_status).cast::<i32>()==0{*(&raw mut crate::input::edit::retired::pc_schar).cast::<u32>()=grid_character(*(&raw mut crate::input::edit::retired::pc_col).cast::<i32>(),(&raw mut crate::input::edit::retired::pc_attr).cast::<i32>());*(&raw mut crate::input::edit::retired::pc_status).cast::<i32>()=3;}
 let mut bytes=[0u8;7];let len=crate::unicode::reovim_utf_char2bytes(character,bytes.as_mut_ptr());grid_text(*(&raw mut crate::input::edit::retired::pc_col).cast::<i32>(),bytes.as_ptr(),len,attr);grid_flush();
});
ui!(reovim_edit_unputchar,()->(),_h,{
 let e=&crate::input::edit::retired::reovim_edit_host;let status= *(&raw mut crate::input::edit::retired::pc_status).cast::<i32>();
 if status!=0{if status==1{*window().add(COLUMN).cast::<i32>()+=1;}
  if status==1||status==2{crate::input::edit::arrow::redraw_line(window().cast(),(*cursor(e)).line);}else{
   grid_start(window().add(GRID).cast(),*(&raw mut crate::input::edit::retired::pc_row).cast::<i32>());grid_put(*(&raw mut crate::input::edit::retired::pc_col).cast::<i32>(),*(&raw mut crate::input::edit::retired::pc_schar).cast::<u32>(),*(&raw mut crate::input::edit::retired::pc_attr).cast::<i32>());grid_flush();
  }
 }
});
ui!(reovim_display_dollar,(column:i32)->(),h,{
 let a=&crate::input::edit::retired::reovim_insert_arrow_host;let e=&crate::input::edit::retired::reovim_edit_host;let column=column.max(0);
 if !crate::input::edit::text::redrawing(){return;}let saved=(*cursor(e)).col;(*cursor(e)).col=column;
 let line=super::arrow::current_line(a);(*cursor(e)).col-=crate::value::mbyte::reovim_utf_head_off(line,line.add(column as usize),crate::input::edit::edit_hf::mbyte());
 columns(window().cast(),0);if *window().add(COLUMN).cast::<i32>()<*window().add(WIDTH).cast::<i32>(){reovim_edit_putchar(36,false,h);*(&raw mut crate::startup::globals_retired::dollar_vcol).cast::<i32>()= *window().add(VIRTUAL_COLUMN).cast::<i32>();}(*cursor(e)).col=saved;
});
ui!(reovim_undisplay_dollar,()->(),_h,{
 if *(&raw mut crate::startup::globals_retired::dollar_vcol).cast::<i32>()<0{return;}*(&raw mut crate::startup::globals_retired::dollar_vcol).cast::<i32>()= -1;let e=&crate::input::edit::retired::reovim_edit_host;crate::input::edit::arrow::redraw_line(window().cast(),(*cursor(e)).line);
});
ui!(reovim_get_nolist_virtcol,()->i32,_h,{
 let e=&crate::input::edit::retired::reovim_edit_host;let buf= *window().add(WINDOW_BUFFER).cast::<*mut u8>();
 if buf.is_null()||(*buf.add(BUFFER_FILE).cast::<*mut c_void>()).is_null()||(*cursor(e)).line>*buf.add(crate::input::edit::arrow::LINE_COUNT_OFFSET).cast::<i32>(){return 0;}
 if *window().add(LIST).cast::<i32>()!=0{let mut p= *(&raw const crate::startup::globals_retired::p_cpo).cast::<*const u8>();let mut found=false;while *p!=0{if *p==b'L'{found=true;break;}p=p.add(1);}
 if !found{return crate::input::edit::movement::start_column(cursor(e));}}
 validate_virtual(window().cast());*window().add(VIRTUAL_COLUMN).cast::<i32>()
});

#[inline]
pub(crate) unsafe fn update_top(a0: *mut c_void) {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        let _v = super::viewport(e);
        crate::cursor::viewport::scroll::reovim_update_topline(a0, crate::host_tables::scroll())
    }
}
#[inline]
pub(crate) unsafe fn validate_cursor(a0: *mut c_void) {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        let v = super::viewport(e);
        crate::cursor::viewport::reovim_validate_cursor(a0, v)
    }
}
#[inline]
pub(crate) unsafe fn columns(a0: *mut c_void, a1: i32) {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        let _v = super::viewport(e);
        crate::cursor::viewport::scroll::reovim_curs_columns(a0, a1, crate::host_tables::scroll())
    }
}
#[inline]
pub(crate) unsafe fn validate_virtual(a0: *mut c_void) {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        let v = super::viewport(e);
        crate::cursor::viewport::reovim_validate_virtcol(a0, v)
    }
}
