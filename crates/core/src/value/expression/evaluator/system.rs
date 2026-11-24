//! Shell argument construction and byte serialization preserve Vim value contracts.
use super::retired::hosts;
use super::*;
#[repr(C)]
pub struct SystemHost {
    evaluator: *const EvaluatorHost,
    profiling: *const i32,
    profile_yes: i32,
    verbose: *const i64,
    crnl: bool,
    pub(super) channels: *mut crate::maps::Map,
    channel_type: usize,
    channel_process: usize,
    process_type: i32,
}
macro_rules! system {
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  unsafe fn $name($h:&SystemHost,$($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Native storage, platform services and ownership obey pinned system contracts.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(host:*const SystemHost,$($arg:$ty),*)->$ret{unsafe{$name(&*host,$($arg),*)}}
 };
}
unsafe fn values(h: &SystemHost) -> &ValueHost {
    unsafe { &*(*(*h.evaluator).expression).value }
}
unsafe fn string(h: &SystemHost, tv: *const Value, buf: *mut u8, checked: bool) -> *const u8 {
    unsafe {
        let text = crate::value::reovim_tv_get_string_buf_chk(values(h), tv, buf);
        if !checked && text.is_null() {
            values(h).empty
        } else {
            text
        }
    }
}
unsafe fn duplicate(h: &SystemHost, text: *const u8, n: usize) -> *mut u8 {
    unsafe {
        let p = (values(h).malloc)(n + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text, p, n);
        *p.add(n) = 0;
        p
    }
}
system!(save_tv_as_string,reovim_system_save_string,(h,tv:*mut Value,length:*mut isize,endnl:bool,crlf:bool)->*mut u8,{
 unsafe{
  *length=0;if (*tv).kind==UNKNOWN{return ptr::null_mut();}
  let mut buf=[0u8;65];
  if !matches!((*tv).kind,LIST|NUMBER){let text=string(h,tv,buf.as_mut_ptr(),true);if text.is_null(){*length= -1;return ptr::null_mut();}*length=garray::string_len(text) as isize;return duplicate(h,text,*length as usize);}
  if (*tv).kind==NUMBER{
   let b=hosts::buflist_findnr((*tv).data.number as i32);if b.is_null(){hosts::reovim_system_missing_buffer((*tv).data.number);*length= -1;return ptr::null_mut();}
   let mut line=1;while line<=hosts::reovim_system_lines(b){*length+=garray::string_len(crate::storage::memline::native::ml_get_buf(b,line)) as isize+1;line+=1;}
   if *length==0{return ptr::null_mut();}
   let result=(values(h).malloc)(*length as usize+1).cast::<u8>();let mut out=result;let mut line=1;
   while line <= hosts::reovim_system_lines(b) {
       let text = crate::storage::memline::native::ml_get_buf(b, line);
       let n = garray::string_len(text);
       ptr::copy_nonoverlapping(text, out, n);
       crate::text::reovim_text_memsub(out, b'\n' as _, 0, n);
       out = out.add(n);
       *out = b'\n';
       out = out.add(1);
       line += 1;
   }
   *out=0;*length=out.offset_from(result);return result;
  }
  let list=(*tv).data.list;let mut item=if list.is_null(){ptr::null_mut()}else{(*list).first};
  while !item.is_null(){*length+=garray::string_len(string(h,ptr::addr_of!((*item).value),buf.as_mut_ptr(),false)) as isize+if crlf{2}else{1};item=(*item).next;}
  if *length==0{return ptr::null_mut();}
  let extra=if endnl{if crlf{2}else{1}}else{0};let result=(values(h).malloc)(*length as usize+extra).cast::<u8>();let mut out=result;let mut item=(*list).first;
  while !item.is_null(){let mut text=string(h,ptr::addr_of!((*item).value),buf.as_mut_ptr(),false);while *text!=0{*out=if *text==b'\n'{0}else{*text};out=out.add(1);text=text.add(1);}if endnl || !(*item).next.is_null(){if crlf{*out=b'\r';out=out.add(1);}*out=b'\n';out=out.add(1);}item=(*item).next;}
  *out=0;*length=out.offset_from(result);result
 }
});
system!(tv_to_argv,reovim_system_argv,(h,tv:*mut Value,command:*mut *const u8,executable:*mut bool)->*mut *mut u8,{
 unsafe{
  let mut buf=[0u8;65];if (*tv).kind==STRING{let text=string(h,tv,buf.as_mut_ptr(),false);if !command.is_null(){*command=text;}return hosts::shell_build_argv(text,ptr::null());}
  if (*tv).kind!=LIST{hosts::reovim_system_diagnostic(0,c"expected String or List".as_ptr().cast());return ptr::null_mut();}
  let list=(*tv).data.list;let count=if list.is_null(){0}else{(*list).len};if count==0{hosts::reovim_system_diagnostic(1,ptr::null());return ptr::null_mut();}
  let first=string(h,ptr::addr_of!((*(*list).first).value),buf.as_mut_ptr(),true);let mut resolved=ptr::null_mut();
  if first.is_null() || !crate::filesystem::executable::reovim_os_can_exe(first,&mut resolved,true){if !first.is_null() && !executable.is_null(){hosts::reovim_system_diagnostic(2,first);*executable=false;}return ptr::null_mut();}
  if !command.is_null(){*command=resolved;}
  let argv=(values(h).calloc)(count as usize+1,core::mem::size_of::<*mut u8>()).cast::<*mut u8>();let mut item=(*list).first;let mut i=0;
  while !item.is_null(){let text=string(h,ptr::addr_of!((*item).value),buf.as_mut_ptr(),true);if text.is_null(){hosts::shell_free_argv(argv);(values(h).free)(resolved.cast());return ptr::null_mut();}*argv.add(i)=duplicate(h,text,garray::string_len(text));i+=1;item=(*item).next;}
  (values(h).free)((*argv).cast());*argv=resolved;argv
 }
});
system!(get_system_output_as_rettv,reovim_system_output,(h,args:*mut Value,ret:*mut Value,retlist:bool)->(),{
 unsafe{
  let profiling=*h.profiling==h.profile_yes;(*ret).kind=STRING;(*ret).data.string=ptr::null_mut();
  if (*h.evaluator).secure(){return;}
  let mut len=0;let input=save_tv_as_string(h,args.add(1),&mut len,false,false);if len<0{assert!(input.is_null());return;}
  let mut executable=true;let argv=tv_to_argv(h,args,ptr::null_mut(),&mut executable);
  if argv.is_null(){if !executable{hosts::reovim_system_shell_error(-1);}(values(h).free)(input.cast());return;}
  if *h.verbose>3{let description=hosts::shell_argv_to_str(argv.cast());hosts::reovim_system_verbose_message(description);(values(h).free)(description.cast());}
  let mut wait=core::mem::MaybeUninit::<u64>::uninit();if profiling{crate::profile_retired::prof_child_enter(wait.as_mut_ptr());}
  let mut read=0;let mut result=ptr::null_mut();let status=hosts::os_system(argv,input,len as usize,&mut result,&mut read);
  if profiling{crate::profile_retired::prof_child_exit(wait.as_mut_ptr());}(values(h).free)(input.cast());hosts::reovim_system_shell_error(i64::from(status));
  if result.is_null(){if retlist{crate::value::reovim_tv_list_alloc_ret(values(h),ret,0);}else{(*ret).data.string=duplicate(h,c"".as_ptr().cast(),0);}return;}
  if retlist{let keep=if (*args.add(1)).kind!=UNKNOWN && (*args.add(2)).kind!=UNKNOWN{crate::value::reovim_tv_get_number_chk(values(h),args.add(2),ptr::null_mut()) as i32}else{0};let list=crate::value::expression::reovim_string_to_list((*h.evaluator).expression,result,read,keep!=0);(*ret).data.list=list;if !list.is_null(){(*list).refs+=1;}(*ret).kind=LIST;(values(h).free)(result.cast());}
  else{for i in 0..read{if *result.add(i)==0{*result.add(i)=1;}}if h.crnl{let mut out=result;let mut text=result;while *text!=0{if *text==b'\r' && *text.add(1)==b'\n'{text=text.add(1);}*out= *text;out=out.add(1);text=text.add(1);}*out=0;}(*ret).data.string=result;}
 }
});
system!(f_system,reovim_f_system,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{get_system_output_as_rettv(h,args,ret,false)}});
system!(f_systemlist,reovim_f_systemlist,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{get_system_output_as_rettv(h,args,ret,true)}});
crate::foundations::layout!(
    reovim_system_layout,
    SystemHost {
        evaluator,
        profiling,
        profile_yes,
        verbose,
        crnl,
        channels,
        channel_type,
        channel_process,
        process_type
    }
);

