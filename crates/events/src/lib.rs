//! Parallel sibling crate for event/autocmd subsystems (`autocmd`, `event`),
//! depending only on `reovim-base` + `reovim-state`.
#![allow(clippy::missing_safety_doc)]

pub(crate) use reovim_state::*;

pub mod autocmd;
pub mod event;

/// Zero-initialized `SavedEvent` for C `save_v_event`/`restore_v_event` out-parameter calls.
pub(crate) const fn empty_saved_event() -> value::abi_types::SavedEvent {
    let empty_item = reovim_base::hashtab::HashItem {
        hash: 0,
        key: core::ptr::null_mut(),
    };
    value::abi_types::SavedEvent {
        saved: false,
        table: reovim_base::hashtab::HashTable {
            mask: 0,
            used: 0,
            filled: 0,
            changed: 0,
            locked: 0,
            array: core::ptr::null_mut(),
            smallarray: [empty_item; 16],
        },
    }
}

mod upcall_exports {
    use crate::autocmd::retired as ar;
    use crate::script::api_object::{ApiObject, ApiString};
    use crate::value::{
        Callback,
        abi_types::{AutoCommandSave, Commands},
    };
    use core::ffi::c_void;

    macro_rules! ac_export {
        (safe $up:ident, $target:path, ($($arg:ident: $ty:ty),*) $(-> $ret:ty)?) => {
            #[allow(clippy::too_many_arguments)]
            #[unsafe(export_name = stringify!($up))]
            pub extern "C-unwind" fn $up($($arg: $ty),*) $(-> $ret)? {
                $target($($arg),*)
            }
        };
        ($up:ident, $target:path, ($($arg:ident: $ty:ty),*) $(-> $ret:ty)?) => {
            #[allow(clippy::too_many_arguments)]
            #[unsafe(export_name = stringify!($up))]
            pub unsafe extern "C-unwind" fn $up($($arg: $ty),*) $(-> $ret)? {
                // SAFETY: Caller obeys the Neovim `autocmd` C ABI; checked in `upcall_checks_events`.
                unsafe { $target($($arg),*) }
            }
        };
    }

