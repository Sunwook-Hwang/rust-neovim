//! Thin facade for `crate::autocmd::*` forwarding to parallel sibling crate `reovim-events`
//! via `crate::upcalls_events`. All 12 `autocmd` implementation files live in `crates/events/`.
#![allow(
    clippy::missing_safety_doc,
    clippy::too_many_arguments,
    non_upper_case_globals
)]

use crate::script::api_object::ApiObject;
use crate::upcalls_events as ue;
use core::ffi::c_void;

pub unsafe fn apply_autocmds(
    event: i32,
    fname: *const u8,
    fname_io: *const u8,
    force: bool,
    buf: *mut c_void,
) -> bool {
    // SAFETY: Caller obeys Neovim `apply_autocmds` C ABI.
    unsafe {
        ue::reovim_upcall_ev_ac_apply_autocmds(
            event,
            fname.cast_mut(),
            fname_io.cast_mut(),
            force,
            buf,
        )
    }
}

pub unsafe fn apply_autocmds_group(
    event: i32,
    fname: *const u8,
    fname_io: *const u8,
    force: bool,
    group: i32,
    buf: *mut c_void,
    eap: *mut c_void,
    data: *mut ApiObject,
) -> bool {
    // SAFETY: Caller obeys Neovim `apply_autocmds_group` C ABI.
    unsafe {
        ue::reovim_upcall_ev_ac_apply_autocmds_group(
            event,
            fname.cast_mut(),
            fname_io.cast_mut(),
            force,
            group,
            buf,
            eap,
            data,
        )
    }
}

pub unsafe fn block_autocmds() {
    // SAFETY: Main thread autocmd block counter.
    unsafe { ue::reovim_upcall_ev_ac_block_autocmds() }
}

pub unsafe fn unblock_autocmds() {
    // SAFETY: Main thread autocmd block counter.
    unsafe { ue::reovim_upcall_ev_ac_unblock_autocmds() }
}

pub mod commands {
    use super::ue;

    pub unsafe fn init() {
        // SAFETY: Runs once during editor startup.
        unsafe { ue::reovim_upcall_ev_ac_autocmd_init() }
    }
}

pub mod dispatch {
    use super::ue;
    use core::ffi::c_void;

    pub type DispatchHost = u8;

    pub unsafe fn is_blocked() -> bool {
        // SAFETY: Main thread autocmd block counter.
        unsafe { ue::reovim_upcall_ev_ac_is_autocmd_blocked() }
    }

    pub use is_blocked as is_autocmd_blocked;

    pub unsafe fn reovim_autocmd_apply(
        event: i32,
        fname: *mut u8,
        fname_io: *mut u8,
        force: bool,
        buf: *mut c_void,
        _host: *const DispatchHost,
    ) -> bool {
        // SAFETY: Caller obeys Neovim `apply_autocmds` C ABI.
        unsafe { ue::reovim_upcall_ev_ac_apply_autocmds(event, fname, fname_io, force, buf) }
    }

    pub unsafe fn reovim_autocmd_apply_exarg(
        event: i32,
        fname: *mut u8,
        fname_io: *mut u8,
        force: bool,
        buf: *mut c_void,
        eap: *mut c_void,
        _host: *const DispatchHost,
    ) -> bool {
        // SAFETY: Caller obeys Neovim `apply_autocmds_exarg` C ABI.
        unsafe {
            ue::reovim_upcall_ev_ac_apply_autocmds_exarg(event, fname, fname_io, force, buf, eap)
        }
    }

    pub unsafe fn reovim_autocmd_apply_retval(
        event: i32,
        fname: *mut u8,
        fname_io: *mut u8,
        force: bool,
        buf: *mut c_void,
        retval: *mut i32,
        _host: *const DispatchHost,
    ) -> bool {
        // SAFETY: Caller obeys Neovim `apply_autocmds_retval` C ABI.
        unsafe {
            ue::reovim_upcall_ev_ac_apply_autocmds_retval(
                event, fname, fname_io, force, buf, retval,
            )
        }
    }

