//! Context-free Native callbacks enter canonical Rust API owners directly.
use super::variables::{Scope, Variables};
use super::{buffer, converter, extmark, helpers, ui, vim, vimscript};
use crate::{
    allocation::Arena,
    decoration::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiString as String,
    },
    value::{Dict as VimDict, DictItem, Value, expression::evaluator::parser::ScriptContext},
};
macro_rules! callback {
    ($name:ident,safe,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block) => {
        /// # Safety
        /// Borrowed arguments, Native global owners and returned allocations obey the original API contract.
        #[allow(non_snake_case)]
        pub unsafe extern "C-unwind" fn $name($($arg:$ty),*) -> $ret {
            $body
        }
    };
    ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block) => {
        /// # Safety
        /// Borrowed arguments, Native global owners and returned allocations obey the original API contract.
        #[allow(non_snake_case)]
        pub unsafe extern "C-unwind" fn $name($($arg:$ty),*) -> $ret {
            // SAFETY: Native callback caller satisfies the original C API contract.
            unsafe { $body }
        }
    };
}
callback!(reovim_api_direct_api_free_string,(value:String)->(),{helpers::reovim_api_api_free_string(value)});
callback!(reovim_api_direct_api_free_array,(value:Array)->(),{helpers::free_array(value)});
callback!(reovim_api_direct_api_free_object,(value:Object)->(),{helpers::reovim_api_api_free_object_native(value)});
callback!(reovim_api_direct_api_free_dict,(value:Dict)->(),{helpers::reovim_api_api_free_dict_native(value)});
callback!(reovim_api_direct_api_clear_error,(value:*mut Error)->(),{helpers::reovim_api_api_clear_error_native(value)});
callback!(reovim_api_direct_api_metadata,safe,()->Object,{helpers::metadata_cached()});
callback!(reovim_api_direct_copy_array,(value:Array,arena:*mut Arena)->Array,{helpers::reovim_api_copy_array_native(value,arena)});
callback!(reovim_api_direct_arena_array,(arena:*mut Arena,size:usize)->Array,{helpers::arena_array(arena,size)});
callback!(reovim_api_direct_arena_dict,(arena:*mut Arena,size:usize)->Dict,{helpers::reovim_api_arena_dict(arena,size)});
callback!(reovim_api_direct_ns_initialized,safe,(ns:u32)->bool,{extmark::valid(ns)});
callback!(reovim_api_direct_dict_check_writable,(dict:*mut VimDict,key:String,delete:bool,error:*mut Error)->*mut DictItem,{Variables::from_raw(dict).and_then(|mut variables|variables.writable_item(&key,delete,&mut *error).ok().flatten().map(core::ptr::from_mut)).unwrap_or(core::ptr::null_mut())});
callback!(reovim_api_direct_api_set_sctx,safe,(id:u64)->ScriptContext,{helpers::sctx(id)});
callback!(reovim_api_direct_remote_ui_flush_pending_data,(remote:*mut ui::RemoteUi)->(),{ui::pending(&mut *remote)});
callback!(reovim_api_direct_remote_ui_disconnect,(id:u64,error:*mut Error,error_exit:bool)->(),{ui::disconnect(id,error.as_mut(),error_exit)});
callback!(reovim_api_direct_remote_ui_event,(remote:*mut ui::RemoteUi,name:*mut u8,args:Array)->(),{ui::event(&mut *remote,name,args)});
callback!(reovim_api_direct_nvim_create_buf,(listed:bool,scratch:bool,error:*mut Error)->i32,{vim::create_buffer(listed,scratch,&mut *error)});
callback!(reovim_api_direct_nvim_buf_set_lines,(id:u64,buf:i32,start:i64,end:i64,strict:bool,lines:Array,arena:*mut Arena,error:*mut Error)->(),{buffer::set_lines(id,buf,start,end,strict,lines,arena,&mut *error)});
callback!(reovim_api_indirect_reovim_ctx_execute,(command:String,error:*mut Error)->String,{vimscript::exec_impl(crate::api::helpers::helpers_hf::internal_vim(),command,&vimscript::ExecOptions{output:true},&mut *error)});
callback!(reovim_api_indirect_reovim_provider_bool,(ret:Object,default_true:bool,error:*mut Error)->bool,{helpers::bool_object(&ret,b"provider %s retval",default_true,&mut *error)});
callback!(reovim_api_indirect_reovim_parser_list_object,(tv:*mut Value,out:*mut core::ffi::c_void)->(),{out.cast::<Object>().write(converter::vim_to_object(&mut *tv,None,false))});
callback!(reovim_api_indirect_reovim_parser_string_object,(text:*const u8,out:*mut core::ffi::c_void)->(),{out.cast::<Object>().write(Object{kind:4,data:ApiData{string:helpers::cstr(text)}})});
callback!(reovim_api_indirect_reovim_evaluator_input_feed,(keys:*const u8,flags:*const u8)->(),{let borrowed=|p:*const u8|String{data:p.cast_mut(),size:if p.is_null(){0}else{core::ffi::CStr::from_ptr(p.cast()).to_bytes().len()}};vim::feedkeys(borrowed(keys),borrowed(flags),true)});
callback!(reovim_api_indirect_reovim_window_try_enter,(state:*mut core::ffi::c_void)->(),{helpers::try_enter(&mut *state.cast())});
callback!(reovim_api_indirect_reovim_lua_try_enter,(state:*mut core::ffi::c_void)->(),{helpers::try_enter(&mut *state.cast())});
callback!(reovim_api_indirect_reovim_std_try_enter,(state:*mut core::ffi::c_void)->(),{helpers::try_enter(&mut *state.cast())});
callback!(reovim_api_indirect_reovim_command_try_enter,(state:*mut core::ffi::c_void)->(),{helpers::try_enter(&mut *state.cast())});
callback!(reovim_api_indirect_reovim_window_try_leave,(state:*mut core::ffi::c_void,error:*mut Error)->(),{helpers::try_leave(&*state.cast(),&mut *error)});
callback!(reovim_api_indirect_reovim_lua_try_leave,(state:*mut core::ffi::c_void,error:*mut Error)->(),{helpers::try_leave(&*state.cast(),&mut *error)});
callback!(reovim_api_indirect_reovim_std_try_leave,(state:*mut core::ffi::c_void,error:*mut Error)->(),{helpers::try_leave(&*state.cast(),&mut *error)});
callback!(reovim_api_indirect_reovim_command_try_leave,(state:*mut core::ffi::c_void,error:*mut Error)->(),{helpers::try_leave(&*state.cast(),&mut *error)});
callback!(reovim_api_indirect_reovim_window_find_api_window,(handle:i32)->*mut core::ffi::c_void,{let mut error=Error{kind:-1,message:core::ptr::null_mut()};let window=helpers::reovim_api_find_window_by_handle(handle,&mut error);helpers::reovim_api_api_clear_error_native(&mut error);window});
callback!(reovim_api_indirect_reovim_window_find_for_float,(handle:i32,error:*mut Error)->*mut core::ffi::c_void,{helpers::reovim_api_find_window_by_handle(handle,error)});
callback!(reovim_api_indirect_reovim_window_find_preview_buffer,(handle:i32,error:*mut Error)->*mut core::ffi::c_void,{helpers::reovim_api_find_buffer_by_handle(handle,error)});
callback!(reovim_api_indirect_reovim_mapping_find_buffer,(handle:i32,error:*mut Error)->*mut core::ffi::c_void,{helpers::reovim_api_find_buffer_by_handle(handle,error)});
callback!(reovim_api_indirect_reovim_window_create_preview_buffer,(error:*mut Error)->i32,{vim::create_buffer(false,true,&mut *error)});
callback!(reovim_api_indirect_reovim_lua_context,safe,()->ScriptContext,{helpers::sctx(crate::api::helpers::helpers_hf::internal_lua())});
/// The variables of the scope that Lua names by `letter`, `None` when there is no such scope.
/// Null after an invalid handle was reported in `error`.
pub fn lua_scope_dict(letter: u8, handle: i32, error: &mut Error) -> Option<*mut VimDict> {
    let scope = Scope::from_letter(letter, handle)?;
    Some(
        scope
            .variables(error)
            .map_or(core::ptr::null_mut(), |variables| variables.as_ptr()),
    )
}
callback!(reovim_api_indirect_reovim_mapping_dict_to_value,(dict:Dict,result:*mut Value)->(),{let mut object=Object{kind:6,data:ApiData{dict}};converter::object_to_vim(&mut object,&mut *result,true)});
callback!(reovim_api_indirect_reovim_option_arena_dict,(arena:*mut Arena,size:usize)->Dict,{helpers::reovim_api_arena_dict(arena,size)});
callback!(reovim_api_indirect_reovim_metadata_dictionary,(arena:*mut Arena,size:usize)->Dict,{helpers::reovim_api_arena_dict(arena,size)});
callback!(reovim_api_indirect_reovim_metadata_string,(arena:*mut Arena,text:String)->String,{helpers::arena_string(arena,text)});
callback!(reovim_api_indirect_reovim_ui_namespace_name,safe,(ns:u32)->*const u8,{extmark::describe(ns as i32,c"(UNKNOWN PLUGIN)".as_ptr().cast())});

