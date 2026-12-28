//! Context-free Native callbacks enter canonical Rust API owners directly.
use super::variables::{Scope, Variables};
use super::{extmark, helpers, ui, vim};
use crate::{
    allocation::Arena,
    decoration::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiString as String,
    },
    value::{
        Dict as VimDict, DictItem, expression::evaluator::parser::ScriptContext, owned::OwnedDict,
    },
};
macro_rules! callback {
    ($name:ident,safe,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block) => {
        /// Safe Native callback with scalar/empty arguments and no caller safety preconditions.
        #[allow(non_snake_case)]
        pub extern "C-unwind" fn $name($($arg:$ty),*) -> $ret {
            $body
        }
    };
}
callback!(reovim_api_direct_api_clear_error,safe,(value:&mut Error)->(),{helpers::reovim_api_api_clear_error_native(value)});
callback!(reovim_api_direct_api_metadata,safe,()->Object,{helpers::metadata_cached()});
callback!(reovim_api_direct_copy_array,safe,(value:Array,arena:Option<&mut Arena>)->Array,{helpers::reovim_api_copy_array_native(value,arena)});
callback!(reovim_api_direct_ns_initialized,safe,(ns:u32)->bool,{extmark::valid(ns)});

/// # Safety
/// `dict` is null or a live `VimDict`, `key` is a valid API string, and `error` is writable.
pub unsafe extern "C-unwind" fn reovim_api_direct_dict_check_writable(
    dict: *mut VimDict,
    key: String,
    delete: bool,
    error: *mut Error,
) -> *mut DictItem {
    // SAFETY: Caller supplies a live nullable `dict` and writable `error` on the main thread.
    let (vars, error) = unsafe { (OwnedDict::share_raw(dict).map(Variables::from), &mut *error) };
    vars.and_then(|mut variables| {
        variables
            .writable_item(&key, delete, error)
            .ok()
            .flatten()
            .map(core::ptr::from_mut)
    })
    .unwrap_or(core::ptr::null_mut())
}

callback!(reovim_api_direct_api_set_sctx,safe,(id:u64)->ScriptContext,{helpers::sctx(id)});

pub(crate) fn evaluator_input_feed(keys: &[u8], flags: Option<&[u8]>) {
    vim::feedkeys(
        helpers::lent(keys),
        flags.map_or_else(helpers::empty_string, helpers::lent),
        true,
    );
}

callback!(reovim_api_indirect_reovim_window_find_api_window,safe,(handle:i32)->*mut core::ffi::c_void,{let mut error=Error{kind:-1,message:core::ptr::null_mut()};let window=helpers::find_window_live(handle,&mut error).map_or(core::ptr::null_mut(),|w|w.as_ptr());helpers::clear_error(&mut error);window});
callback!(reovim_api_indirect_reovim_window_find_for_float,safe,(handle:i32,error:&mut Error)->*mut core::ffi::c_void,{helpers::reovim_api_find_window_by_handle(handle,error)});
callback!(reovim_api_indirect_reovim_window_find_preview_buffer,safe,(handle:i32,error:&mut Error)->*mut core::ffi::c_void,{helpers::reovim_api_find_buffer_by_handle(handle,error)});
callback!(reovim_api_indirect_reovim_window_create_preview_buffer,safe,(error:&mut Error)->i32,{vim::create_buffer(false,true,error)});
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
callback!(reovim_api_indirect_reovim_metadata_dictionary,safe,(arena:Option<&mut Arena>,size:usize)->Dict,{helpers::reovim_api_arena_dict(arena,size)});
callback!(reovim_api_indirect_reovim_metadata_string,safe,(arena:Option<&mut Arena>,text:String)->String,{helpers::arena_string(arena,text)});
callback!(reovim_api_indirect_reovim_window_float_error,safe,(error:&mut Error,last:bool)->(),{let text=if last{b"Cannot change last window into float".as_slice()}else{reovim_base::errors::E_CMDWIN.to_bytes()};helpers::set_error(error,0,text)});

pub(crate) fn job_set_variable(
    dict: Option<&OwnedDict>,
    name: &core::ffi::CStr,
    value: i64,
    error: &mut Error,
) {
    let key = helpers::lent(name.to_bytes());
    let object = Object {
        kind: 2,
        data: ApiData { integer: value },
    };
    if let Some(dict) = dict {
        let mut variables = Variables::from(dict.clone());
        variables.set(&key, object, false, None, error);
    }
}

callback!(reovim_api_indirect_reovim_shutdown_api_extmark_free_all_mem,safe,()->(),{extmark::free_all()});
callback!(reovim_api_indirect_reovim_shutdown_remote_ui_free_all_mem,safe,()->(),{ui::free_all()});
