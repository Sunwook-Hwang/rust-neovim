//! Compile-time signature checks matching `reovim_state::upcalls_events` declarations
//! and `reovim_events` exports.

use core::ffi::c_void;
use reovim_base::autocmd_event::AutoEvent;
use reovim_base::buffer_store::BufferNumber;
use reovim_base::typed_refs::LiveBufferMut;
use reovim_events::upcall_exports as defs;
use reovim_state::allocation::Arena;
use reovim_state::script::api_object::{ApiArray as Array, ApiDict, ApiError as Error, ApiObject};
use reovim_state::upcalls_events as decls;
use reovim_state::value::{
    Callback,
    abi_types::{
        AutoCommandSave, AutocmdFilter, AutocmdRequest, AutocmdRow, CallbackReader as Reader,
        ChannelFacts, Exarg, JobRequest,
    },
    shared::OwnedDict,
};

macro_rules! check_upcall_ev {
    ($name:ident, ($($arg:ty),*) $(-> $ret:ty)?) => {
        const _: extern "C-unwind" fn($($arg),*) $(-> $ret)? =
            decls::$name;
        const _: extern "C-unwind" fn($($arg),*) $(-> $ret)? = defs::$name;
    };
    ($name:ident, rust ($($arg:ty),*) $(-> $ret:ty)?) => {
        const _: fn($($arg),*) $(-> $ret)? =
            decls::$name;
        const _: fn($($arg),*) $(-> $ret)? = defs::$name;
    };
}

/// The same for a function with the ABI of Rust.
macro_rules! r {
    ($name:ident, ($($arg:ty),* $(,)?) $(-> $ret:ty)?) => {
        const _: fn($($arg),*) $(-> $ret)? = decls::$name;
        const _: fn($($arg),*) $(-> $ret)? = defs::$name;
    };
}

