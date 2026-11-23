//! Context-free Native callbacks enter canonical Rust API owners directly.
use super::{buffer, converter, extmark, helpers, ui, vim, vimscript};
use crate::{
    allocation::Arena,
    decoration::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiString as String,
    },
    value::{Dict as VimDict, DictItem, Value, expression::evaluator::parser::ScriptContext},
};
pub(crate) unsafe fn ui_host() -> *const ui::Host {
    &raw const crate::api::ui::reovim_api_ui_host
}
macro_rules! callback {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
 /// # Safety
 /// Borrowed arguments, Native global owners and returned allocations obey the original API contract.
 #[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
};}
callback!(reovim_api_direct_api_free_string,(value:String)->(),{helpers::reovim_api_api_free_string(&helpers::reovim_api_helpers_host,value)});
callback!(reovim_api_direct_api_free_array,(value:Array)->(),{helpers::reovim_api_api_free_array(&helpers::reovim_api_helpers_host,value)});
callback!(reovim_api_direct_api_free_object,(value:Object)->(),{helpers::reovim_api_api_free_object_native(value)});
callback!(reovim_api_direct_api_free_dict,(value:Dict)->(),{helpers::reovim_api_api_free_dict_native(value)});
callback!(reovim_api_direct_api_clear_error,(value:*mut Error)->(),{helpers::reovim_api_api_clear_error_native(value)});
callback!(reovim_api_direct_api_metadata,()->Object,{helpers::reovim_api_api_metadata_native()});
callback!(reovim_api_direct_copy_array,(value:Array,arena:*mut Arena)->Array,{helpers::reovim_api_copy_array_native(value,arena)});
callback!(reovim_api_direct_arena_array,(arena:*mut Arena,size:usize)->Array,{helpers::reovim_api_arena_array(&helpers::reovim_api_helpers_host,arena,size)});
callback!(reovim_api_direct_arena_dict,(arena:*mut Arena,size:usize)->Dict,{helpers::reovim_api_arena_dict(&helpers::reovim_api_helpers_host,arena,size)});
callback!(reovim_api_direct_ns_initialized,(ns:u32)->bool,{extmark::reovim_api_ns_initialized(&extmark::reovim_api_extmark_host,ns)});
callback!(reovim_api_direct_dict_check_writable,(dict:*mut VimDict,key:String,delete:bool,error:*mut Error)->*mut DictItem,{helpers::reovim_api_dict_check_writable(&helpers::reovim_api_helpers_host,dict,key,delete,error)});
callback!(reovim_api_direct_api_set_sctx,(id:u64)->ScriptContext,{helpers::reovim_api_api_set_sctx(&helpers::reovim_api_helpers_host,id)});
callback!(reovim_api_direct_remote_ui_flush_pending_data,(remote:*mut ui::RemoteUi)->(),{ui::reovim_api_ui_pending(&crate::api::ui::reovim_api_ui_host,remote)});
callback!(reovim_api_direct_remote_ui_disconnect,(id:u64,error:*mut Error,error_exit:bool)->(),{ui::reovim_api_ui_disconnect(&crate::api::ui::reovim_api_ui_host,id,error,error_exit)});
callback!(reovim_api_direct_remote_ui_event,(remote:*mut ui::RemoteUi,name:*mut u8,args:Array)->(),{ui::reovim_api_ui_event(&crate::api::ui::reovim_api_ui_host,remote,name,args)});
callback!(reovim_api_direct_nvim_create_buf,(listed:bool,scratch:bool,error:*mut Error)->i32,{vim::reovim_api_vim_create_buf(&crate::api::vim::reovim_api_vim_host,listed,scratch,error)});
callback!(reovim_api_direct_nvim_buf_set_lines,(id:u64,buf:i32,start:i64,end:i64,strict:bool,lines:Array,arena:*mut Arena,error:*mut Error)->(),{buffer::reovim_api_buffer_set_lines(&crate::api::buffer::reovim_api_buffer_host,id,buf,start,end,strict,lines,arena,error)});
callback!(reovim_api_indirect_reovim_ctx_execute,(command:String,error:*mut Error)->String,{vimscript::reovim_api_vimscript_exec_impl(&crate::api::vimscript::reovim_api_vimscript_host,helpers::reovim_api_helpers_host.internal_vim,command,&vimscript::ExecOptions{output:true},error)});
callback!(reovim_api_indirect_reovim_provider_bool,(ret:Object,default_true:bool,error:*mut Error)->bool,{helpers::reovim_api_api_object_to_bool(&helpers::reovim_api_helpers_host,ret,c"provider %s retval".as_ptr().cast(),default_true,error)});
callback!(reovim_api_indirect_reovim_parser_list_object,(tv:*mut Value,out:*mut core::ffi::c_void)->(),{out.cast::<Object>().write(converter::reovim_api_vim_to_object(&helpers::reovim_api_helpers_host,tv,core::ptr::null_mut(),false))});
callback!(reovim_api_indirect_reovim_parser_string_object,(text:*const u8,out:*mut core::ffi::c_void)->(),{out.cast::<Object>().write(Object{kind:4,data:ApiData{string:helpers::reovim_api_cstr_to_string(&helpers::reovim_api_helpers_host,text)}})});
callback!(reovim_api_indirect_reovim_evaluator_input_feed,(keys:*const u8,flags:*const u8)->(),{let borrowed=|p:*const u8|String{data:p.cast_mut(),size:if p.is_null(){0}else{core::ffi::CStr::from_ptr(p.cast()).to_bytes().len()}};vim::reovim_api_vim_feedkeys(&crate::api::vim::reovim_api_vim_host,borrowed(keys),borrowed(flags),true)});
callback!(reovim_api_indirect_reovim_window_try_enter,(state:*mut core::ffi::c_void)->(),{helpers::reovim_api_try_enter(&helpers::reovim_api_helpers_host,state.cast())});
callback!(reovim_api_indirect_reovim_lua_try_enter,(state:*mut core::ffi::c_void)->(),{helpers::reovim_api_try_enter(&helpers::reovim_api_helpers_host,state.cast())});
callback!(reovim_api_indirect_reovim_std_try_enter,(state:*mut core::ffi::c_void)->(),{helpers::reovim_api_try_enter(&helpers::reovim_api_helpers_host,state.cast())});
callback!(reovim_api_indirect_reovim_command_try_enter,(state:*mut core::ffi::c_void)->(),{helpers::reovim_api_try_enter(&helpers::reovim_api_helpers_host,state.cast())});
callback!(reovim_api_indirect_reovim_window_try_leave,(state:*mut core::ffi::c_void,error:*mut Error)->(),{helpers::reovim_api_try_leave(&helpers::reovim_api_helpers_host,state.cast(),error)});
callback!(reovim_api_indirect_reovim_lua_try_leave,(state:*mut core::ffi::c_void,error:*mut Error)->(),{helpers::reovim_api_try_leave(&helpers::reovim_api_helpers_host,state.cast(),error)});
callback!(reovim_api_indirect_reovim_std_try_leave,(state:*mut core::ffi::c_void,error:*mut Error)->(),{helpers::reovim_api_try_leave(&helpers::reovim_api_helpers_host,state.cast(),error)});
callback!(reovim_api_indirect_reovim_command_try_leave,(state:*mut core::ffi::c_void,error:*mut Error)->(),{helpers::reovim_api_try_leave(&helpers::reovim_api_helpers_host,state.cast(),error)});
callback!(reovim_api_indirect_reovim_window_find_api_window,(handle:i32)->*mut core::ffi::c_void,{let mut error=Error{kind:-1,message:core::ptr::null_mut()};let window=helpers::reovim_api_find_window_by_handle(&helpers::reovim_api_helpers_host,handle,&mut error);helpers::reovim_api_api_clear_error_native(&mut error);window});
callback!(reovim_api_indirect_reovim_window_find_for_float,(handle:i32,error:*mut Error)->*mut core::ffi::c_void,{helpers::reovim_api_find_window_by_handle(&helpers::reovim_api_helpers_host,handle,error)});
callback!(reovim_api_indirect_reovim_window_find_preview_buffer,(handle:i32,error:*mut Error)->*mut core::ffi::c_void,{helpers::reovim_api_find_buffer_by_handle(&helpers::reovim_api_helpers_host,handle,error)});
callback!(reovim_api_indirect_reovim_mapping_find_buffer,(handle:i32,error:*mut Error)->*mut core::ffi::c_void,{helpers::reovim_api_find_buffer_by_handle(&helpers::reovim_api_helpers_host,handle,error)});
callback!(reovim_api_indirect_reovim_window_create_preview_buffer,(error:*mut Error)->i32,{vim::reovim_api_vim_create_buf(&crate::api::vim::reovim_api_vim_host,false,true,error)});
callback!(reovim_api_indirect_reovim_lua_context,()->ScriptContext,{helpers::reovim_api_api_set_sctx(&helpers::reovim_api_helpers_host,helpers::reovim_api_helpers_host.internal_lua)});
callback!(reovim_api_indirect_reovim_lua_find_scope,(kind:i32,handle:i32,error:*mut Error)->*mut core::ffi::c_void,{match kind{0=>helpers::reovim_api_find_buffer_by_handle(&helpers::reovim_api_helpers_host,handle,error),1=>helpers::reovim_api_find_window_by_handle(&helpers::reovim_api_helpers_host,handle,error),_=>helpers::reovim_api_find_tab_by_handle(&helpers::reovim_api_helpers_host,handle,error)}});
callback!(reovim_api_indirect_reovim_mapping_dict_to_value,(dict:Dict,result:*mut Value)->(),{let mut object=Object{kind:6,data:ApiData{dict}};converter::reovim_api_object_to_vim_take_luaref(&helpers::reovim_api_helpers_host,&mut object,result,true,core::ptr::null_mut())});
callback!(reovim_api_indirect_reovim_option_arena_dict,(arena:*mut Arena,size:usize)->Dict,{helpers::reovim_api_arena_dict(&helpers::reovim_api_helpers_host,arena,size)});
callback!(reovim_api_indirect_reovim_metadata_dictionary,(arena:*mut Arena,size:usize)->Dict,{helpers::reovim_api_arena_dict(&helpers::reovim_api_helpers_host,arena,size)});
callback!(reovim_api_indirect_reovim_metadata_string,(arena:*mut Arena,text:String)->String,{helpers::reovim_api_arena_string(&helpers::reovim_api_helpers_host,arena,text)});
callback!(reovim_api_indirect_reovim_ui_namespace_name,(ns:u32)->*const u8,{extmark::reovim_api_describe_ns_native(ns as i32,c"(UNKNOWN PLUGIN)".as_ptr().cast())});

