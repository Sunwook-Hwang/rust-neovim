//! Retired `getchar.c` (`REOVIM_RUST_CORE`): all 59 non-static C entry points, all 3 host
//! tables (`reovim_input_buffer_host`, `reovim_mapping_reader_host`, `reovim_reader_host`),
//! and all file-scope statics and callbacks previously owned by `getchar.c`.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::{
    Block, Buffer, RecordingState, TypeBuffer, reovim_CancelRedo, reovim_f_getchar,
    reovim_f_getcharmod, reovim_f_getcharstr, reovim_getcmdkeycmd,
};
use crate::runtime_rs::uv::error::UvError;
use crate::{
    allocation::{xfree, xmalloc, xrealloc},
    input::HistoryFunctionData,
    value::{Value, mbyte::Position},
};
use core::{
    ffi::{CStr, c_void},
    mem::size_of,
    ptr,
};
use reovim_base::SyncCell;

use crate::ffi::libc_ext::{fprintf, stderr};

const TYPELEN_INIT: usize = 265;
const NSCRIPT: usize = 15;
const ON_KEY_INIT_CAP: usize = 51;
const FILE_DESCRIPTOR_SIZE: usize = 48;

const _: () = assert!(size_of::<TypeBuffer>() == 48);

#[repr(C, align(8))]
#[derive(Clone, Copy)]
struct FileDescriptor([u8; FILE_DESCRIPTOR_SIZE]);
const _: () = assert!(size_of::<FileDescriptor>() == FILE_DESCRIPTOR_SIZE);

#[repr(C)]
struct OnKeyBuf {
    size: usize,
    capacity: usize,
    items: *mut u8,
}

const EMPTY_BUFFER: Buffer = Buffer {
    first: Block {
        next: ptr::null_mut(),
        length: 0,
        string: [0],
    },
    current: ptr::null_mut(),
    index: 0,
    space: 0,
    create_block: false,
};

const EMPTY_TYPE_BUFFER: TypeBuffer = TypeBuffer {
    bytes: ptr::null_mut(),
    noremap: ptr::null_mut(),
    capacity: 0,
    offset: 0,
    length: 0,
    mapped: 0,
    silent: 0,
    no_abbreviation: 0,
    changed: 0,
};

const EMPTY_RECORDING: RecordingState = RecordingState {
    bytes: [0; 22],
    previous: 0,
    length: 0,
    special: 0,
    multibyte: 0,
};

const fn s(text: &CStr) -> *const u8 {
    text.as_ptr().cast()
}

// File-scope statics previously owned by `getchar.c`.
static curscript: SyncCell<i32> = SyncCell::new(-1);
static scriptin: SyncCell<[FileDescriptor; NSCRIPT]> =
    SyncCell::new([FileDescriptor([0; FILE_DESCRIPTOR_SIZE]); NSCRIPT]);
static redobuff: SyncCell<Buffer> = SyncCell::new(EMPTY_BUFFER);
static old_redobuff: SyncCell<Buffer> = SyncCell::new(EMPTY_BUFFER);
static recordbuff: SyncCell<Buffer> = SyncCell::new(EMPTY_BUFFER);
static readbuf1: SyncCell<Buffer> = SyncCell::new(EMPTY_BUFFER);
static readbuf2: SyncCell<Buffer> = SyncCell::new(EMPTY_BUFFER);
static on_key_init_array: SyncCell<[u8; ON_KEY_INIT_CAP]> = SyncCell::new([0; ON_KEY_INIT_CAP]);
static on_key_buf: SyncCell<OnKeyBuf> = SyncCell::new(OnKeyBuf {
    size: 0,
    capacity: ON_KEY_INIT_CAP,
    items: on_key_init_array.get().cast(),
});
static on_key_ignore_len: SyncCell<usize> = SyncCell::new(0);
static typeahead_char: SyncCell<i32> = SyncCell::new(0);
static block_redo: SyncCell<bool> = SyncCell::new(false);
static KeyNoremap: SyncCell<i32> = SyncCell::new(0);
static typebuf_init: SyncCell<[u8; TYPELEN_INIT]> = SyncCell::new([0; TYPELEN_INIT]);
static noremapbuf_init: SyncCell<[u8; TYPELEN_INIT]> = SyncCell::new([0; TYPELEN_INIT]);
static last_recorded_len: SyncCell<usize> = SyncCell::new(0);
static saved_typebuf: SyncCell<[TypeBuffer; NSCRIPT]> = SyncCell::new([EMPTY_TYPE_BUFFER; NSCRIPT]);
static old_char: SyncCell<i32> = SyncCell::new(-1);
static old_mod_mask: SyncCell<i32> = SyncCell::new(0);
static old_mouse_grid: SyncCell<i32> = SyncCell::new(0);
static old_mouse_row: SyncCell<i32> = SyncCell::new(0);
static old_mouse_col: SyncCell<i32> = SyncCell::new(0);
static old_KeyStuffed: SyncCell<i32> = SyncCell::new(0);
static no_reduce_keys: SyncCell<i32> = SyncCell::new(0);

