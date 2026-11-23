//! Retired `memory.c` (REOVIM_RUST_CORE): its C entry points (`xmalloc` and friends, the
//! arena), the `reovim_allocation_host` table, the `static` callbacks and file-scope state
//! the table named, the `UNIT_TESTING` allocator hooks and, with the `exitfree` feature,
//! `free_all_mem`. The kernels stay in `crate::allocation`; every entry point calls them
//! with this table, exactly as the C wrappers did (checked by
//! `tests/core_retired_garray_memory_verify.py`).
#![allow(non_upper_case_globals)]
use crate::allocation::{
    AllocationHost, Arena, Block, Compare, Get, Set, reovim_alloc_block, reovim_arena_alloc,
    reovim_arena_alloc_block, reovim_arena_allocz, reovim_arena_finish, reovim_arena_mem_free,
    reovim_arena_memdupz, reovim_arena_strdup, reovim_free_block, reovim_mergesort_list,
    reovim_strequal, reovim_strnequal, reovim_time_to_bytes, reovim_try_malloc,
    reovim_verbose_try_malloc, reovim_xcalloc, reovim_xfree, reovim_xmalloc, reovim_xmallocz,
    reovim_xmemcpyz, reovim_xmemdup, reovim_xmemdupz, reovim_xmemrchr, reovim_xrealloc,
    reovim_xstpcpy, reovim_xstrdup, reovim_xstrdupnul, reovim_xstrndup,
};
use core::{ffi::c_void, ptr};

// Declarations mirror the C prototypes; other modules spell some of the same symbols with
// other pointee types.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    fn malloc(size: usize) -> *mut c_void;
    fn calloc(count: usize, size: usize) -> *mut c_void;
    fn realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    fn free(ptr: *mut c_void);
    fn clear_sb_text(all: bool);
    fn mf_release_all() -> bool;
    fn preserve_exit(errmsg: *const u8);
    fn semsg(format: *const u8, ...) -> bool;
    static e_outofmem: u8;
    static mut did_outofmem_msg: bool;
    static mut emsg_silent: i32;
    static mut arena_alloc_count: usize;
}

/// `MemMalloc`/`MemCalloc`/`MemRealloc`/`MemFree` of `memory.h`.
pub type MemMalloc = unsafe extern "C" fn(usize) -> *mut c_void;
pub type MemCalloc = unsafe extern "C" fn(usize, usize) -> *mut c_void;
pub type MemRealloc = unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void;
pub type MemFree = unsafe extern "C" fn(*mut c_void);

// The ON build compiles memory.c with `UNIT_TESTING` (nvim_bin, LuaJIT builds), which routes
// `malloc`/`calloc`/`realloc`/`free` through these replaceable hooks for the unit tests.
#[unsafe(no_mangle)]
pub static mut mem_malloc: MemMalloc = malloc;
#[unsafe(no_mangle)]
pub static mut mem_free: MemFree = free;
#[unsafe(no_mangle)]
pub static mut mem_calloc: MemCalloc = calloc;
#[unsafe(no_mangle)]
pub static mut mem_realloc: MemRealloc = realloc;

// File-scope `static` state of the retired file.
static mut reovim_allocation_trying: bool = false;
static mut arena_reuse_blk: *mut Block = ptr::null_mut();
static mut arena_reuse_blk_count: usize = 0;

// `static` C callbacks of the retired file, ported one to one.
unsafe extern "C" fn reovim_allocation_malloc(n: usize) -> *mut c_void {
    unsafe { mem_malloc(n) }
}
unsafe extern "C" fn reovim_allocation_calloc(n: usize, size: usize) -> *mut c_void {
    unsafe { mem_calloc(n, size) }
}
unsafe extern "C" fn reovim_allocation_realloc(p: *mut c_void, n: usize) -> *mut c_void {
    unsafe { mem_realloc(p, n) }
}
unsafe extern "C" fn reovim_allocation_free(p: *mut c_void) {
    unsafe { mem_free(p) }
}
/// `semsg(_("E342: Out of memory!  (allocating %" PRIu64 " bytes)"), (uint64_t)size)`;
/// `_()` does not translate in this build (`ENABLE_LIBINTL=OFF`).
unsafe extern "C" fn reovim_allocation_report(size: usize) {
    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    let format = c"E342: Out of memory!  (allocating %lu bytes)";
    #[cfg(not(all(target_os = "linux", target_pointer_width = "64")))]
    let format = c"E342: Out of memory!  (allocating %llu bytes)";
    unsafe { semsg(format.as_ptr().cast(), size as u64) };
}

// SAFETY: the table is never mutated; its pointers name process-global C/Rust state that the
// single-threaded editor core accesses exactly as it did through the C table.
unsafe impl Sync for AllocationHost {}