// Fixed-signature error adapters retain libc printf precision and the Native 1MiB cap.
unsafe extern "C" {
    fn snprintf(output: *mut u8, size: usize, format: *const u8, ...) -> i32;
    pub(super) static e_cmdwin: u8;
}
macro_rules! formatted_error {($error:expr,$kind:expr,$format:expr $(,$arg:expr)* $(,)?)=>{{
 let error=$error;let kind=$kind;let format=$format;
 assert_ne!(kind,-1);
 let length=snprintf(core::ptr::null_mut(),0,format $(,$arg)*);
 assert!(length>=0);
 let size=(length as usize+1).min(1024*1024);
 (*error).message=crate::allocation::reovim_xmalloc(size,helpers::reovim_api_helpers_host.allocation).cast();
 snprintf((*error).message,size,format $(,$arg)*);
 (*error).kind=kind;
}};}
callback!(reovim_api_indirect_reovim_ctx_error,(error:*mut Error,kind:i32,text:*const u8)->(),{helpers::set_error(&helpers::reovim_api_helpers_host,error,kind,helpers::bytes(text))});
callback!(reovim_api_indirect_reovim_lua_conversion_error,(error:*mut Error,kind:i32,text:*const u8)->(),{helpers::set_error(&helpers::reovim_api_helpers_host,error,kind,helpers::bytes(text))});
callback!(reovim_api_indirect_reovim_rpc_error,(error:*mut Error,kind:i32,text:*const u8)->(),{helpers::set_error(&helpers::reovim_api_helpers_host,error,kind,helpers::bytes(text))});
callback!(reovim_api_indirect_reovim_unpacker_error,(error:*mut Error,kind:i32,text:*const u8)->(),{helpers::set_error(&helpers::reovim_api_helpers_host,error,kind,helpers::bytes(text))});
callback!(reovim_api_indirect_reovim_option_api_error,(error:*mut Error,text:*const u8)->(),{helpers::set_error(&helpers::reovim_api_helpers_host,error,0,helpers::bytes(text))});
callback!(reovim_api_indirect_reovim_window_float_error,(error:*mut Error,last:bool)->(),{let text=if last{c"Cannot change last window into float".as_ptr().cast()}else{core::ptr::addr_of!(e_cmdwin)};helpers::set_error(&helpers::reovim_api_helpers_host,error,0,helpers::bytes(text))});
callback!(reovim_api_indirect_reovim_window_switch_error,(error:*mut Error,handle:i32)->(),{formatted_error!(error,0,c"Failed to switch to window %d".as_ptr().cast(),handle)});
callback!(reovim_api_indirect_reovim_highlight_id_error,(error:*mut Error)->(),{helpers::set_error(&helpers::reovim_api_helpers_host,error,1,b"Highlight id out of bounds")});
callback!(reovim_api_indirect_reovim_hl_invalid_attribute,(error:*mut Error,id:i64)->(),{formatted_error!(error,0,c"Invalid attribute id: %lld".as_ptr().cast(),id)});
callback!(reovim_api_indirect_reovim_hl_dictionary_error,(error:*mut Error,code:i32,key:*const u8,text:*const u8)->(),{match code{
0=>helpers::reovim_api_api_err_invalid(&helpers::reovim_api_helpers_host,error,c"highlight color".as_ptr().cast(),text,0,true),
1=>helpers::reovim_api_api_err_exp(&helpers::reovim_api_helpers_host,error,key,c"String or Integer".as_ptr().cast(),core::ptr::null()),
2=>helpers::reovim_api_api_err_invalid(&helpers::reovim_api_helpers_host,error,c"blend".as_ptr().cast(),c"out of range".as_ptr().cast(),0,false),
3=>formatted_error!(error,1,c"Invalid Key: '%s'".as_ptr().cast(),key),_=>()}});
callback!(reovim_api_indirect_reovim_lua_type_error,(error:*mut Error,kind:i32,table:bool)->(),{if table{formatted_error!(error,1,c"Expected %s-like Lua table".as_ptr().cast(),helpers::typename(kind))}else{let name=if kind==3{c"number"}else{c"table"};formatted_error!(error,1,c"Expected Lua %s".as_ptr().cast(),name.as_ptr())}});
callback!(reovim_api_indirect_reovim_lua_key_error,(error:*mut Error,key:*const u8,length:usize)->(),{formatted_error!(error,1,c"invalid key: %.*s".as_ptr().cast(),length as i32,key)});
callback!(reovim_api_indirect_reovim_lua_runtime_error,(error:*mut Error,kind:i32,length:usize,text:*const u8)->(),{formatted_error!(error,kind,c"Lua: %.*s".as_ptr().cast(),length as i32,text)});
callback!(reovim_api_indirect_reovim_lua_argument_conversion_error,(error:*mut Error,argument:i32)->(),{formatted_error!(error,0,c"error converting argument %d".as_ptr().cast(),argument)});
callback!(reovim_api_indirect_reovim_lua_invalid_channel,(error:*mut Error,channel:u64)->(),{formatted_error!(error,1,c"Invalid channel: %llu".as_ptr().cast(),channel)});
callback!(reovim_api_indirect_reovim_mapping_api_error,(error:*mut Error,validation:bool,message:*const u8,argument:*const u8)->(),{formatted_error!(error,i32::from(validation),message,argument)});
callback!(reovim_api_indirect_reovim_option_invalid_option_name,(error:*mut Error,name:*const u8)->(),{helpers::reovim_api_api_err_invalid(&helpers::reovim_api_helpers_host,error,c"option (not found)".as_ptr().cast(),name,0,true)});
callback!(reovim_api_indirect_reovim_ui_invalid_grid,(error:*mut Error,handle:i64)->(),{helpers::reovim_api_api_err_invalid(&helpers::reovim_api_helpers_host,error,c"window handle".as_ptr().cast(),core::ptr::null(),handle,false)});
callback!(reovim_api_indirect_reovim_ui_client_request_error,(error:*mut Error)->(),{helpers::set_error(&helpers::reovim_api_helpers_host,error,1,b"'redraw' cannot be sent as a request")});