fn format_bounded_c_prefix(prefix: &[u8], text: &[u8]) -> Vec<u8> {
    let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    let mut out = Vec::with_capacity(prefix.len() + end);
    out.extend_from_slice(prefix);
    out.extend_from_slice(&text[..end]);
    out
}

fn format_single_percent_s(template: &[u8], arg: Option<&[u8]>) -> Vec<u8> {
    let Some(pos) = template.windows(2).position(|w| w == b"%s") else {
        return template.to_vec();
    };
    let arg = arg.unwrap_or(b"");
    let mut out = Vec::with_capacity(template.len() - 2 + arg.len());
    out.extend_from_slice(&template[..pos]);
    out.extend_from_slice(arg);
    out.extend_from_slice(&template[pos + 2..]);
    out
}

fn format_lua_type_error(kind_name: &[u8], kind: i32, table: bool) -> Vec<u8> {
    if table {
        let mut out =
            Vec::with_capacity(b"Expected ".len() + kind_name.len() + b"-like Lua table".len());
        out.extend_from_slice(b"Expected ");
        out.extend_from_slice(kind_name);
        out.extend_from_slice(b"-like Lua table");
        out
    } else {
        let name: &[u8] = if kind == 3 { b"number" } else { b"table" };
        let mut out = Vec::with_capacity(b"Expected Lua ".len() + name.len());
        out.extend_from_slice(b"Expected Lua ");
        out.extend_from_slice(name);
        out
    }
}