#[unsafe(no_mangle)]
pub static reovim_allocation_host: AllocationHost = AllocationHost {
    malloc: reovim_allocation_malloc,
    calloc: reovim_allocation_calloc,
    realloc: reovim_allocation_realloc,
    free: reovim_allocation_free,
    release_scrollback: clear_sb_text,
    release_memfiles: mf_release_all,
    exit: preserve_exit,
    report: reovim_allocation_report,
    out_of_memory: &raw const e_outofmem,
    too_large: c"Nvim: Data too large to fit into virtual memory space\n"
        .as_ptr()
        .cast(),
    trying: &raw mut reovim_allocation_trying,
    reported: &raw mut did_outofmem_msg,
    silent: &raw mut emsg_silent,
    reuse: &raw mut arena_reuse_blk,
    reused: &raw mut arena_reuse_blk_count,
    allocated: &raw mut arena_alloc_count,
};

// C entry points of the retired file; each calls the Rust kernel with the table above.
macro_rules! entry {
    ($($name:ident => $kernel:ident($($arg:ident: $ty:ty),*) -> $ret:ty;)*) => {$(
        /// # Safety
        /// Arguments satisfy the C contract of the function of the same name in `memory.h`.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { $kernel($($arg,)* &raw const reovim_allocation_host) }
        }
    )*};
}
entry! {
    try_malloc => reovim_try_malloc(size: usize) -> *mut c_void;
    verbose_try_malloc => reovim_verbose_try_malloc(size: usize) -> *mut c_void;
    xmalloc => reovim_xmalloc(size: usize) -> *mut c_void;
    xfree => reovim_xfree(ptr: *mut c_void) -> ();
    xcalloc => reovim_xcalloc(count: usize, size: usize) -> *mut c_void;
    xrealloc => reovim_xrealloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    xmallocz => reovim_xmallocz(size: usize) -> *mut c_void;
    xmemdupz => reovim_xmemdupz(data: *const c_void, len: usize) -> *mut c_void;
    xmemcpyz => reovim_xmemcpyz(dst: *mut c_void, src: *const c_void, len: usize) -> *mut c_void;
    xstpcpy => reovim_xstpcpy(dst: *mut u8, src: *const u8) -> *mut u8;
    xstrdup => reovim_xstrdup(str: *const u8) -> *mut u8;
    xstrdupnul => reovim_xstrdupnul(str: *const u8) -> *mut u8;
    xmemrchr => reovim_xmemrchr(src: *const c_void, c: u8, len: usize) -> *mut c_void;
    xstrndup => reovim_xstrndup(str: *const u8, len: usize) -> *mut u8;
    xmemdup => reovim_xmemdup(data: *const c_void, len: usize) -> *mut c_void;
    strequal => reovim_strequal(a: *const u8, b: *const u8) -> bool;
    strnequal => reovim_strnequal(a: *const u8, b: *const u8, n: usize) -> bool;
    time_to_bytes => reovim_time_to_bytes(time_: i64, buf: *mut u8) -> ();
    mergesort_list => reovim_mergesort_list(head: *mut c_void, get_next: Get, set_next: Set,
        get_prev: Get, set_prev: Set, compare: Compare) -> *mut c_void;
    arena_finish => reovim_arena_finish(arena: *mut Arena) -> *mut Block;
    alloc_block => reovim_alloc_block() -> *mut c_void;
    arena_alloc_block => reovim_arena_alloc_block(arena: *mut Arena) -> ();
    arena_alloc => reovim_arena_alloc(arena: *mut Arena, size: usize, align: bool) -> *mut c_void;
    free_block => reovim_free_block(block: *mut c_void) -> ();
    arena_mem_free => reovim_arena_mem_free(mem: *mut Block) -> ();
    arena_allocz => reovim_arena_allocz(arena: *mut Arena, size: usize) -> *mut u8;
    arena_memdupz => reovim_arena_memdupz(arena: *mut Arena, buf: *const u8, size: usize) -> *mut u8;
    arena_strdup => reovim_arena_strdup(arena: *mut Arena, str: *const u8) -> *mut u8;
}

/// `#if defined(EXITFREE)` part of the retired file. Enabled by the `exitfree` cargo feature,
/// which CMake passes when `main_lib` carries the `EXITFREE` definition (sanitizer / IWYU
/// builds); the C functions it names exist only in those builds.
#[cfg(feature = "exitfree")]
mod exitfree {
    use super::reovim_allocation_host;
    use crate::allocation::shutdown::{BufferReference, ShutdownHost, reovim_free_all_mem};
    use crate::maps::Map;
    use crate::value::window::WindowHost;
    use core::{ffi::c_void, ptr};

    #[unsafe(no_mangle)]
    pub static mut entered_free_all_mem: bool = false;

    /// `offsetof(tabpage_T, tp_next)`, `offsetof(buf_T, b_next)`, `offsetof(buf_T, b_nwindows)`.
    const TAB_NEXT: usize = 8;
    const BUFFER_NEXT: usize = 120;
    const BUFFER_WINDOWS: usize = 136;
    /// `MAP_ALL_MODES` of `state_defs.h`, `DOBUF_WIPE` of `buffer.h`.
    const MAP_ALL_MODES: i32 = 255;
    const DOBUF_WIPE: i32 = 4;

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

