//! Parallel sibling crate for event/autocmd subsystems (`autocmd`, `event`),
//! depending only on `reovim-base` + `reovim-state`.
#![allow(clippy::missing_safety_doc)]

pub(crate) use reovim_state::*;

pub mod autocmd;
pub mod event;

mod upcall_exports {
    use crate::autocmd::retired as ar;
    use crate::script::api_object::{ApiObject, ApiString};
    use crate::value::{
        Callback,
        abi_types::{AutoCommandSave, Commands},
    };
    use core::ffi::c_void;

    macro_rules! ac_export {
        ($up:ident, $target:path, ($($arg:ident: $ty:ty),*) $(-> $ret:ty)?) => {
            #[allow(clippy::too_many_arguments)]
            #[unsafe(export_name = stringify!($up))]
            pub unsafe extern "C-unwind" fn $up($($arg: $ty),*) $(-> $ret)? {
                // SAFETY: Caller obeys the Neovim `autocmd` C ABI; checked in `upcall_checks_events`.
                unsafe { $target($($arg),*) }
            }
        };
    }

    ac_export!(
        reovim_upcall_ev_ac_autocmd_init,
        crate::autocmd::commands::init,
        ()
    );
    ac_export!(
        reovim_upcall_ev_ac_autocmd_free_all_mem,
        ar::autocmd_free_all_mem,
        ()
    );
    ac_export!(reovim_upcall_ev_ac_aucmd_del_for_event_and_group, ar::aucmd_del_for_event_and_group, (event: i32, group: i32));
    ac_export!(reovim_upcall_ev_ac_au_get_autocmds_for_event, ar::au_get_autocmds_for_event, (event: i32) -> *mut Commands);
    ac_export!(reovim_upcall_ev_ac_aubuflocal_remove, ar::aubuflocal_remove, (buf: *mut c_void));
    ac_export!(reovim_upcall_ev_ac_augroup_add, ar::augroup_add, (name: *const u8) -> i32);
    ac_export!(reovim_upcall_ev_ac_augroup_del, ar::augroup_del, (name: *const u8, stupid_legacy_mode: bool));
    ac_export!(reovim_upcall_ev_ac_augroup_find, ar::augroup_find, (name: *const u8) -> i32);
    ac_export!(reovim_upcall_ev_ac_augroup_name, ar::augroup_name, (group: i32) -> *mut u8);
    ac_export!(reovim_upcall_ev_ac_augroup_exists, ar::augroup_exists, (name: *const u8) -> bool);
    ac_export!(reovim_upcall_ev_ac_do_augroup, ar::do_augroup, (arg: *mut u8, del_group: bool));
    ac_export!(
        reovim_upcall_ev_ac_free_all_autocmds,
        ar::free_all_autocmds,
        ()
    );
    ac_export!(reovim_upcall_ev_ac_is_aucmd_win, ar::is_aucmd_win, (win: *mut c_void) -> bool);
    ac_export!(reovim_upcall_ev_ac_event_name2nr, ar::event_name2nr, (start: *const u8, end: *mut *mut u8) -> i32);
    ac_export!(reovim_upcall_ev_ac_event_name2nr_str, ar::event_name2nr_str, (str: ApiString) -> i32);
    ac_export!(reovim_upcall_ev_ac_event_nr2name, ar::event_nr2name, (event: i32) -> *const u8);
    ac_export!(reovim_upcall_ev_ac_event_ignored, ar::event_ignored, (event: i32, ei: *mut u8) -> bool);
    ac_export!(reovim_upcall_ev_ac_check_ei, ar::check_ei, (ei: *mut u8) -> i32);
    ac_export!(reovim_upcall_ev_ac_au_event_disable, ar::au_event_disable, (what: *mut u8) -> *mut u8);
    ac_export!(reovim_upcall_ev_ac_au_event_restore, ar::au_event_restore, (old_ei: *mut u8));
    ac_export!(reovim_upcall_ev_ac_do_autocmd, ar::do_autocmd, (eap: *mut c_void, arg_in: *mut u8, forceit: i32));
    ac_export!(reovim_upcall_ev_ac_do_all_autocmd_events, ar::do_all_autocmd_events, (pat: *const u8, once: bool, nested: i32, cmd: *const u8, del: bool, group: i32));
    ac_export!(reovim_upcall_ev_ac_do_autocmd_event, ar::do_autocmd_event, (event: i32, pat: *const u8, once: bool, nested: i32, cmd: *const u8, del: bool, group: i32) -> i32);
    ac_export!(reovim_upcall_ev_ac_autocmd_register, ar::autocmd_register, (id: i64, event: i32, pat: *const u8, patlen: i32, group: i32, once: bool, nested: bool, desc: *const u8, handler_cmd: *const u8, handler_fn: *mut Callback) -> i32);
    ac_export!(reovim_upcall_ev_ac_aucmd_span_pattern, ar::aucmd_span_pattern, (pat: *const u8, start: *mut *const u8) -> usize);
    ac_export!(reovim_upcall_ev_ac_do_doautocmd, ar::do_doautocmd, (arg_start: *mut u8, do_msg: bool, did_something: *mut bool) -> i32);
    ac_export!(reovim_upcall_ev_ac_ex_doautoall, ar::ex_doautoall, (eap: *mut c_void));
    ac_export!(reovim_upcall_ev_ac_check_nomodeline, ar::check_nomodeline, (argp: *mut *mut u8) -> bool);
    ac_export!(reovim_upcall_ev_ac_aucmd_prepbuf, ar::aucmd_prepbuf, (aco: *mut AutoCommandSave, buf: *mut c_void));
    ac_export!(reovim_upcall_ev_ac_aucmd_restbuf, ar::aucmd_restbuf, (aco: *mut AutoCommandSave));
    ac_export!(reovim_upcall_ev_ac_aucmd_defer, ar::aucmd_defer, (event: i32, fname: *mut u8, fname_io: *mut u8, group: i32, buf: *mut c_void, eap: *mut c_void, data: *mut ApiObject));
    ac_export!(reovim_upcall_ev_ac_apply_autocmds, ar::apply_autocmds, (event: i32, fname: *mut u8, fname_io: *mut u8, force: bool, buf: *mut c_void) -> bool);
    ac_export!(reovim_upcall_ev_ac_apply_autocmds_exarg, ar::apply_autocmds_exarg, (event: i32, fname: *mut u8, fname_io: *mut u8, force: bool, buf: *mut c_void, eap: *mut c_void) -> bool);
    ac_export!(reovim_upcall_ev_ac_apply_autocmds_retval, ar::apply_autocmds_retval, (event: i32, fname: *mut u8, fname_io: *mut u8, force: bool, buf: *mut c_void, retval: *mut i32) -> bool);
    ac_export!(reovim_upcall_ev_ac_apply_autocmds_group, ar::apply_autocmds_group, (event: i32, fname: *mut u8, fname_io: *mut u8, force: bool, group: i32, buf: *mut c_void, eap: *mut c_void, data: *mut ApiObject) -> bool);
    ac_export!(reovim_upcall_ev_ac_has_event, ar::has_event, (event: i32) -> bool);
    ac_export!(reovim_upcall_ev_ac_trigger_cursorhold, ar::trigger_cursorhold, () -> bool);
    ac_export!(reovim_upcall_ev_ac_block_autocmds, ar::block_autocmds, ());
    ac_export!(
        reovim_upcall_ev_ac_unblock_autocmds,
        ar::unblock_autocmds,
        ()
    );
    ac_export!(reovim_upcall_ev_ac_is_autocmd_blocked, crate::autocmd::dispatch::is_blocked, () -> bool);
    ac_export!(reovim_upcall_ev_ac_has_autocmd, ar::has_autocmd, (event: i32, sfname: *mut u8, buf: *mut c_void) -> bool);
    ac_export!(reovim_upcall_ev_ac_expand_get_augroup_name, ar::expand_get_augroup_name, (xp: *mut c_void, idx: i32) -> *mut u8);
    ac_export!(reovim_upcall_ev_ac_set_context_in_autocmd, ar::set_context_in_autocmd, (xp: *mut c_void, arg: *mut u8, doautocmd: bool) -> *mut u8);
    ac_export!(reovim_upcall_ev_ac_expand_get_event_name, ar::expand_get_event_name, (xp: *mut c_void, idx: i32) -> *mut u8);
    ac_export!(reovim_upcall_ev_ac_get_event_name_no_group, ar::get_event_name_no_group, (xp: *mut c_void, idx: i32, win: bool) -> *mut u8);
    ac_export!(reovim_upcall_ev_ac_autocmd_supported, ar::autocmd_supported, (event: *const u8) -> bool);
    ac_export!(reovim_upcall_ev_ac_au_exists, ar::au_exists, (arg: *const u8) -> bool);
    ac_export!(reovim_upcall_ev_ac_aupat_is_buflocal, ar::aupat_is_buflocal, (pat: *const u8, patlen: i32) -> bool);
    ac_export!(reovim_upcall_ev_ac_aupat_get_buflocal_nr, ar::aupat_get_buflocal_nr, (pat: *const u8, patlen: i32) -> i32);
    ac_export!(reovim_upcall_ev_ac_aupat_normalize_buflocal_pat, ar::aupat_normalize_buflocal_pat, (dest: *mut u8, pat: *const u8, patlen: i32, buflocal_nr: i32));
    ac_export!(reovim_upcall_ev_ac_autocmd_delete_event, ar::autocmd_delete_event, (group: i32, event: i32, pat: *const u8) -> i32);
    ac_export!(reovim_upcall_ev_ac_autocmd_delete_id, ar::autocmd_delete_id, (id: i64) -> bool);
    ac_export!(reovim_upcall_ev_ac_aucmd_handler_to_string, ar::aucmd_handler_to_string, (ac: *mut crate::value::abi_types::Command) -> *mut u8);
    ac_export!(reovim_upcall_ev_ac_may_trigger_vim_suspend_resume, ar::may_trigger_vim_suspend_resume, (suspend: bool));
    ac_export!(reovim_upcall_ev_ac_do_autocmd_uienter, ar::do_autocmd_uienter, (chanid: u64, attached: bool));
    ac_export!(reovim_upcall_ev_ac_do_autocmd_focusgained, ar::do_autocmd_focusgained, (gained: bool));
    ac_export!(reovim_upcall_ev_ac_do_filetype_autocmd, ar::do_filetype_autocmd, (buf: *mut c_void, force: bool) -> bool);
    ac_export!(reovim_upcall_ev_ac_getnextac, ar::getnextac, (c: i32, cookie: *mut c_void, indent: i32, do_concat: bool) -> *mut u8);
    ac_export!(reovim_upcall_ev_ac_do_termresponse_autocmd, ar::do_termresponse_autocmd, (sequence: ApiString));

