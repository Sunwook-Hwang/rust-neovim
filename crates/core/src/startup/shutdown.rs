//! Exit cleanup ordering and buffer invalidation belong to the Rust core.
#[cfg(not(feature = "exitfree"))]
#[allow(dead_code)]
const _: () = {
    let _ = crate::value::window::reovim_free_tabpage;
    let _ = crate::value::window::reovim_win_free_all;
};
#[cfg(feature = "exitfree")]
use crate::allocation::reovim_arena_free_reuse_blks;
#[cfg(feature = "exitfree")]
use crate::maps::Map;
#[cfg(feature = "exitfree")]
use core::{ffi::c_void, ptr};

#[cfg(feature = "exitfree")]
#[repr(C)]
pub struct BufferReference {
    pub buffer: *mut c_void,
    pub number: i32,
    pub free_count: i32,
}

#[cfg(feature = "exitfree")]
impl Default for BufferReference {
    fn default() -> Self {
        Self {
            buffer: ptr::null_mut(),
            number: 0,
            free_count: 0,
        }
    }
}

#[cfg(feature = "exitfree")]
use reovim_base::typed_refs::{LiveBufferMut, LiveTabpage, buf, tab};

#[cfg(feature = "exitfree")]
const MAP_ALL_MODES: i32 = 255;
#[cfg(feature = "exitfree")]
const DOBUF_WIPE: i32 = 4;

#[cfg(feature = "exitfree")]
use crate::upcalls_l6_api::{
    reovim_upcall_l6a_reovim_api_indirect_reovim_shutdown_api_extmark_free_all_mem as reovim_api_indirect_reovim_shutdown_api_extmark_free_all_mem,
    reovim_upcall_l6a_reovim_api_indirect_reovim_shutdown_remote_ui_free_all_mem as reovim_api_indirect_reovim_shutdown_remote_ui_free_all_mem,
};
#[cfg(feature = "exitfree")]
use crate::{
    autocmd::{
        block_autocmds,
        retired::{autocmd_free_all_mem, free_all_autocmds},
    },
    compositor::retired::entry_ui_comp_free_all_mem as ui_comp_free_all_mem,
    decoration_provider::drawline::retired::drawline_free_all_mem,
    environment::{home::free_homedir, users::entry_free_users as free_users},
    event::{channel::retired::channel_free_all_mem, rpc_channel::retired::rpc_free_all_mem},
    grid::retired::entry_grid_free_all_mem as grid_free_all_mem,
    lua::converter::executor::retired::nlua_free_all_mem,
    message::{
        reovim_clear_sb_text as clear_sb_text, reovim_msg_hist_clear as msg_hist_clear,
        reovim_reset_last_sourcing as reset_last_sourcing, reovim_set_keep_msg as set_keep_msg,
    },
    options::option_retired::c_free_all_options as free_all_options,
    paths::file_search::free_findfile,
    quickfix::{
        command::reovim_qf_command_busy as check_quickfix_busy,
        dummy::reovim_qf_dummy_free_all as free_quickfix,
    },
    regex::entry_free_regexp_stuff as free_regexp_stuff,
    search::patterns::retired::entry_free_search_patterns as free_search_patterns,
    spell::retired::entry_spell_free_all as spell_free_all,
    startup::shutdown::exitfree::entered_free_all_mem,
    statusline::retired::stl_clear_click_defs,
    storage::{
        buffer_retired::{bufref_valid, close_buffer, free_titles, set_bufref},
        updates::buf_free_callbacks,
    },
    tag::resources::reovim_tag_free_all as free_tag_stuff,
    upcalls_l4_display::reovim_upcall_l4d_decor_free_all_mem as decor_free_all_mem,
    upcalls_l4_display::reovim_upcall_l4d_diff_clear as diff_clear,
    upcalls_l4_display::reovim_upcall_l4d_hg_free_all as reovim_group_free_highlight,
    upcalls_l4_display::reovim_upcall_l4d_hl_clear_tables as clear_hl_tables,
    upcalls_l4_eval::{
        reovim_upcall_l4e_alist_clear as alist_clear, reovim_upcall_l4e_e_eval_clear as eval_clear,
        reovim_upcall_l4e_ex_comclear as ex_comclear,
    },
    upcalls_l4_eval::{
        reovim_upcall_l4e_do_cmdline_cmd as do_cmdline_cmd,
        reovim_upcall_l4e_free_cd_dir as free_cd_dir,
        reovim_upcall_l4e_free_prev_shellcmd as free_prev_shellcmd,
        reovim_upcall_l4e_sub_set_replacement as retired_sub_set_replacement,
    },
    upcalls_l5_edit::reovim_upcall_l5e_m_free_all as free_all_marks,
    upcalls_l5_input::{
        reovim_upcall_l5i_buf_close_all_scripts as close_all_scripts,
        reovim_upcall_l5i_buf_reset_redobuff as ResetRedobuff,
        reovim_upcall_l5i_compl_free_stuff as free_insexpand_stuff,
        reovim_upcall_l5i_edit_free_last_insert as free_last_insert,
        reovim_upcall_l5i_h_init as init_history,
        reovim_upcall_l5i_map_clear_mode as map_clear_mode,
        reovim_upcall_l5i_reg_clear as clear_registers,
        reovim_upcall_l5i_reg_set_expr_line as set_expr_line,
    },
    upcalls_l6_ui::reovim_upcall_l6u_sign_free_all as free_signs,
    upcalls_l6_ui::{
        reovim_upcall_l6u_cl_free_all_mem as ui_client_free_all_mem,
        reovim_upcall_l6u_free_all_mem as ui_free_all_mem,
    },
    value::abi_types::Replacement,
    value::{context::ctx_free_all, window::eval_retired::REOVIM_WINDOW_HOST},
};

