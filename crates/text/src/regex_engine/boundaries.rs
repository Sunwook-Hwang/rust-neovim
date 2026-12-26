//! Execution frontends share canonical regex state and allocation owners.
use super::{Match, Prog, program::Compiled};
use core::ptr;
use std::rc::Rc;
macro_rules! export {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$r:ident,$body:block)=>{
 /// # Safety
 /// Host and inputs follow the Native program,state and callback lifetime contracts.
#[allow(unused_unsafe)] pub unsafe fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
 };
}
pub fn reovim_regex_free_scratch() {
    super::cache::drain_unreferenced();
    super::regstack_clear();
    super::backpos_clear();
    super::clear_line_copy_buf();
    super::clear_previous_sub();
}
pub fn reovim_regex_cpo_flags() {
    super::reg_cpo_lit_set(i32::from(super::cpo_literal()));
}
export!(reovim_regex_multiline,(prog:*const Prog)->i32,_r,{prog.cast::<Compiled>().as_ref().map_or(0,|prog|(prog.flags&4)as i32)});
pub fn reovim_regex_word(character: i32) -> bool {
    super::reovim_regex_is_word_buf(character, super::rex_get().buf)
}
export!(reovim_regex_skip,(start:*mut u8,delimiter:i32,magic:i32)->*mut u8,r,{super::skip_regexp_ex(start,delimiter,magic,ptr::null_mut(),ptr::null_mut(),ptr::null_mut())});
export!(reovim_regex_exec,(matched:*mut Match,line:*const u8,col:i32)->bool,r,{super::vim_regexec_string(matched,line,col,false)});
export!(reovim_regex_exec_newlines,(matched:*mut Match,line:*const u8,col:i32)->bool,r,{super::vim_regexec_string(matched,line,col,true)});
export!(reovim_regex_exec_program,(prog:*mut *mut Prog,ignore_case:bool,line:*const u8,col:i32)->bool,r,{
    let mut matched=Match{prog:*prog,start:[ptr::null_mut();10],end:[ptr::null_mut();10],col:0,ic:ignore_case};
    let result=super::vim_regexec_string(&mut matched,line,col,false);
    *prog=matched.prog;result
});
export!(reovim_regex_free_program,(prog:*mut Prog)->(),_r,{
    // The handle is what `Rc::into_raw` gave in `Program::into_handle`.
    if !prog.is_null() { drop(super::Program(Rc::from_raw(prog.cast::<Compiled>()))); }
});