static reovim_redo_block: SyncCell<*mut Block> = SyncCell::new(ptr::null_mut());
static reovim_redo_pointer: SyncCell<*mut u8> = SyncCell::new(ptr::null_mut());
static reovim_recording_state: SyncCell<RecordingState> = SyncCell::new(EMPTY_RECORDING);
static reovim_script_count: SyncCell<i32> = SyncCell::new(0);
static reovim_last_get_recorded: SyncCell<usize> = SyncCell::new(0);
static reovim_showcmd_state: SyncCell<RecordingState> = SyncCell::new(EMPTY_RECORDING);
pub(crate) static reovim_reader_previous_normal_key: SyncCell<i32> = SyncCell::new(0);

#[inline]
const fn kv_roundup32(mut x: usize) -> usize {
    x = x.wrapping_sub(1);
    x |= x >> 1;
    x |= x >> 2;
    x |= x >> 4;
    x |= x >> 8;
    x |= x >> 16;
    x.wrapping_add(1)
}

pub(super) unsafe extern "C" fn reovim_on_key_append(bytes: *const u8, length: usize) {
    if length == 0 {
        return;
    }
    unsafe {
        let init_ptr = on_key_init_array.get().cast::<u8>();
        if (*on_key_buf.get()).capacity < (*on_key_buf.get()).size + length {
            let mut new_cap = kv_roundup32((*on_key_buf.get()).size + length);
            if new_cap < ON_KEY_INIT_CAP {
                new_cap = ON_KEY_INIT_CAP;
            }
            if new_cap == ON_KEY_INIT_CAP {
                if (*on_key_buf.get()).items != init_ptr {
                    ptr::copy_nonoverlapping(
                        (*on_key_buf.get()).items,
                        init_ptr,
                        (*on_key_buf.get()).size,
                    );
                    xfree((*on_key_buf.get()).items.cast());
                    (*on_key_buf.get()).items = init_ptr;
                }
            } else if (*on_key_buf.get()).items == init_ptr {
                let dst = xmalloc(new_cap).cast::<u8>();
                ptr::copy_nonoverlapping((*on_key_buf.get()).items, dst, (*on_key_buf.get()).size);
                (*on_key_buf.get()).items = dst;
            } else {
                (*on_key_buf.get()).items =
                    xrealloc((*on_key_buf.get()).items.cast(), new_cap).cast::<u8>();
            }
            (*on_key_buf.get()).capacity = new_cap;
        }
        ptr::copy_nonoverlapping(
            bytes,
            (*on_key_buf.get()).items.add((*on_key_buf.get()).size),
            length,
        );
        (*on_key_buf.get()).size += length;
    }
}

pub(super) unsafe extern "C" fn reovim_buffer_reset_on_key() {
    unsafe {
        let init_ptr = on_key_init_array.get().cast::<u8>();
        if (*on_key_buf.get()).items != init_ptr {
            xfree((*on_key_buf.get()).items.cast());
        }
        (*on_key_buf.get()).capacity = ON_KEY_INIT_CAP;
        (*on_key_buf.get()).size = 0;
        (*on_key_buf.get()).items = init_ptr;
    }
}

