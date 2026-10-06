//! Prompt submission prepares buffer state before entering reentrant callbacks.
use super::*;
#[repr(C)]
pub struct PromptHost {
    evaluator: *const EvaluatorHost,
    buffer: *mut *mut u8,
    window: *mut *mut u8,
    offsets: [usize; 7],
    is_prompt: unsafe extern "C" fn(*mut c_void) -> bool,
    line: unsafe extern "C" fn(*mut c_void, i32) -> *mut u8,
    append: unsafe extern "C" fn(i32, *mut u8, i32, bool) -> i32,
    appended: unsafe extern "C" fn(i32, i32),
    clear_undo: unsafe extern "C" fn(*mut c_void),
    lookup: *const buffer_builtins::BufferBuiltinHost,
    text: unsafe extern "C" fn(*mut c_void) -> *const u8,
}
const LINES: usize = 0;
const START_LINE: usize = 1;
const START_COLUMN: usize = 2;
const CALLBACK: usize = 3;
const INTERRUPT: usize = 4;
const APPEND_LINE: usize = 5;
const CURSOR: usize = 6;
unsafe fn values(h: &PromptHost) -> &ValueHost {
    unsafe { &*(*(*h.evaluator).expression).value }
}
unsafe fn field<T>(h: &PromptHost, b: *mut u8, i: usize) -> *mut T {
    unsafe { b.add(h.offsets[i]).cast() }
}
macro_rules! prompt {
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  unsafe fn $name($h:&PromptHost,$($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Host offsets and services obey the pinned main-thread prompt contract.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(host:*const PromptHost,$($arg:$ty),*)->$ret{unsafe{$name(&*host,$($arg),*)}}
 };
}
prompt!(prompt_get_input,reovim_prompt_input,(h,b:*mut u8)->*mut u8,{
 unsafe{
  if !(h.is_prompt)(b.cast()){return ptr::null_mut();}
  let first=*field::<i32>(h,b,START_LINE);let last=*field::<i32>(h,b,LINES);let mut text=(h.line)(b.cast(),first);
  let column=*field::<i32>(h,b,START_COLUMN);
  let mut used=garray::string_len(text);
  if used as i32>=column{
   text=text.offset(column as isize);
   // Valid native columns use the already known suffix length. Retain the
   // original scan for a negative offset rather than assuming byte ownership.
   used=if column>=0{used-column as usize}else{garray::string_len(text)};
  }
  let allocator=&*values(h).array;
  let mut capacity=used+1;
  let mut full=(values(h).malloc)(capacity).cast::<u8>();
  ptr::copy_nonoverlapping(text,full,used+1);
  // ml_get_buf storage is consumed within each iteration. Native allocation
  // services retain ownership; no line pointer survives the next line lookup.
  for line in first+1..=last{
   let text=(h.line)(b.cast(),line);
   let length=garray::string_len(text);
   let required=used+length+2;
   if required>capacity{
    capacity=required.max(capacity.saturating_mul(2));
    full=(allocator.realloc)(full.cast(),capacity).cast();
   }
   *full.add(used)=b'\n';
   ptr::copy_nonoverlapping(text,full.add(used+1),length+1);
   used+=length+1;
  }
  full
 }
});
prompt!(prompt_invoke_callback,reovim_prompt_submit,(h)->(),{
 unsafe{
  let line=*field::<i32>(h,*h.buffer,LINES);let input=prompt_get_input(h,*h.buffer);if input.is_null(){return;}
  (h.append)(line,c"".as_ptr().cast_mut().cast(),0,false);(h.appended)(line,1);
  let cursor=field::<i32>(h,*h.window,CURSOR);*cursor=line+1;*cursor.add(1)=0;
  *field::<i32>(h,*h.buffer,START_LINE)=line+1;
  let cb=field::<Callback>(h,*h.buffer,CALLBACK);
  if (*cb).kind==0{(values(h).free)(input.cast());}
  else{
   let mut argv=[Value{kind:STRING,lock:0,data:Payload{string:input}},Value{kind:UNKNOWN,lock:0,data:Payload{number:0}}];let mut ret=core::mem::MaybeUninit::<Value>::uninit();
   reovim_callback_call(h.evaluator,cb,1,argv.as_mut_ptr(),ret.as_mut_ptr());(values(h).clear)(&mut argv[0]);(values(h).clear)(ret.as_mut_ptr());
  }
  (h.clear_undo)((*h.buffer).cast());*field::<i32>(h,*h.buffer,START_LINE)= *field::<i32>(h,*h.buffer,LINES);*field::<bool>(h,*h.buffer,APPEND_LINE)=true;
 }
});
prompt!(invoke_prompt_interrupt,reovim_prompt_interrupt,(h)->bool,{
 unsafe{
  let cb=field::<Callback>(h,*h.buffer,INTERRUPT);if (*cb).kind==0{return false;}
  let mut argv=Value{kind:UNKNOWN,lock:0,data:Payload{number:0}};let mut ret=core::mem::MaybeUninit::<Value>::uninit();*values(h).got_int.cast_mut()=false;
  let result=reovim_callback_call(h.evaluator,cb,0,&mut argv,ret.as_mut_ptr());(values(h).clear)(ret.as_mut_ptr());result
 }
});
crate::foundations::layout!(
    reovim_prompt_layout,
    PromptHost {
        evaluator,
        buffer,
        window,
        offsets,
        is_prompt,
        line,
        append,
        appended,
        clear_undo,
        lookup,
        text
    }
);

prompt!(f_prompt_getprompt,reovim_f_prompt_getprompt,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let v=values(h);(*ret).kind=STRING;(*ret).data.string=ptr::null_mut();let b=buffer_builtins::reovim_tv_get_buf_from_arg(h.lookup,args);if b.is_null() || !(h.is_prompt)(b){return;}let text=(h.text)(b);let size=garray::string_len(text)+1;let copy=(v.malloc)(size).cast::<u8>();ptr::copy_nonoverlapping(text,copy,size);(*ret).data.string=copy;}
});
prompt!(f_prompt_getinput,reovim_f_prompt_getinput,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{(*ret).kind=STRING;(*ret).data.string=ptr::null_mut();let b=buffer_builtins::reovim_tv_get_buf_from_arg(h.lookup,args);if b.is_null() || !(h.is_prompt)(b){return;}(*ret).data.string=prompt_get_input(h,b.cast());}
});
