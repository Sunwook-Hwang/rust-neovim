//! Input builtins use the existing Rust prompt and typeahead implementations directly.
use super::*;
use crate::input::buffer::{self, BufferHost, SavedTypeahead};
#[repr(C)]
pub struct InputBuiltinHost {
    evaluator: *const EvaluatorHost,
    options: *const crate::options::OptionHost,
    buffer: *const BufferHost,
    saved: *mut GArray,
    secret: *mut bool,
    stars: *mut i32,
    verbose: *const i64,
    row: *mut i32,
    rows: *const i32,
    lines_left: *mut i32,
    scroll: *mut i32,
    command_row: *const i32,
    mouse_row: *const i32,
    kind: unsafe extern "C" fn(*const u8),
    start: unsafe extern "C" fn(),
    clear: unsafe extern "C" fn(),
    puts: unsafe extern "C" fn(*const u8),
    putchar: unsafe extern "C" fn(i32),
    has_messages: unsafe extern "C" fn() -> bool,
    prompt: unsafe extern "C" fn(*mut u8, i32, bool, *mut bool) -> i32,
    verbose_message: unsafe extern "C" fn(*const u8) -> i32,
    feed: unsafe extern "C" fn(*const u8, *const u8),
}
macro_rules! input_builtin{
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  unsafe fn $name($h:&InputBuiltinHost,$($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Native input state and values follow the builtin and typeahead contracts.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(host:*const InputBuiltinHost,$($arg:$ty),*)->$ret{unsafe{$name(&*host,$($arg),*)}}
 };
}
unsafe fn values(h: &InputBuiltinHost) -> &ValueHost {
    unsafe { &*(*(*h.evaluator).expression).value }
}
unsafe fn string(h: &InputBuiltinHost, tv: *const Value, buf: *mut u8) -> *const u8 {
    unsafe {
        let p = crate::value::reovim_tv_get_string_buf_chk(values(h), tv, buf);
        if p.is_null() { values(h).empty } else { p }
    }
}
input_builtin!(f_input,reovim_f_input,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{crate::completion::reovim_get_user_input(args,ret,false,*h.secret,h.options)}});
input_builtin!(f_inputdialog,reovim_f_inputdialog,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{crate::completion::reovim_get_user_input(args,ret,true,*h.secret,h.options)}});
input_builtin!(f_inputsecret,reovim_f_inputsecret,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{*h.stars+=1;*h.secret=true;f_input(h,args,ret);*h.stars-=1;*h.secret=false;}
});
input_builtin!(f_inputlist,reovim_f_inputlist,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let v=values(h);if (*args).kind!=LIST{(v.string_error)(c"E686: Argument of %s must be a List".as_ptr().cast(),c"inputlist()".as_ptr().cast());return;}
  (h.kind)(c"confirm".as_ptr().cast());(h.start)();*h.row=*h.rows-1;*h.lines_left= *h.rows;*h.scroll=1;(h.clear)();let list=(*args).data.list;let mut item=if list.is_null(){ptr::null_mut()}else{(*list).first};while !item.is_null(){let mut buf=[0u8;65];(h.puts)(string(h,ptr::addr_of!((*item).value),buf.as_mut_ptr()));if !(h.has_messages)() || !(*item).next.is_null(){(h.putchar)(10);}item=(*item).next;}
  let mut mouse=false;let mut selected=(h.prompt)(ptr::null_mut(),0,false,&mut mouse);if mouse{selected=if list.is_null(){0}else{(*list).len}-(*h.command_row-*h.mouse_row);}(*ret).data.number=i64::from(selected);
 }
});
input_builtin!(f_inputsave,reovim_f_inputsave,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let _=(args,ret);let p=garray::reovim_ga_append_via_ptr(values(h).array,h.saved,core::mem::size_of::<SavedTypeahead>()).cast::<SavedTypeahead>();buffer::reovim_save_typeahead(p,h.buffer);}
});
input_builtin!(f_inputrestore,reovim_f_inputrestore,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let _=args;if (*h.saved).len!=0{(*h.saved).len-=1;buffer::reovim_restore_typeahead((*h.saved).data.cast::<SavedTypeahead>().offset((*h.saved).len as isize),h.buffer);}else if *h.verbose>1{(h.verbose_message)((values(h).translate_text)(c"called inputrestore() more often than inputsave()".as_ptr().cast()));(*ret).data.number=1;}}
});
input_builtin!(f_feedkeys,reovim_f_feedkeys,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let _=ret;if (*h.evaluator).secure(){return;}let mut keybuf=[0u8;65];let mut flagbuf=[0u8;65];let keys=string(h,args,keybuf.as_mut_ptr());let flags=if (*args.add(1)).kind!=UNKNOWN{string(h,args.add(1),flagbuf.as_mut_ptr())}else{ptr::null()};(h.feed)(keys,flags);}
});
input_builtin!(f_fnameescape,reovim_f_fnameescape,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let mut buf=[0u8;65];(*ret).data.string=crate::completion::reovim_vim_strsave_fnameescape(string(h,args,buf.as_mut_ptr()),0,h.options);(*ret).kind=STRING;}
});
crate::foundations::layout!(
    reovim_input_builtin_layout,
    InputBuiltinHost {
        evaluator,
        options,
        buffer,
        saved,
        secret,
        stars,
        verbose,
        row,
        rows,
        lines_left,
        scroll,
        command_row,
        mouse_row,
        kind,
        start,
        clear,
        puts,
        putchar,
        has_messages,
        prompt,
        verbose_message,
        feed
    }
);

#[path = "input_builtins_funcs_retired.rs"]
pub(crate) mod input_builtins_funcs_retired;