    // `static` wrappers of the retired file that bind arguments.
    unsafe extern "C" fn reovim_shutdown_ex_comclear() {
        unsafe { ex_comclear(ptr::null_mut()) }
    }
    unsafe extern "C" fn reovim_shutdown_alist_clear() {
        unsafe { alist_clear((&raw mut global_alist).cast()) }
    }
    unsafe extern "C" fn reovim_shutdown_set_expr_line() {
        unsafe { set_expr_line(ptr::null_mut()) }
    }
    unsafe extern "C" fn reovim_shutdown_clear_sb_text() {
        unsafe { clear_sb_text(true) }
    }
    unsafe extern "C" fn reovim_shutdown_set_keep_msg() {
        unsafe { set_keep_msg(ptr::null(), 0) }
    }
    unsafe extern "C" fn reovim_shutdown_msg_hist_clear() {
        unsafe { msg_hist_clear(0) }
    }
    unsafe extern "C" fn reovim_shutdown_stl_clear_click_defs() {
        unsafe { stl_clear_click_defs(tab_page_click_defs, tab_page_click_defs_size) }
    }
    unsafe extern "C" fn reovim_shutdown_clear_hl_tables() {
        unsafe { clear_hl_tables(false) }
    }
    unsafe extern "C" fn reovim_shutdown_command(cmd: *const u8) {
        unsafe { do_cmdline_cmd(cmd.cast()) };
    }
    unsafe extern "C" fn reovim_shutdown_mappings(buf: *mut c_void, abbreviation: bool) {
        unsafe { map_clear_mode(buf, MAP_ALL_MODES, false, abbreviation) }
    }
    unsafe extern "C" fn reovim_shutdown_close(buf: *mut c_void) {
        unsafe { close_buffer(ptr::null_mut(), buf, DOBUF_WIPE, false, false) };
    }

    struct SyncShutdownHost(ShutdownHost);
    // SAFETY: never mutated; pointers name process-global editor state.
    unsafe impl Sync for SyncShutdownHost {}

    static reovim_shutdown_host: SyncShutdownHost = SyncShutdownHost(ShutdownHost {
        window_owner: &raw const reovim_window_host,
        operations: [
            block_autocmds,
            spell_free_all,
            reovim_shutdown_ex_comclear,
            free_titles,
            free_findfile,
            free_all_autocmds,
            free_all_marks,
            reovim_shutdown_alist_clear,
            free_homedir,
            free_users,
            free_search_patterns,
            free_old_sub,
            free_last_insert,
            free_insexpand_stuff,
            free_prev_shellcmd,
            free_regexp_stuff,
            free_tag_stuff,
            free_cd_dir,
            free_signs,
            reovim_shutdown_set_expr_line,
            reovim_shutdown_clear_sb_text,
            reovim_shutdown_set_keep_msg,
            init_history,
            free_quickfix,
            close_all_scripts,
            free_all_options,
            clear_registers,
            ResetRedobuff,
            free_highlight,
            reset_last_sourcing,
            reovim_shutdown_msg_hist_clear,
            channel_free_all_mem,
            eval_clear,
            reovim_api_indirect_reovim_shutdown_api_extmark_free_all_mem,
            ctx_free_all,
            grid_free_all_mem,
            reovim_shutdown_stl_clear_click_defs,
            reovim_shutdown_clear_hl_tables,
            check_quickfix_busy,
            decor_free_all_mem,
            drawline_free_all_mem,
            ui_client_free_all_mem,
            reovim_api_indirect_reovim_shutdown_remote_ui_free_all_mem,
            ui_free_all_mem,
            ui_comp_free_all_mem,
            nlua_free_all_mem,
            rpc_free_all_mem,
            autocmd_free_all_mem,
        ],
        command: reovim_shutdown_command,
        mappings: reovim_shutdown_mappings,
        diff: diff_clear,
        set_reference: set_bufref,
        valid_reference: bufref_valid,
        callbacks: buf_free_callbacks,
        close_buffer: reovim_shutdown_close,
        entered: &raw mut entered_free_all_mem,
        equal_always: &raw mut p_ea,
        auto_directory: &raw mut p_acd,
        history: &raw mut p_hi,
        first_tab: &raw mut first_tabpage,
        current_tab: &raw mut curtab,
        current_buffer: &raw mut curbuf,
        current_window: &raw mut curwin,
        first_buffer: &raw mut firstbuf,
        last_command: &raw mut last_cmdline,
        new_last_command: &raw mut new_last_cmdline,
        click_definitions: &raw mut tab_page_click_defs,
        ui_channel: &raw mut ui_client_channel_id,
        handles: [
            &raw mut buffer_handles,
            &raw mut window_handles,
            &raw mut tabpage_handles,
        ],
        tab_next: TAB_NEXT,
        buffer_next: BUFFER_NEXT,
        buffer_windows: BUFFER_WINDOWS,
        allocation: &raw const reovim_allocation_host,
    });

    /// Free everything that we allocated (`EXITFREE` builds only).
    ///
    /// # Safety
    /// Called once at exit by `main.c`, on the main thread.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn free_all_mem() {
        unsafe { reovim_free_all_mem(&raw const reovim_shutdown_host.0) }
    }
}
