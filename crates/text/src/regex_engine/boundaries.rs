//! Execution frontends share canonical regex state and allocation owners.
use core::ptr;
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
pub fn reovim_regex_word(character: i32) -> bool {
    super::reovim_regex_is_word_buf(character, super::rex_get().buf)
}
export!(reovim_regex_skip,(start:*mut u8,delimiter:i32,magic:i32)->*mut u8,r,{super::skip_regexp_ex(start,delimiter,magic,ptr::null_mut(),ptr::null_mut(),ptr::null_mut())});
