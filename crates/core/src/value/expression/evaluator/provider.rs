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
pub type ProviderHost = u8;
macro_rules! provider {
 ($name:ident,$symbol:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
  unsafe fn $name($($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Host fields, caller scope and values obey native provider main-thread contracts.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(_host:*const ProviderHost,$($arg:$ty),*)->$ret{unsafe{$name($($arg),*)}}
 };
}
unsafe fn values() -> &'static ValueHost {
    unsafe { &*(*(*crate::host_tables::evaluator()).expression).value }
}
fn user_host() -> *const userfunc::UserFunctionHost {
    (&raw const super::retired::hosts::reovim_user_function_host).cast()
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
provider!(eval_has_provider,reovim_provider_has,(feature:*const u8,throw_fast:bool)->bool,{
 unsafe{
  let ev = crate::host_tables::evaluator();
  let bytes=std::ffi::CStr::from_ptr(feature.cast()).to_bytes();
  if !matches!(bytes,b"clipboard"|b"python3"|b"python3_compiled"|b"python3_dynamic"|b"perl"|b"ruby"|b"node"){return false;}
  if throw_fast && !super::retired::hosts::nlua_is_deferred_safe(){super::retired::hosts::reovim_provider_diagnostic(0,ptr::null(),ptr::null());return false;}
  let mut normalized=[0u8;32];name(&mut normalized,b"",feature,b"");if let Some(i)=normalized.iter().position(|b|*b==b'_'){normalized[i]=0;}
  let mut buffer=[0u8;256];let mut tv=core::mem::MaybeUninit::<Value>::uninit();let mut len=name(&mut buffer,b"g:loaded_",normalized.as_ptr(),b"_provider");
  if reovim_eval_variable(ev,buffer.as_ptr(),len,tv.as_mut_ptr(),ptr::null_mut(),false,true)==0{
   len=name(&mut buffer,b"provider#",normalized.as_ptr(),b"#bogus");((*ev).autoload)(buffer.as_ptr(),len as usize,false);
   len=name(&mut buffer,b"g:loaded_",normalized.as_ptr(),b"_provider");
   if reovim_eval_variable(ev,buffer.as_ptr(),len,tv.as_mut_ptr(),ptr::null_mut(),false,true)==0{
    name(&mut buffer,b"provider#",normalized.as_ptr(),b"#Call");if !userfunc::reovim_user_find_func(user_host(),buffer.as_ptr()).is_null() && super::retired::hosts::p_lpl()!=0{super::retired::hosts::reovim_provider_diagnostic(1,normalized.as_ptr(),ptr::null());}return false;
   }
  }
  let mut ok=(*tv.as_ptr()).kind==NUMBER && (*tv.as_ptr()).data.number==2;
  if ok{name(&mut buffer,b"provider#",normalized.as_ptr(),b"#Call");if userfunc::reovim_user_find_func(user_host(),buffer.as_ptr()).is_null(){super::retired::hosts::reovim_provider_diagnostic(2,normalized.as_ptr(),buffer.as_ptr());ok=false;}}
  ok
 }
});
provider!(eval_call_provider,reovim_provider_call,(key:*mut u8,method:*mut u8,arguments:*mut List,discard:bool)->Value,{
 unsafe{
  use super::retired::hosts;
  if !eval_has_provider(key,false){hosts::reovim_provider_diagnostic(3,key,ptr::null());return Value{kind:NUMBER,lock:0,data:Payload{number:0}};}
  let ev = crate::host_tables::evaluator();
  let scope = (&raw mut hosts::provider_caller_scope).cast::<CallerScope>();
  let script = (&raw const hosts::current_sctx).cast::<parser::ScriptContext>();
  let stack = (&raw const hosts::exestack).cast::<GArray>();
  let mut buffer=[0u8;256];let len=name(&mut buffer,b"provider#",key,b"#Call");let saved=*scope;
  *scope=CallerScope{script:*script,entry:*(*stack).data.cast::<StackEntry>().add(((*stack).len-1) as usize),filename:*hosts::autocmd_fname_ptr(),pattern:*hosts::autocmd_match_ptr(),full:*hosts::autocmd_fname_full_ptr(),buffer:*hosts::autocmd_bufnr_ptr(),call:userfunc::reovim_user_get_current_funccal(user_host()).cast()};
  let mut entry=core::mem::MaybeUninit::<userfunc::SavedCall>::uninit();userfunc::reovim_user_save_funccal(user_host(),entry.as_mut_ptr());*hosts::provider_call_nesting_ptr()+=1;
  let mut args=[Value{kind:STRING,lock:0,data:Payload{string:method}},Value{kind:LIST,lock:0,data:Payload{list:arguments}},Value{kind:UNKNOWN,lock:0,data:Payload{number:0}}];let mut ret=Value{kind:UNKNOWN,lock:0,data:Payload{number:0}};
  if !arguments.is_null(){(*arguments).refs+=1;}
  let line=(*ev).cursor_line();let mut execution=FuncExec{firstline:line,lastline:line,..FuncExec::evaluated()};
  userfunc::reovim_user_call_func(user_host(),buffer.as_ptr(),len,&mut ret,2,args.as_mut_ptr(),&mut execution);
  crate::value::reovim_tv_list_unref(values(),arguments);userfunc::reovim_user_restore_funccal(user_host());*scope=saved;*hosts::provider_call_nesting_ptr()-=1;assert!(*hosts::provider_call_nesting_ptr()>=0);
  if discard{(values().clear)(&mut ret);}ret
 }
});
provider!(script_host_eval,reovim_provider_eval,(key:*mut u8,args:*mut Value,ret:*mut Value)->(),{
 unsafe{
  if (*crate::host_tables::evaluator()).secure(){return;}
if (*args).kind!=STRING{(values().message)((values().translate_text)(c"E474: Invalid argument".as_ptr().cast()));return;}
  let list=crate::value::reovim_tv_list_alloc(values(),1);crate::value::reovim_tv_list_append_string(values(),list,(*args).data.string,-1);
  *ret=eval_call_provider(key,c"eval".as_ptr().cast_mut().cast(),list,false);
 }
});
crate::foundations::layout!(
    reovim_provider_layout,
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
provider!(f_py3eval,reovim_f_py3eval,(args:*mut Value,ret:*mut Value)->(),{unsafe{script_host_eval(c"python3".as_ptr().cast_mut().cast(),args,ret)}});
provider!(f_perleval,reovim_f_perleval,(args:*mut Value,ret:*mut Value)->(),{unsafe{script_host_eval(c"perl".as_ptr().cast_mut().cast(),args,ret)}});
provider!(f_rubyeval,reovim_f_rubyeval,(args:*mut Value,ret:*mut Value)->(),{unsafe{script_host_eval(c"ruby".as_ptr().cast_mut().cast(),args,ret)}});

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
