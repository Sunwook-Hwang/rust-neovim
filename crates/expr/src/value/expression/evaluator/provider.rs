//! Provider dispatch preserves caller scope across reentrant Vimscript calls.
use super::*;
pub use crate::value::expr_types::StackEntry;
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
  pub unsafe extern "C" fn $symbol(_host:*const ProviderHost,$($arg:$ty),*)->$ret{unsafe{$name($($arg),*)}}
 };
}
fn format_provider_name(buffer: &mut [u8], prefix: &[u8], middle: &[u8], suffix: &[u8]) -> i32 {
    let mut count = 0usize;
    for part in [prefix, middle, suffix] {
        for &byte in part {
            if count + 1 < buffer.len() {
                buffer[count] = byte;
            }
            count += 1;
        }
    }
    if !buffer.is_empty() {
        buffer[count.min(buffer.len() - 1)] = 0;
    }
    count as i32
}
provider!(eval_has_provider,reovim_provider_has,(feature:*const u8,throw_fast:bool)->bool,{
 unsafe{
  let bytes=std::ffi::CStr::from_ptr(feature.cast()).to_bytes();
  if !matches!(bytes,b"clipboard"|b"python3"|b"python3_compiled"|b"python3_dynamic"|b"perl"|b"ruby"|b"node"){return false;}
  if throw_fast && !super::retired::hosts::nlua_is_deferred_safe(){super::retired::hosts::reovim_provider_diagnostic(0,ptr::null(),ptr::null());return false;}
  let mut normalized=[0u8;32];let norm_len=(format_provider_name(&mut normalized,b"",bytes,b"") as usize).min(normalized.len()-1);let norm_end=normalized[..norm_len].iter().position(|b|*b==b'_').unwrap_or(norm_len);normalized[norm_end]=0;let norm_slice=&normalized[..norm_end];
  let mut buffer=[0u8;256];let mut tv=core::mem::MaybeUninit::<Value>::uninit();let mut len=format_provider_name(&mut buffer,b"g:loaded_",norm_slice,b"_provider");
  if reovim_eval_variable(buffer.as_ptr(),len,tv.as_mut_ptr(),ptr::null_mut(),false,true)==0{
   let native=false;
   if !native{len=format_provider_name(&mut buffer,b"provider#",norm_slice,b"#bogus");crate::runtime::retired::c_script_autoload(buffer.as_ptr(),len as usize,false);}
   len=format_provider_name(&mut buffer,b"g:loaded_",norm_slice,b"_provider");
   if reovim_eval_variable(buffer.as_ptr(),len,tv.as_mut_ptr(),ptr::null_mut(),false,true)==0{
    format_provider_name(&mut buffer,b"provider#",norm_slice,b"#Call");if !userfunc::reovim_user_find_func(buffer.as_ptr()).is_null() && *crate::startup::globals_retired::p_lpl.get().cast_const().cast::<i32>()!=0{super::retired::hosts::reovim_provider_diagnostic(1,normalized.as_ptr(),ptr::null());}return false;
   }
  }
  let mut ok=(*tv.as_ptr()).kind==NUMBER && (*tv.as_ptr()).data.number==2;
  if ok{format_provider_name(&mut buffer,b"provider#",norm_slice,b"#Call");if userfunc::reovim_user_find_func(buffer.as_ptr()).is_null(){super::retired::hosts::reovim_provider_diagnostic(2,normalized.as_ptr(),buffer.as_ptr());ok=false;}}
  ok
 }
});