callback!(reovim_api_indirect_reovim_ctx_error,(error:*mut Error,kind:i32,text:*const u8)->(),{helpers::set_error(&mut *error,kind,helpers::bytes(text))});
callback!(reovim_api_indirect_reovim_lua_conversion_error,(error:*mut Error,kind:i32,text:*const u8)->(),{helpers::set_error(&mut *error,kind,helpers::bytes(text))});
callback!(reovim_api_indirect_reovim_rpc_error,(error:*mut Error,kind:i32,text:*const u8)->(),{helpers::set_error(&mut *error,kind,helpers::bytes(text))});
callback!(reovim_api_indirect_reovim_unpacker_error,(error:*mut Error,kind:i32,text:*const u8)->(),{helpers::set_error(&mut *error,kind,helpers::bytes(text))});
callback!(reovim_api_indirect_reovim_option_api_error,(error:*mut Error,text:*const u8)->(),{helpers::set_error(&mut *error,0,helpers::bytes(text))});
callback!(reovim_api_indirect_reovim_window_float_error,(error:*mut Error,last:bool)->(),{let text=if last{c"Cannot change last window into float".as_ptr().cast()}else{reovim_base::errors::E_CMDWIN.as_ptr().cast()};helpers::set_error(&mut *error,0,helpers::bytes(text))});
callback!(reovim_api_indirect_reovim_window_switch_error,(error:*mut Error,handle:i32)->(),{helpers::set_error(&mut *error,0,format!("Failed to switch to window {handle}").as_bytes())});
callback!(reovim_api_indirect_reovim_highlight_id_error,(error:*mut Error)->(),{helpers::set_error(&mut *error,1,b"Highlight id out of bounds")});
callback!(reovim_api_indirect_reovim_hl_invalid_attribute,(error:*mut Error,id:i64)->(),{helpers::set_error(&mut *error,0,format!("Invalid attribute id: {id}").as_bytes())});
callback!(reovim_api_indirect_reovim_hl_dictionary_error,(error:*mut Error,code:i32,key:*const u8,text:*const u8)->(),{match code{
0=>helpers::invalid(&mut *error,c"highlight color".as_ptr().cast(),text,0,true),
1=>helpers::expected(&mut *error,key,c"String or Integer".as_ptr().cast(),core::ptr::null()),
2=>helpers::set_out_of_range(&mut *error,c"blend"),
3=>{let msg=format_single_percent_s(b"Invalid Key: '%s'",Some(helpers::bytes(key)));helpers::set_error(&mut *error,1,&msg)},_=>()}});
callback!(reovim_api_indirect_reovim_lua_type_error,(error:*mut Error,kind:i32,table:bool)->(),{let kind_name=if table{helpers::bytes(helpers::typename(kind))}else{b""};let msg=format_lua_type_error(kind_name,kind,table);helpers::set_error(&mut *error,1,&msg)});
callback!(reovim_api_indirect_reovim_lua_key_error,(error:*mut Error,key:*const u8,length:usize)->(),{let slice=if length==0||key.is_null(){&[][..]}else{core::slice::from_raw_parts(key,length)};let msg=format_bounded_c_prefix(b"invalid key: ",slice);helpers::set_error(&mut *error,1,&msg)});
callback!(reovim_api_indirect_reovim_lua_runtime_error,(error:*mut Error,kind:i32,length:usize,text:*const u8)->(),{let slice=if length==0||text.is_null(){&[][..]}else{core::slice::from_raw_parts(text,length)};let msg=format_bounded_c_prefix(b"Lua: ",slice);helpers::set_error(&mut *error,kind,&msg)});
callback!(reovim_api_indirect_reovim_lua_argument_conversion_error,(error:*mut Error,argument:i32)->(),{helpers::set_error(&mut *error,0,format!("error converting argument {argument}").as_bytes())});
callback!(reovim_api_indirect_reovim_lua_invalid_channel,(error:*mut Error,channel:u64)->(),{helpers::set_error(&mut *error,1,format!("Invalid channel: {channel}").as_bytes())});
callback!(reovim_api_indirect_reovim_mapping_api_error,(error:*mut Error,validation:bool,message:*const u8,argument:*const u8)->(),{let arg=if argument.is_null(){None}else{Some(helpers::bytes(argument))};let msg=format_single_percent_s(helpers::bytes(message),arg);helpers::set_error(&mut *error,i32::from(validation),&msg)});
callback!(reovim_api_indirect_reovim_option_invalid_option_name,(error:*mut Error,name:*const u8)->(),{helpers::invalid(&mut *error,c"option (not found)".as_ptr().cast(),name,0,true)});
callback!(reovim_api_indirect_reovim_ui_invalid_grid,(error:*mut Error,handle:i64)->(),{helpers::set_invalid_num(&mut *error,c"window handle",handle)});
callback!(reovim_api_indirect_reovim_ui_client_request_error,(error:*mut Error)->(),{helpers::set_error(&mut *error,1,b"'redraw' cannot be sent as a request")});

