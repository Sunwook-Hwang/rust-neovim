//! Retired `getchar.c` (`REOVIM_RUST_CORE`): all 59 non-static C entry points, all 3 host
//! tables (`reovim_input_buffer_host`, `reovim_mapping_reader_host`, `reovim_reader_host`),
//! and all file-scope statics and callbacks previously owned by `getchar.c`.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::{
    Block, Buffer, BufferHost, RecordingState, SavedRedo, SavedTypeahead, TypeBuffer,
    reovim_AppendCharToRedobuff, reovim_AppendNumberToRedobuff, reovim_AppendToRedobuff,
    reovim_AppendToRedobuffLit, reovim_AppendToRedobuffSpec, reovim_CancelRedo,
    reovim_ResetRedobuff, reovim_before_blocking, reovim_char_avail,
    reovim_check_end_reg_executing, reovim_del_typebuf, reovim_f_getchar, reovim_f_getcharmod,
    reovim_f_getcharstr, reovim_fix_input_buffer, reovim_flush_buffers, reovim_get_inserted,
    reovim_get_recorded, reovim_getcmdkeycmd, reovim_gotchars_ignore, reovim_ins_char_typebuf,
    reovim_ins_typebuf, reovim_map_execute_lua, reovim_may_sync_undo, reovim_merge_modifiers,
    reovim_noremap_keys, reovim_open_scriptin, reovim_openscript, reovim_paste_repeat,
    reovim_paste_store, reovim_plain_vgetc, reovim_readbuf1_empty, reovim_restore_typeahead,
    reovim_restoreRedobuff, reovim_safe_vgetc, reovim_save_typeahead, reovim_saveRedobuff,
    reovim_start_redo, reovim_start_redo_ins, reovim_stop_redo_ins, reovim_stuff_empty,
    reovim_stuffReadbuff, reovim_stuffReadbuffLen, reovim_stuffReadbuffSpec,
    reovim_stuffRedoReadbuff, reovim_stuffcharReadbuff, reovim_stuffescaped,
    reovim_stuffnumReadbuff, reovim_typeahead_noflush, reovim_typebuf_changed,
    reovim_typebuf_maplen, reovim_typebuf_typed, reovim_ungetchars, reovim_vgetc, reovim_vpeekc,
    reovim_vpeekc_any, reovim_vungetc,
};
use crate::command::ex_docmd_retired::reovim_ex_display_host;
use crate::cursor::mouse::retired::reovim_mouse_host;
use crate::foundations::cmdhist_retired::reovim_input_host;
use crate::foundations::state_retired::reovim_state_host;
use crate::keycodes::retired::reovim_key_host;
use crate::storage::memline::native::REOVIM_STORAGE_LIFECYCLE_HOST as reovim_storage_lifecycle_host;
use crate::{
    allocation::{xfree, xmalloc, xrealloc},
    cursor::mouse::Host as MouseHost,
    decoration::ApiString,
    input::{
        HistoryFunctionData,
        complete::retired::reovim_complete_host,
        reader::{MappingReaderHost, ReaderHost, reovim_beep_flush, reovim_using_script},
    },
    options::OptionString,
    storage::memline::lifecycle::LifecycleHost as StorageLifecycleHost,
    value::{Value, mbyte::Position},
};
use core::{
    ffi::{CStr, c_void},
    mem::size_of,
    ptr,
};

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    #[cfg_attr(target_os = "macos", link_name = "__stderrp")]
    static stderr: *mut c_void;
    fn fprintf(stream: *mut c_void, fmt: *const u8, ...) -> i32;
    pub(super) fn uv_strerror(err: i32) -> *const u8;
}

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
static mut curscript: i32 = -1;
static mut scriptin: [FileDescriptor; NSCRIPT] =
    [FileDescriptor([0; FILE_DESCRIPTOR_SIZE]); NSCRIPT];