pub(super) unsafe extern "C" fn reovim_script_stdin_error(name: *const u8, error: i32) {
    unsafe {
        let fmt =
            crate::input::prompt::prompt_hf::translate(s(c"Cannot open for reading: \"%s\": %s\n"));
        fprintf(stderr, fmt, name, UvError(error).message_ptr());
    }
}

#[allow(unused_unsafe, dead_code)]
pub mod buffer_hf {
    use super::*;
    #[inline(always)]
    pub(crate) fn redo() -> *mut Buffer {
        redobuff.get()
    }
    #[inline(always)]
    pub(crate) fn old_redo() -> *mut Buffer {
        old_redobuff.get()
    }
    #[inline(always)]
    pub(crate) fn recorded() -> *mut Buffer {
        recordbuff.get()
    }
    #[inline(always)]
    pub(crate) fn read_one() -> *mut Buffer {
        readbuf1.get()
    }
    #[inline(always)]
    pub(crate) fn read_two() -> *mut Buffer {
        readbuf2.get()
    }
    #[inline(always)]
    pub(crate) fn blocked_redo() -> *mut bool {
        block_redo.get()
    }
    #[inline(always)]
    pub(crate) fn last_recorded() -> *mut usize {
        last_recorded_len.get()
    }
    #[inline(always)]
    pub(crate) fn restart_edit() -> *const i32 {
        (crate::startup::globals_retired::restart_edit
            .get()
            .cast::<i32>())
        .cast_const()
    }
    #[inline(always)]
    pub(crate) fn redo_block() -> *mut *mut Block {
        reovim_redo_block.get()
    }
    #[inline(always)]
    pub(crate) fn redo_pointer() -> *mut *mut u8 {
        reovim_redo_pointer.get()
    }
    #[inline(always)]
    pub(crate) fn command_silent() -> *mut bool {
        crate::startup::globals_retired::cmd_silent
            .get()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn visual() -> *mut Position {
        crate::startup::globals_retired::VIsual
            .get()
            .cast::<Position>()
    }
    #[inline(always)]
    pub(crate) fn current_window() -> *const *mut c_void {
        (crate::startup::globals_retired::curwin
            .get()
            .cast::<*mut c_void>())
        .cast_const()
    }
    #[inline(always)]
    pub(crate) fn visual_active() -> *mut bool {
        crate::startup::globals_retired::VIsual_active
            .get()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn visual_select() -> *mut bool {
        crate::startup::globals_retired::VIsual_select
            .get()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn visual_reselect() -> *mut i32 {
        crate::startup::globals_retired::VIsual_reselect
            .get()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn redo_visual_busy() -> *mut bool {
        crate::startup::globals_retired::redo_VIsual_busy
            .get()
            .cast::<bool>()
    }
    #[inline(always)]
    pub fn type_buffer() -> *mut TypeBuffer {
        crate::startup::globals_retired::typebuf
            .get()
            .cast::<TypeBuffer>()
    }
    #[inline(always)]
    pub(crate) fn initial_bytes() -> *mut u8 {
        typebuf_init.get().cast()
    }
    #[inline(always)]
    pub(crate) fn initial_noremap() -> *mut u8 {
        noremapbuf_init.get().cast()
    }
    #[inline(always)]
    pub fn filled() -> *mut bool {
        crate::startup::globals_retired::typebuf_was_filled
            .get()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn key_noremap() -> *const i32 {
        KeyNoremap.get().cast_const()
    }
    #[inline(always)]
    pub(crate) fn key_typed() -> *const bool {
        crate::startup::globals_retired::KeyTyped
            .get()
            .cast_const()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn on_key_ignore() -> *mut usize {
        on_key_ignore_len.get()
    }
    #[inline(always)]
    pub(crate) fn noflush_character() -> *mut i32 {
        typeahead_char.get()
    }
    #[inline(always)]
    pub(crate) fn old_character() -> *mut i32 {
        old_char.get()
    }
    #[inline(always)]
    pub(crate) fn old_modifiers() -> *mut i32 {
        old_mod_mask.get()
    }
    #[inline(always)]
    pub(crate) fn old_stuffed() -> *const i32 {
        old_KeyStuffed.get().cast_const()
    }
    #[inline(always)]
    pub(crate) fn current_script() -> *const i32 {
        curscript.get().cast_const()
    }
    #[inline(always)]
    pub(crate) fn saved_typebuffers() -> *mut TypeBuffer {
        saved_typebuf.get().cast()
    }
    #[inline(always)]
    pub(crate) fn complex_error() -> *const u8 {
        s(c"E74: Command too complex")
    }
    #[inline(always)]
    pub(crate) fn recording_state() -> *mut RecordingState {
        reovim_recording_state.get()
    }
    #[inline(always)]
    pub(crate) fn recording_register() -> *const i32 {
        crate::startup::globals_retired::reg_recording
            .get()
            .cast_const()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn debug_message() -> *mut bool {
        crate::startup::globals_retired::debug_did_msg
            .get()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn mapping_tick() -> *mut i32 {
        crate::startup::globals_retired::maptick.get().cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn arrow_used() -> *const bool {
        crate::startup::globals_retired::arrow_used
            .get()
            .cast_const()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn script_count() -> *mut i32 {
        reovim_script_count.get()
    }
    #[inline(always)]
    pub(crate) fn script_output() -> *const *mut c_void {
        crate::startup::globals_retired::scriptout
            .get()
            .cast_const()
            .cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn update_count() -> *const i64 {
        crate::startup::globals_retired::p_uc
            .get()
            .cast_const()
            .cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn fsync() -> *const i32 {
        crate::startup::globals_retired::p_fs
            .get()
            .cast_const()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn executing_register() -> *mut i32 {
        crate::startup::globals_retired::reg_executing
            .get()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn pending_register_end() -> *mut bool {
        crate::startup::globals_retired::pending_end_reg_executing
            .get()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn collect_allowed() -> *const bool {
        (crate::startup::globals_retired::may_garbage_collect
            .get()
            .cast::<bool>())
        .cast_const()
    }
    #[inline(always)]
    pub(crate) fn disable_available() -> *const bool {
        (&raw const crate::startup::globals_retired::test_disable_char_avail).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn no_mapping() -> *mut i32 {
        crate::startup::globals_retired::no_mapping
            .get()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn old_mouse_grid() -> *mut i32 {
        super::old_mouse_grid.get()
    }
    #[inline(always)]
    pub(crate) fn old_mouse_row() -> *mut i32 {
        super::old_mouse_row.get()
    }
    #[inline(always)]
    pub(crate) fn old_mouse_column() -> *mut i32 {
        old_mouse_col.get()
    }
    #[inline(always)]
    pub(crate) fn mouse_grid() -> *const i32 {
        crate::startup::globals_retired::mouse_grid
            .get()
            .cast_const()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn mouse_row() -> *const i32 {
        crate::startup::globals_retired::mouse_row
            .get()
            .cast_const()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn mouse_column() -> *const i32 {
        crate::startup::globals_retired::mouse_col
            .get()
            .cast_const()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn modifiers() -> *const i32 {
        crate::startup::globals_retired::mod_mask
            .get()
            .cast_const()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn key_stuffed() -> *const i32 {
        crate::startup::globals_retired::KeyStuffed
            .get()
            .cast_const()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn ignored_keys() -> [i32; 4] {
        [-13821, -22777, -22776, -25853]
    }
    #[inline(always)]
    pub(crate) fn ignore_script() -> *const bool {
        crate::startup::globals_retired::ignore_script
            .get()
            .cast_const()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn script_files() -> *mut c_void {
        scriptin.get().cast()
    }
    #[inline(always)]
    pub(crate) fn name_buffer() -> *mut u8 {
        crate::startup::globals_retired::NameBuff.get().cast::<u8>()
    }
    #[inline(always)]
    pub(crate) fn nesting_error() -> *const u8 {
        s(c"E22: Scripts nested too deep")
    }
    #[inline(always)]
    pub fn message_scroll() -> *mut i32 {
        crate::startup::globals_retired::msg_scroll
            .get()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn command_keys() -> [i32; 2] {
        [-26877, -21245]
    }
    #[inline(always)]
    pub(crate) fn command_errors() -> [*const u8; 2] {
        [
            s(c"E1255: <Cmd> mapping must end with <CR>"),
            s(c"E1136: <Cmd> mapping must end with <CR> before second <Cmd>"),
        ]
    }
    #[inline(always)]
    pub(crate) fn no_reduce() -> *const i32 {
        no_reduce_keys.get().cast_const()
    }
    #[inline(always)]
    pub(crate) fn original_character() -> *mut i32 {
        crate::startup::globals_retired::vgetc_char
            .get()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn original_modifiers() -> *mut i32 {
        crate::startup::globals_retired::vgetc_mod_mask
            .get()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn show_commands() -> *const i32 {
        crate::startup::globals_retired::p_sc
            .get()
            .cast_const()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn message_silent() -> *const i32 {
        crate::startup::globals_retired::msg_silent
            .get()
            .cast_const()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn show_command_state() -> *mut RecordingState {
        reovim_showcmd_state.get()
    }
    #[inline(always)]
    pub(crate) fn internal_call_mask() -> u64 {
        9223372036854775808
    }
    #[inline(always)]
    pub(crate) fn paste_keys() -> [i32; 3] {
        [-21328, -17744, -22783]
    }
    #[inline(always)]
    pub(crate) fn repeat_lua() -> *mut i32 {
        crate::startup::globals_retired::repeat_luaref
            .get()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn input_error_flags() -> [*mut bool; 2] {
        [
            crate::startup::globals_retired::did_outofmem_msg
                .get()
                .cast::<bool>(),
            crate::startup::globals_retired::did_swapwrite_msg
                .get()
                .cast::<bool>(),
        ]
    }
    #[inline(always)]
    pub(crate) fn want_collect() -> *const bool {
        crate::startup::globals_retired::want_garbage_collect
            .get()
            .cast_const()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn last_get_recorded() -> *mut usize {
        reovim_last_get_recorded.get()
    }
    #[inline(always)]
    pub(crate) fn allow_keys() -> *mut i32 {
        crate::startup::globals_retired::allow_keys
            .get()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn modifier_flags() -> [i32; 3] {
        [8, 2, 4]
    }
    #[inline(always)]
    pub(crate) fn key_aliases() -> [[i32; 2]; 26] {
        [
            [-13899, b'+' as i32],
            [-14155, b'-' as i32],
            [-14411, b'/' as i32],
            [-14667, b'*' as i32],
            [-16715, 13],
            [-16971, b'.' as i32],
            [-19787, b',' as i32],
            [-20043, b'=' as i32],
            [-17227, b'0' as i32],
            [-17483, b'1' as i32],
            [-17739, b'2' as i32],
            [-17995, b'3' as i32],
            [-18251, b'4' as i32],
            [-18507, b'5' as i32],
            [-18763, b'6' as i32],
            [-19019, b'7' as i32],
            [-19275, b'8' as i32],
            [-19531, b'9' as i32],
            [-30027, -30059],
            [-16893, -30059],
            [-25675, -25707],
            [-17149, -25707],
            [-27723, -27755],
            [-17405, -27755],
            [-29259, -29291],
            [-17661, -29291],
        ]
    }
    #[inline(always)]
    pub(crate) fn home_keys() -> [i32; 5] {
        [-16381, -16637, -12835, -22525, -26731]
    }
    #[inline(always)]
    pub(crate) fn end_keys() -> [i32; 5] {
        [-15869, -16125, -14122, -22781, -14144]
    }
    #[inline(always)]
    pub(crate) fn on_key_size() -> *mut usize {
        // SAFETY: `on_key_buf` is initialized static `SyncCell` storage; raw field projection does not dereference.
        unsafe { &raw mut (*on_key_buf.get()).size }
    }
    #[inline(always)]
    pub(crate) fn on_key_bytes() -> *mut *mut u8 {
        // SAFETY: `on_key_buf` is initialized static `SyncCell` storage; raw field projection does not dereference.
        unsafe { &raw mut (*on_key_buf.get()).items }
    }
    #[inline(always)]
    pub(crate) fn called_error() -> *const i32 {
        crate::startup::globals_retired::called_emsg
            .get()
            .cast_const()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn message_position() -> [*const i32; 2] {
        [
            (crate::startup::globals_retired::msg_row.get().cast::<i32>()).cast_const(),
            crate::startup::globals_retired::msg_col
                .get()
                .cast_const()
                .cast::<i32>(),
        ]
    }
    #[inline(always)]
    pub(crate) fn mouse_variables() -> [i32; 4] {
        [51, 52, 53, 54]
    }
    #[inline(always)]
    pub(crate) fn window_mouse_offsets() -> [usize; 2] {
        [112, 0]
    }
    #[inline(always)]
    pub(crate) fn open_error_format() -> *const u8 {
        s(c"E484: Can't open file %s: %s")
    }
    #[inline(always)]
    pub(crate) fn invalid_number_format() -> *const u8 {
        s(c"E475: Invalid argument: %s")
    }
    #[inline(always)]
    pub(crate) fn invalid_cursor_format() -> *const u8 {
        s(c"E475: Invalid value for argument %s: %s")
    }
}

// Live `getchar.c` entry points re-exported directly without redundant wrappers.
pub use super::{
    reovim_AppendCharToRedobuff as AppendCharToRedobuff,
    reovim_AppendNumberToRedobuff as AppendNumberToRedobuff,
    reovim_AppendToRedobuff as AppendToRedobuff, reovim_AppendToRedobuffLit as AppendToRedobuffLit,
    reovim_AppendToRedobuffSpec as AppendToRedobuffSpec, reovim_ResetRedobuff as ResetRedobuff,
    reovim_before_blocking as before_blocking, reovim_flush_buffers as flush_buffers,
    reovim_ins_char_typebuf as ins_char_typebuf, reovim_ins_typebuf as ins_typebuf,
    reovim_map_execute_lua as map_execute_lua, reovim_merge_modifiers as merge_modifiers,
    reovim_open_scriptin as open_scriptin, reovim_paste_repeat as paste_repeat,
    reovim_plain_vgetc as plain_vgetc, reovim_restore_typeahead as restore_typeahead,
    reovim_restoreRedobuff as restoreRedobuff, reovim_save_typeahead as save_typeahead,
    reovim_saveRedobuff as saveRedobuff, reovim_start_redo as start_redo,
    reovim_stuff_empty as stuff_empty, reovim_stuffReadbuff as stuffReadbuff,
    reovim_stuffcharReadbuff as stuffcharReadbuff, reovim_stuffnumReadbuff as stuffnumReadbuff,
    reovim_typebuf_maplen as typebuf_maplen, reovim_typebuf_typed as typebuf_typed,
    reovim_ungetchars as ungetchars, reovim_vgetc as vgetc, reovim_vpeekc as vpeekc,
};
pub use crate::input::reader::{
    reovim_beep_flush as beep_flush, reovim_using_script as using_script,
};

// Exported for plugin `ffi.cdef` callers (mini.nvim).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn CancelRedo() {
    // SAFETY: Caller obeys the `CancelRedo` C-ABI contract.
    unsafe { reovim_CancelRedo() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_getchar(
    argvars: *mut Value,
    rettv: *mut Value,
    fptr: HistoryFunctionData,
) {
    // SAFETY: Caller obeys the VimL builtin C-ABI contract for `f_getchar`.
    unsafe { reovim_f_getchar(argvars, rettv, fptr) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_getcharstr(
    argvars: *mut Value,
    rettv: *mut Value,
    fptr: HistoryFunctionData,
) {
    // SAFETY: Caller obeys the VimL builtin C-ABI contract for `f_getcharstr`.
    unsafe { reovim_f_getcharstr(argvars, rettv, fptr) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_getcharmod(
    argvars: *mut Value,
    rettv: *mut Value,
    fptr: HistoryFunctionData,
) {
    // SAFETY: Caller obeys the VimL builtin C-ABI contract for `f_getcharmod`.
    unsafe { reovim_f_getcharmod(argvars, rettv, fptr) }
}

pub unsafe extern "C" fn getcmdkeycmd(
    promptc: i32,
    cookie: *mut c_void,
    indent: i32,
    do_concat: bool,
) -> *mut u8 {
    // SAFETY: Passed as `extern "C"` getline callback to `do_cmdline`; caller obeys contract.
    unsafe { reovim_getcmdkeycmd(promptc, cookie, indent, do_concat) }
}