callback!(reovim_api_indirect_reovim_buffer_paste,(text:String,arena:*mut Arena,error:*mut Error)->(),{let _=vim::reovim_api_vim_paste(&crate::api::vim::reovim_api_vim_host,helpers::reovim_api_helpers_host.internal_lua,text,false,-1,arena,error);});
callback!(reovim_api_indirect_reovim_hl_remote_define,(remote:*mut core::ffi::c_void,id:i64,rgb:crate::highlight::HlAttrs,cterm:crate::highlight::HlAttrs,info:Array)->(),{ui::reovim_api_ui_attr_define(&crate::api::ui::reovim_api_ui_host,remote.cast(),id,rgb,cterm,info)});
callback!(reovim_api_indirect_reovim_message_multiline,(text:*const u8,highlight:i32,check:bool,history:bool,clear:*mut bool)->(),{let borrowed=String{data:text.cast_mut(),size:core::ffi::CStr::from_ptr(text.cast()).to_bytes().len()};crate::message::reovim_msg_multiline(borrowed,highlight,check,history,clear,crate::api::vim::reovim_api_vim_host.messages)});
callback!(reovim_api_indirect_reovim_message_echo,(chunks:Array,id:*const u8,status:*const u8)->(),{
let borrowed=|p:*const u8|String{data:p.cast_mut(),size:core::ffi::CStr::from_ptr(p.cast()).to_bytes().len()};
let mut options:vim::EchoOptions=core::mem::zeroed();options.kind=borrowed(c"progress".as_ptr().cast());options.source=borrowed(c"nvim".as_ptr().cast());options.status=borrowed(status);options.id=Object{kind:4,data:ApiData{string:borrowed(id)}};
let mut error=Error{kind:-1,message:core::ptr::null_mut()};let _=vim::reovim_api_vim_echo(&crate::api::vim::reovim_api_vim_host,chunks,false,&options,&mut error);
});