    pub unsafe fn reovim_autocmd_do(
        arg_start: *mut u8,
        do_msg: bool,
        did_something: *mut bool,
        _host: *const DispatchHost,
    ) -> i32 {
        // SAFETY: Caller obeys Neovim `do_doautocmd` C ABI.
        unsafe { ue::reovim_upcall_ev_ac_do_doautocmd(arg_start, do_msg, did_something) }
    }

    pub unsafe fn reovim_autocmd_disable_event(
        what: *mut u8,
        _host: *const DispatchHost,
    ) -> *mut u8 {
        // SAFETY: Caller obeys Neovim `au_event_disable` C ABI.
        unsafe { ue::reovim_upcall_ev_ac_au_event_disable(what) }
    }

    pub unsafe fn reovim_autocmd_restore_event(old_ei: *mut u8, _host: *const DispatchHost) {
        // SAFETY: Caller obeys Neovim `au_event_restore` C ABI.
        unsafe { ue::reovim_upcall_ev_ac_au_event_restore(old_ei) }
    }

    pub unsafe fn reovim_autocmd_has_event(event: i32, _host: *const DispatchHost) -> bool {
        // SAFETY: Caller passes valid autocmd event id.
        unsafe { ue::reovim_upcall_ev_ac_has_event(event) }
    }

    pub unsafe fn reovim_autocmd_trigger_cursorhold(_host: *const DispatchHost) -> bool {
        // SAFETY: Main thread CursorHold autocmd dispatch.
        unsafe { ue::reovim_upcall_ev_ac_trigger_cursorhold() }
    }

    pub unsafe fn reovim_autocmd_block(_host: *const DispatchHost) {
        // SAFETY: Main thread autocmd block counter.
        unsafe { ue::reovim_upcall_ev_ac_block_autocmds() }
    }

    pub unsafe fn reovim_autocmd_unblock(_host: *const DispatchHost) {
        // SAFETY: Main thread autocmd block counter.
        unsafe { ue::reovim_upcall_ev_ac_unblock_autocmds() }
    }

    pub mod direct {
        use super::ue;

        pub unsafe fn has_event(event: i32) -> bool {
            // SAFETY: Caller passes valid autocmd event id.
            unsafe { ue::reovim_upcall_ev_ac_has_event(event) }
        }
    }
}

pub mod context {
    use super::ue;
    use crate::value::abi_types::AutoCommandSave;
    use core::ffi::c_void;

    pub type ContextHost = u8;

    pub unsafe fn reovim_autocmd_prepare(
        aco: *mut AutoCommandSave,
        buf: *mut c_void,
        _host: *const ContextHost,
    ) {
        // SAFETY: Caller passes valid `aco_save_T*` and `buf_T*`.
        unsafe { ue::reovim_upcall_ev_ac_aucmd_prepbuf(aco, buf) }
    }

    pub unsafe fn reovim_autocmd_restore(aco: *mut AutoCommandSave, _host: *const ContextHost) {
        // SAFETY: Caller passes valid `aco_save_T*`.
        unsafe { ue::reovim_upcall_ev_ac_aucmd_restbuf(aco) }
    }

    pub unsafe fn reovim_autocmd_is_window(win: *mut c_void, _host: *const ContextHost) -> bool {
        // SAFETY: Caller passes valid `win_T*` or null.
        unsafe { ue::reovim_upcall_ev_ac_is_aucmd_win(win) }
    }

    pub unsafe fn reovim_autocmd_defer(
        event: i32,
        fname: *mut u8,
        fname_io: *mut u8,
        group: i32,
        buf: *mut c_void,
        eap: *mut c_void,
        data: *mut crate::script::api_object::ApiObject,
        _host: *const ContextHost,
    ) {
        // SAFETY: Caller obeys Neovim `aucmd_defer` C ABI.
        unsafe {
            ue::reovim_upcall_ev_ac_aucmd_defer(event, fname, fname_io, group, buf, eap, data)
        }
    }

    pub unsafe fn autocmd_window_needed(buf: *mut c_void) -> bool {
        // SAFETY: Caller passes valid `buf_T*`.
        unsafe { ue::reovim_upcall_ev_ac_autocmd_window_needed(buf) }
    }