    #[unsafe(export_name = "reovim_upcall_ev_ac_dump_fire_stats")]
    pub extern "C-unwind" fn reovim_upcall_ev_ac_dump_fire_stats() {
        crate::autocmd::engine::dump_fire_stats();
    }

    #[unsafe(export_name = "reovim_upcall_ev_ac_autocmd_window_needed")]
    pub unsafe extern "C-unwind" fn reovim_upcall_ev_ac_autocmd_window_needed(
        buf: *mut c_void,
    ) -> bool {
        // SAFETY: Caller passes valid `buf_T*`.
        unsafe { crate::autocmd::context::autocmd_window_needed(buf) }
    }

    #[unsafe(export_name = "reovim_upcall_ev_ac_has_event_by_name")]
    pub unsafe extern "C-unwind" fn reovim_upcall_ev_ac_has_event_by_name(
        name_ptr: *const u8,
        name_len: usize,
    ) -> bool {
        // SAFETY: Caller passes valid UTF-8 slice `(name_ptr, name_len)`.
        let target = unsafe { core::slice::from_raw_parts(name_ptr, name_len) };
        ar::EVENT_NAMES
            .iter()
            .find(|e| {
                // SAFETY: `EVENT_NAMES` entries point at static C strings of `length` bytes.
                let name = unsafe { core::slice::from_raw_parts(e.name, e.length) };
                name == target
            })
            // SAFETY: main thread; `has_event` reads the autocmd table for a valid event id.
            .is_none_or(|e| unsafe { crate::autocmd::dispatch::direct::has_event(e.event.abs()) })
    }

