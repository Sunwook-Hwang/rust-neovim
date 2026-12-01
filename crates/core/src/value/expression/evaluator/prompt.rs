//! Prompt submission prepares buffer state before entering reentrant callbacks.
use super::retired::hosts;
use super::*;
pub type PromptHost = u8;
/// `offsetof(buf_T, b_ml.ml_line_count)`, `b_prompt_start.mark.lnum`, `b_prompt_start.mark.col`,
/// `b_prompt_callback`, `b_prompt_interrupt`, `b_prompt_append_new_line`; `offsetof(win_T, w_cursor.lnum)`
const OFFSETS: [usize; 7] = [8, 11224, 11228, 11184, 11200, 11216, 136];
const LINES: usize = 0;
const START_LINE: usize = 1;
const START_COLUMN: usize = 2;
const CALLBACK: usize = 3;
const INTERRUPT: usize = 4;
const APPEND_LINE: usize = 5;
const CURSOR: usize = 6;
unsafe fn values() -> &'static ValueHost {
    &crate::value::typval_retired::reovim_value_host
}
fn lookup_host() -> *const buffer_builtins::BufferBuiltinHost {
    (&raw const hosts::reovim_buffer_builtin_host).cast()
}
unsafe fn field<T>(b: *mut u8, i: usize) -> *mut T {
    unsafe { b.add(OFFSETS[i]).cast() }
}
macro_rules! prompt {
 ($name:ident,$symbol:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
  unsafe fn $name($($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Host offsets and services obey the pinned main-thread prompt contract.
  pub unsafe extern "C" fn $symbol(_host:*const PromptHost,$($arg:$ty),*)->$ret{unsafe{$name($($arg),*)}}
 };
}
prompt!(prompt_get_input,reovim_prompt_input,(b:*mut u8)->*mut u8,{
 unsafe{
  if !hosts::bt_prompt(b.cast()){return ptr::null_mut();}
  let first=*field::<i32>(b,START_LINE);let last=*field::<i32>(b,LINES);let mut text=crate::storage::memline::native::ml_get_buf(b.cast(),first);
  let column=*field::<i32>(b,START_COLUMN);
  let mut used=garray::string_len(text);
  if used as i32>=column{
   text=text.offset(column as isize);
   // Valid native columns use the already known suffix length. Retain the
   // original scan for a negative offset rather than assuming byte ownership.
   used=if column>=0{used-column as usize}else{garray::string_len(text)};
  }
  let allocator=&*values().array();
  let mut capacity=used+1;
  let mut full=crate::allocation::xmalloc(capacity).cast::<u8>();
  ptr::copy_nonoverlapping(text,full,used+1);
  // ml_get_buf storage is consumed within each iteration. Native allocation
  // services retain ownership; no line pointer survives the next line lookup.
  for line in first+1..=last{
   let text=crate::storage::memline::native::ml_get_buf(b.cast(),line);
   let length=garray::string_len(text);
   let required=used+length+2;
   if required>capacity{
    capacity=required.max(capacity.saturating_mul(2));
    full=allocator.realloc(full.cast(),capacity).cast();
   }
   *full.add(used)=b'\n';
   ptr::copy_nonoverlapping(text,full.add(used+1),length+1);
   used+=length+1;
  }
  full
 }
});
prompt!(prompt_invoke_callback,reovim_prompt_submit,()->(),{
 unsafe{
  let curbuf = hosts::curbuf().cast::<u8>();
  let curwin = hosts::curwin().cast::<u8>();
  let line=*field::<i32>(curbuf,LINES);let input=prompt_get_input(curbuf);if input.is_null(){return;}
  crate::storage::memline::native::ml_append(line,c"".as_ptr().cast_mut().cast(),0,false);crate::storage::change::retired::appended_lines_mark(line,1);
  let cursor=field::<i32>(curwin,CURSOR);*cursor=line+1;*cursor.add(1)=0;
  *field::<i32>(curbuf,START_LINE)=line+1;
  let cb=field::<Callback>(curbuf,CALLBACK);
  if (*cb).kind==0{crate::allocation::xfree(input.cast());}
  else{
   let mut argv=[Value{kind:STRING,lock:0,data:Payload{string:input}},Value{kind:UNKNOWN,lock:0,data:Payload{number:0}}];let mut ret=core::mem::MaybeUninit::<Value>::uninit();
   reovim_callback_call(crate::host_tables::evaluator(),cb,1,argv.as_mut_ptr(),ret.as_mut_ptr());crate::value::typval_retired::entry_tv_clear(&mut argv[0]);crate::value::typval_retired::entry_tv_clear(ret.as_mut_ptr());
  }
  crate::storage::undo::retired::entry_u_clearallandblockfree(curbuf.cast());*field::<i32>(curbuf,START_LINE)= *field::<i32>(curbuf,LINES);*field::<bool>(curbuf,APPEND_LINE)=true;
 }
});
prompt!(invoke_prompt_interrupt,reovim_prompt_interrupt,()->bool,{
 unsafe{
  let curbuf = hosts::curbuf().cast::<u8>();
  let cb=field::<Callback>(curbuf,INTERRUPT);if (*cb).kind==0{return false;}
  let mut argv=Value{kind:UNKNOWN,lock:0,data:Payload{number:0}};let mut ret=core::mem::MaybeUninit::<Value>::uninit();*values().got_int().cast_mut()=false;
  let result=reovim_callback_call(crate::host_tables::evaluator(),cb,0,&mut argv,ret.as_mut_ptr());crate::value::typval_retired::entry_tv_clear(ret.as_mut_ptr());result
 }
});
prompt!(f_prompt_getprompt,reovim_f_prompt_getprompt,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: link-time L5 input upcall; caller satisfies editor invariants.
 unsafe{let _v=values();(*ret).kind=STRING;(*ret).data.string=ptr::null_mut();let b=buffer_builtins::reovim_tv_get_buf_from_arg(lookup_host(),args);if b.is_null() || !hosts::bt_prompt(b){return;}let text=crate::upcalls_l5_input::reovim_upcall_l5i_edit_buf_prompt_text(b.cast());let size=garray::string_len(text)+1;let copy=crate::allocation::xmalloc(size).cast::<u8>();ptr::copy_nonoverlapping(text,copy,size);(*ret).data.string=copy;}
});
prompt!(f_prompt_getinput,reovim_f_prompt_getinput,(args:*mut Value,ret:*mut Value)->(),{
 unsafe{(*ret).kind=STRING;(*ret).data.string=ptr::null_mut();let b=buffer_builtins::reovim_tv_get_buf_from_arg(lookup_host(),args);if b.is_null() || !hosts::bt_prompt(b){return;}(*ret).data.string=prompt_get_input(b.cast());}
});