static mut redobuff: Buffer = EMPTY_BUFFER;
static mut old_redobuff: Buffer = EMPTY_BUFFER;
static mut recordbuff: Buffer = EMPTY_BUFFER;
static mut readbuf1: Buffer = EMPTY_BUFFER;
static mut readbuf2: Buffer = EMPTY_BUFFER;
static mut on_key_init_array: [u8; ON_KEY_INIT_CAP] = [0; ON_KEY_INIT_CAP];
static mut on_key_buf: OnKeyBuf = OnKeyBuf {
    size: 0,
    capacity: ON_KEY_INIT_CAP,
    items: (&raw mut on_key_init_array).cast(),
};
static mut on_key_ignore_len: usize = 0;
static mut typeahead_char: i32 = 0;
static mut block_redo: bool = false;
static mut KeyNoremap: i32 = 0;
static mut typebuf_init: [u8; TYPELEN_INIT] = [0; TYPELEN_INIT];
static mut noremapbuf_init: [u8; TYPELEN_INIT] = [0; TYPELEN_INIT];
static mut last_recorded_len: usize = 0;
static mut saved_typebuf: [TypeBuffer; NSCRIPT] = [EMPTY_TYPE_BUFFER; NSCRIPT];
static mut old_char: i32 = -1;
static mut old_mod_mask: i32 = 0;
static mut old_mouse_grid: i32 = 0;
static mut old_mouse_row: i32 = 0;
static mut old_mouse_col: i32 = 0;
static mut old_KeyStuffed: i32 = 0;
static mut no_reduce_keys: i32 = 0;

static mut reovim_redo_block: *mut Block = ptr::null_mut();
static mut reovim_redo_pointer: *mut u8 = ptr::null_mut();
static mut reovim_recording_state: RecordingState = EMPTY_RECORDING;
static mut reovim_script_count: i32 = 0;
static mut reovim_last_get_recorded: usize = 0;
static mut reovim_showcmd_state: RecordingState = EMPTY_RECORDING;
pub(crate) static mut reovim_reader_previous_normal_key: i32 = 0;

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
        let init_ptr = (&raw mut on_key_init_array).cast::<u8>();
        if on_key_buf.capacity < on_key_buf.size + length {
            let mut new_cap = kv_roundup32(on_key_buf.size + length);
            if new_cap < ON_KEY_INIT_CAP {
                new_cap = ON_KEY_INIT_CAP;
            }
            if new_cap == ON_KEY_INIT_CAP {
                if on_key_buf.items != init_ptr {
                    ptr::copy_nonoverlapping(on_key_buf.items, init_ptr, on_key_buf.size);
                    xfree(on_key_buf.items.cast());
                    on_key_buf.items = init_ptr;
                }
            } else if on_key_buf.items == init_ptr {
                let dst = xmalloc(new_cap).cast::<u8>();
                ptr::copy_nonoverlapping(on_key_buf.items, dst, on_key_buf.size);
                on_key_buf.items = dst;
            } else {
                on_key_buf.items = xrealloc(on_key_buf.items.cast(), new_cap).cast::<u8>();
            }
            on_key_buf.capacity = new_cap;
        }
        ptr::copy_nonoverlapping(bytes, on_key_buf.items.add(on_key_buf.size), length);
        on_key_buf.size += length;
    }
}

pub(super) unsafe extern "C" fn reovim_buffer_reset_on_key() {
    unsafe {
        let init_ptr = (&raw mut on_key_init_array).cast::<u8>();
        if on_key_buf.items != init_ptr {
            xfree(on_key_buf.items.cast());
        }
        on_key_buf.capacity = ON_KEY_INIT_CAP;
        on_key_buf.size = 0;
        on_key_buf.items = init_ptr;
    }
}

pub(super) unsafe extern "C" fn reovim_script_stdin_error(name: *const u8, error: i32) {
    unsafe {
        let fmt =
            crate::input::prompt::prompt_hf::translate(s(c"Cannot open for reading: \"%s\": %s\n"));
        fprintf(stderr, fmt, name, uv_strerror(error));
    }
}