    // --- F4: event/{channel,rpc_channel} ---
    use crate::allocation::{Arena, Block};
    use crate::event::channel as ch;
    use crate::event::channel::retired as chr;
    use crate::event::rpc_channel::retired as rpcr;
    use crate::script::api_object::{ApiArray as Array, ApiDict, ApiError as Error};
    use crate::value::{Dict, abi_types::CallbackReader as Reader};

    ac_export!(reovim_upcall_ev_ch_init, chr::channel_init, ());
    ac_export!(reovim_upcall_ev_ch_teardown, chr::channel_teardown, ());
    ac_export!(reovim_upcall_ev_ch_alloc, chr::channel_alloc, (kind: i32) -> *mut c_void);
    #[unsafe(export_name = "reovim_upcall_ev_ch_free_all_mem")]
    pub unsafe extern "C-unwind" fn reovim_upcall_ev_ch_free_all_mem() {
        #[cfg(feature = "exitfree")]
        // SAFETY: Runs under `exitfree` shutdown.
        unsafe {
            chr::channel_free_all_mem();
        }
    }
    ac_export!(reovim_upcall_ev_ch_find_native, ch::reovim_channel_find_native, (id: u64) -> *mut c_void);
    ac_export!(reovim_upcall_ev_ch_incref_native, ch::reovim_channel_incref_native, (c: *mut c_void));
    ac_export!(reovim_upcall_ev_ch_decref_native, ch::reovim_channel_decref_native, (c: *mut c_void));
    ac_export!(reovim_upcall_ev_ch_close_native, ch::reovim_channel_close_native, (id: u64, part: i32, error: *mut *const u8) -> bool);
    ac_export!(reovim_upcall_ev_ch_from_connection_native, ch::reovim_channel_from_connection_native, (watcher: *mut c_void));
    ac_export!(reovim_upcall_ev_ch_reader_free_native, ch::reovim_channel_reader_free_native, (r: *mut Reader));
    ac_export!(reovim_upcall_ev_ch_create_event_native, ch::reovim_channel_create_event_native, (c: *mut c_void, source: *const u8));
    ac_export!(reovim_upcall_ev_ch_terminal_alloc_native, ch::reovim_channel_terminal_alloc_native, (buf: *mut c_void, c: *mut c_void));
    ac_export!(reovim_upcall_ev_ch_job_running_native, ch::reovim_channel_job_running_native, (id: u64) -> bool);
    ac_export!(reovim_upcall_ev_ch_send_native, ch::reovim_channel_send_native, (id: u64, data: *mut u8, len: usize, owned: bool, error: *mut *const u8) -> usize);
    ac_export!(reovim_upcall_ev_ch_job_start_native, ch::reovim_channel_job_start_native, (argv: *mut *mut u8, exepath: *const u8, out: Reader, err: Reader, on_exit: Callback, pty: bool, rpc_mode: bool, overlapped: bool, detach: bool, stdin: i32, cwd: *const u8, width: u16, height: u16, env: *mut Dict, status: *mut i64) -> *mut c_void);
    ac_export!(reovim_upcall_ev_ch_from_stdio_native, ch::reovim_channel_from_stdio_native, (rpc_mode: bool, out: Reader, error: *mut *const u8) -> u64);
    ac_export!(reovim_upcall_ev_ch_info_native, ch::reovim_channel_info_native, (id: u64, arena: *mut Arena) -> ApiDict);
    ac_export!(reovim_upcall_ev_ch_all_info_native, ch::reovim_channel_all_info_native, (arena: *mut Arena) -> Array);
    ac_export!(reovim_upcall_ev_ch_connect, chr::channel_connect, (tcp: bool, address: *const u8, rpc: bool, on_output: Reader, timeout: i32, error: *mut *const u8) -> u64);

