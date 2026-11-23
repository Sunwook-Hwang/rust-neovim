//! Exit cleanup ordering and buffer invalidation belong to the Rust core.
use super::{AllocationHost, reovim_arena_free_reuse_blks};
use crate::maps::Map;
use core::{ffi::c_void, mem::MaybeUninit, ptr};
#[repr(C)]
pub struct BufferReference {
    buffer: *mut c_void,
    number: i32,
    free_count: i32,
}
#[repr(C)]
pub struct ShutdownHost {
    pub window_owner: *const crate::value::window::WindowHost,
    pub operations: [unsafe extern "C" fn(); 48],
    pub command: unsafe extern "C" fn(*const u8),
    pub mappings: unsafe extern "C" fn(*mut c_void, bool),
    pub diff: unsafe extern "C" fn(*mut c_void),
    pub set_reference: unsafe extern "C" fn(*mut BufferReference, *mut c_void),
    pub valid_reference: unsafe extern "C" fn(*mut BufferReference) -> bool,
    pub callbacks: unsafe extern "C" fn(*mut c_void),
    pub close_buffer: unsafe extern "C" fn(*mut c_void),

    pub entered: *mut bool,
    pub equal_always: *mut i32,
    pub auto_directory: *mut i32,
    pub history: *mut i64,
    pub first_tab: *mut *mut c_void,
    pub current_tab: *mut *mut c_void,
    pub current_buffer: *mut *mut c_void,
    pub current_window: *mut *mut c_void,
    pub first_buffer: *mut *mut c_void,
    pub last_command: *mut *mut u8,
    pub new_last_command: *mut *mut u8,
    pub click_definitions: *mut *mut c_void,
    pub ui_channel: *mut u64,
    pub handles: [*mut Map; 3],
    pub tab_next: usize,
    pub buffer_next: usize,
    pub buffer_windows: usize,
    pub allocation: *const AllocationHost,
}
const BLOCK_AUTOCMDS: usize = 0;
const SPELL_FREE_ALL: usize = 1;
const EX_COMCLEAR: usize = 2;
const FREE_TITLES: usize = 3;
const SET_EXPR_LINE: usize = 19;
const CLEAR_SB_TEXT: usize = 20;
const SET_KEEP_MSG: usize = 21;
const INIT_HISTORY: usize = 22;
const CLOSE_ALL_SCRIPTS: usize = 24;
const FREE_ALL_OPTIONS: usize = 25;
const CLEAR_REGISTERS: usize = 26;
const RESETREDOBUFF: usize = 27;
const FREE_HIGHLIGHT: usize = 28;
const RESET_LAST_SOURCING: usize = 29;
const MSG_HIST_CLEAR: usize = 30;
const CTX_FREE_ALL: usize = 34;
const GRID_FREE_ALL_MEM: usize = 35;
const STL_CLEAR_CLICK_DEFS: usize = 36;
const CLEAR_HL_TABLES: usize = 37;
const DRAWLINE_FREE_ALL_MEM: usize = 40;
const UI_CLIENT_FREE_ALL_MEM: usize = 41;
const REMOTE_UI_FREE_ALL_MEM: usize = 42;
const AUTOCMD_FREE_ALL_MEM: usize = 47;
/// # Safety
/// The native exit state, layout offsets and cleanup services are valid and exclusive.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_free_all_mem(host: *const ShutdownHost) {
    unsafe {
        let h = &*host;
        if *h.entered {
            return;
        }
        *h.entered = true;
        (h.operations[BLOCK_AUTOCMDS])();
        *h.equal_always = 0;
        let first = *h.first_tab;
        if !first.is_null() && !(*first.byte_add(h.tab_next).cast::<*mut c_void>()).is_null() {
            (h.command)(c"tabonly!".as_ptr().cast());
        }
        (h.operations[SPELL_FREE_ALL])();
        (h.operations[EX_COMCLEAR])();
        if !(*h.current_buffer).is_null() {
            for command in [c"aunmenu *", c"tlunmenu *", c"menutranslate clear"] {
                (h.command)(command.as_ptr().cast());
            }
            (h.mappings)(*h.current_buffer, false);
            (h.mappings)(*h.current_buffer, true);
            for command in [c"breakdel *", c"profdel *", c"set keymap="] {
                (h.command)(command.as_ptr().cast());
            }
        }
        for &operation in &h.operations[FREE_TITLES..=SET_EXPR_LINE] {
            operation();
        }
        if !(*h.current_tab).is_null() {
            (h.diff)(*h.current_tab);
        }
        (h.operations[CLEAR_SB_TEXT])();
        let allocation = &*h.allocation;
        (allocation.free)((*h.last_command).cast());
        (allocation.free)((*h.new_last_command).cast());
        (h.operations[SET_KEEP_MSG])();
        *h.history = 0;
        for &operation in &h.operations[INIT_HISTORY..=CLOSE_ALL_SCRIPTS] {
            operation();
        }
        if !(*h.current_window).is_null() {
            crate::value::window::reovim_win_free_all(h.window_owner);
        }
        (h.operations[FREE_ALL_OPTIONS])();
        *h.auto_directory = 0;
        let mut buffer = *h.first_buffer;
        while !buffer.is_null() {
            let mut reference = MaybeUninit::<BufferReference>::uninit();
            (h.set_reference)(reference.as_mut_ptr(), buffer);
            let next = *buffer.byte_add(h.buffer_next).cast::<*mut c_void>();
            *buffer.byte_add(h.buffer_windows).cast::<i32>() = 0;
            (h.callbacks)(buffer);
            (h.close_buffer)(buffer);
            buffer = if (h.valid_reference)(reference.as_mut_ptr()) {
                next
            } else {
                *h.first_buffer
            };
        }
        (h.operations[CLEAR_REGISTERS])();
        (h.operations[RESETREDOBUFF])();
        (h.operations[RESETREDOBUFF])();
        (h.operations[FREE_HIGHLIGHT])();
        (h.operations[RESET_LAST_SOURCING])();
        if !(*h.first_tab).is_null() {
            h.free_tab(*h.first_tab);
            *h.first_tab = ptr::null_mut();
        }
        for &operation in &h.operations[MSG_HIST_CLEAR..=CTX_FREE_ALL] {
            operation();
        }
        for map in h.handles {
            (allocation.free)((*map).set.keys.cast());
            (allocation.free)((*map).set.hash.hash.cast());
            (allocation.free)((*map).values.cast());
            map.write_bytes(0, 1);
        }
        (h.operations[GRID_FREE_ALL_MEM])();
        (h.operations[STL_CLEAR_CLICK_DEFS])();
        (allocation.free)(*h.click_definitions);
        for &operation in &h.operations[CLEAR_HL_TABLES..=DRAWLINE_FREE_ALL_MEM] {
            operation();
        }
        if *h.ui_channel != 0 {
            (h.operations[UI_CLIENT_FREE_ALL_MEM])();
        }
        for &operation in &h.operations[REMOTE_UI_FREE_ALL_MEM..=AUTOCMD_FREE_ALL_MEM] {
            operation();
        }
        reovim_arena_free_reuse_blks(allocation);
    }
}

crate::foundations::layout!(
    reovim_foundations_allocation_shutdown_layout,
    ShutdownHost {
        window_owner,
        operations,
        command,
        mappings,
        diff,
        set_reference,
        valid_reference,
        callbacks,
        close_buffer,
        entered,
        equal_always,
        auto_directory,
        history,
        first_tab,
        current_tab,
        current_buffer,
        current_window,
        first_buffer,
        last_command,
        new_last_command,
        click_definitions,
        ui_channel,
        handles,
        tab_next,
        buffer_next,
        buffer_windows,
        allocation
    },
    BufferReference {
        buffer,
        number,
        free_count
    }
);

impl ShutdownHost {
    #[inline]
    pub(crate) unsafe fn free_tab(&self, a0: *mut c_void) {
        unsafe { crate::value::window::reovim_free_tabpage(a0, self.window_owner) }
    }
}
