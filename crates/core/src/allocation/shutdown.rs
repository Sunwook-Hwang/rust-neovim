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
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    fn block_autocmds();
    fn spell_free_all();
    fn ex_comclear(eap: *mut c_void);
    fn free_titles();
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
    fn free_cd_dir();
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
    fn eval_clear();
    fn reovim_api_indirect_reovim_shutdown_api_extmark_free_all_mem();
    fn ctx_free_all();
    fn grid_free_all_mem();
    fn stl_clear_click_defs(click_defs: *mut c_void, click_defs_size: usize);
    fn clear_hl_tables(reinit: bool);
    fn check_quickfix_busy();
    fn decor_free_all_mem();
    fn drawline_free_all_mem();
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
    fn buf_free_callbacks(buf: *mut c_void);
    fn close_buffer(
        win: *mut c_void,
        buf: *mut c_void,
        action: i32,
        abort_if_last: bool,
        ignore_abort: bool,
    ) -> bool;
    static mut entered_free_all_mem: bool;
    static mut global_alist: u8;
    static mut tab_page_click_defs: *mut c_void;
    static mut tab_page_click_defs_size: usize;
    static mut p_ea: i32;
    static mut p_acd: i32;
    static mut p_hi: i64;
    static mut first_tabpage: *mut c_void;
    static mut curtab: *mut c_void;
    static mut curbuf: *mut c_void;
    static mut curwin: *mut c_void;
    static mut firstbuf: *mut c_void;
    static mut last_cmdline: *mut u8;
    static mut new_last_cmdline: *mut u8;
    static mut ui_client_channel_id: u64;
    static mut buffer_handles: Map;
    static mut window_handles: Map;
    static mut tabpage_handles: Map;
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
        p_ea = 0;
        let first = first_tabpage;
        if !first.is_null() && !(*first.byte_add(TAB_NEXT).cast::<*mut c_void>()).is_null() {
            do_cmdline_cmd(c"tabonly!".as_ptr());
        }
        spell_free_all();
        ex_comclear(ptr::null_mut());
        if !curbuf.is_null() {
            for command in [c"aunmenu *", c"tlunmenu *", c"menutranslate clear"] {
                do_cmdline_cmd(command.as_ptr());
            }
            map_clear_mode(curbuf, MAP_ALL_MODES, false, false);
            map_clear_mode(curbuf, MAP_ALL_MODES, false, true);
            for command in [c"breakdel *", c"profdel *", c"set keymap="] {
                do_cmdline_cmd(command.as_ptr());
            }
        }
        free_titles();
        free_findfile();
        free_all_autocmds();
        free_all_marks();
        alist_clear((&raw mut global_alist).cast());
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
        if !curtab.is_null() {
            diff_clear(curtab);
        }
        clear_sb_text(true);
        let allocation = &reovim_allocation_host;
        (allocation.free)(last_cmdline.cast());
        (allocation.free)(new_last_cmdline.cast());
        set_keep_msg(ptr::null(), 0);
        p_hi = 0;
        init_history();
        free_quickfix();
        close_all_scripts();
        if !curwin.is_null() {
            crate::value::window::reovim_win_free_all(&raw const reovim_window_host);
        }
        free_all_options();
        p_acd = 0;
        let mut buffer = firstbuf;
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
                firstbuf
            };
        }
        clear_registers();
        ResetRedobuff();
        ResetRedobuff();
        free_highlight();
        reset_last_sourcing();
        if !first_tabpage.is_null() {
            crate::value::window::reovim_free_tabpage(first_tabpage, &raw const reovim_window_host);
            first_tabpage = ptr::null_mut();
        }
        msg_hist_clear(0);
        channel_free_all_mem();
        eval_clear();
        reovim_api_indirect_reovim_shutdown_api_extmark_free_all_mem();
        ctx_free_all();
        for map in [
            &raw mut buffer_handles,
            &raw mut window_handles,
            &raw mut tabpage_handles,
        ] {
            (allocation.free)((*map).set.keys.cast());
            (allocation.free)((*map).set.hash.hash.cast());
            (allocation.free)((*map).values.cast());
            map.write_bytes(0, 1);
        }
        grid_free_all_mem();
        stl_clear_click_defs(tab_page_click_defs, tab_page_click_defs_size);
        (allocation.free)(tab_page_click_defs);
        clear_hl_tables(false);
        check_quickfix_busy();
        decor_free_all_mem();
        drawline_free_all_mem();
        if ui_client_channel_id != 0 {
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
