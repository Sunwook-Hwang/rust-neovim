//! Echo and execute evaluation retain message ordering around reentrant expressions.
use super::retired::hosts;
use super::*;
use userfunc::ExCommand;
pub type MessageHost = u8;
/// `CMD_echo`, `CMD_echon`, `CMD_execute`, `CMD_echomsg`, `CMD_echoerr`
const COMMANDS: [i32; 5] = [135, 139, 151, 138, 136];
macro_rules! message {
 ($name:ident,$symbol:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
  unsafe fn $name($($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Main-thread command storage and message services obey pinned evaluator contracts.
  pub unsafe extern "C" fn $symbol(_host:*const MessageHost,$($arg:$ty),*)->$ret{unsafe{$name($($arg),*)}}
 };
}
message!(ex_echo,reovim_message_echo,(command:*mut ExCommand)->(),{
 unsafe{
  let mut arg=(*command).arg;let mut start=true;let mut clear=true;let before=*hosts::did_emsg_ptr();let called=hosts::called_emsg();
  let mut context=EvalArg::parsing();reovim_fill_evalarg_from_eap(&mut context,command.cast(),(*command).skip!=0);if (*command).skip!=0{reovim_base::editor_globals::add_emsg_skip(1);}
  while !matches!(*arg,0|b'|'|b'\n') && !*crate::value::host::got_int(){
   *super::eval_host::need_clear_eos()=true;let previous=arg;let mut ret=core::mem::MaybeUninit::<Value>::uninit();
   if reovim_eval1(&mut arg,ret.as_mut_ptr(),&mut context)==0{if !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting() && *hosts::did_emsg_ptr()==before && hosts::called_emsg()==called{(crate::value::typval_retired::reovim_value_string_error)(super::eval_host::invexpr(),previous);}*super::eval_host::need_clear_eos()=false;break;}*super::eval_host::need_clear_eos()=false;
   if (*command).skip==0{
    if start{start=false;hosts::msg_ext_set_append((*command).index==COMMANDS[1]);hosts::msg_ext_set_kind(c"echo".as_ptr().cast());if (*command).index==COMMANDS[0]{if !reovim_base::editor_globals::msg_didout(){hosts::msg_sb_eol();}hosts::msg_start();}}
    else if (*command).index==COMMANDS[0]{hosts::msg_puts_hl(c" ".as_ptr().cast(),*hosts::echo_hl_id.get(),false);}
    let text=parser::reovim_encode_tv2echo(ret.as_mut_ptr(),ptr::null_mut());crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_message_multiline(text.cast(),*hosts::echo_hl_id.get(),true,false,&mut clear);crate::allocation::xfree(text.cast());
   }
   crate::value::typval_retired::entry_tv_clear(ret.as_mut_ptr());arg=crate::text::reovim_text_skipwhite(arg);
  }
  (*command).next=super::eval_host::next_command(arg);reovim_clear_evalarg(&mut context,command.cast());hosts::msg_ext_set_append(false);
  if (*command).skip!=0{reovim_base::editor_globals::add_emsg_skip(-1);}else{if hosts::reovim_message_has_messages() && matches!(*(*command).arg,0|b'|'|b'\n'){hosts::reovim_message_empty();}else if clear{hosts::msg_clr_eos();}
if (*command).index==COMMANDS[0]{hosts::reovim_message_end();}}
 }
});
message!(ex_execute,reovim_message_execute,(command:*mut ExCommand)->(),{
 unsafe{
  let mut arg=(*command).arg;let mut result=1;let mut array=GArray{len:0,maxlen:0,itemsize:1,growsize:80,data:ptr::null_mut()};
  if (*command).skip!=0{reovim_base::editor_globals::add_emsg_skip(1);}
  while !matches!(*arg,0|b'|'|b'\n'){
   let mut ret=core::mem::MaybeUninit::<Value>::uninit();result=reovim_eval1_emsg(&mut arg,ret.as_mut_ptr(),command.cast());if result==0{break;}
   if (*command).skip==0{
    let mut buffer=[0u8;65];let text=if (*command).index==COMMANDS[2]{let s=crate::value::reovim_tv_get_string_buf_chk(ret.as_ptr(),buffer.as_mut_ptr());if s.is_null(){crate::value::host::empty()}else{s}}
    else if (*ret.as_ptr()).kind==STRING{parser::reovim_encode_tv2echo(ret.as_mut_ptr(),ptr::null_mut())}
    else{parser::reovim_encode_tv2string(ret.as_mut_ptr(),ptr::null_mut())};
    let len=garray::string_len(text);crate::garray::reovim_ga_grow(&mut array,len as i32+2);
    if array.len!=0{*array.data.add(array.len as usize)=b' ';array.len+=1;}ptr::copy_nonoverlapping(text,array.data.add(array.len as usize),len+1);if (*command).index!=COMMANDS[2]{crate::allocation::xfree(text.cast_mut().cast());}array.len+=len as i32;
   }
   crate::value::typval_retired::entry_tv_clear(ret.as_mut_ptr());arg=crate::text::reovim_text_skipwhite(arg);
  }
  if result!=0 && !array.data.is_null(){
   if (*command).index==COMMANDS[3]{hosts::msg_ext_set_kind(c"echomsg".as_ptr().cast());hosts::msg(array.data,*hosts::echo_hl_id.get());}
   else if (*command).index==COMMANDS[4]{let saved=*hosts::did_emsg_ptr();hosts::reovim_message_error(array.data);if !*crate::startup::globals_retired::force_abort.get().cast_const().cast::<bool>(){*hosts::did_emsg_ptr()=saved;}}
   else if (*command).index==COMMANDS[2]{hosts::reovim_message_execute_line(array.data,command.cast());}
  }
  crate::garray::reovim_ga_clear(&mut array);if (*command).skip!=0{reovim_base::editor_globals::add_emsg_skip(-1);}(*command).next=super::eval_host::next_command(arg);
 }
});
// SAFETY: command is the live ExCommand passed by the ex dispatcher, and echo_hl_id is a host global touched only on the main thread.
message!(ex_echohl,reovim_message_highlight,(command:*mut ExCommand)->(),{unsafe{*hosts::echo_hl_id.get()=crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_name2id((*command).arg)}});
message!(get_echo_hl_id,reovim_message_highlight_id,()->i32,{unsafe{*hosts::echo_hl_id.get()}});
message!(last_set_msg,reovim_message_last_set,(context:parser::ScriptContext)->(),{
 unsafe{
  if context.id==0{return;}let mut free=false;let text=hosts::get_scriptname(context,&mut free);reovim_base::editor_globals::set_msg_ext_skip_verbose(true);hosts::verbose_enter();
  hosts::msg_puts(crate::value::typval_retired::reovim_value_translate(c"\n\tLast set from ".as_ptr().cast()));hosts::msg_puts(text);
  if context.line>0{hosts::msg_puts(crate::value::typval_retired::reovim_value_translate(c" line ".as_ptr().cast()));hosts::msg_outnum(context.line);}
  else if hosts::script_is_lua(context.id){hosts::msg_puts(crate::value::typval_retired::reovim_value_translate(c" (run Nvim with -V1 for more details)".as_ptr().cast()));}
  if free{crate::allocation::xfree(text.cast());}hosts::verbose_leave();
 }
});
