//! Compile-time signature checks matching `reovim_state::upcalls_events` declarations
//! against `reovim_events` exports.

use core::ffi::c_void;
use reovim_state::allocation::{Arena, Block};
use reovim_state::script::api_object::{
    ApiArray as Array, ApiDict, ApiError as Error, ApiObject, ApiString,
};
use reovim_state::value::{
    Callback, Dict,
    abi_types::{AutoCommandSave, CallbackReader as Reader, Command, Commands},
};

macro_rules! check_upcall_ev {
    ($name:ident, ($($arg:ty),*) $(-> $ret:ty)?) => {
        const _: unsafe extern "C-unwind" fn($($arg),*) $(-> $ret)? =
            reovim_state::upcalls_events::$name;
    };
}

check_upcall_ev!(reovim_upcall_ev_ac_autocmd_init, ());
check_upcall_ev!(reovim_upcall_ev_ac_autocmd_free_all_mem, ());
check_upcall_ev!(
    reovim_upcall_ev_ac_aucmd_del_for_event_and_group,
    (i32, i32)
);
check_upcall_ev!(reovim_upcall_ev_ac_au_get_autocmds_for_event, (i32) -> *mut Commands);
check_upcall_ev!(reovim_upcall_ev_ac_aubuflocal_remove, (*mut c_void));
check_upcall_ev!(reovim_upcall_ev_ac_augroup_add, (*const u8) -> i32);
check_upcall_ev!(reovim_upcall_ev_ac_augroup_del, (*const u8, bool));
check_upcall_ev!(reovim_upcall_ev_ac_augroup_find, (*const u8) -> i32);
check_upcall_ev!(reovim_upcall_ev_ac_augroup_name, (i32) -> *mut u8);
check_upcall_ev!(reovim_upcall_ev_ac_augroup_exists, (*const u8) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_do_augroup, (*mut u8, bool));
check_upcall_ev!(reovim_upcall_ev_ac_free_all_autocmds, ());
check_upcall_ev!(reovim_upcall_ev_ac_is_aucmd_win, (*mut c_void) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_event_name2nr, (*const u8, *mut *mut u8) -> i32);
check_upcall_ev!(reovim_upcall_ev_ac_event_name2nr_str, (ApiString) -> i32);
check_upcall_ev!(reovim_upcall_ev_ac_event_nr2name, (i32) -> *const u8);
check_upcall_ev!(reovim_upcall_ev_ac_event_ignored, (i32, *mut u8) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_check_ei, (*mut u8) -> i32);
check_upcall_ev!(reovim_upcall_ev_ac_au_event_disable, (*mut u8) -> *mut u8);
check_upcall_ev!(reovim_upcall_ev_ac_au_event_restore, (*mut u8));
check_upcall_ev!(reovim_upcall_ev_ac_do_autocmd, (*mut c_void, *mut u8, i32));
check_upcall_ev!(
    reovim_upcall_ev_ac_do_all_autocmd_events,
    (*const u8, bool, i32, *const u8, bool, i32)
);
check_upcall_ev!(reovim_upcall_ev_ac_do_autocmd_event, (i32, *const u8, bool, i32, *const u8, bool, i32) -> i32);
check_upcall_ev!(reovim_upcall_ev_ac_autocmd_register, (i64, i32, *const u8, i32, i32, bool, bool, *const u8, *const u8, *mut Callback) -> i32);
check_upcall_ev!(reovim_upcall_ev_ac_aucmd_span_pattern, (*const u8, *mut *const u8) -> usize);
check_upcall_ev!(reovim_upcall_ev_ac_do_doautocmd, (*mut u8, bool, *mut bool) -> i32);
check_upcall_ev!(reovim_upcall_ev_ac_ex_doautoall, (*mut c_void));
check_upcall_ev!(reovim_upcall_ev_ac_check_nomodeline, (*mut *mut u8) -> bool);
check_upcall_ev!(
    reovim_upcall_ev_ac_aucmd_prepbuf,
    (*mut AutoCommandSave, *mut c_void)
);
check_upcall_ev!(reovim_upcall_ev_ac_aucmd_restbuf, (*mut AutoCommandSave));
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
check_upcall_ev!(reovim_upcall_ev_ac_apply_autocmds, (i32, *mut u8, *mut u8, bool, *mut c_void) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_apply_autocmds_exarg, (i32, *mut u8, *mut u8, bool, *mut c_void, *mut c_void) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_apply_autocmds_retval, (i32, *mut u8, *mut u8, bool, *mut c_void, *mut i32) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_apply_autocmds_group, (i32, *mut u8, *mut u8, bool, i32, *mut c_void, *mut c_void, *mut ApiObject) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_has_event, (i32) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_trigger_cursorhold, () -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_block_autocmds, ());
check_upcall_ev!(reovim_upcall_ev_ac_unblock_autocmds, ());
check_upcall_ev!(reovim_upcall_ev_ac_is_autocmd_blocked, () -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_has_autocmd, (i32, *mut u8, *mut c_void) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_expand_get_augroup_name, (*mut c_void, i32) -> *mut u8);
check_upcall_ev!(reovim_upcall_ev_ac_set_context_in_autocmd, (*mut c_void, *mut u8, bool) -> *mut u8);
check_upcall_ev!(reovim_upcall_ev_ac_expand_get_event_name, (*mut c_void, i32) -> *mut u8);
check_upcall_ev!(reovim_upcall_ev_ac_get_event_name_no_group, (*mut c_void, i32, bool) -> *mut u8);
check_upcall_ev!(reovim_upcall_ev_ac_autocmd_supported, (*const u8) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_au_exists, (*const u8) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_aupat_is_buflocal, (*const u8, i32) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_aupat_get_buflocal_nr, (*const u8, i32) -> i32);
check_upcall_ev!(
    reovim_upcall_ev_ac_aupat_normalize_buflocal_pat,
    (*mut u8, *const u8, i32, i32)
);
check_upcall_ev!(reovim_upcall_ev_ac_autocmd_delete_event, (i32, i32, *const u8) -> i32);
check_upcall_ev!(reovim_upcall_ev_ac_autocmd_delete_id, (i64) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_aucmd_handler_to_string, (*mut Command) -> *mut u8);
check_upcall_ev!(reovim_upcall_ev_ac_may_trigger_vim_suspend_resume, (bool));
check_upcall_ev!(reovim_upcall_ev_ac_do_autocmd_uienter, (u64, bool));
check_upcall_ev!(reovim_upcall_ev_ac_do_autocmd_focusgained, (bool));
check_upcall_ev!(reovim_upcall_ev_ac_do_filetype_autocmd, (*mut c_void, bool) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_getnextac, (i32, *mut c_void, i32, bool) -> *mut u8);
check_upcall_ev!(reovim_upcall_ev_ac_do_termresponse_autocmd, (ApiString));
check_upcall_ev!(reovim_upcall_ev_ac_dump_fire_stats, ());
check_upcall_ev!(reovim_upcall_ev_ac_autocmd_window_needed, (*mut c_void) -> bool);
check_upcall_ev!(reovim_upcall_ev_ac_has_event_by_name, (*const u8, usize) -> bool);

