//! L6 `api` link-time downcall shims for L0–L5 (`upcalls_l6_api.rs`, C5d).
#![allow(non_snake_case)]
use crate::allocation::Arena;
use crate::event::unpacker::Dispatch;
use crate::event::unpacker::Handler;
use crate::highlight::core::dictionary::KeyHighlight;
use crate::script::ScriptEngine;
use crate::script::api_object::ApiArray as Array;
use crate::script::api_object::ApiDict as Dict;
use crate::script::api_object::ApiError as Error;
use crate::script::api_object::ApiObject as Object;
use crate::script::api_object::ApiString as String;
use crate::value::Value;
use crate::value::abi_types::Config;
use crate::value::abi_types::NativeVec;
use crate::value::abi_types::VirtChunk;
use crate::value::expression::evaluator::parser::encoding::Event;
use core::ffi::c_void;
macro_rules! upcall_export {
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?) -> $ret:ty, $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(unused_unsafe, clippy::too_many_arguments)]
        pub(crate) unsafe extern "C-unwind" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller obeys the target L6 API contract; static hosts are singletons.
            unsafe { $body }
        }
    };
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?), $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(unused_unsafe, clippy::too_many_arguments)]
        pub(crate) unsafe extern "C-unwind" fn $name($($arg: $ty),*) {
            // SAFETY: Caller obeys the target L6 API contract; static hosts are singletons.
            unsafe { $body }
        }
    };
}
upcall_export!(reovim_upcall_l6a_reovim_api_buffer_collect_native, (b: *mut c_void, n: usize, start: i32, idx: i32, replace: bool, a: *mut Array, state: *mut c_void, arena: *mut Arena), super::buffer::reovim_api_buffer_collect_native(b, n, start, idx, replace, a, state, arena));
upcall_export!(reovim_upcall_l6a_call_script_ref, (engine: ScriptEngine, id: i32, count: i32, args: *mut Value, result: *mut Value), super::converter::call_script_ref(engine, id, count, args, result));
upcall_export!(reovim_upcall_l6a_direct_leaf, (tv: *const Value) -> bool, super::converter::direct_leaf(tv));
upcall_export!(reovim_upcall_l6a_entry_object_to_vim, (o: Object, tv: *mut Value, err: *mut Error), super::converter::entry_object_to_vim(o, tv, err));
upcall_export!(reovim_upcall_l6a_output_control, (context: *mut c_void, kind: i32) -> bool, super::converter::output_control(context, kind));
upcall_export!(reovim_upcall_l6a_output_leaf, (context: *mut c_void, tv: *const Value), super::converter::output_leaf(context, tv));
upcall_export!(reovim_upcall_l6a_output_list_leaf, (context: *mut c_void, tv: *const Value), super::converter::output_list_leaf(context, tv));
upcall_export!(reovim_upcall_l6a_output_numeric, (context: *mut c_void, kind: i32, number: i64) -> bool, super::converter::output_numeric(context, kind, number));
upcall_export!(reovim_upcall_l6a_output_text, (context: *mut c_void, bytes: *const u8, length: usize) -> bool, super::converter::output_text(context, bytes, length));
upcall_export!(reovim_upcall_l6a_reovim_api_object_to_vim_native, (o: Object, tv: *mut Value, err: *mut Error), super::converter::reovim_api_object_to_vim_native(o, tv, err));
upcall_export!(reovim_upcall_l6a_reovim_api_object_to_vim_take_luaref_native, (o: *mut Object, tv: *mut Value, take: bool, err: *mut Error), super::converter::reovim_api_object_to_vim_take_luaref_native(o, tv, take, err));
upcall_export!(reovim_upcall_l6a_reovim_api_vim_to_object_native, (tv: *mut Value, arena: *mut Arena, reuse: bool) -> Object, super::converter::reovim_api_vim_to_object_native(tv, arena, reuse));
upcall_export!(reovim_upcall_l6a_output, (context: *mut c_void, event: *const Event) -> bool, super::converter::output(context, &*event));
upcall_export!(reovim_upcall_l6a_reovim_api_dispatch_native, (name: *const u8, n: usize, err: *mut Error) -> Handler, super::dispatch::reovim_api_dispatch_native(name, n, err));
upcall_export!(reovim_upcall_l6a_reovim_api_create_anonymous_namespace_native, () -> i32, super::extmark::reovim_api_create_anonymous_namespace_native());
upcall_export!(reovim_upcall_l6a_reovim_api_create_namespace_native, (name: String) -> i64, super::extmark::reovim_api_create_namespace_native(name));
upcall_export!(reovim_upcall_l6a_reovim_api_describe_ns_native, (ns: i32, unknown: *const u8) -> *const u8, super::extmark::reovim_api_describe_ns_native(ns, unknown));
upcall_export!(reovim_upcall_l6a_reovim_api_parse_virt_text, (chunks: Array, err: *mut Error, width: *mut i32) -> NativeVec<VirtChunk>, super::extmark::reovim_api_parse_virt_text(chunks, err, width));
upcall_export!(reovim_upcall_l6a_reovim_api_virt_text_to_array_native, (vt: NativeVec<VirtChunk>, hl_name: bool, arena: *mut Arena) -> Array, super::extmark::reovim_api_virt_text_to_array_native(vt, hl_name, arena));
upcall_export!(reovim_upcall_l6a_KeyDict__shada_search_pat_get_field, (str_: *const u8, len: usize) -> *mut c_void, super::dispatch_retired::KeyDict__shada_search_pat_get_field(str_, len).cast());
upcall_export!(reovim_upcall_l6a_KeyDict__shada_mark_get_field, (str_: *const u8, len: usize) -> *mut c_void, super::dispatch_retired::KeyDict__shada_mark_get_field(str_, len).cast());
upcall_export!(reovim_upcall_l6a_KeyDict__shada_register_get_field, (str_: *const u8, len: usize) -> *mut c_void, super::dispatch_retired::KeyDict__shada_register_get_field(str_, len).cast());
upcall_export!(reovim_upcall_l6a_KeyDict__shada_buflist_item_get_field, (str_: *const u8, len: usize) -> *mut c_void, super::dispatch_retired::KeyDict__shada_buflist_item_get_field(str_, len).cast());
upcall_export!(reovim_upcall_l6a_handle_nvim_get_mode, () -> Option<Dispatch>, Some(super::dispatch_retired::handle_nvim_get_mode));
upcall_export!(reovim_upcall_l6a_handle_nvim_paste, () -> Option<Dispatch>, Some(super::dispatch_retired::handle_nvim_paste));
upcall_export!(reovim_upcall_l6a_handle_nvim_ui_try_resize, () -> Option<Dispatch>, Some(super::dispatch_retired::handle_nvim_ui_try_resize));
upcall_export!(reovim_upcall_l6a_hl_dict_to_keydict, (dict: *mut c_void, values: Dict, err: *mut Error) -> bool, super::helpers::entry_api_dict_to_keydict(dict, super::dispatch_retired::KeyDict_highlight_get_field, values, err));
upcall_export!(reovim_upcall_l6a_hl_cterm_dict_to_keydict, (dict: *mut c_void, values: Dict, err: *mut Error) -> bool, super::helpers::entry_api_dict_to_keydict(dict, super::dispatch_retired::KeyDict_highlight_cterm_get_field, values, err));
upcall_export!(reovim_upcall_l6a_api_clear_error, (err: *mut Error), super::helpers::api_clear_error(err));
upcall_export!(reovim_upcall_l6a_api_free_dict, (d: Dict), super::helpers::api_free_dict(d));
upcall_export!(reovim_upcall_l6a_api_free_object, (o: Object), super::helpers::api_free_object(o));
upcall_export!(reovim_upcall_l6a_api_free_string, (s: String), super::helpers::api_free_string(s));
upcall_export!(reovim_upcall_l6a_entry_api_metadata_raw, () -> String, super::helpers::entry_api_metadata_raw());
upcall_export!(reovim_upcall_l6a_entry_cstr_as_string, (p: *const u8) -> String, super::helpers::entry_cstr_as_string(p));
upcall_export!(reovim_upcall_l6a_entry_find_buffer_by_handle, (id: i32, e: *mut Error) -> *mut c_void, super::helpers::entry_find_buffer_by_handle(id, e));
upcall_export!(reovim_upcall_l6a_reovim_api_api_clear_error_native, (err: *mut Error), super::helpers::reovim_api_api_clear_error_native(err));
upcall_export!(reovim_upcall_l6a_reovim_api_api_free_dict_native, (d: Dict), super::helpers::reovim_api_api_free_dict_native(d));
upcall_export!(reovim_upcall_l6a_reovim_api_api_free_object_native, (o: Object), super::helpers::reovim_api_api_free_object_native(o));
upcall_export!(reovim_upcall_l6a_reovim_api_api_metadata_native, () -> Object, super::helpers::reovim_api_api_metadata_native());
upcall_export!(reovim_upcall_l6a_reovim_api_copy_array_native, (a: Array, arena: *mut Arena) -> Array, super::helpers::reovim_api_copy_array_native(a, arena));
upcall_export!(reovim_upcall_l6a_reovim_api_copy_dict_native, (d: Dict, arena: *mut Arena) -> Dict, super::helpers::reovim_api_copy_dict_native(d, arena));
upcall_export!(reovim_upcall_l6a_reovim_api_copy_object_native, (o: Object, arena: *mut Arena) -> Object, super::helpers::reovim_api_copy_object_native(o, arena));
upcall_export!(reovim_upcall_l6a_reovim_api_cstr_as_string, (p: *const u8) -> String, super::helpers::reovim_api_cstr_as_string(p));
upcall_export!(reovim_upcall_l6a_reovim_api_string_to_array_native, (s: String, crlf: bool, arena: *mut Arena) -> Array, super::helpers::reovim_api_string_to_array_native(s, crlf, arena));
upcall_export!(reovim_upcall_l6a_entry_api_clear_error, (err: *mut Error), super::helpers::entry_api_clear_error(err));
upcall_export!(reovim_upcall_l6a_entry_api_free_object, (o: Object), super::helpers::entry_api_free_object(o));
upcall_export!(reovim_upcall_l6a_entry_copy_object, (o: Object, arena: *mut Arena) -> Object, super::helpers::entry_copy_object(o, arena));
upcall_export!(reovim_upcall_l6a_copy_string, (s: String, arena: *mut Arena) -> String, super::helpers::direct::copy_string(s, arena));
upcall_export!(reovim_upcall_l6a_arena_array, (arena: *mut Arena, n: usize) -> Array, super::helpers::arena_array(&super::helpers::reovim_api_helpers_host, arena, n));
upcall_export!(reovim_upcall_l6a_arena_dict, (arena: *mut Arena, n: usize) -> Dict, super::helpers::arena_dict(&super::helpers::reovim_api_helpers_host, arena, n));
upcall_export!(reovim_upcall_l6a_arena_string, (arena: *mut Arena, s: String) -> String, super::helpers::arena_string(&super::helpers::reovim_api_helpers_host, arena, s));
upcall_export!(reovim_upcall_l6a_reovim_api_arena_dict, (arena: *mut Arena, n: usize) -> Dict, super::helpers::reovim_api_arena_dict(&super::helpers::reovim_api_helpers_host, arena, n));
upcall_export!(reovim_upcall_l6a_reovim_api_find_buffer_by_handle, (id: i32, e: *mut Error) -> *mut c_void, super::helpers::reovim_api_find_buffer_by_handle(&super::helpers::reovim_api_helpers_host, id, e));
upcall_export!(reovim_upcall_l6a_api_set_error_str, (err: *mut Error, kind: i32, text: *const u8), super::helpers::entry_api_set_error(err, kind, c"%s".as_ptr().cast(), text));
upcall_export!(reovim_upcall_l6a_remote_ui_hl_group_set, (ui: *mut c_void, name: String, id: i64), super::ui::remote_ui_hl_group_set(ui.cast(), name, id));
upcall_export!(
    reovim_upcall_l6a_remote_ui_wait_for_attach,
    (),
    super::ui::remote_ui_wait_for_attach()
);
upcall_export!(reovim_upcall_l6a_nvim_set_hl, (id: u64, ns: i64, name: String, opts: *mut KeyHighlight, err: *mut Error), super::vim::nvim_set_hl(id, ns, name, opts, err));
upcall_export!(reovim_upcall_l6a_nvim_set_var, (name: String, o: Object, err: *mut Error), super::vim::nvim_set_var(name, o, err));
upcall_export!(reovim_upcall_l6a_reovim_api_win_config_winborder, (c: *mut Config, value: *mut u8, e: *mut Error) -> bool, super::win_config::reovim_api_win_config_winborder(c, value, e));