    pub unsafe fn aucmd_prepbuf(aco: *mut AutoCommandSave, buf: *mut c_void) {
        // SAFETY: Caller passes valid `aco_save_T*` and `buf_T*`.
        unsafe { ue::reovim_upcall_ev_ac_aucmd_prepbuf(aco, buf) }
    }

    pub unsafe fn aucmd_restbuf(aco: *mut AutoCommandSave) {
        // SAFETY: Caller passes valid `aco_save_T*`.
        unsafe { ue::reovim_upcall_ev_ac_aucmd_restbuf(aco) }
    }

    pub unsafe fn is_aucmd_win(win: *mut c_void) -> bool {
        // SAFETY: Caller passes valid `win_T*` or null.
        unsafe { ue::reovim_upcall_ev_ac_is_aucmd_win(win) }
    }
}

pub mod groups {
    use super::ue;
    use core::ffi::c_void;

    pub unsafe fn reovim_autocmd_group_exists(name: *const u8, _host: *const c_void) -> bool {
        // SAFETY: Caller passes valid NUL-terminated group name.
        unsafe { ue::reovim_upcall_ev_ac_augroup_exists(name) }
    }

    pub unsafe fn reovim_autocmd_event_no_group(
        xp: *mut c_void,
        idx: i32,
        win: bool,
        _host: *const c_void,
    ) -> *mut u8 {
        // SAFETY: Caller obeys Neovim `get_event_name_no_group` C ABI.
        unsafe { ue::reovim_upcall_ev_ac_get_event_name_no_group(xp, idx, win) }
    }
}

pub mod execution {
    use super::ue;
    use core::ffi::c_void;

    pub unsafe fn reovim_autocmd_has_match(
        event: i32,
        sfname: *mut u8,
        buf: *mut c_void,
        _host: *const c_void,
    ) -> bool {
        // SAFETY: Caller obeys Neovim `has_autocmd` C ABI.
        unsafe { ue::reovim_upcall_ev_ac_has_autocmd(event, sfname, buf) }
    }
}

pub mod engine {
    use super::ue;

    pub const BUFFER: [usize; 10] = [208, 7742, 7743, 7744, 136, 160, 168, 10688, 10416, 120];

    pub fn dump_fire_stats() {
        // SAFETY: Reads autocmd fire counters on shutdown.
        unsafe { ue::reovim_upcall_ev_ac_dump_fire_stats() }
    }
}

