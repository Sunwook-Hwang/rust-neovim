//! Provider dispatch preserves caller scope across reentrant Vimscript calls.
use super::*;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StackEntry {
    pub(crate) line: i32,
    pub(crate) name: *mut u8,
    pub(crate) kind: i32,
    pub(crate) info: *mut c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CallerScope {
    pub(super) script: parser::ScriptContext,
    pub(super) entry: StackEntry,
    pub(super) filename: *mut u8,
    pub(super) pattern: *mut u8,
    pub(super) full: bool,
    pub(super) buffer: i32,
    pub(super) call: *mut c_void,
}
#[repr(C)]
pub struct ProviderHost {
    evaluator: *const EvaluatorHost,
    pub(super) user: *const userfunc::UserFunctionHost,
    pub(super) scope: *mut CallerScope,
    pub(super) script: *const parser::ScriptContext,
    pub(super) stack: *const GArray,
    pub(super) filename: *const *mut u8,
    pub(super) pattern: *const *mut u8,
    pub(super) full: *const bool,
    pub(super) buffer: *const i32,
    pub(super) nesting: *mut i32,
    load_plugins: *const i32,
}
macro_rules! provider {
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  unsafe fn $name($h:&ProviderHost,$($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Host fields, caller scope and values obey native provider main-thread contracts.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(host:*const ProviderHost,$($arg:$ty),*)->$ret{unsafe{$name(&*host,$($arg),*)}}
 };
}
unsafe fn values(h: &ProviderHost) -> &ValueHost {
    unsafe { &*(*(*h.evaluator).expression).value }
}
unsafe fn name(buffer: &mut [u8], prefix: &[u8], middle: *const u8, suffix: &[u8]) -> i32 {
    unsafe {
        let text = std::ffi::CStr::from_ptr(middle.cast()).to_bytes();
        let mut count = 0;
        for part in [prefix, text, suffix] {
            for byte in part {
                if count + 1 < buffer.len() {
                    buffer[count] = *byte;
                }
                count += 1;
            }
        }
        buffer[count.min(buffer.len() - 1)] = 0;
        count as i32
    }
}
provider!(eval_has_provider,reovim_provider_has,(h,feature:*const u8,throw_fast:bool)->bool,{
 unsafe{
  let bytes=std::ffi::CStr::from_ptr(feature.cast()).to_bytes();
  if !matches!(bytes,b"clipboard"|b"python3"|b"python3_compiled"|b"python3_dynamic"|b"perl"|b"ruby"|b"node"){return false;}
  if throw_fast && !super::retired::hosts::nlua_is_deferred_safe(){super::retired::hosts::reovim_provider_diagnostic(0,ptr::null(),ptr::null());return false;}
  let mut normalized=[0u8;32];name(&mut normalized,b"",feature,b"");if let Some(i)=normalized.iter().position(|b|*b==b'_'){normalized[i]=0;}
  let mut buffer=[0u8;256];let mut tv=core::mem::MaybeUninit::<Value>::uninit();let mut len=name(&mut buffer,b"g:loaded_",normalized.as_ptr(),b"_provider");
  if reovim_eval_variable(h.evaluator,buffer.as_ptr(),len,tv.as_mut_ptr(),ptr::null_mut(),false,true)==0{
   len=name(&mut buffer,b"provider#",normalized.as_ptr(),b"#bogus");((*h.evaluator).autoload)(buffer.as_ptr(),len as usize,false);
   len=name(&mut buffer,b"g:loaded_",normalized.as_ptr(),b"_provider");
   if reovim_eval_variable(h.evaluator,buffer.as_ptr(),len,tv.as_mut_ptr(),ptr::null_mut(),false,true)==0{
    name(&mut buffer,b"provider#",normalized.as_ptr(),b"#Call");if !userfunc::reovim_user_find_func(h.user,buffer.as_ptr()).is_null() && *h.load_plugins!=0{super::retired::hosts::reovim_provider_diagnostic(1,normalized.as_ptr(),ptr::null());}return false;
   }
  }
  let mut ok=(*tv.as_ptr()).kind==NUMBER && (*tv.as_ptr()).data.number==2;
  if ok{name(&mut buffer,b"provider#",normalized.as_ptr(),b"#Call");if userfunc::reovim_user_find_func(h.user,buffer.as_ptr()).is_null(){super::retired::hosts::reovim_provider_diagnostic(2,normalized.as_ptr(),buffer.as_ptr());ok=false;}}
  ok
 }
});
provider!(eval_call_provider,reovim_provider_call,(h,key:*mut u8,method:*mut u8,arguments:*mut List,discard:bool)->Value,{
 unsafe{
  if !eval_has_provider(h,key,false){super::retired::hosts::reovim_provider_diagnostic(3,key,ptr::null());return Value{kind:NUMBER,lock:0,data:Payload{number:0}};}
  let mut buffer=[0u8;256];let len=name(&mut buffer,b"provider#",key,b"#Call");let saved=*h.scope;
  *h.scope=CallerScope{script:*h.script,entry:*(*h.stack).data.cast::<StackEntry>().add(((*h.stack).len-1) as usize),filename:*h.filename,pattern:*h.pattern,full:*h.full,buffer:*h.buffer,call:userfunc::reovim_user_get_current_funccal(h.user).cast()};
  let mut entry=core::mem::MaybeUninit::<userfunc::SavedCall>::uninit();userfunc::reovim_user_save_funccal(h.user,entry.as_mut_ptr());*h.nesting+=1;
  let mut args=[Value{kind:STRING,lock:0,data:Payload{string:method}},Value{kind:LIST,lock:0,data:Payload{list:arguments}},Value{kind:UNKNOWN,lock:0,data:Payload{number:0}}];let mut ret=Value{kind:UNKNOWN,lock:0,data:Payload{number:0}};
  if !arguments.is_null(){(*arguments).refs+=1;}
  let line=(*h.evaluator).cursor_line();let mut execution=FuncExec{firstline:line,lastline:line,..FuncExec::evaluated()};
  userfunc::reovim_user_call_func(h.user,buffer.as_ptr(),len,&mut ret,2,args.as_mut_ptr(),&mut execution);
  crate::value::reovim_tv_list_unref(values(h),arguments);userfunc::reovim_user_restore_funccal(h.user);*h.scope=saved;*h.nesting-=1;assert!(*h.nesting>=0);
  if discard{(values(h).clear)(&mut ret);}ret
 }
});
provider!(script_host_eval,reovim_provider_eval,(h,key:*mut u8,args:*mut Value,ret:*mut Value)->(),{
 unsafe{
  if (*h.evaluator).secure(){return;}
if (*args).kind!=STRING{(values(h).message)((values(h).translate_text)(c"E474: Invalid argument".as_ptr().cast()));return;}
  let list=crate::value::reovim_tv_list_alloc(values(h),1);crate::value::reovim_tv_list_append_string(values(h),list,(*args).data.string,-1);
  *ret=eval_call_provider(h,key,c"eval".as_ptr().cast_mut().cast(),list,false);
 }
});
crate::foundations::layout!(
    reovim_provider_layout,
    ProviderHost {
        evaluator,
        user,
        scope,
        script,
        stack,
        filename,
        pattern,
        full,
        buffer,
        nesting,
        load_plugins
    },
    StackEntry {
        line,
        name,
        kind,
        info
    },
    CallerScope {
        script,
        entry,
        filename,
        pattern,
        full,
        buffer,
        call
    }
);
provider!(f_py3eval,reovim_f_py3eval,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{script_host_eval(h,c"python3".as_ptr().cast_mut().cast(),args,ret)}});
provider!(f_perleval,reovim_f_perleval,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{script_host_eval(h,c"perl".as_ptr().cast_mut().cast(),args,ret)}});
provider!(f_rubyeval,reovim_f_rubyeval,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{script_host_eval(h,c"ruby".as_ptr().cast_mut().cast(),args,ret)}});

pub(crate) mod direct {
    use super::{List, Value, reovim_provider_call, reovim_provider_has};

    pub(crate) unsafe fn eval_call_provider(
        key: *mut u8,
        method: *mut u8,
        arguments: *mut List,
        discard: bool,
    ) -> Value {
        unsafe {
            reovim_provider_call(
                crate::host_tables::provider(),
                key,
                method,
                arguments,
                discard,
            )
        }
    }

    pub(crate) unsafe fn eval_has_provider(feature: *const u8, throw_fast: bool) -> bool {
        unsafe { reovim_provider_has(crate::host_tables::provider(), feature, throw_fast) }
    }
}