r!(reovim_autocmd_fire, (AutoEvent<'_>) -> bool);
r!(reovim_autocmd_fire_command, (AutoEvent<'_>, Option<&Exarg>) -> bool);
r!(reovim_autocmd_fire_status, (AutoEvent<'_>, &mut i32) -> bool);
r!(reovim_autocmd_fire_group, (AutoEvent<'_>, i32, Option<&ApiObject>) -> bool);

check_upcall_ev!(reovim_upcall_ev_ac_autocmd_init, ());
check_upcall_ev!(reovim_upcall_ev_ac_autocmd_free_all_mem, ());
check_upcall_ev!(
    reovim_upcall_ev_ac_aucmd_del_for_event_and_group,
    (i32, i32)
);
r!(reovim_upcall_ev_ac_rows, (i32, AutocmdFilter<'_>, Option<&mut crate::allocation::Arena>) -> Vec<AutocmdRow>);
r!(reovim_upcall_ev_ac_all_call_lua, (i32) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_aubuflocal_remove, (BufferNumber));
r!(
    reovim_upcall_ev_ac_aucmd_defer,
    (
        i32,
        &core::ffi::CStr,
        BufferNumber,
        crate::script::api_own::OwnedObject
    )
);
r!(reovim_upcall_ev_ac_augroup_add, (&[u8]) -> i32);
r!(
    reovim_upcall_ev_ac_augroup_del,
    (Option<&core::ffi::CStr>, bool)
);
r!(reovim_upcall_ev_ac_augroup_find, (&[u8]) -> i32);
r!(reovim_upcall_ev_ac_augroup_name, (i32) -> Option<std::ffi::CString>);
r!(reovim_upcall_ev_ac_augroup_exists, (&core::ffi::CStr) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_free_all_autocmds, ());
check_upcall_ev!(reovim_upcall_ev_ac_is_aucmd_win, (*mut c_void) -> bool);
r!(reovim_upcall_ev_ac_event_name2nr_str, (&[u8]) -> i32);
r!(reovim_upcall_ev_ac_event_nr2name, (i32) -> &'static core::ffi::CStr);
r!(reovim_upcall_ev_ac_event_ignored, (i32, &core::ffi::CStr) -> bool);
r!(reovim_upcall_ev_ac_check_ei, (&core::ffi::CStr, bool) -> bool);
r!(reovim_upcall_ev_ac_au_event_disable, (&core::ffi::CStr) -> std::ffi::CString);
r!(reovim_upcall_ev_ac_au_event_restore, (&core::ffi::CStr));
r!(reovim_upcall_ev_ac_autocmd_register, (AutocmdRequest<'_>) -> bool);
r!(reovim_upcall_ev_ac_do_doautocmd, (&core::ffi::CStr, bool, Option<&mut bool>) -> i32);
check_upcall_ev!(
    reovim_upcall_ev_ac_aucmd_prepbuf,
    rust(&mut AutoCommandSave, reovim_base::typed_refs::LiveBuffer<'_>)
);
check_upcall_ev!(reovim_upcall_ev_ac_aucmd_restbuf, (&mut AutoCommandSave));
check_upcall_ev!(reovim_upcall_ev_ac_has_event, (i32) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_trigger_cursorhold, () -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_block_autocmds, ());
check_upcall_ev!(reovim_upcall_ev_ac_unblock_autocmds, ());
check_upcall_ev!(reovim_upcall_ev_ac_is_autocmd_blocked, () -> bool);
r!(reovim_upcall_ev_ac_has_autocmd, (i32, &core::ffi::CStr, Option<reovim_base::typed_refs::LiveBuffer<'_>>) -> bool);
const _: reovim_base::expand::NameGetter = decls::reovim_upcall_ev_ac_expand_get_augroup_name;
const _: reovim_base::expand::NameGetter = defs::reovim_upcall_ev_ac_expand_get_augroup_name;
r!(reovim_upcall_ev_ac_set_context_in_autocmd, (&reovim_base::expand::Expand, &core::ffi::CStr, bool) -> Option<usize>);
const _: reovim_base::expand::NameGetter = decls::reovim_upcall_ev_ac_expand_get_event_name;
const _: reovim_base::expand::NameGetter = defs::reovim_upcall_ev_ac_expand_get_event_name;
r!(reovim_upcall_ev_ac_get_event_name_no_group, (i32, bool) -> Option<&'static core::ffi::CStr>);
r!(reovim_upcall_ev_ac_autocmd_supported, (&core::ffi::CStr) -> bool);
r!(reovim_upcall_ev_ac_au_exists, (&core::ffi::CStr) -> bool);
r!(reovim_upcall_ev_ac_autocmd_delete_event, (i32, i32, &[u8]) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_autocmd_delete_id, (i64) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_may_trigger_vim_suspend_resume, (bool));
check_upcall_ev!(reovim_upcall_ev_ac_do_autocmd_uienter, (u64, bool));
check_upcall_ev!(reovim_upcall_ev_ac_do_autocmd_focusgained, (bool));
r!(reovim_upcall_ev_ac_do_filetype_autocmd, (reovim_base::typed_refs::LiveBuffer<'_>, bool) -> bool);
r!(reovim_upcall_ev_ac_do_termresponse_autocmd, (&[u8]));
check_upcall_ev!(reovim_upcall_ev_ac_dump_fire_stats, ());

// --- F4: event/{channel,rpc_channel} ---
check_upcall_ev!(reovim_upcall_ev_ch_init, ());
check_upcall_ev!(reovim_upcall_ev_ch_teardown, ());
r!(
    reovim_upcall_ev_ch_terminal_alloc_native,
    (LiveBufferMut<'_>, u64)
);
check_upcall_ev!(reovim_upcall_ev_ch_job_running_native, (u64) -> bool);
r!(reovim_upcall_ev_ch_incref_native, (u64) -> bool);
r!(reovim_upcall_ev_ch_decref_native, (u64));
r!(reovim_upcall_ev_ch_facts, (u64) -> Option<ChannelFacts>);
type Visitor<'a> = &'a mut dyn FnMut(&Callback, Option<&OwnedDict>);
r!(reovim_upcall_ev_ch_for_each_callback, (Visitor<'_>));
r!(reovim_upcall_ev_ch_open_internal, (i32) -> u64);
r!(reovim_upcall_ev_ch_internal_input, (u64) -> Option<i32>);
r!(
    reovim_upcall_ev_ch_set_terminal,
    (u64, reovim_base::terminal_id::TerminalId)
);
r!(reovim_upcall_ev_ch_terminal_closed, (u64));
r!(reovim_upcall_ev_ch_set_detach, (u64, bool) -> bool);
r!(reovim_upcall_ev_ch_close_native, (u64, i32) -> Result<(), &'static core::ffi::CStr>);
r!(reovim_upcall_ev_ch_create_event_native, (u64));
r!(reovim_upcall_ev_ch_send_native, (u64, &[u8]) -> Result<usize, &'static core::ffi::CStr>);
r!(reovim_upcall_ev_ch_job_start_native, (JobRequest) -> Result<u64, i64>);
r!(reovim_upcall_ev_ch_from_stdio_native, (bool, Reader) -> Result<u64, &'static core::ffi::CStr>);
r!(reovim_upcall_ev_ch_info_native, (u64, Option<&mut Arena>) -> ApiDict);
r!(reovim_upcall_ev_ch_all_info_native, (Option<&mut Arena>) -> Array);
r!(reovim_upcall_ev_ch_connect, (bool, &core::ffi::CStr, bool, Reader, i32) -> Result<u64, &'static core::ffi::CStr>);
r!(reovim_upcall_ev_rpc_notify, (u64, &core::ffi::CStr, &[reovim_state::event::packer::Item<'_>]) -> bool);
r!(reovim_upcall_ev_rpc_send_event, (u64, Option<&core::ffi::CStr>, &mut [ApiObject]) -> bool);
r!(reovim_upcall_ev_rpc_send_call, (u64, Option<&core::ffi::CStr>, &mut [ApiObject], &mut Arena, &mut Error) -> ApiObject);
r!(reovim_upcall_ev_rpc_write_raw, (u64, std::rc::Rc<Vec<u8>>) -> bool);
r!(
    reovim_upcall_ev_rpc_set_client_info,
    (u64, reovim_state::script::api_own::ApiOwned<ApiDict>) -> Result<(), &'static core::ffi::CStr>
);
r!(reovim_upcall_ev_rpc_get_client_info, (u64, &[u8]) -> Option<reovim_state::allocation::HeapText>);

r!(reovim_upcall_ev_ac_do_augroup, (&core::ffi::CStr, bool));
r!(
    reovim_upcall_ev_ac_do_autocmd,
    (&mut reovim_state::value::ex_command::ExCommand<'_>)
);
