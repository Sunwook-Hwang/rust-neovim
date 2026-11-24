//! Context builtin type selection and transactional context replacement.
use super::*;
use crate::allocation::{self, AllocationHost, Arena};
use crate::decoration::{ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiString};
#[repr(C)]
pub struct Context {
    regs: ApiString,
    jumps: ApiString,
    bufs: ApiString,
    gvars: ApiString,
    funcs: ApiArray,
}
#[repr(C)]
pub struct ContextBuiltinHost {
    evaluator: *const EvaluatorHost,
    allocator: *const AllocationHost,
    all: *const i32,
    flags: [i32; 6],
    dictionary_kind: i32,
    no_error: i32,
    did_emsg: *mut i32,
    size: unsafe extern "C" fn() -> usize,
    get: unsafe extern "C" fn(usize) -> *mut Context,
    restore: unsafe extern "C" fn(*mut Context, i32) -> bool,
    save: unsafe extern "C" fn(*mut Context, i32),
    to_dict: unsafe extern "C" fn(*mut Context, *mut Arena) -> ApiDict,
    from_dict: unsafe extern "C" fn(ApiDict, *mut Context, *mut ApiError) -> i32,
    to_object: unsafe extern "C" fn(*mut Value, *mut Arena, bool) -> ApiObject,
    to_value: unsafe extern "C" fn(ApiObject, *mut Value, *mut ApiError),
    free_context: unsafe extern "C" fn(*mut Context),
    clear_error: unsafe extern "C" fn(*mut ApiError),
    invalid_index: unsafe extern "C" fn(),
}
macro_rules! context_builtin{
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  unsafe fn $name($h:&ContextBuiltinHost,$($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Native context storage, API objects and arena allocations satisfy the builtin contracts.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(host:*const ContextBuiltinHost,$($arg:$ty),*)->$ret{unsafe{$name(&*host,$($arg),*)}}
 };
}
unsafe fn values(h: &ContextBuiltinHost) -> &ValueHost {
    unsafe { &*(*(*h.evaluator).expression).value }
}
context_builtin!(f_ctxget,reovim_f_ctxget,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let v=values(h);let index=if (*args).kind==NUMBER{(*args).data.number as usize}else if (*args).kind!=UNKNOWN{(v.string_error)(c"E475: Invalid argument: %s".as_ptr().cast(),c"expected nothing or a Number as an argument".as_ptr().cast());return;}else{0};let ctx=(h.get)(index);if ctx.is_null(){(h.invalid_index)();return;}
  let mut arena=Arena{block:ptr::null_mut(),position:0,size:0};let dict=(h.to_dict)(ctx,&mut arena);let mut error=ApiError{kind:h.no_error,message:ptr::null_mut()};(h.to_value)(ApiObject{kind:h.dictionary_kind,data:ApiData{dict}},ret,&mut error);let memory=allocation::reovim_arena_finish(&mut arena,h.allocator);allocation::reovim_arena_mem_free(memory,h.allocator);(h.clear_error)(&mut error);
 }
});
context_builtin!(f_ctxpop,reovim_f_ctxpop,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let _=(args,ret);if !(h.restore)(ptr::null_mut(),*h.all){(values(h).message)(c"Context stack is empty".as_ptr().cast());}}
});
context_builtin!(f_ctxpush,reovim_f_ctxpush,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let _=ret;let v=values(h);let mut flags=*h.all;if (*args).kind==LIST{flags=0;let list=(*args).data.list;let mut item=if list.is_null(){ptr::null_mut()}else{(*list).first};while !item.is_null(){let tv=ptr::addr_of!((*item).value);if (*tv).kind==STRING && !(*tv).data.string.is_null(){let name=std::ffi::CStr::from_ptr((*tv).data.string.cast()).to_bytes();let flag=match name{b"regs"=>Some(0),b"jumps"=>Some(1),b"bufs"=>Some(2),b"gvars"=>Some(3),b"sfuncs"=>Some(4),b"funcs"=>Some(5),_=>None};if let Some(flag)=flag{flags|=h.flags[flag];}}item=(*item).next;}}
  else if (*args).kind!=UNKNOWN{(v.string_error)(c"E475: Invalid argument: %s".as_ptr().cast(),c"expected nothing or a List as an argument".as_ptr().cast());return;}(h.save)(ptr::null_mut(),flags);
 }
});
context_builtin!(f_ctxset,reovim_f_ctxset,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let _=ret;let v=values(h);if (*args).kind!=DICT{(v.string_error)(c"E475: Invalid argument: %s".as_ptr().cast(),c"expected dictionary as first argument".as_ptr().cast());return;}
  let index=if (*args.add(1)).kind==NUMBER{(*args.add(1)).data.number as usize}else if (*args.add(1)).kind!=UNKNOWN{(v.string_error)(c"E475: Invalid argument: %s".as_ptr().cast(),c"expected nothing or a Number as second argument".as_ptr().cast());return;}else{0};let ctx=(h.get)(index);if ctx.is_null(){(h.invalid_index)();return;}
  let saved=*h.did_emsg;*h.did_emsg=0;let mut arena=Arena{block:ptr::null_mut(),position:0,size:0};let dict=(h.to_object)(args,&mut arena,true).data.dict;let mut temporary=core::mem::MaybeUninit::<Context>::zeroed().assume_init();let mut error=ApiError{kind:h.no_error,message:ptr::null_mut()};(h.from_dict)(dict,&mut temporary,&mut error);
  if error.kind!=h.no_error{(v.string_error)(c"%s".as_ptr().cast(),error.message);(h.free_context)(&mut temporary);}else{(h.free_context)(ctx);ptr::copy_nonoverlapping(&temporary,ctx,1);}
  let memory=allocation::reovim_arena_finish(&mut arena,h.allocator);allocation::reovim_arena_mem_free(memory,h.allocator);(h.clear_error)(&mut error);*h.did_emsg=saved;
 }
});
context_builtin!(f_ctxsize,reovim_f_ctxsize,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{let _=args;(*ret).kind=NUMBER;(*ret).data.number=(h.size)() as i64;}});
crate::foundations::layout!(
    reovim_context_builtin_layout,
    ContextBuiltinHost {
        evaluator,
        allocator,
        all,
        flags,
        dictionary_kind,
        no_error,
        did_emsg,
        size,
        get,
        restore,
        save,
        to_dict,
        from_dict,
        to_object,
        to_value,
        free_context,
        clear_error,
        invalid_index
    },
    Context {
        regs,
        jumps,
        bufs,
        gvars,
        funcs
    },
    Arena {
        block,
        position,
        size
    },
    ApiError { kind, message },
    ApiObject { kind, data }
);

#[path = "context_builtins_funcs_retired.rs"]
pub(crate) mod context_builtins_funcs_retired;