    ac_export!(reovim_upcall_ev_ac_autocmd_init, ar::autocmd_init, ());
    ac_export!(
        reovim_upcall_ev_ac_autocmd_free_all_mem,
        ar::autocmd_free_all_mem,
        ()
    );
    ac_export!(safe reovim_upcall_ev_ac_aucmd_del_for_event_and_group, ar::aucmd_del_for_event_and_group, (event: i32, group: i32));
    ac_export!(safe reovim_upcall_ev_ac_au_get_autocmds_for_event, ar::au_get_autocmds_for_event, (event: i32) -> *mut Commands);
    ac_export!(reovim_upcall_ev_ac_aubuflocal_remove, ar::aubuflocal_remove, (buf: *mut c_void));
    ac_export!(reovim_upcall_ev_ac_augroup_add, ar::augroup_add, (name: *const u8) -> i32);
    ac_export!(reovim_upcall_ev_ac_augroup_del, ar::augroup_del, (name: *const u8, stupid_legacy_mode: bool));
    ac_export!(reovim_upcall_ev_ac_augroup_find, ar::augroup_find, (name: *const u8) -> i32);
    ac_export!(safe reovim_upcall_ev_ac_augroup_name, ar::augroup_name, (group: i32) -> *mut u8);
    ac_export!(reovim_upcall_ev_ac_augroup_exists, ar::augroup_exists, (name: *const u8) -> bool);
    ac_export!(reovim_upcall_ev_ac_do_augroup, ar::do_augroup, (arg: *mut u8, del_group: bool));
    ac_export!(
        safe reovim_upcall_ev_ac_free_all_autocmds,
        ar::free_all_autocmds,
        ()
    );
    ac_export!(safe reovim_upcall_ev_ac_is_aucmd_win, crate::autocmd::context::is_aucmd_win, (win: *mut c_void) -> bool);
    ac_export!(reovim_upcall_ev_ac_event_name2nr, ar::event_name2nr, (start: *const u8, end: *mut *mut u8) -> i32);
    ac_export!(reovim_upcall_ev_ac_event_name2nr_str, ar::event_name2nr_str, (str: ApiString) -> i32);
    #[unsafe(export_name = "reovim_upcall_ev_ac_event_nr2name")]
    pub extern "C-unwind" fn reovim_upcall_ev_ac_event_nr2name(event: i32) -> *const u8 {
        crate::autocmd::reovim_autocmd_event_name(event, core::ptr::null())
    }
    ac_export!(reovim_upcall_ev_ac_event_ignored, ar::event_ignored, (event: i32, ei: *mut u8) -> bool);
    ac_export!(reovim_upcall_ev_ac_check_ei, ar::check_ei, (ei: *mut u8) -> i32);
    ac_export!(reovim_upcall_ev_ac_au_event_disable, ar::au_event_disable, (what: *mut u8) -> *mut u8);
    ac_export!(reovim_upcall_ev_ac_au_event_restore, ar::au_event_restore, (old_ei: *mut u8));
    ac_export!(reovim_upcall_ev_ac_do_autocmd, ar::do_autocmd, (eap: &mut crate::value::abi_types::Exarg, arg_in: *mut u8, forceit: i32));
    ac_export!(reovim_upcall_ev_ac_do_all_autocmd_events, ar::do_all_autocmd_events, (pat: *const u8, once: bool, nested: i32, cmd: *const u8, del: bool, group: i32));
    ac_export!(reovim_upcall_ev_ac_do_autocmd_event, ar::do_autocmd_event, (event: i32, pat: *const u8, once: bool, nested: i32, cmd: *const u8, del: bool, group: i32) -> i32);
    ac_export!(reovim_upcall_ev_ac_autocmd_register, ar::autocmd_register, (id: i64, event: i32, pat: *const u8, patlen: i32, group: i32, once: bool, nested: bool, desc: *const u8, handler_cmd: *const u8, handler_fn: *mut Callback) -> i32);
    ac_export!(reovim_upcall_ev_ac_do_doautocmd, ar::do_doautocmd, (arg_start: *mut u8, do_msg: bool, did_something: *mut bool) -> i32);
    ac_export!(reovim_upcall_ev_ac_aucmd_prepbuf, ar::aucmd_prepbuf, (aco: *mut AutoCommandSave, buf: *mut c_void));
    ac_export!(reovim_upcall_ev_ac_aucmd_restbuf, ar::aucmd_restbuf, (aco: *mut AutoCommandSave));
    ac_export!(reovim_upcall_ev_ac_aucmd_defer, ar::aucmd_defer, (event: i32, fname: *mut u8, fname_io: *mut u8, group: i32, buf: *mut c_void, eap: *mut c_void, data: *mut ApiObject));
    ac_export!(reovim_upcall_ev_ac_apply_autocmds, ar::apply_autocmds, (event: i32, fname: *mut u8, fname_io: *mut u8, force: bool, buf: *mut c_void) -> bool);
    ac_export!(reovim_upcall_ev_ac_apply_autocmds_exarg, ar::apply_autocmds_exarg, (event: i32, fname: *mut u8, fname_io: *mut u8, force: bool, buf: *mut c_void, eap: *mut c_void) -> bool);
    ac_export!(reovim_upcall_ev_ac_apply_autocmds_retval, ar::apply_autocmds_retval, (event: i32, fname: *mut u8, fname_io: *mut u8, force: bool, buf: *mut c_void, retval: *mut i32) -> bool);
    ac_export!(reovim_upcall_ev_ac_apply_autocmds_group, ar::apply_autocmds_group, (event: i32, fname: *mut u8, fname_io: *mut u8, force: bool, group: i32, buf: *mut c_void, eap: *mut c_void, data: *mut ApiObject) -> bool);
    #[unsafe(export_name = "reovim_upcall_ev_ac_has_event")]
    pub extern "C-unwind" fn reovim_upcall_ev_ac_has_event(event: i32) -> bool {
        crate::autocmd::dispatch::reovim_autocmd_has_event(event)
    }
    ac_export!(safe reovim_upcall_ev_ac_trigger_cursorhold, ar::trigger_cursorhold, () -> bool);
    ac_export!(safe reovim_upcall_ev_ac_block_autocmds, ar::block_autocmds, ());
    ac_export!(
        safe reovim_upcall_ev_ac_unblock_autocmds,
        ar::unblock_autocmds,
        ()
    );
    #[unsafe(export_name = "reovim_upcall_ev_ac_is_autocmd_blocked")]
    pub extern "C-unwind" fn reovim_upcall_ev_ac_is_autocmd_blocked() -> bool {
        crate::autocmd::dispatch::is_blocked()
    }
    ac_export!(reovim_upcall_ev_ac_has_autocmd, ar::has_autocmd, (event: i32, sfname: *mut u8, buf: *mut c_void) -> bool);
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_expand_get_augroup_name(
        xp: &reovim_base::expand::Expand,
        idx: i32,
    ) -> *mut u8 {
        ar::expand_get_augroup_name(xp, idx)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_set_context_in_autocmd(
        xp: &reovim_base::expand::Expand,
        argument: &core::ffi::CStr,
        doautocmd: bool,
    ) -> Option<usize> {
        crate::autocmd::commands::set_context_in_autocmd(xp, argument, doautocmd)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_expand_get_event_name(
        xp: &reovim_base::expand::Expand,
        idx: i32,
    ) -> *mut u8 {
        ar::expand_get_event_name(xp, idx)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_ev_ac_get_event_name_no_group(
        index: i32,
        window: bool,
    ) -> Option<&'static core::ffi::CStr> {
        crate::autocmd::groups::reovim_autocmd_event_no_group(index, window)
    }
    ac_export!(reovim_upcall_ev_ac_autocmd_supported, ar::autocmd_supported, (event: *const u8) -> bool);
    ac_export!(reovim_upcall_ev_ac_au_exists, ar::au_exists, (arg: *const u8) -> bool);
    ac_export!(reovim_upcall_ev_ac_aupat_get_buflocal_nr, ar::aupat_get_buflocal_nr, (pat: *const u8, patlen: i32) -> i32);
    ac_export!(reovim_upcall_ev_ac_aupat_normalize_buflocal_pat, ar::aupat_normalize_buflocal_pat, (dest: *mut u8, pat: *const u8, patlen: i32, buflocal_nr: i32));
    ac_export!(reovim_upcall_ev_ac_autocmd_delete_event, ar::autocmd_delete_event, (group: i32, event: i32, pat: *const u8) -> i32);
    #[unsafe(export_name = "reovim_upcall_ev_ac_autocmd_delete_id")]
    pub extern "C-unwind" fn reovim_upcall_ev_ac_autocmd_delete_id(id: i64) -> bool {
        crate::autocmd::registry::reovim_autocmd_delete_id(id, core::ptr::null())
    }
    ac_export!(reovim_upcall_ev_ac_may_trigger_vim_suspend_resume, ar::may_trigger_vim_suspend_resume, (suspend: bool));
    ac_export!(reovim_upcall_ev_ac_do_autocmd_uienter, ar::do_autocmd_uienter, (chanid: u64, attached: bool));
    ac_export!(reovim_upcall_ev_ac_do_autocmd_focusgained, ar::do_autocmd_focusgained, (gained: bool));
    ac_export!(reovim_upcall_ev_ac_do_filetype_autocmd, ar::do_filetype_autocmd, (buf: *mut c_void, force: bool) -> bool);
    ac_export!(reovim_upcall_ev_ac_do_termresponse_autocmd, ar::do_termresponse_autocmd, (sequence: ApiString));

    #[unsafe(export_name = "reovim_upcall_ev_ac_dump_fire_stats")]
    pub extern "C-unwind" fn reovim_upcall_ev_ac_dump_fire_stats() {
        crate::autocmd::engine::dump_fire_stats();
    }

    #[unsafe(export_name = "reovim_upcall_ev_ac_autocmd_window_needed")]
    pub extern "C-unwind" fn reovim_upcall_ev_ac_autocmd_window_needed(buf: *mut c_void) -> bool {
        crate::autocmd::context::autocmd_window_needed(buf)
    }

    // --- F4: event/{channel,rpc_channel} ---
    use crate::allocation::{Arena, Block};
    use crate::event::channel as ch;
    use crate::event::rpc_channel as rpc;
    use crate::script::api_object::{ApiArray as Array, ApiDict, ApiError as Error};
    use crate::value::{Dict, abi_types::CallbackReader as Reader};

    macro_rules! safe_export {
        (safe $up:ident, $target:path, ($($arg:ident: $ty:ty),*) $(-> $ret:ty)?) => {
            #[unsafe(export_name = stringify!($up))]
            pub extern "C-unwind" fn $up($($arg: $ty),*) $(-> $ret)? {
                $target($($arg),*)
            }
        };
        ($up:ident, $target:path, ($($arg:ident: $ty:ty),*) $(-> $ret:ty)?) => {
            #[unsafe(export_name = stringify!($up))]
            pub unsafe extern "C-unwind" fn $up($($arg: $ty),*) $(-> $ret)? {
                $target($($arg),*)
            }
        };
    }

    safe_export!(safe reovim_upcall_ev_ch_init, ch::init, ());
    safe_export!(safe reovim_upcall_ev_ch_teardown, ch::teardown, ());
    safe_export!(safe reovim_upcall_ev_ch_alloc, ch::alloc, (kind: i32) -> *mut c_void);
    #[unsafe(export_name = "reovim_upcall_ev_ch_find_native")]
    pub extern "C-unwind" fn reovim_upcall_ev_ch_find_native(id: u64) -> *mut c_void {
        ch::find(id)
    }
    #[unsafe(export_name = "reovim_upcall_ev_ch_for_each_native")]
    pub extern "C-unwind" fn reovim_upcall_ev_ch_for_each_native(
        cb: extern "C" fn(*mut c_void, *mut c_void),
        ctx: *mut c_void,
    ) {
        ch::for_each(cb, ctx);
    }
    safe_export!(reovim_upcall_ev_ch_incref_native, ch::incref, (c: *mut c_void));
    safe_export!(reovim_upcall_ev_ch_decref_native, ch::decref, (c: *mut c_void));
    safe_export!(reovim_upcall_ev_ch_close_native, ch::close, (id: u64, part: i32, error: *mut *const u8) -> bool);
    safe_export!(reovim_upcall_ev_ch_from_connection_native, ch::from_connection, (watcher: *mut c_void));
    safe_export!(reovim_upcall_ev_ch_reader_free_native, ch::reader_free, (r: *mut Reader));
    safe_export!(reovim_upcall_ev_ch_create_event_native, ch::create_event, (c: *mut c_void, source: *const u8));
    safe_export!(reovim_upcall_ev_ch_terminal_alloc_native, ch::terminal_alloc, (buf: *mut c_void, c: *mut c_void));
    safe_export!(safe reovim_upcall_ev_ch_job_running_native, ch::job_running, (id: u64) -> bool);
    safe_export!(reovim_upcall_ev_ch_send_native, ch::send, (id: u64, data: *mut u8, len: usize, owned: bool, error: *mut *const u8) -> usize);
    safe_export!(reovim_upcall_ev_ch_job_start_native, ch::job_start, (argv: *mut *mut u8, exepath: *const u8, out: Reader, err: Reader, on_exit: Callback, pty: bool, rpc_mode: bool, overlapped: bool, detach: bool, stdin: i32, cwd: *const u8, width: u16, height: u16, env: *mut Dict, status: *mut i64) -> *mut c_void);
    safe_export!(reovim_upcall_ev_ch_from_stdio_native, ch::from_stdio, (rpc_mode: bool, out: Reader, error: *mut *const u8) -> u64);
    safe_export!(reovim_upcall_ev_ch_info_native, ch::info, (id: u64, arena: *mut Arena) -> ApiDict);
    safe_export!(reovim_upcall_ev_ch_all_info_native, ch::all_info, (arena: *mut Arena) -> Array);
    safe_export!(reovim_upcall_ev_ch_connect, ch::connect_with_stack_req, (tcp: bool, address: *const u8, rpc: bool, on_output: Reader, timeout: i32, error: *mut *const u8) -> u64);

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
        ch::connect(tcp, address, rpc_mode, out, timeout, error, req)
    }

    safe_export!(reovim_upcall_ev_rpc_send_event, rpc::send_event, (id: u64, name: *const u8, args: Array) -> bool);
    safe_export!(reovim_upcall_ev_rpc_send_call, rpc::send_call, (id: u64, method_name: *const u8, args: Array, result_mem: *mut *mut Block, err: *mut Error) -> ApiObject);
    safe_export!(reovim_upcall_ev_rpc_write_raw, rpc::write_raw, (id: u64, buffer: *mut crate::event::wstream::Buffer) -> bool);
    safe_export!(reovim_upcall_ev_rpc_set_client_info, rpc::set_info, (id: u64, info: ApiDict));
    safe_export!(reovim_upcall_ev_rpc_get_client_info, rpc::get_info, (chan: *mut c_void, key: *const u8) -> *const u8);
}