provider!(eval_call_provider,reovim_provider_call,(key:*mut u8,method:*mut u8,arguments:*mut List,discard:bool)->Value,{
 unsafe{
  use super::retired::hosts;
  if !eval_has_provider(key,false){hosts::reovim_provider_diagnostic(3,key,ptr::null());return Value{kind:NUMBER,lock:0,data:Payload{number:0}};}
  let scope = hosts::provider_caller_scope.get().cast::<CallerScope>();
  let script = hosts::current_sctx.get().cast_const().cast::<parser::ScriptContext>();
  let stack = hosts::exestack.get().cast_const().cast::<GArray>();
  let key_bytes=std::ffi::CStr::from_ptr(key.cast()).to_bytes();
  let mut buffer=[0u8;256];let len=format_provider_name(&mut buffer,b"provider#",key_bytes,b"#Call");let saved=*scope;
  *scope=CallerScope{script:*script,entry:*(*stack).data.cast::<StackEntry>().add(((*stack).len-1) as usize),filename:*hosts::autocmd_fname_ptr(),pattern:*hosts::autocmd_match_ptr(),full:reovim_base::editor_globals::autocmd_fname_full()!=0,buffer:reovim_base::editor_globals::autocmd_bufnr(),call:userfunc::reovim_user_get_current_funccal().cast()};
  let mut entry=core::mem::MaybeUninit::<userfunc::SavedCall>::uninit();userfunc::reovim_user_save_funccal(entry.as_mut_ptr());reovim_base::editor_globals::set_provider_call_nesting(reovim_base::editor_globals::provider_call_nesting()+1);
  let mut args=[Value{kind:STRING,lock:0,data:Payload{string:method}},Value{kind:LIST,lock:0,data:Payload{list:arguments}},Value{kind:UNKNOWN,lock:0,data:Payload{number:0}}];let mut ret=Value{kind:UNKNOWN,lock:0,data:Payload{number:0}};
  if !arguments.is_null(){(*arguments).refs+=1;}
  let line=crate::value::expression::evaluator::eval_host::cursor_line();let mut execution=FuncExec{firstline:line,lastline:line,..FuncExec::evaluated()};
  userfunc::reovim_user_call_func(buffer.as_ptr(),len,&mut ret,2,args.as_mut_ptr(),&mut execution);
  crate::value::reovim_tv_list_unref(arguments);userfunc::reovim_user_restore_funccal();*scope=saved;reovim_base::editor_globals::set_provider_call_nesting(reovim_base::editor_globals::provider_call_nesting()-1);assert!(reovim_base::editor_globals::provider_call_nesting()>=0);
  if discard{crate::value::typval_retired::entry_tv_clear(&mut ret);}ret
 }
});
provider!(script_host_eval,reovim_provider_eval,(key:*mut u8,args:*mut Value,ret:*mut Value)->(),{
 unsafe{
  if crate::value::expression::evaluator::eval_host::secure(){return;}
if (*args).kind!=STRING{(crate::value::typval_retired::reovim_value_message)(crate::value::typval_retired::reovim_value_translate(c"E474: Invalid argument".as_ptr().cast()));return;}
  let list=crate::value::reovim_tv_list_alloc(1);crate::value::reovim_tv_list_append_string(list,(*args).data.string,-1);
  *ret=eval_call_provider(key,c"eval".as_ptr().cast_mut().cast(),list,false);
 }
});
provider!(f_py3eval,reovim_f_py3eval,(args:*mut Value,ret:*mut Value)->(),{unsafe{script_host_eval(c"python3".as_ptr().cast_mut().cast(),args,ret)}});
provider!(f_perleval,reovim_f_perleval,(args:*mut Value,ret:*mut Value)->(),{unsafe{script_host_eval(c"perl".as_ptr().cast_mut().cast(),args,ret)}});
provider!(f_rubyeval,reovim_f_rubyeval,(args:*mut Value,ret:*mut Value)->(),{unsafe{script_host_eval(c"ruby".as_ptr().cast_mut().cast(),args,ret)}});

pub mod direct {
    use super::{List, Value, reovim_provider_call, reovim_provider_has};

    pub unsafe fn eval_call_provider(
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

    pub unsafe fn eval_has_provider(feature: *const u8, throw_fast: bool) -> bool {
        unsafe { reovim_provider_has(crate::host_tables::provider(), feature, throw_fast) }
    }
}

#[cfg(test)]
mod provider_name_tests {
    use super::format_provider_name;

    #[test]
    fn format_provider_name_concatenates_and_truncates_with_nul() {
        let mut buf = [0xffu8; 32];
        let n = format_provider_name(&mut buf, b"provider#", b"python3", b"#Call");
        assert_eq!(n, 21);
        assert_eq!(&buf[..22], b"provider#python3#Call\0");

        let mut small = [0xffu8; 8];
        let n = format_provider_name(&mut small, b"g:loaded_", b"node", b"_provider");
        assert_eq!(n, 22);
        assert_eq!(&small, b"g:loade\0");
    }
}