// SAFETY: host tables are immutable and their pointers name process-lifetime objects.
unsafe impl Sync for BufferHost {}

#[unsafe(no_mangle)]
pub static reovim_input_buffer_host: BufferHost = BufferHost(0);

#[allow(unused_unsafe, dead_code)]
pub(crate) mod buffer_hf {
    use super::*;
    #[inline(always)]
    pub(crate) fn mouse() -> *const crate::cursor::mouse::Host {
        (&raw const reovim_mouse_host).cast::<MouseHost>()
    }
    #[inline(always)]
    pub(crate) fn prompt() -> *const crate::input::prompt::PromptHost {
        &raw const crate::input::prompt::retired::reovim_prompt_input_host
    }
    #[inline(always)]
    pub(crate) fn input() -> *const crate::input::InputHost {
        &raw const reovim_input_host
    }
    #[inline(always)]
    pub(crate) fn state() -> *const crate::input::state::StateHost {
        &raw const reovim_state_host
    }
    #[inline(always)]
    pub(crate) fn keys() -> *const crate::keycodes::KeyHost {
        &raw const reovim_key_host
    }
    #[inline(always)]
    pub(crate) fn redo() -> *mut Buffer {
        &raw mut redobuff
    }
    #[inline(always)]
    pub(crate) fn old_redo() -> *mut Buffer {
        &raw mut old_redobuff
    }
    #[inline(always)]
    pub(crate) fn recorded() -> *mut Buffer {
        &raw mut recordbuff
    }
    #[inline(always)]
    pub(crate) fn read_one() -> *mut Buffer {
        &raw mut readbuf1
    }
    #[inline(always)]
    pub(crate) fn read_two() -> *mut Buffer {
        &raw mut readbuf2
    }
    #[inline(always)]
    pub(crate) fn blocked_redo() -> *mut bool {
        &raw mut block_redo
    }
    #[inline(always)]
    pub(crate) fn last_recorded() -> *mut usize {
        &raw mut last_recorded_len
    }
    #[inline(always)]
    pub(crate) fn restart_edit() -> *const i32 {
        ((&raw mut crate::startup::globals_retired::restart_edit).cast::<i32>()).cast_const()
    }
    #[inline(always)]
    pub(crate) fn redo_block() -> *mut *mut Block {
        &raw mut reovim_redo_block
    }
    #[inline(always)]
    pub(crate) fn redo_pointer() -> *mut *mut u8 {
        &raw mut reovim_redo_pointer
    }
    #[inline(always)]
    pub(crate) fn command_silent() -> *mut bool {
        (&raw mut crate::startup::globals_retired::cmd_silent).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn visual() -> *mut Position {
        (&raw mut crate::startup::globals_retired::VIsual).cast::<Position>()
    }
    #[inline(always)]
    pub(crate) fn current_window() -> *const *mut c_void {
        ((&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>()).cast_const()
    }
    #[inline(always)]
    pub(crate) fn visual_active() -> *mut bool {
        (&raw mut crate::startup::globals_retired::VIsual_active).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn visual_select() -> *mut bool {
        (&raw mut crate::startup::globals_retired::VIsual_select).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn visual_reselect() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::VIsual_reselect).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn redo_visual_busy() -> *mut bool {
        (&raw mut crate::startup::globals_retired::redo_VIsual_busy).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn type_buffer() -> *mut TypeBuffer {
        (&raw mut crate::startup::globals_retired::typebuf).cast::<TypeBuffer>()
    }
    #[inline(always)]
    pub(crate) fn initial_bytes() -> *mut u8 {
        (&raw mut typebuf_init).cast()
    }
    #[inline(always)]
    pub(crate) fn initial_noremap() -> *mut u8 {
        (&raw mut noremapbuf_init).cast()
    }
    #[inline(always)]
    pub(crate) fn filled() -> *mut bool {
        (&raw mut crate::startup::globals_retired::typebuf_was_filled).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn key_noremap() -> *const i32 {
        (&raw mut KeyNoremap).cast_const()
    }
    #[inline(always)]
    pub(crate) fn key_typed() -> *const bool {
        (&raw const crate::startup::globals_retired::KeyTyped).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn on_key_ignore() -> *mut usize {
        &raw mut on_key_ignore_len
    }
    #[inline(always)]
    pub(crate) fn noflush_character() -> *mut i32 {
        &raw mut typeahead_char
    }
    #[inline(always)]
    pub(crate) fn old_character() -> *mut i32 {
        &raw mut old_char
    }
    #[inline(always)]
    pub(crate) fn old_modifiers() -> *mut i32 {
        &raw mut old_mod_mask
    }
    #[inline(always)]
    pub(crate) fn old_stuffed() -> *const i32 {
        (&raw mut old_KeyStuffed).cast_const()
    }
    #[inline(always)]
    pub(crate) fn current_script() -> *const i32 {
        (&raw mut curscript).cast_const()
    }
    #[inline(always)]
    pub(crate) fn saved_typebuffers() -> *mut TypeBuffer {
        (&raw mut saved_typebuf).cast()
    }
    #[inline(always)]
    pub(crate) fn complex_error() -> *const u8 {
        s(c"E74: Command too complex")
    }
    #[inline(always)]
    pub(crate) fn recording_state() -> *mut RecordingState {
        &raw mut reovim_recording_state
    }
    #[inline(always)]
    pub(crate) fn recording_register() -> *const i32 {
        (&raw const crate::startup::globals_retired::reg_recording).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn debug_message() -> *mut bool {
        (&raw mut crate::startup::globals_retired::debug_did_msg).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn mapping_tick() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::maptick).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn arrow_used() -> *const bool {
        (&raw const crate::startup::globals_retired::arrow_used).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn script_count() -> *mut i32 {
        &raw mut reovim_script_count
    }
    #[inline(always)]
    pub(crate) fn script_output() -> *const *mut c_void {
        (&raw const crate::startup::globals_retired::scriptout).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn update_count() -> *const i64 {
        (&raw const crate::startup::globals_retired::p_uc).cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn fsync() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_fs).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn executing_register() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::reg_executing).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn pending_register_end() -> *mut bool {
        (&raw mut crate::startup::globals_retired::pending_end_reg_executing).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn collect_allowed() -> *const bool {
        ((&raw mut crate::startup::globals_retired::may_garbage_collect).cast::<bool>())
            .cast_const()
    }
    #[inline(always)]
    pub(crate) fn disable_available() -> *const bool {
        (&raw const crate::startup::globals_retired::test_disable_char_avail).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn no_mapping() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::no_mapping).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn old_mouse_grid() -> *mut i32 {
        &raw mut super::old_mouse_grid
    }
    #[inline(always)]
    pub(crate) fn old_mouse_row() -> *mut i32 {
        &raw mut super::old_mouse_row
    }
    #[inline(always)]
    pub(crate) fn old_mouse_column() -> *mut i32 {
        &raw mut old_mouse_col
    }
    #[inline(always)]
    pub(crate) fn mouse_grid() -> *const i32 {
        (&raw const crate::startup::globals_retired::mouse_grid).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn mouse_row() -> *const i32 {
        (&raw const crate::startup::globals_retired::mouse_row).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn mouse_column() -> *const i32 {
        (&raw const crate::startup::globals_retired::mouse_col).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn modifiers() -> *const i32 {
        (&raw const crate::startup::globals_retired::mod_mask).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn key_stuffed() -> *const i32 {
        (&raw const crate::startup::globals_retired::KeyStuffed).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn ignored_keys() -> [i32; 4] {
        [-13821, -22777, -22776, -25853]
    }
    #[inline(always)]
    pub(crate) fn reader() -> *const crate::input::reader::ReaderHost {
        &raw const reovim_reader_host
    }
    #[inline(always)]
    pub(crate) fn completion() -> *const crate::input::complete::CompleteHost {
        &raw const reovim_complete_host
    }
    #[inline(always)]
    pub(crate) fn ignore_script() -> *const bool {
        (&raw const crate::startup::globals_retired::ignore_script).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn script_files() -> *mut c_void {
        (&raw mut scriptin).cast()
    }
    #[inline(always)]
    pub(crate) fn name_buffer() -> *mut u8 {
        (&raw mut crate::startup::globals_retired::NameBuff).cast::<u8>()
    }
    #[inline(always)]
    pub(crate) fn nesting_error() -> *const u8 {
        s(c"E22: Scripts nested too deep")
    }
    #[inline(always)]
    pub(crate) fn message_scroll() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::msg_scroll).cast::<i32>()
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
        (&raw mut no_reduce_keys).cast_const()
    }
    #[inline(always)]
    pub(crate) fn original_character() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::vgetc_char).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn original_modifiers() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::vgetc_mod_mask).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn show_commands() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_sc).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn message_silent() -> *const i32 {
        (&raw const crate::startup::globals_retired::msg_silent).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn show_command_state() -> *mut RecordingState {
        &raw mut reovim_showcmd_state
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
        (&raw mut crate::startup::globals_retired::repeat_luaref).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn input_error_flags() -> [*mut bool; 2] {
        [
            (&raw mut crate::startup::globals_retired::did_outofmem_msg).cast::<bool>(),
            (&raw mut crate::startup::globals_retired::did_swapwrite_msg).cast::<bool>(),
        ]
    }
    #[inline(always)]
    pub(crate) fn want_collect() -> *const bool {
        (&raw const crate::startup::globals_retired::want_garbage_collect).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn last_get_recorded() -> *mut usize {
        &raw mut reovim_last_get_recorded
    }
    #[inline(always)]
    pub(crate) fn allow_keys() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::allow_keys).cast::<i32>()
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
        unsafe { &raw mut on_key_buf.size }
    }
    #[inline(always)]
    pub(crate) fn on_key_bytes() -> *mut *mut u8 {
        unsafe { &raw mut on_key_buf.items }
    }
    #[inline(always)]
    pub(crate) fn called_error() -> *const i32 {
        (&raw const crate::startup::globals_retired::called_emsg).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn message_position() -> [*const i32; 2] {
        [
            ((&raw mut crate::startup::globals_retired::msg_row).cast::<i32>()).cast_const(),
            (&raw const crate::startup::globals_retired::msg_col).cast::<i32>(),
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
    pub(crate) fn storage_lifecycle() -> *const crate::storage::memline::lifecycle::LifecycleHost {
        (&raw const reovim_storage_lifecycle_host).cast::<StorageLifecycleHost>()
    }
    #[inline(always)]
    pub(crate) fn display_owner() -> *const crate::command::display::DisplayHost {
        &raw const reovim_ex_display_host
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

#[unsafe(no_mangle)]
pub static reovim_mapping_reader_host: MappingReaderHost = MappingReaderHost(0);

#[unsafe(no_mangle)]
pub static reovim_reader_host: ReaderHost = ReaderHost(0);

const HOST: *const BufferHost = &raw const reovim_input_buffer_host;
const MAP_HOST: *const MappingReaderHost = &raw const reovim_mapping_reader_host;

// All 59 non-static C entry points of `getchar.c`.

pub unsafe extern "C" fn get_recorded() -> *mut u8 {
    unsafe { reovim_get_recorded(HOST) }
}

pub unsafe extern "C" fn get_inserted() -> OptionString {
    unsafe { reovim_get_inserted(HOST) }
}

pub unsafe extern "C" fn stuff_empty() -> bool {
    unsafe { reovim_stuff_empty(HOST) }
}

pub unsafe extern "C" fn readbuf1_empty() -> bool {
    unsafe { reovim_readbuf1_empty(HOST) }
}

pub unsafe extern "C" fn typeahead_noflush(c: i32) {
    unsafe { reovim_typeahead_noflush(c, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn flush_buffers(flush_typeahead: i32) {
    unsafe { reovim_flush_buffers(flush_typeahead, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn beep_flush() {
    unsafe { reovim_beep_flush(MAP_HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ResetRedobuff() {
    unsafe { reovim_ResetRedobuff(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn CancelRedo() {
    unsafe { reovim_CancelRedo(HOST) }
}

pub unsafe extern "C" fn saveRedobuff(save_redo: *mut SavedRedo) {
    unsafe { reovim_saveRedobuff(save_redo, HOST) }
}

pub unsafe extern "C" fn restoreRedobuff(save_redo: *mut SavedRedo) {
    unsafe { reovim_restoreRedobuff(save_redo, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn AppendToRedobuff(text: *const u8) {
    unsafe { reovim_AppendToRedobuff(text, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn AppendToRedobuffLit(text: *const u8, len: i32) {
    unsafe { reovim_AppendToRedobuffLit(text, len, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn AppendToRedobuffSpec(text: *const u8) {
    unsafe { reovim_AppendToRedobuffSpec(text, HOST) }
}

pub unsafe extern "C" fn AppendCharToRedobuff(c: i32) {
    unsafe { reovim_AppendCharToRedobuff(c, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn AppendNumberToRedobuff(n: i32) {
    unsafe { reovim_AppendNumberToRedobuff(n, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn stuffReadbuff(text: *const u8) {
    unsafe { reovim_stuffReadbuff(text, HOST) }
}

pub unsafe extern "C" fn stuffRedoReadbuff(text: *const u8) {
    unsafe { reovim_stuffRedoReadbuff(text, HOST) }
}

pub unsafe extern "C" fn stuffReadbuffLen(text: *const u8, len: isize) {
    unsafe { reovim_stuffReadbuffLen(text, len, HOST) }
}

pub unsafe extern "C" fn stuffReadbuffSpec(text: *const u8) {
    unsafe { reovim_stuffReadbuffSpec(text, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn stuffcharReadbuff(c: i32) {
    unsafe { reovim_stuffcharReadbuff(c, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn stuffnumReadbuff(n: i32) {
    unsafe { reovim_stuffnumReadbuff(n, HOST) }
}

pub unsafe extern "C" fn stuffescaped(arg: *const u8, literally: bool) {
    unsafe { reovim_stuffescaped(arg, literally, HOST) }
}

pub unsafe extern "C" fn start_redo(count: i32, old_redo: bool) -> i32 {
    unsafe { reovim_start_redo(count, old_redo, HOST) }
}

pub unsafe extern "C" fn start_redo_ins() -> i32 {
    unsafe { reovim_start_redo_ins(HOST) }
}

pub unsafe extern "C" fn stop_redo_ins() {
    unsafe { reovim_stop_redo_ins(HOST) }
}

pub unsafe extern "C" fn noremap_keys() -> bool {
    unsafe { reovim_noremap_keys(HOST) }
}

pub unsafe extern "C" fn ins_typebuf(
    str_ptr: *mut u8,
    noremap: i32,
    offset: i32,
    nottyped: bool,
    silent: bool,
) -> i32 {
    unsafe { reovim_ins_typebuf(str_ptr, noremap, offset, nottyped, silent, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_char_typebuf(c: i32, modifiers: i32, on_key_ignore: bool) -> i32 {
    unsafe { reovim_ins_char_typebuf(c, modifiers, on_key_ignore, HOST) }
}

pub unsafe extern "C" fn typebuf_changed(tb_change_cnt: i32) -> bool {
    unsafe { reovim_typebuf_changed(tb_change_cnt, HOST) }
}

pub unsafe extern "C" fn typebuf_typed() -> i32 {
    unsafe { reovim_typebuf_typed(HOST) }
}

pub unsafe extern "C" fn typebuf_maplen() -> i32 {
    unsafe { reovim_typebuf_maplen(HOST) }
}

pub unsafe extern "C" fn del_typebuf(len: i32, offset: i32) {
    unsafe { reovim_del_typebuf(len, offset, HOST) }
}

pub unsafe extern "C" fn gotchars_ignore() {
    unsafe { reovim_gotchars_ignore(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ungetchars(len: i32) {
    unsafe { reovim_ungetchars(len, HOST) }
}

pub unsafe extern "C" fn may_sync_undo() {
    unsafe { reovim_may_sync_undo(HOST) }
}

pub unsafe extern "C" fn save_typeahead(tp: *mut SavedTypeahead) {
    unsafe { reovim_save_typeahead(tp, HOST) }
}

pub unsafe extern "C" fn restore_typeahead(tp: *mut SavedTypeahead) {
    unsafe { reovim_restore_typeahead(tp, HOST) }
}

pub unsafe extern "C" fn openscript(name: *mut u8, directly: bool) {
    unsafe { reovim_openscript(name, directly, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn open_scriptin(scriptin_name: *mut u8) -> bool {
    unsafe { reovim_open_scriptin(scriptin_name, HOST) }
}

pub unsafe extern "C" fn using_script() -> i32 {
    unsafe { reovim_using_script(MAP_HOST) }
}

pub unsafe extern "C" fn before_blocking() {
    unsafe { reovim_before_blocking(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn merge_modifiers(c_arg: i32, modifiers: *mut i32) -> i32 {
    unsafe { reovim_merge_modifiers(c_arg, modifiers, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vgetc() -> i32 {
    unsafe { reovim_vgetc(HOST) }
}

pub unsafe extern "C" fn safe_vgetc() -> i32 {
    unsafe { reovim_safe_vgetc(HOST) }
}

pub unsafe extern "C" fn plain_vgetc() -> i32 {
    unsafe { reovim_plain_vgetc(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vpeekc() -> i32 {
    unsafe { reovim_vpeekc(HOST) }
}

pub unsafe extern "C" fn vpeekc_any() -> i32 {
    unsafe { reovim_vpeekc_any(HOST) }
}

pub unsafe extern "C" fn char_avail() -> bool {
    unsafe { reovim_char_avail(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_getchar(
    argvars: *mut Value,
    rettv: *mut Value,
    fptr: HistoryFunctionData,
) {
    unsafe { reovim_f_getchar(argvars, rettv, fptr, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_getcharstr(
    argvars: *mut Value,
    rettv: *mut Value,
    fptr: HistoryFunctionData,
) {
    unsafe { reovim_f_getcharstr(argvars, rettv, fptr, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_getcharmod(
    argvars: *mut Value,
    rettv: *mut Value,
    fptr: HistoryFunctionData,
) {
    unsafe { reovim_f_getcharmod(argvars, rettv, fptr, HOST) }
}

pub unsafe extern "C" fn vungetc(c: i32) {
    unsafe { reovim_vungetc(c, HOST) }
}

pub unsafe extern "C" fn check_end_reg_executing(advance: bool) {
    unsafe { reovim_check_end_reg_executing(advance, HOST) }
}

pub unsafe extern "C" fn fix_input_buffer(buf: *mut u8, len: i32) -> i32 {
    unsafe { reovim_fix_input_buffer(buf, len, HOST) }
}

pub unsafe extern "C" fn getcmdkeycmd(
    promptc: i32,
    cookie: *mut c_void,
    indent: i32,
    do_concat: bool,
) -> *mut u8 {
    unsafe { reovim_getcmdkeycmd(promptc, cookie, indent, do_concat, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn map_execute_lua(may_repeat: bool, discard: bool) -> bool {
    unsafe { reovim_map_execute_lua(may_repeat, discard, HOST) }
}

pub unsafe extern "C" fn paste_store(channel_id: u64, state: i32, str_val: ApiString, crlf: bool) {
    unsafe { reovim_paste_store(channel_id, state, str_val, crlf, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn paste_repeat(count: i32) {
    unsafe { reovim_paste_repeat(count, HOST) }
}
