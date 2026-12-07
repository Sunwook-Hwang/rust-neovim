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

pub use ue::reovim_upcall_ev_ac_block_autocmds as block_autocmds;

pub use ue::reovim_upcall_ev_ac_unblock_autocmds as unblock_autocmds;

pub mod commands {
    use super::ue;

    pub use ue::reovim_upcall_ev_ac_autocmd_init as init;
}

pub mod dispatch {
    use super::ue;

    pub use ue::reovim_upcall_ev_ac_is_autocmd_blocked as is_blocked;

    pub use is_blocked as is_autocmd_blocked;

    pub use ue::reovim_upcall_ev_ac_apply_autocmds as reovim_autocmd_apply;

    pub use ue::reovim_upcall_ev_ac_apply_autocmds_exarg as reovim_autocmd_apply_exarg;

    pub use ue::reovim_upcall_ev_ac_apply_autocmds_retval as reovim_autocmd_apply_retval;

    pub use ue::reovim_upcall_ev_ac_do_doautocmd as reovim_autocmd_do;

    pub use ue::reovim_upcall_ev_ac_au_event_disable as reovim_autocmd_disable_event;

    pub use ue::reovim_upcall_ev_ac_au_event_restore as reovim_autocmd_restore_event;

    pub use ue::reovim_upcall_ev_ac_has_event as reovim_autocmd_has_event;

    pub use ue::reovim_upcall_ev_ac_trigger_cursorhold as reovim_autocmd_trigger_cursorhold;

    pub use ue::reovim_upcall_ev_ac_block_autocmds as reovim_autocmd_block;

    pub use ue::reovim_upcall_ev_ac_unblock_autocmds as reovim_autocmd_unblock;

    pub mod direct {
        use super::ue;

        pub use ue::reovim_upcall_ev_ac_has_event as has_event;
    }
}

pub mod context {
    use super::ue;

    pub use ue::reovim_upcall_ev_ac_aucmd_prepbuf as reovim_autocmd_prepare;

    pub use ue::reovim_upcall_ev_ac_aucmd_restbuf as reovim_autocmd_restore;

    pub use ue::reovim_upcall_ev_ac_is_aucmd_win as reovim_autocmd_is_window;

    pub use ue::reovim_upcall_ev_ac_aucmd_defer as reovim_autocmd_defer;

    pub use ue::reovim_upcall_ev_ac_autocmd_window_needed as autocmd_window_needed;

    pub use ue::reovim_upcall_ev_ac_aucmd_prepbuf as aucmd_prepbuf;

    pub use ue::reovim_upcall_ev_ac_aucmd_restbuf as aucmd_restbuf;

    pub use ue::reovim_upcall_ev_ac_is_aucmd_win as is_aucmd_win;
}

pub mod groups {
    use super::ue;
    use core::ffi::c_void;

    pub unsafe fn reovim_autocmd_group_exists(name: *const u8, _host: *const c_void) -> bool {
        // SAFETY: Caller passes a valid NUL-terminated augroup name on the main thread.
        unsafe { ue::reovim_upcall_ev_ac_augroup_exists(name) }
    }

    pub unsafe fn reovim_autocmd_event_no_group(
        xp: *mut c_void,
        idx: i32,
        include_win: bool,
        _host: *const c_void,
    ) -> *mut u8 {
        // SAFETY: Caller passes valid `expand_T` pointer on the main thread.
        unsafe { ue::reovim_upcall_ev_ac_get_event_name_no_group(xp, idx, include_win) }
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
        // SAFETY: Caller passes valid filename/buffer pointers on the main thread.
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
        reovim_upcall_ev_ac_augroup_add as augroup_add,
        reovim_upcall_ev_ac_augroup_del as augroup_del,
        reovim_upcall_ev_ac_augroup_exists as augroup_exists,
        reovim_upcall_ev_ac_augroup_find as augroup_find,
        reovim_upcall_ev_ac_augroup_name as augroup_name,
        reovim_upcall_ev_ac_aupat_get_buflocal_nr as aupat_get_buflocal_nr,
        reovim_upcall_ev_ac_aupat_normalize_buflocal_pat as aupat_normalize_buflocal_pat,
        reovim_upcall_ev_ac_autocmd_delete_event as autocmd_delete_event,
        reovim_upcall_ev_ac_autocmd_delete_id as autocmd_delete_id,
        reovim_upcall_ev_ac_autocmd_free_all_mem as autocmd_free_all_mem,
        reovim_upcall_ev_ac_autocmd_init as autocmd_init,
        reovim_upcall_ev_ac_autocmd_register as autocmd_register,
        reovim_upcall_ev_ac_autocmd_supported as autocmd_supported,
        reovim_upcall_ev_ac_block_autocmds as block_autocmds,
        reovim_upcall_ev_ac_check_ei as check_ei,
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

    pub unsafe extern "C-unwind" fn aucmd_span_pattern(
        pat: *const u8,
        start: *mut *const u8,
    ) -> usize {
        // SAFETY: `pat` is a NUL-terminated C string and `start` is a valid out-pointer.
        unsafe {
            let bytes = core::ffi::CStr::from_ptr(pat.cast()).to_bytes();
            let (offset, len) = reovim_base::text::autocmd_pattern_span_bytes(bytes);
            start.write(pat.add(offset));
            len
        }
    }

    pub unsafe extern "C-unwind" fn check_nomodeline(argp: *mut *mut u8) -> bool {
        // SAFETY: `*argp` is a valid NUL-terminated C string.
        unsafe {
            let bytes = core::ffi::CStr::from_ptr((*argp).cast()).to_bytes();
            if let Some(offset) = reovim_base::text::strip_nomodeline_prefix(bytes) {
                *argp = (*argp).add(offset);
                false
            } else {
                true
            }
        }
    }

    pub unsafe extern "C-unwind" fn aupat_is_buflocal(pat: *const u8, patlen: i32) -> bool {
        if pat.is_null() || patlen < 0 {
            return false;
        }
        // SAFETY: Caller guarantees `pat` is readable for `patlen` bytes.
        let slice = unsafe { core::slice::from_raw_parts(pat, patlen as usize) };
        reovim_base::text::is_buflocal_pattern(slice)
    }
}