pub mod retired {
    #[cfg(windows)]
    pub use crate::startup::globals_retired::p_ssl;
    pub use crate::upcalls_events::{
        reovim_upcall_ev_ac_apply_autocmds as apply_autocmds,
        reovim_upcall_ev_ac_apply_autocmds_exarg as apply_autocmds_exarg,
        reovim_upcall_ev_ac_apply_autocmds_group as apply_autocmds_group,
        reovim_upcall_ev_ac_apply_autocmds_retval as apply_autocmds_retval,
        reovim_upcall_ev_ac_au_event_disable as au_event_disable,
        reovim_upcall_ev_ac_au_event_restore as au_event_restore,
        reovim_upcall_ev_ac_au_exists as au_exists,
        reovim_upcall_ev_ac_au_get_autocmds_for_event as au_get_autocmds_for_event,
        reovim_upcall_ev_ac_aubuflocal_remove as aubuflocal_remove,
        reovim_upcall_ev_ac_aucmd_defer as aucmd_defer,
        reovim_upcall_ev_ac_aucmd_del_for_event_and_group as aucmd_del_for_event_and_group,
        reovim_upcall_ev_ac_aucmd_handler_to_string as aucmd_handler_to_string,
        reovim_upcall_ev_ac_aucmd_prepbuf as aucmd_prepbuf,
        reovim_upcall_ev_ac_aucmd_restbuf as aucmd_restbuf,
        reovim_upcall_ev_ac_aucmd_span_pattern as aucmd_span_pattern,
        reovim_upcall_ev_ac_augroup_add as augroup_add,
        reovim_upcall_ev_ac_augroup_del as augroup_del,
        reovim_upcall_ev_ac_augroup_exists as augroup_exists,
        reovim_upcall_ev_ac_augroup_find as augroup_find,
        reovim_upcall_ev_ac_augroup_name as augroup_name,
        reovim_upcall_ev_ac_aupat_get_buflocal_nr as aupat_get_buflocal_nr,
        reovim_upcall_ev_ac_aupat_is_buflocal as aupat_is_buflocal,
        reovim_upcall_ev_ac_aupat_normalize_buflocal_pat as aupat_normalize_buflocal_pat,
        reovim_upcall_ev_ac_autocmd_delete_event as autocmd_delete_event,
        reovim_upcall_ev_ac_autocmd_delete_id as autocmd_delete_id,
        reovim_upcall_ev_ac_autocmd_free_all_mem as autocmd_free_all_mem,
        reovim_upcall_ev_ac_autocmd_init as autocmd_init,
        reovim_upcall_ev_ac_autocmd_register as autocmd_register,
        reovim_upcall_ev_ac_autocmd_supported as autocmd_supported,
        reovim_upcall_ev_ac_block_autocmds as block_autocmds,
        reovim_upcall_ev_ac_check_ei as check_ei,
        reovim_upcall_ev_ac_check_nomodeline as check_nomodeline,
        reovim_upcall_ev_ac_do_all_autocmd_events as do_all_autocmd_events,
        reovim_upcall_ev_ac_do_augroup as do_augroup, reovim_upcall_ev_ac_do_autocmd as do_autocmd,
        reovim_upcall_ev_ac_do_autocmd_event as do_autocmd_event,
        reovim_upcall_ev_ac_do_autocmd_focusgained as do_autocmd_focusgained,
        reovim_upcall_ev_ac_do_autocmd_uienter as do_autocmd_uienter,
        reovim_upcall_ev_ac_do_doautocmd as do_doautocmd,
        reovim_upcall_ev_ac_do_filetype_autocmd as do_filetype_autocmd,
        reovim_upcall_ev_ac_do_termresponse_autocmd as do_termresponse_autocmd,
        reovim_upcall_ev_ac_event_ignored as event_ignored,
        reovim_upcall_ev_ac_event_name2nr as event_name2nr,
        reovim_upcall_ev_ac_event_name2nr_str as event_name2nr_str,
        reovim_upcall_ev_ac_event_nr2name as event_nr2name,
        reovim_upcall_ev_ac_ex_doautoall as ex_doautoall,
        reovim_upcall_ev_ac_free_all_autocmds as free_all_autocmds,
        reovim_upcall_ev_ac_get_event_name_no_group as get_event_name_no_group,
        reovim_upcall_ev_ac_getnextac as getnextac, reovim_upcall_ev_ac_has_autocmd as has_autocmd,
        reovim_upcall_ev_ac_has_event as has_event,
        reovim_upcall_ev_ac_is_aucmd_win as is_aucmd_win,
        reovim_upcall_ev_ac_is_autocmd_blocked as is_autocmd_blocked,
        reovim_upcall_ev_ac_may_trigger_vim_suspend_resume as may_trigger_vim_suspend_resume,
        reovim_upcall_ev_ac_set_context_in_autocmd as set_context_in_autocmd,
        reovim_upcall_ev_ac_trigger_cursorhold as trigger_cursorhold,
        reovim_upcall_ev_ac_unblock_autocmds as unblock_autocmds,
    };

    pub unsafe extern "C" fn expand_get_augroup_name(
        xp: *mut core::ffi::c_void,
        idx: i32,
    ) -> *mut u8 {
        // SAFETY: Caller obeys Neovim `OptionGetter` C ABI.
        unsafe { super::ue::reovim_upcall_ev_ac_expand_get_augroup_name(xp, idx) }
    }

    pub unsafe extern "C" fn expand_get_event_name(
        xp: *mut core::ffi::c_void,
        idx: i32,
    ) -> *mut u8 {
        // SAFETY: Caller obeys Neovim `OptionGetter` C ABI.
        unsafe { super::ue::reovim_upcall_ev_ac_expand_get_event_name(xp, idx) }
    }

    pub static CONTEXT_TOKEN: super::context::ContextHost = 0;
    pub static DISPATCH_TOKEN: super::dispatch::DispatchHost = 0;
    pub use CONTEXT_TOKEN as reovim_autocmd_context_host;
    pub use DISPATCH_TOKEN as reovim_autocmd_dispatch_host;
}
