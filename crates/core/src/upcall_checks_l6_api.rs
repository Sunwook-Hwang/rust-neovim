//! Compile-time signature verification for all L6 `api` downcalls (C5d, `R1b`).
use crate::allocation::Arena;
use crate::api::upcall_exports as defs;
use crate::event::unpacker::Dispatch;
use crate::event::unpacker::Handler;
use crate::highlight::core::dictionary::KeyHighlight;
use crate::script::ScriptEngine;
use crate::script::api_object::ApiArray as Array;
use crate::script::api_object::ApiDict as Dict;
use crate::script::api_object::ApiError as Error;
use crate::script::api_object::ApiObject as Object;
use crate::script::api_object::ApiString as String;
use crate::script::api_object::HlAttrs;
use crate::upcalls_l6_api as decls;
use crate::value::Dict as VimDict;
use crate::value::Value;
use crate::value::abi_types::Config;
use crate::value::abi_types::NativeVec;
use crate::value::abi_types::ScriptContext;
use crate::value::abi_types::VirtChunk;
use crate::value::expression::evaluator::parser::encoding::Event;
use core::ffi::c_void;
type V = *mut c_void;
type E = *mut Error;
type A = *mut Arena;
type T = *mut Value;
macro_rules! check_upcall_l6a {
    ($name:ident, ($($arg:ty),* $(,)?) -> $ret:ty) => {
        const _: () = {
            let _: unsafe extern "C-unwind" fn($($arg),*) -> $ret = decls::$name;
            let _: unsafe extern "C-unwind" fn($($arg),*) -> $ret = defs::$name;
        };
    };
    ($name:ident, ($($arg:ty),* $(,)?)) => {
        const _: () = {
            let _: unsafe extern "C-unwind" fn($($arg),*) = decls::$name;
            let _: unsafe extern "C-unwind" fn($($arg),*) = defs::$name;
        };
    };
}
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_buffer_collect_native,
    (V, usize, i32, i32, bool, *mut Array, V, A)
);
check_upcall_l6a!(
    reovim_upcall_l6a_call_script_ref,
    (ScriptEngine, i32, i32, T, T)
);
check_upcall_l6a!(reovim_upcall_l6a_direct_leaf, (*const Value) -> bool);
check_upcall_l6a!(reovim_upcall_l6a_entry_object_to_vim, (Object, T, E));
check_upcall_l6a!(reovim_upcall_l6a_output_control, (V, i32) -> bool);
check_upcall_l6a!(reovim_upcall_l6a_output_leaf, (V, *const Value));
check_upcall_l6a!(reovim_upcall_l6a_output_list_leaf, (V, *const Value));
check_upcall_l6a!(reovim_upcall_l6a_output_numeric, (V, i32, i64) -> bool);
check_upcall_l6a!(reovim_upcall_l6a_output_text, (V, *const u8, usize) -> bool);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_object_to_vim_native,
    (Object, T, E)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_object_to_vim_take_luaref_native,
    (*mut Object, T, bool, E)
);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_vim_to_object_native, (T, A, bool) -> Object);
check_upcall_l6a!(reovim_upcall_l6a_output, (V, *const Event) -> bool);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_dispatch_native, (*const u8, usize, E) -> Handler);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_create_anonymous_namespace_native, () -> i32);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_create_namespace_native, (String) -> i64);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_describe_ns_native, (i32, *const u8) -> *const u8);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_parse_virt_text, (Array, E, *mut i32) -> NativeVec<VirtChunk>);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_virt_text_to_array_native, (NativeVec<VirtChunk>, bool, A) -> Array);
check_upcall_l6a!(reovim_upcall_l6a_KeyDict__shada_search_pat_get_field, (*const u8, usize) -> V);
check_upcall_l6a!(reovim_upcall_l6a_KeyDict__shada_mark_get_field, (*const u8, usize) -> V);
check_upcall_l6a!(reovim_upcall_l6a_KeyDict__shada_register_get_field, (*const u8, usize) -> V);
check_upcall_l6a!(reovim_upcall_l6a_KeyDict__shada_buflist_item_get_field, (*const u8, usize) -> V);
check_upcall_l6a!(reovim_upcall_l6a_handle_nvim_get_mode, () -> Option<Dispatch>);
check_upcall_l6a!(reovim_upcall_l6a_handle_nvim_paste, () -> Option<Dispatch>);
check_upcall_l6a!(reovim_upcall_l6a_handle_nvim_ui_try_resize, () -> Option<Dispatch>);
check_upcall_l6a!(reovim_upcall_l6a_hl_dict_to_keydict, (V, Dict, E) -> bool);
check_upcall_l6a!(reovim_upcall_l6a_hl_cterm_dict_to_keydict, (V, Dict, E) -> bool);
check_upcall_l6a!(reovim_upcall_l6a_api_clear_error, (E));
check_upcall_l6a!(reovim_upcall_l6a_api_free_dict, (Dict));
check_upcall_l6a!(reovim_upcall_l6a_api_free_object, (Object));
check_upcall_l6a!(reovim_upcall_l6a_api_free_string, (String));
check_upcall_l6a!(reovim_upcall_l6a_entry_api_metadata_raw, () -> String);
check_upcall_l6a!(reovim_upcall_l6a_entry_cstr_as_string, (*const u8) -> String);
check_upcall_l6a!(reovim_upcall_l6a_entry_find_buffer_by_handle, (i32, E) -> V);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_api_clear_error_native, (E));
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_api_free_dict_native, (Dict));
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_api_free_object_native,
    (Object)
);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_api_metadata_native, () -> Object);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_copy_array_native, (Array, A) -> Array);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_copy_dict_native, (Dict, A) -> Dict);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_copy_object_native, (Object, A) -> Object);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_cstr_as_string, (*const u8) -> String);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_string_to_array_native, (String, bool, A) -> Array);
check_upcall_l6a!(reovim_upcall_l6a_entry_api_clear_error, (E));
check_upcall_l6a!(reovim_upcall_l6a_entry_api_free_object, (Object));
check_upcall_l6a!(reovim_upcall_l6a_entry_copy_object, (Object, A) -> Object);
check_upcall_l6a!(reovim_upcall_l6a_copy_string, (String, A) -> String);
check_upcall_l6a!(reovim_upcall_l6a_arena_array, (A, usize) -> Array);
check_upcall_l6a!(reovim_upcall_l6a_arena_dict, (A, usize) -> Dict);
check_upcall_l6a!(reovim_upcall_l6a_arena_string, (A, String) -> String);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_arena_dict, (A, usize) -> Dict);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_find_buffer_by_handle, (i32, E) -> V);
check_upcall_l6a!(reovim_upcall_l6a_api_set_error_str, (E, i32, *const u8));
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_direct_api_clear_error, (E));
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_direct_api_free_array, (Array));
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_direct_api_free_object,
    (Object)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_direct_api_free_string,
    (String)
);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_direct_api_set_sctx, (u64) -> ScriptContext);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_direct_arena_array, (A, usize) -> Array);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_direct_arena_dict, (A, usize) -> Dict);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_direct_nvim__chan_set_detach,
    (u64, bool, E)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_direct_nvim_command,
    (String, E)
);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_direct_nvim_create_buf, (bool, bool, E) -> i32);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_direct_remote_ui_connect,
    (u64, *mut u8, E)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_direct_remote_ui_disconnect,
    (u64, E, bool)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_direct_remote_ui_flush_pending_data,
    (V)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_buffer_paste,
    (String, A, E)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_command_try_enter,
    (V)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_command_try_leave,
    (V, E)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_ctx_error,
    (E, i32, *const u8)
);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_indirect_reovim_ctx_execute, (String, E) -> String);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_evaluator_input_feed,
    (*const u8, *const u8)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_highlight_id_error,
    (E)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_hl_dictionary_error,
    (E, i32, *const u8, *const u8)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_hl_invalid_attribute,
    (E, i64)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_hl_remote_define,
    (V, i64, HlAttrs, HlAttrs, Array)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_job_set_variable,
    (*mut VimDict, *const u8, i64, E)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_mapping_api_error,
    (E, bool, *const u8, *const u8)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_mapping_dict_to_value,
    (Dict, T)
);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_indirect_reovim_mapping_find_buffer, (i32, E) -> V);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_message_echo,
    (Array, *const u8, *const u8)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_message_multiline,
    (*const u8, i32, bool, bool, *mut bool)
);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_indirect_reovim_metadata_dictionary, (A, usize) -> Dict);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_indirect_reovim_metadata_string, (A, String) -> String);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_option_api_error,
    (E, *const u8)
);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_indirect_reovim_option_arena_dict, (A, usize) -> Dict);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_option_invalid_option_name,
    (E, *const u8)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_parser_list_object,
    (T, V)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_parser_string_object,
    (*const u8, V)
);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_indirect_reovim_provider_bool, (Object, bool, E) -> bool);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_rpc_error,
    (E, i32, *const u8)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_shutdown_api_extmark_free_all_mem,
    ()
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_shutdown_remote_ui_free_all_mem,
    ()
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_unpacker_error,
    (E, i32, *const u8)
);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_indirect_reovim_window_create_preview_buffer, (E) -> i32);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_indirect_reovim_window_find_api_window, (i32) -> V);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_indirect_reovim_window_find_for_float, (i32, E) -> V);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_indirect_reovim_window_find_preview_buffer, (i32, E) -> V);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_window_float_error,
    (E, bool)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_window_switch_error,
    (E, i32)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_window_try_enter,
    (V)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_window_try_leave,
    (V, E)
);
check_upcall_l6a!(reovim_upcall_l6a_remote_ui_hl_group_set, (V, String, i64));
check_upcall_l6a!(reovim_upcall_l6a_remote_ui_wait_for_attach, ());
check_upcall_l6a!(
    reovim_upcall_l6a_nvim_set_hl,
    (u64, i64, String, *mut KeyHighlight, E)
);
check_upcall_l6a!(reovim_upcall_l6a_nvim_set_var, (String, Object, E));
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_win_config_winborder, (*mut Config, *mut u8, E) -> bool);
check_upcall_l6a!(reovim_upcall_l6a_dump_dispatch_stats, ());
