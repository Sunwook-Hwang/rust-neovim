//! Exit cleanup ordering and buffer invalidation belong to the Rust core.
#[cfg(not(feature = "exitfree"))]
#[allow(dead_code)]
const _: () = {
    let _ = crate::value::window::reovim_free_tabpage;
    let _ = crate::value::window::reovim_win_free_all;
};
#[cfg(feature = "exitfree")]
use super::reovim_arena_free_reuse_blks;
#[cfg(feature = "exitfree")]
use crate::foundations::memory_retired::reovim_allocation_host;
#[cfg(feature = "exitfree")]
use crate::maps::Map;
#[cfg(feature = "exitfree")]
use crate::value::window::WindowHost;
#[cfg(feature = "exitfree")]
use core::{ffi::c_void, mem::MaybeUninit, ptr};

#[cfg(feature = "exitfree")]
#[repr(C)]
pub struct BufferReference {
    buffer: *mut c_void,
    number: i32,
    free_count: i32,
}

#[cfg(feature = "exitfree")]
const TAB_NEXT: usize = 8;
#[cfg(feature = "exitfree")]
const BUFFER_NEXT: usize = 120;
#[cfg(feature = "exitfree")]
const BUFFER_WINDOWS: usize = 136;
#[cfg(feature = "exitfree")]
const MAP_ALL_MODES: i32 = 255;
#[cfg(feature = "exitfree")]
const DOBUF_WIPE: i32 = 4;

#[cfg(feature = "exitfree")]
use crate::{
    command::ex_docmd_retired::free_cd_dir,
    completion::user_context::usercmd_retired::ex_comclear,
    decoration_provider::decor_free_all_mem,
    drawline::retired::drawline_free_all_mem,
    storage::{
        buffer_retired::{close_buffer, free_titles},
        updates::buf_free_callbacks,
    },
    value::{context::ctx_free_all, expression::evaluator::retired::eval_clear},
};

#[cfg(feature = "exitfree")]
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    fn block_autocmds();
    fn spell_free_all();
    fn free_findfile();
    fn free_all_autocmds();
    fn free_all_marks();
    fn alist_clear(al: *mut c_void);
    fn free_homedir();
    fn free_users();
    fn free_search_patterns();
    fn free_old_sub();
    fn free_last_insert();
    fn free_insexpand_stuff();
    fn free_prev_shellcmd();
    fn free_regexp_stuff();
    fn free_tag_stuff();
    fn free_signs();
    fn set_expr_line(new_line: *mut u8);
    fn clear_sb_text(all: bool);
    fn set_keep_msg(s: *const u8, hl_id: i32);
    fn init_history();
    fn free_quickfix();
    fn close_all_scripts();
    fn free_all_options();
    fn clear_registers();
    fn ResetRedobuff();
    fn free_highlight();
    fn reset_last_sourcing();
    fn msg_hist_clear(keep: i32);
    fn channel_free_all_mem();
    fn reovim_api_indirect_reovim_shutdown_api_extmark_free_all_mem();
    fn grid_free_all_mem();
    fn stl_clear_click_defs(click_defs: *mut c_void, click_defs_size: usize);
    fn clear_hl_tables(reinit: bool);
    fn check_quickfix_busy();
    fn ui_client_free_all_mem();
    fn reovim_api_indirect_reovim_shutdown_remote_ui_free_all_mem();
    fn ui_free_all_mem();
    fn ui_comp_free_all_mem();
    fn nlua_free_all_mem();
    fn rpc_free_all_mem();
    fn autocmd_free_all_mem();
    fn do_cmdline_cmd(cmd: *const core::ffi::c_char) -> i32;
    fn map_clear_mode(buf: *mut c_void, mode: i32, local: bool, abbr: bool);
    fn diff_clear(tp: *mut c_void);
    fn set_bufref(bufref: *mut BufferReference, buf: *mut c_void);
    fn bufref_valid(bufref: *mut BufferReference) -> bool;
    static mut entered_free_all_mem: bool;
    static reovim_window_host: WindowHost;
}