callback!(reovim_api_indirect_reovim_job_set_variable,(dict:*mut VimDict,name:*const u8,value:i64,error:*mut Error)->(),{let key=String{data:name.cast_mut(),size:core::ffi::CStr::from_ptr(name.cast()).to_bytes().len()};let object=Object{kind:2,data:ApiData{integer:value}};let _=helpers::reovim_api_dict_set_var(&helpers::reovim_api_helpers_host,dict,key,object,false,false,core::ptr::null_mut(),error);});
callback!(reovim_api_indirect_reovim_xdiff_error,(error:*mut Error,kind:i32,text:*const u8)->(),{helpers::set_error(&helpers::reovim_api_helpers_host,error,kind,helpers::bytes(text))});
callback!(reovim_api_indirect_reovim_xdiff_hunk_error,(error:*mut Error,text:*const u8)->(),{formatted_error!(error,0,c"on_hunk: %s".as_ptr().cast(),text)});
callback!(reovim_api_indirect_reovim_shutdown_api_extmark_free_all_mem,()->(),{extmark::reovim_api_extmark_free_all(&extmark::reovim_api_extmark_host)});
callback!(reovim_api_indirect_reovim_shutdown_remote_ui_free_all_mem,()->(),{ui::reovim_api_ui_free_all(&crate::api::ui::reovim_api_ui_host)});

callback!(reovim_api_direct_remote_ui_connect,(id:u64,address:*mut u8,error:*mut Error)->(),{ui::reovim_api_ui_connect(&crate::api::ui::reovim_api_ui_host,id,address,error)});
callback!(reovim_api_direct_nvim__chan_set_detach,(id:u64,detach:bool,error:*mut Error)->(),{vim::reovim_api_vim_chan_set_detach(&crate::api::vim::reovim_api_vim_host,id,detach,error)});
callback!(reovim_api_direct_nvim_command,(command:String,error:*mut Error)->(),{vimscript::reovim_api_vimscript_command(&crate::api::vimscript::reovim_api_vimscript_host,command,error)});
callback!(reovim_api_indirect_reovim_line_editing_multiline,(text:*const u8,clear:*mut bool)->(),{let borrowed=String{data:text.cast_mut(),size:core::ffi::CStr::from_ptr(text.cast()).to_bytes().len()};crate::message::reovim_msg_multiline(borrowed,0,true,false,clear,crate::api::vim::reovim_api_vim_host.messages)});
