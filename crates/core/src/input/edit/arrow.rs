//! Insert arrow boundaries retain undo/redo ordering and re-read Native state after services.
use super::*;
use crate::input::buffer as input_buffer;
/// Every former `ArrowHost` field is a constant or a direct reference now; the type stays as an
/// address token because exports and other hosts still pass `&ArrowHost` pointers.
pub type ArrowHost = u8;
/// `offsetof(buf_T,b_ml.ml_line_count)`.
pub(crate) const LINE_COUNT_OFFSET: usize = 8;
#[inline]
pub(crate) unsafe fn open_fold() {
    unsafe { crate::fold::reovim_fold_open_cursor(&raw const super::reovim_fold_query_host) }
}
#[inline]
pub(crate) unsafe fn redraw_line(window: *mut c_void, line: i32) {
    unsafe {
        let m = super::messages(&crate::input::edit::retired::reovim_edit_host);
        crate::screen::reovim_redraw_winline(window, line, (*m).screen)
    }
}

pub(crate) unsafe fn current_line(_h: &ArrowHost) -> *mut u8 {
    unsafe {
        let change = &crate::storage::change::retired::reovim_storage_change_host;
        crate::storage::memline::reovim_ml_get(
            (*cursor(&crate::input::edit::retired::reovim_edit_host)).line,
            change.memline(),
        )
    }
}
macro_rules! controller {
 ($name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$h:ident,$body:block)=>{
 /// # Safety
 /// Insert/undo globals and current buffer/window services obey the Native controller contract.
 #[unsafe(no_mangle)]
 pub unsafe extern "C" fn $name($($arg:$typ,)*host:*const ArrowHost)->$ret{unsafe{let $h=&*host;$body}}
 };
}
controller!(reovim_check_spell_redraw,()->(),_h,{
 if *(&raw mut crate::startup::globals_retired::spell_redraw_lnum).cast::<i32>()!=0{let line= *(&raw mut crate::startup::globals_retired::spell_redraw_lnum).cast::<i32>();*(&raw mut crate::startup::globals_retired::spell_redraw_lnum).cast::<i32>()=0;redraw_line(*crate::input::buffer::buffer_hf::current_window(),line);}
});
controller!(reovim_start_arrow_common,(end:*mut Position,end_change:bool)->(),h,{
 if !*super::retired::arrow_used()&&end_change{input_buffer::reovim_AppendToRedobuff(c"\x1b".as_ptr().cast(),crate::input::edit::edit_hf::buffers());super::lifecycle::reovim_stop_insert(end,0,0,(&raw const crate::input::edit::retired::reovim_insert_lifecycle_host));*super::retired::arrow_used()=true;}
 reovim_check_spell_redraw(h);
});
controller!(reovim_start_arrow,(end:*mut Position)->(),h,{reovim_start_arrow_common(end,true,h);});
controller!(reovim_start_arrow_with_change,(end:*mut Position,end_change:bool)->(),h,{
 reovim_start_arrow_common(end,end_change,h);if !end_change{input_buffer::reovim_AppendCharToRedobuff(7,crate::input::edit::edit_hf::buffers());input_buffer::reovim_AppendCharToRedobuff(85,crate::input::edit::edit_hf::buffers());}
});
controller!(reovim_stop_arrow,()->i32,h,{
 let e=&crate::input::edit::retired::reovim_edit_host;let b=&*crate::input::edit::edit_hf::buffers();let need=crate::input::edit::edit_hf::need_undo().cast_mut();
 if *super::retired::arrow_used(){
  *((&raw mut crate::startup::globals_retired::Insstart).cast::<crate::value::mbyte::Position>())= *cursor(e);if (*((&raw mut crate::startup::globals_retired::Insstart).cast::<crate::value::mbyte::Position>())).col>(*(&raw const crate::startup::globals_retired::Insstart_orig).cast::<crate::value::mbyte::Position>()).col&&!*need{*(&raw mut crate::input::edit::retired::update_Insstart_orig).cast::<bool>()=false;}
  *(&raw mut crate::input::edit::retired::Insstart_textlen).cast::<i32>()=crate::input::edit::retired::reovim_insert_line_width(current_line(h));
  if crate::storage::undo::reovim_undo_save_cursor((&raw const crate::storage::undo::retired::reovim_storage_undo_host).cast::<crate::storage::undo::UndoHost>())==1{*super::retired::arrow_used()=false;*need=false;}
  *(&raw mut crate::startup::globals_retired::ai_col).cast::<i32>()=0;
  if *(*crate::input::buffer::buffer_hf::state()).mode&0x200!=0{*(&raw mut crate::startup::globals_retired::orig_line_count).cast::<i32>()= *buffer(e).add(LINE_COUNT_OFFSET).cast::<i32>();*(&raw mut crate::startup::globals_retired::vr_lines_changed).cast::<i32>()=1;}
  input_buffer::reovim_ResetRedobuff(b);input_buffer::reovim_AppendToRedobuff(c"1i".as_ptr().cast(),b);*(&raw mut crate::input::edit::retired::new_insert_skip).cast::<i32>()=2;
 }else if *need&&crate::storage::undo::reovim_undo_save_cursor((&raw const crate::storage::undo::retired::reovim_storage_undo_host).cast::<crate::storage::undo::UndoHost>())==1{*need=false;}
 open_fold();i32::from(!(*super::retired::arrow_used()||*need))
});
controller!(reovim_echeck_abbr,(character:i32)->bool,h,{
 if *(&raw const crate::startup::globals_retired::p_paste).cast::<i32>()!=0||*super::retired::no_abbr()||*super::retired::arrow_used(){return false;}
 let e=&crate::input::edit::retired::reovim_edit_host;let position=cursor(e);super::super::mapping::reovim_check_abbr(character,current_line(h),(*position).col,if (*position).line==(*((&raw mut crate::startup::globals_retired::Insstart).cast::<crate::value::mbyte::Position>())).line{(*((&raw mut crate::startup::globals_retired::Insstart).cast::<crate::value::mbyte::Position>())).col}else{0},(&raw const crate::input::mapping::retired::reovim_mapping_host).cast::<crate::input::mapping::MappingHost>())
});
