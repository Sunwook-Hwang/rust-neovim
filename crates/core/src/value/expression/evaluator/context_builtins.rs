//! Context builtin type selection and transactional context replacement.
#[allow(unused_imports)]
use self::context_builtins_funcs_retired::*;
use super::*;
use crate::allocation::{self, AllocationHost, Arena};
use crate::decoration::{ApiArray, ApiData, ApiError, ApiObject, ApiString};
#[repr(C)]
pub struct Context {
    regs: ApiString,
    jumps: ApiString,
    bufs: ApiString,
    gvars: ApiString,
    funcs: ApiArray,
}
const ALLOCATOR: *const AllocationHost = &raw const reovim_allocation_host;
const ALL: *const i32 = &raw const kCtxAll;
const FLAGS: [i32; 6] = [1, 2, 4, 8, 16, 32];
const DICTIONARY_KIND: i32 = 6;
const NO_ERROR: i32 = -1;
const DID_EMSG: *mut i32 = (&raw mut did_emsg).cast();
macro_rules! context_builtin{
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  #[allow(unused_variables)]
  unsafe fn $name($($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Native context storage, API objects and arena allocations satisfy the builtin contracts.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol($($arg:$ty),*)->$ret{unsafe{$name($($arg),*)}}
 };
}
unsafe fn values() -> &'static ValueHost {
    unsafe { &*(*vars::retired::reovim_evaluator_host.expression).value }
}
context_builtin!(f_ctxget,reovim_f_ctxget,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let v=values();let index=if (*args).kind==NUMBER{(*args).data.number as usize}else if (*args).kind!=UNKNOWN{(crate::value::typval_retired::reovim_value_string_error)(c"E475: Invalid argument: %s".as_ptr().cast(),c"expected nothing or a Number as an argument".as_ptr().cast());return;}else{0};let ctx=funcs_retired::native::ctx_get(index);if ctx.is_null(){context_builtins_funcs_retired::reovim_context_invalid_index();return;}
  let mut arena=Arena{block:ptr::null_mut(),position:0,size:0};let dict=funcs_retired::native::ctx_to_dict(ctx,&mut arena);let mut error=ApiError{kind:NO_ERROR,message:ptr::null_mut()};funcs_retired::native::reovim_api_object_to_vim_native(ApiObject{kind:DICTIONARY_KIND,data:ApiData{dict}},ret,&mut error);let memory=allocation::reovim_arena_finish(&mut arena,ALLOCATOR);allocation::reovim_arena_mem_free(memory,ALLOCATOR);funcs_retired::native::reovim_api_api_clear_error_native(&mut error);
 }
});
context_builtin!(f_ctxpop,reovim_f_ctxpop,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let _=(args,ret);if !funcs_retired::native::ctx_restore(ptr::null_mut(),*ALL){(crate::value::typval_retired::reovim_value_message)(c"Context stack is empty".as_ptr().cast());}}
});
context_builtin!(f_ctxpush,reovim_f_ctxpush,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let _=ret;let v=values();let mut flags=*ALL;if (*args).kind==LIST{flags=0;let list=(*args).data.list;let mut item=if list.is_null(){ptr::null_mut()}else{(*list).first};while !item.is_null(){let tv=ptr::addr_of!((*item).value);if (*tv).kind==STRING && !(*tv).data.string.is_null(){let name=std::ffi::CStr::from_ptr((*tv).data.string.cast()).to_bytes();let flag=match name{b"regs"=>Some(0),b"jumps"=>Some(1),b"bufs"=>Some(2),b"gvars"=>Some(3),b"sfuncs"=>Some(4),b"funcs"=>Some(5),_=>None};if let Some(flag)=flag{flags|=FLAGS[flag];}}item=(*item).next;}}
  else if (*args).kind!=UNKNOWN{(crate::value::typval_retired::reovim_value_string_error)(c"E475: Invalid argument: %s".as_ptr().cast(),c"expected nothing or a List as an argument".as_ptr().cast());return;}funcs_retired::native::ctx_save(ptr::null_mut(),flags);
 }
});
context_builtin!(f_ctxset,reovim_f_ctxset,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let _=ret;let v=values();if (*args).kind!=DICT{(crate::value::typval_retired::reovim_value_string_error)(c"E475: Invalid argument: %s".as_ptr().cast(),c"expected dictionary as first argument".as_ptr().cast());return;}
  let index=if (*args.add(1)).kind==NUMBER{(*args.add(1)).data.number as usize}else if (*args.add(1)).kind!=UNKNOWN{(crate::value::typval_retired::reovim_value_string_error)(c"E475: Invalid argument: %s".as_ptr().cast(),c"expected nothing or a Number as second argument".as_ptr().cast());return;}else{0};let ctx=funcs_retired::native::ctx_get(index);if ctx.is_null(){context_builtins_funcs_retired::reovim_context_invalid_index();return;}
  let saved=*DID_EMSG;*DID_EMSG=0;let mut arena=Arena{block:ptr::null_mut(),position:0,size:0};let dict=funcs_retired::native::reovim_api_vim_to_object_native(args,&mut arena,true).data.dict;let mut temporary=core::mem::MaybeUninit::<Context>::zeroed().assume_init();let mut error=ApiError{kind:NO_ERROR,message:ptr::null_mut()};funcs_retired::native::ctx_from_dict(dict,&mut temporary,&mut error);
  if error.kind!=NO_ERROR{(crate::value::typval_retired::reovim_value_string_error)(c"%s".as_ptr().cast(),error.message);funcs_retired::native::ctx_free(&mut temporary);}else{funcs_retired::native::ctx_free(ctx);ptr::copy_nonoverlapping(&temporary,ctx,1);}
  let memory=allocation::reovim_arena_finish(&mut arena,ALLOCATOR);allocation::reovim_arena_mem_free(memory,ALLOCATOR);funcs_retired::native::reovim_api_api_clear_error_native(&mut error);*DID_EMSG=saved;
 }
});
context_builtin!(f_ctxsize,reovim_f_ctxsize,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{let _=args;(*ret).kind=NUMBER;(*ret).data.number=funcs_retired::native::ctx_size() as i64;}});

#[path = "context_builtins_funcs_retired.rs"]
pub(crate) mod context_builtins_funcs_retired;