    #[unsafe(export_name = "reovim_upcall_ev_ch_connect_raw")]
    pub unsafe extern "C-unwind" fn reovim_upcall_ev_ch_connect_raw(
        tcp: bool,
        address: *const u8,
        rpc_mode: bool,
        out: *const Reader,
        timeout: i32,
        error: *mut *const u8,
        req: *mut c_void,
    ) -> u64 {
        // SAFETY: Caller obeys Neovim `channel_connect` C ABI.
        unsafe {
            ch::reovim_channel_channel_connect(
                tcp,
                address,
                rpc_mode,
                out,
                timeout,
                error,
                req,
                ch::native_host(),
            )
        }
    }

    ac_export!(reovim_upcall_ev_rpc_send_event, rpcr::rpc_send_event, (id: u64, name: *const u8, args: Array) -> bool);
    ac_export!(reovim_upcall_ev_rpc_send_call, rpcr::rpc_send_call, (id: u64, method_name: *const u8, args: Array, result_mem: *mut *mut Block, err: *mut Error) -> ApiObject);
    ac_export!(reovim_upcall_ev_rpc_write_raw, rpcr::rpc_write_raw, (id: u64, buffer: *mut crate::event::wstream::Buffer) -> bool);
    ac_export!(reovim_upcall_ev_rpc_set_client_info, rpcr::rpc_set_client_info, (id: u64, info: ApiDict));
    ac_export!(reovim_upcall_ev_rpc_get_client_info, rpcr::get_client_info, (chan: *mut c_void, key: *const u8) -> *const u8);
    #[unsafe(export_name = "reovim_upcall_ev_rpc_free_all_mem")]
    pub unsafe extern "C-unwind" fn reovim_upcall_ev_rpc_free_all_mem() {
        #[cfg(feature = "exitfree")]
        // SAFETY: Runs under `exitfree` shutdown.
        unsafe {
            rpcr::rpc_free_all_mem();
        }
    }
}
