//! Compile-time signature checks matching `reovim_state::upcalls_events` declarations
//! against `reovim_events` exports.

use core::ffi::c_void;
use reovim_base::autocmd_event::AutoEvent;
use reovim_base::buffer_store::BufferNumber;
use reovim_base::typed_refs::LiveBufferMut;
use reovim_state::allocation::Arena;
use reovim_state::script::api_object::{
    ApiArray as Array, ApiDict, ApiError as Error, ApiObject, ApiString,
};
use reovim_state::value::{
    Callback,
    abi_types::{
        AutoCommandSave, CallbackReader as Reader, ChannelFacts, Commands, Exarg, JobRequest,
    },
    owned::OwnedDict,
};

macro_rules! check_upcall_ev {
    ($name:ident, ($($arg:ty),*) $(-> $ret:ty)?) => {
        const _: unsafe extern "C-unwind" fn($($arg),*) $(-> $ret)? =
            reovim_state::upcalls_events::$name;
    };
}

const _: fn(AutoEvent<'_>) -> bool = reovim_state::upcalls_events::reovim_autocmd_fire;
const _: fn(AutoEvent<'_>, Option<&Exarg>) -> bool =
    reovim_state::upcalls_events::reovim_autocmd_fire_command;
const _: fn(AutoEvent<'_>, &mut i32) -> bool =
    reovim_state::upcalls_events::reovim_autocmd_fire_status;
const _: fn(AutoEvent<'_>, i32, Option<&ApiObject>) -> bool =
    reovim_state::upcalls_events::reovim_autocmd_fire_group;

check_upcall_ev!(reovim_upcall_ev_ac_autocmd_init, ());
check_upcall_ev!(reovim_upcall_ev_ac_autocmd_free_all_mem, ());
check_upcall_ev!(
    reovim_upcall_ev_ac_aucmd_del_for_event_and_group,
    (i32, i32)
);
const _: fn(i32) -> *mut Commands =
    reovim_state::upcalls_events::reovim_upcall_ev_ac_au_get_autocmds_for_event;
check_upcall_ev!(reovim_upcall_ev_ac_aubuflocal_remove, (BufferNumber));
check_upcall_ev!(reovim_upcall_ev_ac_augroup_add, (*const u8) -> i32);
check_upcall_ev!(reovim_upcall_ev_ac_augroup_del, (*const u8, bool));
check_upcall_ev!(reovim_upcall_ev_ac_augroup_find, (*const u8) -> i32);
check_upcall_ev!(reovim_upcall_ev_ac_augroup_name, (i32) -> *mut u8);
const _: fn(&core::ffi::CStr) -> bool =
    reovim_state::upcalls_events::reovim_upcall_ev_ac_augroup_exists;
check_upcall_ev!(reovim_upcall_ev_ac_free_all_autocmds, ());
check_upcall_ev!(reovim_upcall_ev_ac_is_aucmd_win, (*mut c_void) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_event_name2nr, (*const u8, *mut *mut u8) -> i32);
check_upcall_ev!(reovim_upcall_ev_ac_event_name2nr_str, (ApiString) -> i32);
check_upcall_ev!(reovim_upcall_ev_ac_event_nr2name, (i32) -> *const u8);
check_upcall_ev!(reovim_upcall_ev_ac_event_ignored, (i32, *mut u8) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_check_ei, (*mut u8) -> i32);
const _: fn(&core::ffi::CStr) -> std::ffi::CString =
    reovim_state::upcalls_events::reovim_upcall_ev_ac_au_event_disable;
const _: fn(&core::ffi::CStr) = reovim_state::upcalls_events::reovim_upcall_ev_ac_au_event_restore;
check_upcall_ev!(
    reovim_upcall_ev_ac_do_all_autocmd_events,
    (*const u8, bool, i32, *const u8, bool, i32)
);
check_upcall_ev!(reovim_upcall_ev_ac_do_autocmd_event, (i32, *const u8, bool, i32, *const u8, bool, i32) -> i32);
check_upcall_ev!(reovim_upcall_ev_ac_autocmd_register, (i64, i32, *const u8, i32, i32, bool, bool, *const u8, *const u8, *mut Callback) -> i32);
const _: fn(&core::ffi::CStr, bool, Option<&mut bool>) -> i32 =
    reovim_state::upcalls_events::reovim_upcall_ev_ac_do_doautocmd;
check_upcall_ev!(
    reovim_upcall_ev_ac_aucmd_prepbuf,
    (
        &mut AutoCommandSave,
        reovim_base::typed_refs::LiveBuffer<'_>
    )
);
check_upcall_ev!(reovim_upcall_ev_ac_aucmd_restbuf, (&mut AutoCommandSave));
check_upcall_ev!(
    reovim_upcall_ev_ac_aucmd_defer,
    (
        i32,
        *mut u8,
        *mut u8,
        i32,
        *mut c_void,
        *mut c_void,
        *mut ApiObject
    )
);
check_upcall_ev!(reovim_upcall_ev_ac_has_event, (i32) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_trigger_cursorhold, () -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_block_autocmds, ());
check_upcall_ev!(reovim_upcall_ev_ac_unblock_autocmds, ());
check_upcall_ev!(reovim_upcall_ev_ac_is_autocmd_blocked, () -> bool);
const _: fn(i32, &core::ffi::CStr, Option<reovim_base::typed_refs::LiveBuffer<'_>>) -> bool =
    reovim_state::upcalls_events::reovim_upcall_ev_ac_has_autocmd;
const _: fn(&reovim_base::expand::Expand, i32) -> *mut u8 =
    reovim_state::upcalls_events::reovim_upcall_ev_ac_expand_get_augroup_name;
const _: fn(&reovim_base::expand::Expand, &core::ffi::CStr, bool) -> Option<usize> =
    reovim_state::upcalls_events::reovim_upcall_ev_ac_set_context_in_autocmd;
const _: fn(&reovim_base::expand::Expand, i32) -> *mut u8 =
    reovim_state::upcalls_events::reovim_upcall_ev_ac_expand_get_event_name;
const _: fn(i32, bool) -> Option<&'static core::ffi::CStr> =
    reovim_state::upcalls_events::reovim_upcall_ev_ac_get_event_name_no_group;
check_upcall_ev!(reovim_upcall_ev_ac_autocmd_supported, (*const u8) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_au_exists, (*const u8) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_aupat_get_buflocal_nr, (*const u8, i32) -> i32);
check_upcall_ev!(
    reovim_upcall_ev_ac_aupat_normalize_buflocal_pat,
    (*mut u8, *const u8, i32, i32)
);
check_upcall_ev!(reovim_upcall_ev_ac_autocmd_delete_event, (i32, i32, *const u8) -> i32);
check_upcall_ev!(reovim_upcall_ev_ac_autocmd_delete_id, (i64) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_may_trigger_vim_suspend_resume, (bool));
check_upcall_ev!(reovim_upcall_ev_ac_do_autocmd_uienter, (u64, bool));
check_upcall_ev!(reovim_upcall_ev_ac_do_autocmd_focusgained, (bool));
check_upcall_ev!(reovim_upcall_ev_ac_do_filetype_autocmd, (*mut c_void, bool) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_do_termresponse_autocmd, (ApiString));
check_upcall_ev!(reovim_upcall_ev_ac_dump_fire_stats, ());

// --- F4: event/{channel,rpc_channel} ---
check_upcall_ev!(reovim_upcall_ev_ch_init, ());
check_upcall_ev!(reovim_upcall_ev_ch_teardown, ());
const _: fn(LiveBufferMut<'_>, u64) =
    reovim_state::upcalls_events::reovim_upcall_ev_ch_terminal_alloc_native;
check_upcall_ev!(reovim_upcall_ev_ch_job_running_native, (u64) -> bool);
const _: fn(u64) -> bool = reovim_state::upcalls_events::reovim_upcall_ev_ch_incref_native;
const _: fn(u64) = reovim_state::upcalls_events::reovim_upcall_ev_ch_decref_native;
const _: fn(u64) -> Option<ChannelFacts> = reovim_state::upcalls_events::reovim_upcall_ev_ch_facts;
type Visitor<'a> = &'a mut dyn FnMut(&Callback, Option<&OwnedDict>);
const _: fn(Visitor<'_>) = reovim_state::upcalls_events::reovim_upcall_ev_ch_for_each_callback;
const _: fn(i32) -> u64 = reovim_state::upcalls_events::reovim_upcall_ev_ch_open_internal;
const _: fn(u64) -> Option<i32> = reovim_state::upcalls_events::reovim_upcall_ev_ch_internal_input;
const _: fn(u64, reovim_base::terminal_id::TerminalId) =
    reovim_state::upcalls_events::reovim_upcall_ev_ch_set_terminal;
const _: fn(u64) = reovim_state::upcalls_events::reovim_upcall_ev_ch_terminal_closed;
const _: fn(u64, bool) -> bool = reovim_state::upcalls_events::reovim_upcall_ev_ch_set_detach;
const _: fn(u64, i32) -> Result<(), &'static core::ffi::CStr> =
    reovim_state::upcalls_events::reovim_upcall_ev_ch_close_native;
const _: fn(u64) = reovim_state::upcalls_events::reovim_upcall_ev_ch_create_event_native;
const _: fn(u64, &[u8]) -> Result<usize, &'static core::ffi::CStr> =
    reovim_state::upcalls_events::reovim_upcall_ev_ch_send_native;
const _: fn(JobRequest) -> Result<u64, i64> =
    reovim_state::upcalls_events::reovim_upcall_ev_ch_job_start_native;
const _: fn(bool, Reader) -> Result<u64, &'static core::ffi::CStr> =
    reovim_state::upcalls_events::reovim_upcall_ev_ch_from_stdio_native;
check_upcall_ev!(reovim_upcall_ev_ch_info_native, (u64, Option<&mut Arena>) -> ApiDict);
check_upcall_ev!(reovim_upcall_ev_ch_all_info_native, (Option<&mut Arena>) -> Array);
const _: fn(bool, &core::ffi::CStr, bool, Reader, i32) -> Result<u64, &'static core::ffi::CStr> =
    reovim_state::upcalls_events::reovim_upcall_ev_ch_connect;
const _: fn(u64, &core::ffi::CStr, &[reovim_state::event::packer::Item<'_>]) -> bool =
    reovim_state::upcalls_events::reovim_upcall_ev_rpc_notify;
check_upcall_ev!(reovim_upcall_ev_rpc_send_event, (u64, *const u8, Array) -> bool);
check_upcall_ev!(reovim_upcall_ev_rpc_send_call, (u64, *const u8, Array, &mut Arena, &mut Error) -> ApiObject);
const _: fn(u64, std::rc::Rc<Vec<u8>>) -> bool =
    reovim_state::upcalls_events::reovim_upcall_ev_rpc_write_raw;
const _: fn(u64, reovim_state::script::api_own::ApiOwned<ApiDict>) =
    reovim_state::upcalls_events::reovim_upcall_ev_rpc_set_client_info;
const _: fn(u64, &[u8]) -> Option<reovim_state::allocation::HeapText> =
    reovim_state::upcalls_events::reovim_upcall_ev_rpc_get_client_info;

const _: fn(&core::ffi::CStr, bool) = reovim_state::upcalls_events::reovim_upcall_ev_ac_do_augroup;
const _: fn(&mut reovim_state::value::ex_command::ExCommand<'_>) =
    reovim_state::upcalls_events::reovim_upcall_ev_ac_do_autocmd;
