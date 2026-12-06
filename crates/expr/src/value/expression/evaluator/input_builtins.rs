//! Input builtins use the existing Rust prompt and typeahead implementations directly.
#[allow(unused_imports)]
use self::input_builtins_funcs_retired::*;
use super::*;
use crate::value::abi_types::SavedTypeahead;
const OPTIONS: *const crate::options::OptionHost = (&raw const reovim_option_host).cast();
const STARS: *mut i32 = (&raw mut cmdline_star).cast();
const VERBOSE: *const i64 = (&raw const p_verbose).cast();
const ROW: *mut i32 = (&raw mut msg_row).cast();
const ROWS: *const i32 = (&raw const Rows).cast();
const LINES_LEFT: *mut i32 = (&raw mut lines_left).cast();
const SCROLL: *mut i32 = (&raw mut msg_scroll).cast();
const COMMAND_ROW: *const i32 = (&raw const cmdline_row).cast();
const MOUSE_ROW: *const i32 = (&raw const mouse_row).cast();
macro_rules! input_builtin{
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  unsafe fn $name($($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Native input state and values follow the builtin and typeahead contracts.
  pub unsafe extern "C" fn $symbol($($arg:$ty),*)->$ret{unsafe{$name($($arg),*)}}
 };
}
unsafe fn values() -> &'static ValueHost {
    &crate::value::typval_retired::reovim_value_host
}
unsafe fn string(tv: *const Value, buf: *mut u8) -> *const u8 {
    unsafe {
        let p = crate::value::reovim_tv_get_string_buf_chk(values(), tv, buf);
        if p.is_null() { values().empty() } else { p }
    }
}
input_builtin!(f_input,reovim_f_input,(h,args:*mut Value,ret:*mut Value)->(),{
    // SAFETY: Caller passes valid Vimscript `args`/`ret` pointers for `input()`.
    unsafe{crate::completion::reovim_get_user_input(args,ret,false,inputsecret_get(),OPTIONS)}
});
input_builtin!(f_inputdialog,reovim_f_inputdialog,(h,args:*mut Value,ret:*mut Value)->(),{
    // SAFETY: Caller passes valid Vimscript `args`/`ret` pointers for `inputdialog()`.
    unsafe{crate::completion::reovim_get_user_input(args,ret,true,inputsecret_get(),OPTIONS)}
});
input_builtin!(f_inputsecret,reovim_f_inputsecret,(h,args:*mut Value,ret:*mut Value)->(),{
    // SAFETY: Main-thread `STARS` counter and `args`/`ret` are valid for `inputsecret()`.
    unsafe{*STARS+=1;inputsecret_set(true);f_input(args,ret);*STARS-=1;inputsecret_set(false);}
});
input_builtin!(f_inputlist,reovim_f_inputlist,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let _v=values();if (*args).kind!=LIST{(crate::value::typval_retired::reovim_value_string_error)(c"E686: Argument of %s must be a List".as_ptr().cast(),c"inputlist()".as_ptr().cast());return;}
  funcs_retired::native::msg_ext_set_kind(c"confirm".as_ptr().cast());funcs_retired::native::msg_start();*ROW=*ROWS-1;*LINES_LEFT= *ROWS;*SCROLL=1;funcs_retired::native::msg_clr_eos();let list=(*args).data.list;let mut item=if list.is_null(){ptr::null_mut()}else{(*list).first};while !item.is_null(){let mut buf=[0u8;65];funcs_retired::native::msg_puts(string(ptr::addr_of!((*item).value),buf.as_mut_ptr()));if !input_builtins_funcs_retired::reovim_evaluator_input_messages() || !(*item).next.is_null(){funcs_retired::native::msg_putchar(10);}item=(*item).next;}
  let mut mouse=false;let mut selected=funcs_retired::native::prompt_for_input(ptr::null_mut(),0,false,&mut mouse);if mouse{selected=if list.is_null(){0}else{(*list).len}-(*COMMAND_ROW-*MOUSE_ROW);}(*ret).data.number=i64::from(selected);
 }
});
input_builtin!(f_inputsave,reovim_f_inputsave,(h,args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Saves typeahead buffer into ga_userinput array via L5 input downcall.
 unsafe{let _=(args,ret);let saved=ga_userinput_ptr();let p=garray::reovim_ga_append_via_ptr(values().array(),saved,core::mem::size_of::<SavedTypeahead>()).cast::<SavedTypeahead>();crate::upcalls_l5_input::reovim_upcall_l5i_buf_save_typeahead(p.cast());}
});
input_builtin!(f_inputrestore,reovim_f_inputrestore,(h,args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Restores typeahead buffer from ga_userinput array via L5 input downcall.
 unsafe{let _=args;let saved=ga_userinput_ptr();if (*saved).len!=0{(*saved).len-=1;crate::upcalls_l5_input::reovim_upcall_l5i_buf_restore_typeahead((*saved).data.cast::<SavedTypeahead>().offset((*saved).len as isize).cast());}else if *VERBOSE>1{funcs_retired::native::verb_msg(crate::value::typval_retired::reovim_value_translate(c"called inputrestore() more often than inputsave()".as_ptr().cast()));(*ret).data.number=1;}}
});
input_builtin!(f_feedkeys,reovim_f_feedkeys,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let _=ret;if vars::retired::reovim_evaluator_host.secure(){return;}let mut keybuf=[0u8;65];let mut flagbuf=[0u8;65];let keys=string(args,keybuf.as_mut_ptr());let flags=if (*args.add(1)).kind!=UNKNOWN{string(args.add(1),flagbuf.as_mut_ptr())}else{ptr::null()};funcs_retired::native::reovim_api_indirect_reovim_evaluator_input_feed(keys,flags);}
});
input_builtin!(f_fnameescape,reovim_f_fnameescape,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let mut buf=[0u8;65];(*ret).data.string=crate::completion::reovim_vim_strsave_fnameescape(string(args,buf.as_mut_ptr()),0,OPTIONS);(*ret).kind=STRING;}
});

#[path = "input_builtins_funcs_retired.rs"]
pub(crate) mod input_builtins_funcs_retired;
