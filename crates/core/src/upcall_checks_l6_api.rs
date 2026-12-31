//! Compile-time signature verification for all L6 `api` downcalls (C5d, `R1b`).
use crate::allocation::Arena;
use crate::api::upcall_exports as defs;
use crate::event::unpacker::Handler;
use crate::script::ScriptEngine;
use crate::script::api_object::ApiArray as Array;
use crate::script::api_object::ApiDict as Dict;
use crate::script::api_object::ApiError as Error;
use crate::script::api_object::ApiObject as Object;
use crate::script::api_object::ApiString as String;
use crate::upcalls_l6_api as decls;
use crate::value::Value;
use crate::value::abi_types::ScriptContext;
use crate::value::abi_types::VirtChunk;
use core::ffi::c_void;
use reovim_state::typed_refs::LiveBuffer;
type V = *mut c_void;
macro_rules! check_upcall_l6a {
    ($name:ident, unsafe ($($arg:ty),* $(,)?) -> $ret:ty) => {
        const _: () = {
            let _: unsafe extern "C-unwind" fn($($arg),*) -> $ret = decls::$name;
            let _: unsafe extern "C-unwind" fn($($arg),*) -> $ret = defs::$name;
        };
    };
    ($name:ident, rust ($($arg:ty),* $(,)?) -> $ret:ty) => {
        const _: () = {
            let _: fn($($arg),*) -> $ret = decls::$name;
            let _: fn($($arg),*) -> $ret = defs::$name;
        };
    };
    ($name:ident, ($($arg:ty),* $(,)?) -> $ret:ty) => {
        const _: () = {
            let _: extern "C-unwind" fn($($arg),*) -> $ret = decls::$name;
            let _: extern "C-unwind" fn($($arg),*) -> $ret = defs::$name;
        };
    };
    ($name:ident, ($($arg:ty),* $(,)?)) => {
        const _: () = {
            let _: extern "C-unwind" fn($($arg),*) = decls::$name;
            let _: extern "C-unwind" fn($($arg),*) = defs::$name;
        };
    };
}
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_buffer_collect_native,
    rust(LiveBuffer<'_>, usize, i32, Option<&mut Arena>) -> Array
);
check_upcall_l6a!(
    reovim_upcall_l6a_try_call,
    rust(&mut Error, &mut dyn FnMut()) -> ()
);
check_upcall_l6a!(
    reovim_upcall_l6a_call_script_ref,
    rust(ScriptEngine, i32, &mut [crate::value::Value], &mut crate::value::Value) -> ()
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_object_to_vim_native,
    rust(Object, &mut Value) -> ()
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_object_to_vim_take_luaref_native,
    rust(&mut Object, &mut Value) -> ()
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_vim_to_object_native,
    rust(&Value, Option<&mut Arena>, bool) -> Object
);
check_upcall_l6a!(
    reovim_upcall_l6a_dict_to_key,
    rust(&mut dyn reovim_state::script::keyset::KeyDict, Dict, &mut Error) -> bool
);
check_upcall_l6a!(
    reovim_upcall_l6a_highlight_error,
    rust(&mut Error, reovim_state::highlight::HighlightError<'_>) -> ()
);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_dispatch_native, rust (&[u8], &mut Error) -> Handler);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_create_anonymous_namespace_native, () -> i32);
// It reads the bytes of an `ApiString`.
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_create_namespace_native,
    unsafe (String) -> i64
);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_describe_ns_native, rust(i32) -> Option<Vec<u8>>);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_parse_virt_text,
    rust(Array, &mut Error) -> Vec<VirtChunk>
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_virt_text_to_array_native,
    rust(&[VirtChunk], bool, Option<&mut Arena>) -> Array
);
check_upcall_l6a!(reovim_upcall_l6a_entry_api_metadata_raw, () -> String);
check_upcall_l6a!(reovim_upcall_l6a_entry_find_buffer_by_handle, (i32, &mut Error) -> V);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_api_metadata_native, () -> Object);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_find_buffer_by_handle, (i32, &mut Error) -> V);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_direct_api_set_sctx, (u64) -> ScriptContext);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_direct_nvim_chan_set_detach,
    rust(u64, bool, &mut Error) -> ()
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_direct_nvim_command,
    rust(&core::ffi::CStr, &mut Error) -> ()
);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_direct_nvim_create_buf, (bool, bool, &mut Error) -> i32);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_direct_remote_ui_connect,
    rust(u64, &core::ffi::CStr, &mut Error) -> ()
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_direct_remote_ui_disconnect,
    rust(u64, Option<&mut Error>, bool) -> ()
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_direct_remote_ui_flush_pending_data,
    (u64)
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_buffer_paste,
    rust(&[u8], &mut Error) -> ()
);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_indirect_reovim_ctx_execute, rust(&core::ffi::CStr, &mut Error) -> crate::script::api_own::ApiOwned<String>);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_evaluator_input_feed,
    rust(&[u8], Option<&[u8]>) -> ()
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_job_set_variable,
    rust(Option<&crate::value::shared::OwnedDict>, &core::ffi::CStr, i64, &mut Error) -> ()
);
check_upcall_l6a!(
    reovim_upcall_l6a_echo_progress,
    rust(&[u8], i32, &core::ffi::CStr, &core::ffi::CStr) -> ()
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_message_multiline,
    rust(&[u8], i32, bool, bool, &mut bool) -> ()
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_metadata_dictionary,
    rust(Option<&mut Arena>, usize) -> Dict
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_metadata_string,
    rust(Option<&mut Arena>, String) -> String
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_shutdown_api_extmark_free_all_mem,
    ()
);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_shutdown_remote_ui_free_all_mem,
    ()
);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_indirect_reovim_window_create_preview_buffer, (&mut Error) -> i32);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_indirect_reovim_window_find_api_window, (i32) -> V);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_indirect_reovim_window_find_for_float, (i32, &mut Error) -> V);
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_indirect_reovim_window_find_preview_buffer, (i32, &mut Error) -> V);
check_upcall_l6a!(
    reovim_upcall_l6a_reovim_api_indirect_reovim_window_float_error,
    (&mut Error, bool)
);
check_upcall_l6a!(reovim_upcall_l6a_remote_ui_wait_for_attach, ());
check_upcall_l6a!(reovim_upcall_l6a_reovim_api_win_config_winborder, rust(&[u8], &mut Error) -> bool);
check_upcall_l6a!(reovim_upcall_l6a_dump_dispatch_stats, ());
check_upcall_l6a!(
    reovim_upcall_l6a_live_files,
    rust(reovim_base::live_files::Event) -> Option<i32>
);