// --- F4: event/{channel,rpc_channel} ---
check_upcall_ev!(reovim_upcall_ev_ch_init, ());
check_upcall_ev!(reovim_upcall_ev_ch_teardown, ());
check_upcall_ev!(reovim_upcall_ev_ch_alloc, (i32) -> *mut c_void);
check_upcall_ev!(reovim_upcall_ev_ch_free_all_mem, ());
check_upcall_ev!(reovim_upcall_ev_ch_find_native, (u64) -> *mut c_void);
check_upcall_ev!(reovim_upcall_ev_ch_incref_native, (*mut c_void));
check_upcall_ev!(reovim_upcall_ev_ch_decref_native, (*mut c_void));
check_upcall_ev!(reovim_upcall_ev_ch_close_native, (u64, i32, *mut *const u8) -> bool);
check_upcall_ev!(reovim_upcall_ev_ch_from_connection_native, (*mut c_void));
check_upcall_ev!(reovim_upcall_ev_ch_reader_free_native, (*mut Reader));
check_upcall_ev!(
    reovim_upcall_ev_ch_create_event_native,
    (*mut c_void, *const u8)
);
check_upcall_ev!(
    reovim_upcall_ev_ch_terminal_alloc_native,
    (*mut c_void, *mut c_void)
);
check_upcall_ev!(reovim_upcall_ev_ch_job_running_native, (u64) -> bool);
check_upcall_ev!(reovim_upcall_ev_ch_send_native, (u64, *mut u8, usize, bool, *mut *const u8) -> usize);
check_upcall_ev!(
    reovim_upcall_ev_ch_job_start_native,
    (*mut *mut u8, *const u8, Reader, Reader, Callback, bool, bool, bool, bool, i32, *const u8, u16, u16, *mut Dict, *mut i64) -> *mut c_void
);
check_upcall_ev!(reovim_upcall_ev_ch_from_stdio_native, (bool, Reader, *mut *const u8) -> u64);
check_upcall_ev!(reovim_upcall_ev_ch_info_native, (u64, *mut Arena) -> ApiDict);
check_upcall_ev!(reovim_upcall_ev_ch_all_info_native, (*mut Arena) -> Array);
check_upcall_ev!(reovim_upcall_ev_ch_connect, (bool, *const u8, bool, Reader, i32, *mut *const u8) -> u64);
check_upcall_ev!(reovim_upcall_ev_ch_connect_raw, (bool, *const u8, bool, *const Reader, i32, *mut *const u8, *mut c_void) -> u64);
check_upcall_ev!(reovim_upcall_ev_rpc_send_event, (u64, *const u8, Array) -> bool);
check_upcall_ev!(reovim_upcall_ev_rpc_send_call, (u64, *const u8, Array, *mut *mut Block, *mut Error) -> ApiObject);
check_upcall_ev!(reovim_upcall_ev_rpc_write_raw, (u64, *mut reovim_state::event::wstream::Buffer) -> bool);
check_upcall_ev!(reovim_upcall_ev_rpc_set_client_info, (u64, ApiDict));
check_upcall_ev!(reovim_upcall_ev_rpc_get_client_info, (*mut c_void, *const u8) -> *const u8);
check_upcall_ev!(reovim_upcall_ev_rpc_free_all_mem, ());