#[cfg(feature = "exitfree")]
#[inline]
unsafe fn free_old_sub() {
    // SAFETY: Clears the global substitute replacement on the main thread during shutdown.
    unsafe {
        retired_sub_set_replacement(Replacement {
            sub: ptr::null_mut(),
            timestamp: 0,
            additional_data: ptr::null_mut(),
        });
    }
}

#[cfg(feature = "exitfree")]
#[inline]
unsafe fn free_highlight() {
    // SAFETY: Tears down highlight groups on the main thread during shutdown.
    unsafe { reovim_group_free_highlight(&raw const reovim_highlight_group_boundary_host) }
}

/// # Safety
/// The native exit state, layout offsets and cleanup services are valid and exclusive.
#[cfg(feature = "exitfree")]
pub(crate) unsafe fn reovim_free_all_mem() {
    // SAFETY: Runs once at editor exit on the main thread; all global tables are exclusively owned.
    unsafe {
        if entered_free_all_mem.swap(true, core::sync::atomic::Ordering::AcqRel) {
            return;
        }
        block_autocmds();
        *crate::startup::globals_retired::p_ea.get().cast::<i32>() = 0;
        let first = *crate::startup::globals_retired::first_tabpage
            .get()
            .cast::<*mut c_void>();
        if LiveTabpage::from_raw(first).is_some_and(|tp| !tp.read(tab::NEXT).is_null()) {
            do_cmdline_cmd(c"tabonly!".as_ptr().cast());
        }
        spell_free_all();
        ex_comclear(ptr::null_mut());
        if !(*crate::startup::globals_retired::curbuf
            .get()
            .cast::<*mut c_void>())
        .is_null()
        {
            for command in [c"aunmenu *", c"tlunmenu *", c"menutranslate clear"] {
                do_cmdline_cmd(command.as_ptr().cast());
            }
            map_clear_mode(
                *crate::startup::globals_retired::curbuf
                    .get()
                    .cast::<*mut c_void>(),
                MAP_ALL_MODES,
                false,
                false,
            );
            map_clear_mode(
                *crate::startup::globals_retired::curbuf
                    .get()
                    .cast::<*mut c_void>(),
                MAP_ALL_MODES,
                false,
                true,
            );
            for command in [c"breakdel *", c"profdel *", c"set keymap="] {
                do_cmdline_cmd(command.as_ptr().cast());
            }
        }
        free_titles();
        free_findfile();
        free_all_autocmds();
        free_all_marks();
        alist_clear(crate::startup::globals_retired::global_alist.get().cast());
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
        if !(*crate::startup::globals_retired::curtab
            .get()
            .cast::<*mut c_void>())
        .is_null()
        {
            diff_clear(
                *crate::startup::globals_retired::curtab
                    .get()
                    .cast::<*mut c_void>(),
            );
        }
        clear_sb_text(true);
        let allocation = &reovim_allocation_host;
        (allocation.free)(
            (*crate::startup::globals_retired::last_cmdline
                .get()
                .cast::<*mut u8>())
            .cast(),
        );
        (allocation.free)(
            (*crate::startup::globals_retired::new_last_cmdline
                .get()
                .cast::<*mut u8>())
            .cast(),
        );
        set_keep_msg(ptr::null(), 0);
        *crate::startup::globals_retired::p_hi.get().cast::<i64>() = 0;
        init_history();
        free_quickfix();
        close_all_scripts();
        if !(*crate::startup::globals_retired::curwin
            .get()
            .cast::<*mut c_void>())
        .is_null()
        {
            crate::value::window::reovim_win_free_all();
        }
        free_all_options();
        *crate::startup::globals_retired::p_acd.get().cast::<i32>() = 0;
        let mut buffer = *crate::startup::globals_retired::firstbuf
            .get()
            .cast::<*mut c_void>();
        while let Some(mut live_buf) = LiveBufferMut::from_raw(buffer) {
            let mut reference = BufferReference::default();
            set_bufref(ptr::from_mut(&mut reference).cast(), buffer);
            let next = live_buf.read(buf::NEXT);
            live_buf.write(buf::WINDOWS, 0);
            buf_free_callbacks(buffer);
            close_buffer(ptr::null_mut(), buffer, DOBUF_WIPE, false, false);
            buffer = if bufref_valid(ptr::from_mut(&mut reference).cast()) {
                next
            } else {
                *crate::startup::globals_retired::firstbuf
                    .get()
                    .cast::<*mut c_void>()
            };
        }
        clear_registers();
        ResetRedobuff();
        ResetRedobuff();
        free_highlight();
        reset_last_sourcing();
        if !(*crate::startup::globals_retired::first_tabpage
            .get()
            .cast::<*mut c_void>())
        .is_null()
        {
            crate::value::window::reovim_free_tabpage(
                *crate::startup::globals_retired::first_tabpage
                    .get()
                    .cast::<*mut c_void>(),
            );
            *crate::startup::globals_retired::first_tabpage
                .get()
                .cast::<*mut c_void>() = ptr::null_mut();
        }
        msg_hist_clear(0);
        channel_free_all_mem();
        eval_clear();
        reovim_api_indirect_reovim_shutdown_api_extmark_free_all_mem();
        ctx_free_all();
        for map in [
            crate::startup::globals_retired::buffer_handles
                .get()
                .cast::<Map>(),
            crate::startup::globals_retired::window_handles
                .get()
                .cast::<Map>(),
            crate::startup::globals_retired::tabpage_handles
                .get()
                .cast::<Map>(),
        ] {
            (allocation.free)((*map).set.keys.cast());
            (allocation.free)((*map).set.hash.hash.cast());
            (allocation.free)((*map).values.cast());
            map.write_bytes(0, 1);
        }
        grid_free_all_mem();
        stl_clear_click_defs(
            (*crate::startup::globals_retired::tab_page_click_defs
                .get()
                .cast::<*mut c_void>())
            .cast(),
            reovim_base::editor_globals::tab_page_click_defs_size(),
        );
        (allocation.free)(
            *crate::startup::globals_retired::tab_page_click_defs
                .get()
                .cast::<*mut c_void>(),
        );
        clear_hl_tables(false);
        check_quickfix_busy();
        decor_free_all_mem();
        drawline_free_all_mem();
        if *crate::startup::globals_retired::ui_client_channel_id
            .get()
            .cast::<u64>()
            != 0
        {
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

/// `#if defined(EXITFREE)` part of the retired file. Enabled by the `exitfree` cargo feature,
/// which CMake passes when `main_lib` carries the `EXITFREE` definition (sanitizer / IWYU
/// builds); the C functions it names exist only in those builds.
#[cfg(feature = "exitfree")]
pub(crate) mod exitfree {
    use crate::startup::shutdown::reovim_free_all_mem;

    pub static entered_free_all_mem: core::sync::atomic::AtomicBool =
        core::sync::atomic::AtomicBool::new(false);

    /// Free everything that we allocated (`EXITFREE` builds only).
    ///
    /// # Safety
    /// Called once at exit by `main.c`, on the main thread.
    pub unsafe extern "C" fn free_all_mem() {
        // SAFETY: Called once at editor exit on the main thread.
        unsafe { reovim_free_all_mem() }
    }
}