callback!(reovim_api_indirect_reovim_buffer_paste,(text:String,arena:*mut Arena,error:*mut Error)->(),{let _=vim::paste(crate::api::helpers::helpers_hf::internal_lua(),text,false,-1,arena,&mut *error);});
callback!(reovim_api_indirect_reovim_hl_remote_define,(remote:*mut core::ffi::c_void,id:i64,rgb:crate::highlight::HlAttrs,cterm:crate::highlight::HlAttrs,info:Array)->(),{ui::attr_define(&mut *remote.cast(),id,rgb,cterm,info)});
callback!(reovim_api_indirect_reovim_message_multiline,(text:*const u8,highlight:i32,check:bool,history:bool,clear:*mut bool)->(),{let borrowed=String{data:text.cast_mut(),size:core::ffi::CStr::from_ptr(text.cast()).to_bytes().len()};crate::message::reovim_msg_multiline(borrowed,highlight,check,history,clear)});
callback!(reovim_api_indirect_reovim_message_echo,(chunks:Array,id:*const u8,status:*const u8)->(),{
let borrowed=|p:*const u8|String{data:p.cast_mut(),size:core::ffi::CStr::from_ptr(p.cast()).to_bytes().len()};
let options=vim::EchoOptions{kind:borrowed(c"progress".as_ptr().cast()),source:borrowed(c"nvim".as_ptr().cast()),status:borrowed(status),id:Object{kind:4,data:ApiData{string:borrowed(id)}},..vim::EchoOptions::default()};
let mut error=Error{kind:-1,message:core::ptr::null_mut()};let _=vim::echo(chunks,false,&options,&mut error);
});

