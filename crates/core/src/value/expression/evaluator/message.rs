//! Echo and execute evaluation retain message ordering around reentrant expressions.
use super::retired::hosts;
use super::*;
use userfunc::ExCommand;
#[repr(C)]
pub struct MessageHost {
    evaluator: *const EvaluatorHost,
    did_emsg: *mut i32,
    called_emsg: *const i32,
    force_abort: *const bool,
    did_output: *const bool,
    highlight: *mut i32,
    commands: [i32; 5],
    skip_verbose: *mut bool,
}
macro_rules! message {
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  unsafe fn $name($h:&MessageHost,$($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Main-thread command storage and message services obey pinned evaluator contracts.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(host:*const MessageHost,$($arg:$ty),*)->$ret{unsafe{$name(&*host,$($arg),*)}}
 };
}
unsafe fn values(h: &MessageHost) -> &ValueHost {
    unsafe { &*(*(*h.evaluator).expression).value }
}
message!(ex_echo,reovim_message_echo,(h,command:*mut ExCommand)->(),{
 unsafe{
  let e=&*h.evaluator;let v=values(h);let mut arg=(*command).arg;let mut start=true;let mut clear=true;let before=*h.did_emsg;let called=*h.called_emsg;
  let mut context=EvalArg::parsing();reovim_fill_evalarg_from_eap(h.evaluator,&mut context,command.cast(),(*command).skip!=0);if (*command).skip!=0{*e.emsg_skip+=1;}
  while !matches!(*arg,0|b'|'|b'\n') && !*v.got_int{
   *e.need_clear_eos=true;let previous=arg;let mut ret=core::mem::MaybeUninit::<Value>::uninit();
   if reovim_eval1(h.evaluator,&mut arg,ret.as_mut_ptr(),&mut context)==0{if !(e.aborting)() && *h.did_emsg==before && *h.called_emsg==called{(v.string_error)(e.invexpr,previous);}*e.need_clear_eos=false;break;}*e.need_clear_eos=false;
   if (*command).skip==0{
    if start{start=false;hosts::msg_ext_set_append((*command).index==h.commands[1]);hosts::msg_ext_set_kind(c"echo".as_ptr().cast());if (*command).index==h.commands[0]{if !*h.did_output{hosts::msg_sb_eol();}hosts::msg_start();}}
    else if (*command).index==h.commands[0]{hosts::msg_puts_hl(c" ".as_ptr().cast(),*h.highlight,false);}
    let text=parser::reovim_encode_tv2echo(h.evaluator,ret.as_mut_ptr(),ptr::null_mut());crate::api::incoming::reovim_api_indirect_reovim_message_multiline(text.cast(),*h.highlight,true,false,&mut clear);(v.free)(text.cast());
   }
   (v.clear)(ret.as_mut_ptr());arg=crate::text::reovim_text_skipwhite(arg);
  }
  (*command).next=e.next_command(arg);reovim_clear_evalarg(h.evaluator,&mut context,command.cast());hosts::msg_ext_set_append(false);
  if (*command).skip!=0{*e.emsg_skip-=1;}else{if hosts::reovim_message_has_messages() && matches!(*(*command).arg,0|b'|'|b'\n'){hosts::reovim_message_empty();}else if clear{hosts::msg_clr_eos();}
if (*command).index==h.commands[0]{hosts::reovim_message_end();}}
 }
});
message!(ex_execute,reovim_message_execute,(h,command:*mut ExCommand)->(),{
 unsafe{
  let e=&*h.evaluator;let v=values(h);let mut arg=(*command).arg;let mut result=1;let mut array=GArray{len:0,maxlen:0,itemsize:1,growsize:80,data:ptr::null_mut()};
  if (*command).skip!=0{*e.emsg_skip+=1;}
  while !matches!(*arg,0|b'|'|b'\n'){
   let mut ret=core::mem::MaybeUninit::<Value>::uninit();result=reovim_eval1_emsg(h.evaluator,&mut arg,ret.as_mut_ptr(),command.cast());if result==0{break;}
   if (*command).skip==0{
    let mut buffer=[0u8;65];let text=if (*command).index==h.commands[2]{let s=crate::value::reovim_tv_get_string_buf_chk(v,ret.as_ptr(),buffer.as_mut_ptr());if s.is_null(){v.empty}else{s}}
    else if (*ret.as_ptr()).kind==STRING{parser::reovim_encode_tv2echo(h.evaluator,ret.as_mut_ptr(),ptr::null_mut())}
    else{parser::reovim_encode_tv2string(h.evaluator,ret.as_mut_ptr(),ptr::null_mut())};
    let len=garray::string_len(text);crate::garray::reovim_ga_grow(v.array,&mut array,len as i32+2);
    if array.len!=0{*array.data.add(array.len as usize)=b' ';array.len+=1;}ptr::copy_nonoverlapping(text,array.data.add(array.len as usize),len+1);if (*command).index!=h.commands[2]{(v.free)(text.cast_mut().cast());}array.len+=len as i32;
   }
   (v.clear)(ret.as_mut_ptr());arg=crate::text::reovim_text_skipwhite(arg);
  }
  if result!=0 && !array.data.is_null(){
   if (*command).index==h.commands[3]{hosts::msg_ext_set_kind(c"echomsg".as_ptr().cast());hosts::msg(array.data,*h.highlight);}
   else if (*command).index==h.commands[4]{let saved=*h.did_emsg;hosts::reovim_message_error(array.data);if !*h.force_abort{*h.did_emsg=saved;}}
   else if (*command).index==h.commands[2]{hosts::reovim_message_execute_line(array.data,command.cast());}
  }
  crate::garray::reovim_ga_clear(v.array,&mut array);if (*command).skip!=0{*e.emsg_skip-=1;}(*command).next=e.next_command(arg);
 }
});
message!(ex_echohl,reovim_message_highlight,(h,command:*mut ExCommand)->(),{unsafe{*h.highlight=crate::highlight_group::retired::syn_name2id((*command).arg)}});
message!(get_echo_hl_id,reovim_message_highlight_id,(h)->i32,{unsafe{*h.highlight}});
message!(last_set_msg,reovim_message_last_set,(h,context:parser::ScriptContext)->(),{
 unsafe{
  if context.id==0{return;}let mut free=false;let text=hosts::get_scriptname(context,&mut free);*h.skip_verbose=true;hosts::verbose_enter();
  hosts::msg_puts((values(h).translate_text)(c"\n\tLast set from ".as_ptr().cast()));hosts::msg_puts(text);
  if context.line>0{hosts::msg_puts((values(h).translate_text)(c" line ".as_ptr().cast()));hosts::msg_outnum(context.line);}
  else if hosts::script_is_lua(context.id){hosts::msg_puts((values(h).translate_text)(c" (run Nvim with -V1 for more details)".as_ptr().cast()));}
  if free{(values(h).free)(text.cast());}hosts::verbose_leave();
 }
});
crate::foundations::layout!(
    reovim_message_layout,
    MessageHost {
        evaluator,
        did_emsg,
        called_emsg,
        force_abort,
        did_output,
        highlight,
        commands,
        skip_verbose
    }
);