/// # Safety
/// The native exit state, layout offsets and cleanup services are valid and exclusive.
#[cfg(feature = "exitfree")]
pub(crate) unsafe fn reovim_free_all_mem() {
    unsafe {
        if entered_free_all_mem {
            return;
        }
        entered_free_all_mem = true;
        block_autocmds();
        *(&raw mut crate::startup::globals_retired::p_ea).cast::<i32>() = 0;
        let first =
            *(&raw mut crate::startup::globals_retired::first_tabpage).cast::<*mut c_void>();
        if !first.is_null() && !(*first.byte_add(TAB_NEXT).cast::<*mut c_void>()).is_null() {
            do_cmdline_cmd(c"tabonly!".as_ptr());
        }
        spell_free_all();
        ex_comclear(ptr::null_mut());
        if !(*(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>()).is_null() {
            for command in [c"aunmenu *", c"tlunmenu *", c"menutranslate clear"] {
                do_cmdline_cmd(command.as_ptr());
            }
            map_clear_mode(
                *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
                MAP_ALL_MODES,
                false,
                false,
            );
            map_clear_mode(
                *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
                MAP_ALL_MODES,
                false,
                true,
            );
            for command in [c"breakdel *", c"profdel *", c"set keymap="] {
                do_cmdline_cmd(command.as_ptr());
            }
        }
        free_titles();
        free_findfile();
        free_all_autocmds();
        free_all_marks();
        alist_clear(((&raw mut crate::startup::globals_retired::global_alist).cast::<u8>()).cast());
        free_homedir();
        free_users();
        free_search_patterns();
        free_old_sub();
        free_last_insert();
        free_insexpand_stuff();
        free_prev_shellcmd();
        free_regexp_stuff();
        free_tag_stuff();
        free_cd_dir();
        free_signs();
        set_expr_line(ptr::null_mut());
        if !(*(&raw mut crate::startup::globals_retired::curtab).cast::<*mut c_void>()).is_null() {
            diff_clear(*(&raw mut crate::startup::globals_retired::curtab).cast::<*mut c_void>());
        }
        clear_sb_text(true);
        let allocation = &reovim_allocation_host;
        (allocation.free)(
            (*(&raw mut crate::startup::globals_retired::last_cmdline).cast::<*mut u8>()).cast(),
        );
        (allocation.free)(
            (*(&raw mut crate::startup::globals_retired::new_last_cmdline).cast::<*mut u8>())
                .cast(),
        );
        set_keep_msg(ptr::null(), 0);
        *(&raw mut crate::startup::globals_retired::p_hi).cast::<i64>() = 0;
        init_history();
        free_quickfix();
        close_all_scripts();
        if !(*(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>()).is_null() {
            crate::value::window::reovim_win_free_all(&raw const reovim_window_host);
        }
        free_all_options();
        *(&raw mut crate::startup::globals_retired::p_acd).cast::<i32>() = 0;
        let mut buffer =
            *(&raw mut crate::startup::globals_retired::firstbuf).cast::<*mut c_void>();
        while !buffer.is_null() {
            let mut reference = MaybeUninit::<BufferReference>::uninit();
            set_bufref(reference.as_mut_ptr(), buffer);
            let next = *buffer.byte_add(BUFFER_NEXT).cast::<*mut c_void>();
            *buffer.byte_add(BUFFER_WINDOWS).cast::<i32>() = 0;
            buf_free_callbacks(buffer);
            close_buffer(ptr::null_mut(), buffer, DOBUF_WIPE, false, false);
            buffer = if bufref_valid(reference.as_mut_ptr()) {
                next
            } else {
                *(&raw mut crate::startup::globals_retired::firstbuf).cast::<*mut c_void>()
            };
        }
        clear_registers();
        ResetRedobuff();
        ResetRedobuff();
        free_highlight();
        reset_last_sourcing();
        if !(*(&raw mut crate::startup::globals_retired::first_tabpage).cast::<*mut c_void>())
            .is_null()
        {
            crate::value::window::reovim_free_tabpage(
                *(&raw mut crate::startup::globals_retired::first_tabpage).cast::<*mut c_void>(),
                &raw const reovim_window_host,
            );
            *(&raw mut crate::startup::globals_retired::first_tabpage).cast::<*mut c_void>() =
                ptr::null_mut();
        }
        msg_hist_clear(0);
        channel_free_all_mem();
        eval_clear();
        reovim_api_indirect_reovim_shutdown_api_extmark_free_all_mem();
        ctx_free_all();
        for map in [
            (&raw mut crate::startup::globals_retired::buffer_handles).cast::<Map>(),
            (&raw mut crate::startup::globals_retired::window_handles).cast::<Map>(),
            (&raw mut crate::startup::globals_retired::tabpage_handles).cast::<Map>(),
        ] {
            (allocation.free)((*map).set.keys.cast());
            (allocation.free)((*map).set.hash.hash.cast());
            (allocation.free)((*map).values.cast());
            map.write_bytes(0, 1);
        }
        grid_free_all_mem();
        stl_clear_click_defs(
            *(&raw mut crate::startup::globals_retired::tab_page_click_defs).cast::<*mut c_void>(),
            *(&raw mut crate::startup::globals_retired::tab_page_click_defs_size).cast::<usize>(),
        );
        (allocation.free)(
            *(&raw mut crate::startup::globals_retired::tab_page_click_defs).cast::<*mut c_void>(),
        );
        clear_hl_tables(false);
        check_quickfix_busy();
        decor_free_all_mem();
        drawline_free_all_mem();
        if *(&raw mut crate::startup::globals_retired::ui_client_channel_id).cast::<u64>() != 0 {
            ui_client_free_all_mem();
        }
        reovim_api_indirect_reovim_shutdown_remote_ui_free_all_mem();
        ui_free_all_mem();
        ui_comp_free_all_mem();
        nlua_free_all_mem();
        rpc_free_all_mem();
        autocmd_free_all_mem();
        reovim_arena_free_reuse_blks(allocation);
    }
}