callback!(reovim_api_indirect_reovim_job_set_variable,(dict:*mut VimDict,name:*const u8,value:i64,error:*mut Error)->(),{let key=String{data:name.cast_mut(),size:core::ffi::CStr::from_ptr(name.cast()).to_bytes().len()};let object=Object{kind:2,data:ApiData{integer:value}};if let Some(mut variables)=Variables::from_raw(dict){variables.set(&key,object,false,None,&mut *error);}});
callback!(reovim_api_indirect_reovim_xdiff_error,(error:*mut Error,kind:i32,text:*const u8)->(),{helpers::set_error(&mut *error,kind,helpers::bytes(text))});
callback!(reovim_api_indirect_reovim_xdiff_hunk_error,(error:*mut Error,text:*const u8)->(),{let msg=format_bounded_c_prefix(b"on_hunk: ",helpers::bytes(text));helpers::set_error(&mut *error,0,&msg)});
callback!(reovim_api_indirect_reovim_shutdown_api_extmark_free_all_mem,safe,()->(),{extmark::free_all()});
callback!(reovim_api_indirect_reovim_shutdown_remote_ui_free_all_mem,safe,()->(),{ui::free_all()});

callback!(reovim_api_direct_remote_ui_connect,(id:u64,address:*mut u8,error:*mut Error)->(),{ui::connect(id,address,&mut *error)});
callback!(reovim_api_direct_nvim__chan_set_detach,(id:u64,detach:bool,error:*mut Error)->(),{vim::channel_detach(id,detach,&mut *error)});
callback!(reovim_api_direct_nvim_command,(command:String,error:*mut Error)->(),{vimscript::command(command,&mut *error)});
callback!(reovim_api_indirect_reovim_line_editing_multiline,(text:*const u8,clear:*mut bool)->(),{let borrowed=String{data:text.cast_mut(),size:core::ffi::CStr::from_ptr(text.cast()).to_bytes().len()};crate::message::reovim_msg_multiline(borrowed,0,true,false,clear)});

#[cfg(test)]
mod incoming_safe_tests {
    use super::{format_bounded_c_prefix, format_lua_type_error, format_single_percent_s};

    #[test]
    fn bounded_prefix_stops_at_nul() {
        assert_eq!(format_bounded_c_prefix(b"Lua: ", b"boom"), b"Lua: boom");
        assert_eq!(
            format_bounded_c_prefix(b"invalid key: ", b"foo\0bar"),
            b"invalid key: foo"
        );
        assert_eq!(format_bounded_c_prefix(b"on_hunk: ", b""), b"on_hunk: ");
    }

    #[test]
    fn single_percent_s_substitutes_or_preserves() {
        assert_eq!(
            format_single_percent_s(b"Invalid Key: '%s'", Some(b"bg")),
            b"Invalid Key: 'bg'"
        );
        assert_eq!(
            format_single_percent_s(b"Invalid (empty) LHS", None),
            b"Invalid (empty) LHS"
        );
        assert_eq!(format_single_percent_s(b"LHS: %s", None), b"LHS: ");
    }

    #[test]
    fn lua_type_error_formats_table_and_scalar_variants() {
        assert_eq!(
            format_lua_type_error(b"Array", 5, true),
            b"Expected Array-like Lua table"
        );
        assert_eq!(format_lua_type_error(b"", 3, false), b"Expected Lua number");
        assert_eq!(format_lua_type_error(b"", 6, false), b"Expected Lua table");
    }
}