system!(common_job_callbacks,reovim_system_job_callbacks,(h,options:*mut Dict,stdout:*mut CallbackReader,stderr:*mut CallbackReader,exit:*mut Callback)->bool,{
 unsafe{
  let v=values(h);
  if crate::value::reovim_tv_dict_get_callback(v,options,c"on_stdout".as_ptr().cast(),9,ptr::addr_of_mut!((*stdout).callback)) && crate::value::reovim_tv_dict_get_callback(v,options,c"on_stderr".as_ptr().cast(),9,ptr::addr_of_mut!((*stderr).callback)) && crate::value::reovim_tv_dict_get_callback(v,options,c"on_exit".as_ptr().cast(),7,exit){
   (*stdout).buffered=crate::value::reovim_tv_dict_get_number_def(v,options,c"stdout_buffered".as_ptr().cast(),0)!=0;(*stderr).buffered=crate::value::reovim_tv_dict_get_number_def(v,options,c"stderr_buffered".as_ptr().cast(),0)!=0;
   if (*stdout).buffered && (*stdout).callback.kind==0{(*stdout).dict=options;}
if (*stderr).buffered && (*stderr).callback.kind==0{(*stderr).dict=options;}(*options).refs+=1;true
  }else{hosts::reovim_channel_reader_free_native(stdout);hosts::reovim_channel_reader_free_native(stderr);crate::value::expression::reovim_callback_free((*h.evaluator).expression,exit);false}
 }
});

system!(find_job,reovim_system_find_job,(h,id:u64,show:bool)->*mut u8,{
 unsafe{
  let empty=ptr::null_mut::<u8>();let slot=crate::maps::reovim_map_get(h.channels,ptr::addr_of!(id).cast(),8,1,core::mem::size_of::<*mut u8>(),ptr::addr_of!(empty).cast(),values(h).array);let channel=*slot.cast::<*mut u8>();
  if channel.is_null() || *channel.add(h.channel_type).cast::<i32>()!=h.process_type || hosts::proc_is_stopped(channel.add(h.channel_process).cast()){
   if show{hosts::reovim_system_diagnostic(if !channel.is_null() && *channel.add(h.channel_type).cast::<i32>()!=h.process_type{3}else{4},ptr::null());}ptr::null_mut()
  }else{channel}
 }
});
