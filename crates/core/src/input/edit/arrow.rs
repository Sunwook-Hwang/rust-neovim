//! Insert arrow boundaries retain undo/redo ordering and re-read Native state after services.
use super::*;
use crate::input::buffer as input_buffer;
#[repr(C)]
pub struct ArrowHost {
    pub edit: *const EditHost,
    pub undo: *const crate::storage::undo::UndoHost,
    pub arrow: *mut bool,
    pub start: *mut Position,
    pub original_start: *const Position,
    pub update_original: *mut bool,
    pub start_width: *mut i32,
    pub indent_column: *mut i32,
    pub original_lines: *mut i32,
    pub changed_lines: *mut i32,
    pub skip: *mut i32,
    pub spell_line: *mut i32,
    pub paste: *const i32,
    pub no_abbreviation: *const bool,
    pub mappings: *const super::super::mapping::MappingHost,
    pub line_count_offset: usize,
    pub line_width: unsafe extern "C" fn(*mut u8) -> i32,
    pub lifecycle: *const super::lifecycle::LifecycleHost,
}
impl ArrowHost {
    #[inline]
    pub(crate) unsafe fn open_fold(&self) {
        unsafe { crate::fold::reovim_fold_open_cursor(&raw const super::reovim_fold_query_host) }
    }
    #[inline]
    pub(crate) unsafe fn redraw_line(&self, window: *mut c_void, line: i32) {
        unsafe {
            let m = super::messages(&*self.edit);
            crate::screen::reovim_redraw_winline(window, line, (*m).screen)
        }
    }
}

pub(crate) unsafe fn current_line(h: &ArrowHost) -> *mut u8 {
    unsafe {
        let change = &crate::storage::change::retired::reovim_storage_change_host;
        crate::storage::memline::reovim_ml_get((*cursor(&*h.edit)).line, change.memline)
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
controller!(reovim_check_spell_redraw,()->(),h,{
 if *h.spell_line!=0{let line= *h.spell_line;*h.spell_line=0;h.redraw_line(*(*(*h.edit).buffers).current_window,line);}
});
controller!(reovim_start_arrow_common,(end:*mut Position,end_change:bool)->(),h,{
 if !*super::retired::arrow_used()&&end_change{input_buffer::reovim_AppendToRedobuff(c"\x1b".as_ptr().cast(),(*h.edit).buffers);super::lifecycle::reovim_stop_insert(end,0,0,h.lifecycle);*super::retired::arrow_used()=true;}
 reovim_check_spell_redraw(h);
});
controller!(reovim_start_arrow,(end:*mut Position)->(),h,{reovim_start_arrow_common(end,true,h);});
controller!(reovim_start_arrow_with_change,(end:*mut Position,end_change:bool)->(),h,{
 reovim_start_arrow_common(end,end_change,h);if !end_change{input_buffer::reovim_AppendCharToRedobuff(7,(*h.edit).buffers);input_buffer::reovim_AppendCharToRedobuff(85,(*h.edit).buffers);}
});
controller!(reovim_stop_arrow,()->i32,h,{
 let e=&*h.edit;let b=&*e.buffers;let need=e.need_undo.cast_mut();
 if *super::retired::arrow_used(){
  *h.start= *cursor(e);if (*h.start).col>(*h.original_start).col&&!*need{*h.update_original=false;}
  *h.start_width=(h.line_width)(current_line(h));
  if crate::storage::undo::reovim_undo_save_cursor(h.undo)==1{*super::retired::arrow_used()=false;*need=false;}
  *h.indent_column=0;
  if *(*b.state).mode&0x200!=0{*h.original_lines= *buffer(e).add(h.line_count_offset).cast::<i32>();*h.changed_lines=1;}
  input_buffer::reovim_ResetRedobuff(b);input_buffer::reovim_AppendToRedobuff(c"1i".as_ptr().cast(),b);*h.skip=2;
 }else if *need&&crate::storage::undo::reovim_undo_save_cursor(h.undo)==1{*need=false;}
 h.open_fold();i32::from(!(*super::retired::arrow_used()||*need))
});
controller!(reovim_echeck_abbr,(character:i32)->bool,h,{
 if *h.paste!=0||*super::retired::no_abbr()||*super::retired::arrow_used(){return false;}
 let e=&*h.edit;let position=cursor(e);super::super::mapping::reovim_check_abbr(character,current_line(h),(*position).col,if (*position).line==(*h.start).line{(*h.start).col}else{0},h.mappings)
});
