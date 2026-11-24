//! Buffer argument lookup preserves temporary option and diagnostic state.
use super::*;
#[repr(C)]
pub struct BufferBuiltinHost {
    evaluator: *const EvaluatorHost,
    current: *const *mut c_void,
    last: *const *mut c_void,
    magic: *mut i32,
    compatibility: *mut *mut u8,
    empty: *mut u8,
    emsg_off: *mut i32,
    number: unsafe extern "C" fn(i32) -> *mut c_void,
    pattern: unsafe extern "C" fn(*const u8, *const u8, bool, bool, bool) -> i32,
    expand: unsafe extern "C" fn(*mut Value) -> *mut c_void,
}
macro_rules! buffer_builtin{
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  unsafe fn $name($h:&BufferBuiltinHost,$($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Host state is native main-thread state and the value obeys its active type.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(host:*const BufferBuiltinHost,$($arg:$ty),*)->$ret{unsafe{$name(&*host,$($arg),*)}}
 };
}
buffer_builtin!(tv_get_buf,reovim_tv_get_buf,(h,tv:*mut Value,current_tab:i32)->*mut c_void,{
 unsafe{
  if (*tv).kind==NUMBER{return (h.number)((*tv).data.number as i32);}
if (*tv).kind!=STRING{return ptr::null_mut();}
  let name=(*tv).data.string;if name.is_null() || *name==0{return *h.current;}
if *name==b'$' && *name.add(1)==0{return *h.last;}
  let saved_magic=*h.magic;*h.magic=1;let saved_compat=*h.compatibility;*h.compatibility=h.empty;
  let number=(h.pattern)(name,name.add(garray::string_len(name)),true,false,current_tab!=0);let mut buffer=(h.number)(number);
  *h.magic=saved_magic;*h.compatibility=saved_compat;if buffer.is_null(){buffer=(h.expand)(tv);}buffer
 }
});
buffer_builtin!(tv_get_buf_from_arg,reovim_tv_get_buf_from_arg,(h,tv:*mut Value)->*mut c_void,{
 unsafe{if !crate::value::expression::reovim_tv_check_str_or_nr((*h.evaluator).expression,tv){return ptr::null_mut();}*h.emsg_off+=1;let buffer=tv_get_buf(h,tv,0);*h.emsg_off-=1;buffer}
});
buffer_builtin!(get_buf_arg,reovim_get_buf_arg,(h,tv:*mut Value)->*mut c_void,{
 unsafe{*h.emsg_off+=1;let buffer=tv_get_buf(h,tv,0);*h.emsg_off-=1;if buffer.is_null(){let v=&*(*(*h.evaluator).expression).value;let mut numbuf=[0u8;65];let text=crate::value::reovim_tv_get_string_buf_chk(v,tv,numbuf.as_mut_ptr());(v.string_error)(c"E158: Invalid buffer name: %s".as_ptr().cast(),if text.is_null(){v.empty}else{text});}buffer}
});
crate::foundations::layout!(
    reovim_buffer_builtin_layout,
    BufferBuiltinHost {
        evaluator,
        current,
        last,
        magic,
        compatibility,
        empty,
        emsg_off,
        number,
        pattern,
        expand
    }
);

#[path = "buffer_builtins_funcs_retired.rs"]
pub(crate) mod buffer_builtins_funcs_retired;
