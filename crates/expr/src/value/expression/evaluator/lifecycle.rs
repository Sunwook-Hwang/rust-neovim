//! Evaluator entrypoints and EXITFREE cleanup preserve native service order.
use super::*;
/// `VV_ARGV`
const ARGV_INDEX: i32 = 89;

macro_rules! lifecycle {
 ($name:ident,$symbol:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
  unsafe fn $name($($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Native evaluator arguments and build-specific cleanup services are valid.
  pub unsafe extern "C" fn $symbol(_host:*const c_void,$($arg:$ty),*)->$ret{unsafe{$name($($arg),*)}}
 };
}
lifecycle!(eval_init,reovim_lifecycle_init,()->(),{
 unsafe{vars::reovim_vars_init();userfunc::reovim_user_func_init();}
});
lifecycle!(eval_clear,reovim_lifecycle_clear,()->(),{
 unsafe{
  // Native eval_clear (EXITFREE): free_locales() is a no-op without HAVE_WORKING_LIBINTL,
  // which this build never defines (the removed cleanup table named it NULL).
  vars::reovim_vars_clear_all();
  crate::runtime::reovim_free_scriptnames();
  crate::runtime::reovim_free_autoload_scriptnames();
  gc::reovim_gc_collect(crate::value::expression::evaluator::eval_host::gc(),false);userfunc::reovim_user_free_all_functions();
 }
});
lifecycle!(eval_to_string,reovim_lifecycle_string,(source:*mut u8,join:bool,simple:bool)->*mut u8,{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{reovim_eval_to_string_eap(source,join,ptr::null_mut(),simple)}
});
lifecycle!(eval_expr,reovim_lifecycle_expression,(source:*mut u8,command:*mut c_void)->*mut Value,{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{parser::reovim_eval_expr_ext(source,command,false)}
});
lifecycle!(set_argv_var,reovim_lifecycle_argv,(argv:*mut *mut u8,count:i32)->(),{
 unsafe{
  let list=crate::value::reovim_tv_list_alloc(count as isize);(*list).lock=2;
  for i in 0..count{crate::value::reovim_tv_list_append_string(list,*argv.add(i as usize),-1);(*(*list).last).value.lock=2;}
  reovim_set_vim_var_list(ARGV_INDEX,list);
 }
});
lifecycle!(get_callback_depth,reovim_lifecycle_callback_depth,()->i32,{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{*crate::value::expression::evaluator::eval_host::callback_depth()}
});
lifecycle!(is_luafunc,reovim_lifecycle_luafunc,(partial:*mut Partial)->bool,{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{partial==crate::value::expression::evaluator::eval_host::lua_partial()}
});
lifecycle!(tv_is_luafunc,reovim_lifecycle_lua_value,(tv:*mut Value)->bool,{
 unsafe{(*tv).kind==PARTIAL && is_luafunc((*tv).data.pointer.cast())}
});
/// Pure Safe Rust formatter for `eval_fmt_source_name_line`: writes `"?"` when `source` is
/// `None`, or `"{source}:{line}"` truncated to `out.len() - 1` bytes with a trailing NUL.
pub fn format_source_name_line_bytes(source: Option<&[u8]>, line: i32, out: &mut [u8]) -> usize {
    let Some(limit) = out.len().checked_sub(1) else {
        return 0;
    };
    let mut offset = 0usize;
    let mut emit = |byte: u8| {
        if offset < limit {
            out[offset] = byte;
            offset += 1;
        }
    };
    match source {
        None => emit(b'?'),
        Some(text) => {
            for &byte in text {
                emit(byte);
            }
            emit(b':');
            if line < 0 {
                emit(b'-');
            }
            let mut magnitude = line.unsigned_abs();
            let mut digits = [0u8; 10];
            let mut n = 0usize;
            loop {
                digits[n] = b'0' + (magnitude % 10) as u8;
                n += 1;
                magnitude /= 10;
                if magnitude == 0 {
                    break;
                }
            }
            while n > 0 {
                n -= 1;
                emit(digits[n]);
            }
        }
    }
    out[offset] = 0;
    offset
}

lifecycle!(eval_fmt_source_name_line,reovim_lifecycle_source_name,(buffer:*mut u8,capacity:usize)->(),{
 // SAFETY: `exestack` is non-empty during execution and `buffer` is writable for `capacity` bytes.
 unsafe{
  let stack = super::retired::hosts::exestack.get().cast_const().cast::<GArray>();
  let entry=(*stack).data.cast::<provider::StackEntry>().add(((*stack).len-1) as usize);
  let source=(*entry).name;
  if capacity==0{return;}
  let out=core::slice::from_raw_parts_mut(buffer,capacity);
  let text=if source.is_null(){None}else{Some(core::ffi::CStr::from_ptr(source.cast()).to_bytes())};
  format_source_name_line_bytes(text,(*entry).line,out);
 }
});
