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
use crate::input::edit::retired::reovim_insert_ui_host;
use crate::input::mapping::retired::reovim_mapping_host;
use crate::input::os::retired::reovim_os_input_host;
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
static mut reovim_reader_previous_normal_key: i32 = 0;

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
        let fmt = ((*reovim_input_buffer_host.prompt).translate)(s(
            c"Cannot open for reading: \"%s\": %s\n",
        ));
        fprintf(stderr, fmt, name, uv_strerror(error));
    }
}

// SAFETY: host tables are immutable and their pointers name process-lifetime objects.
unsafe impl Sync for BufferHost {}
unsafe impl Sync for MappingReaderHost {}
unsafe impl Sync for ReaderHost {}

#[unsafe(no_mangle)]
pub static reovim_input_buffer_host: BufferHost = BufferHost {
    mouse: (&raw const reovim_mouse_host).cast::<MouseHost>(),
    prompt: &raw const crate::input::prompt::retired::reovim_prompt_input_host,
    input: &raw const reovim_input_host,
    state: &raw const reovim_state_host,
    keys: &raw const reovim_key_host,
    redo: &raw mut redobuff,
    old_redo: &raw mut old_redobuff,
    recorded: &raw mut recordbuff,
    read_one: &raw mut readbuf1,
    read_two: &raw mut readbuf2,
    blocked_redo: &raw mut block_redo,
    last_recorded: &raw mut last_recorded_len,
    restart_edit: ((&raw mut crate::startup::globals_retired::restart_edit).cast::<i32>())
        .cast_const(),
    redo_block: &raw mut reovim_redo_block,
    redo_pointer: &raw mut reovim_redo_pointer,
    command_silent: (&raw mut crate::startup::globals_retired::cmd_silent).cast::<bool>(),
    visual: (&raw mut crate::startup::globals_retired::VIsual).cast::<Position>(),
    current_window: ((&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>())
        .cast_const(),
    visual_active: (&raw mut crate::startup::globals_retired::VIsual_active).cast::<bool>(),
    visual_select: (&raw mut crate::startup::globals_retired::VIsual_select).cast::<bool>(),
    visual_reselect: (&raw mut crate::startup::globals_retired::VIsual_reselect).cast::<i32>(),
    redo_visual_busy: (&raw mut crate::startup::globals_retired::redo_VIsual_busy).cast::<bool>(),
    type_buffer: (&raw mut crate::startup::globals_retired::typebuf).cast::<TypeBuffer>(),
    initial_bytes: (&raw mut typebuf_init).cast(),
    initial_noremap: (&raw mut noremapbuf_init).cast(),
    filled: (&raw mut crate::startup::globals_retired::typebuf_was_filled).cast::<bool>(),
    key_noremap: (&raw mut KeyNoremap).cast_const(),
    key_typed: (&raw const crate::startup::globals_retired::KeyTyped).cast::<bool>(),
    on_key_ignore: &raw mut on_key_ignore_len,
    noflush_character: &raw mut typeahead_char,
    old_character: &raw mut old_char,
    old_modifiers: &raw mut old_mod_mask,
    old_stuffed: (&raw mut old_KeyStuffed).cast_const(),
    current_script: (&raw mut curscript).cast_const(),
    saved_typebuffers: (&raw mut saved_typebuf).cast(),
    complex_error: s(c"E74: Command too complex"),
    recording_state: &raw mut reovim_recording_state,
    recording_register: (&raw const crate::startup::globals_retired::reg_recording).cast::<i32>(),
    debug_message: (&raw mut crate::startup::globals_retired::debug_did_msg).cast::<bool>(),
    mapping_tick: (&raw mut crate::startup::globals_retired::maptick).cast::<i32>(),
    arrow_used: (&raw const crate::startup::globals_retired::arrow_used).cast::<bool>(),
    script_count: &raw mut reovim_script_count,
    script_output: (&raw const crate::startup::globals_retired::scriptout).cast::<*mut c_void>(),
    update_count: (&raw const crate::startup::globals_retired::p_uc).cast::<i64>(),
    fsync: (&raw const crate::startup::globals_retired::p_fs).cast::<i32>(),
    executing_register: (&raw mut crate::startup::globals_retired::reg_executing).cast::<i32>(),
    pending_register_end: (&raw mut crate::startup::globals_retired::pending_end_reg_executing)
        .cast::<bool>(),
    collect_allowed: ((&raw mut crate::startup::globals_retired::may_garbage_collect)
        .cast::<bool>())
    .cast_const(),
    disable_available: (&raw const crate::startup::globals_retired::test_disable_char_avail)
        .cast::<bool>(),
    no_mapping: (&raw mut crate::startup::globals_retired::no_mapping).cast::<i32>(),
    old_mouse_grid: &raw mut old_mouse_grid,
    old_mouse_row: &raw mut old_mouse_row,
    old_mouse_column: &raw mut old_mouse_col,
    mouse_grid: (&raw const crate::startup::globals_retired::mouse_grid).cast::<i32>(),
    mouse_row: (&raw const crate::startup::globals_retired::mouse_row).cast::<i32>(),
    mouse_column: (&raw const crate::startup::globals_retired::mouse_col).cast::<i32>(),
    modifiers: (&raw const crate::startup::globals_retired::mod_mask).cast::<i32>(),
    key_stuffed: (&raw const crate::startup::globals_retired::KeyStuffed).cast::<i32>(),
    ignored_keys: [-13821, -22777, -22776, -25853],
    reader: &raw const reovim_reader_host,
    completion: &raw const reovim_complete_host,
    ignore_script: (&raw const crate::startup::globals_retired::ignore_script).cast::<bool>(),
    script_files: (&raw mut scriptin).cast(),
    name_buffer: (&raw mut crate::startup::globals_retired::NameBuff).cast::<u8>(),
    nesting_error: s(c"E22: Scripts nested too deep"),
    message_scroll: (&raw mut crate::startup::globals_retired::msg_scroll).cast::<i32>(),
    command_keys: [-26877, -21245],
    command_errors: [
        s(c"E1255: <Cmd> mapping must end with <CR>"),
        s(c"E1136: <Cmd> mapping must end with <CR> before second <Cmd>"),
    ],
    no_reduce: (&raw mut no_reduce_keys).cast_const(),
    original_character: (&raw mut crate::startup::globals_retired::vgetc_char).cast::<i32>(),
    original_modifiers: (&raw mut crate::startup::globals_retired::vgetc_mod_mask).cast::<i32>(),
    show_commands: (&raw const crate::startup::globals_retired::p_sc).cast::<i32>(),
    message_silent: (&raw const crate::startup::globals_retired::msg_silent).cast::<i32>(),
    show_command_state: &raw mut reovim_showcmd_state,
    internal_call_mask: 9223372036854775808,
    paste_keys: [-21328, -17744, -22783],
    repeat_lua: (&raw mut crate::startup::globals_retired::repeat_luaref).cast::<i32>(),
    input_error_flags: [
        (&raw mut crate::startup::globals_retired::did_outofmem_msg).cast::<bool>(),
        (&raw mut crate::startup::globals_retired::did_swapwrite_msg).cast::<bool>(),
    ],
    want_collect: (&raw const crate::startup::globals_retired::want_garbage_collect).cast::<bool>(),
    last_get_recorded: &raw mut reovim_last_get_recorded,
    allow_keys: (&raw mut crate::startup::globals_retired::allow_keys).cast::<i32>(),
    modifier_flags: [8, 2, 4],
    key_aliases: [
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
    ],
    home_keys: [-16381, -16637, -12835, -22525, -26731],
    end_keys: [-15869, -16125, -14122, -22781, -14144],
    on_key_size: unsafe { &raw mut on_key_buf.size },
    on_key_bytes: unsafe { &raw mut on_key_buf.items },
    called_error: (&raw const crate::startup::globals_retired::called_emsg).cast::<i32>(),
    message_position: [
        ((&raw mut crate::startup::globals_retired::msg_row).cast::<i32>()).cast_const(),
        (&raw const crate::startup::globals_retired::msg_col).cast::<i32>(),
    ],
    mouse_variables: [51, 52, 53, 54],
    window_mouse_offsets: [112, 0],
    storage_lifecycle: (&raw const reovim_storage_lifecycle_host).cast::<StorageLifecycleHost>(),
    display_owner: &raw const reovim_ex_display_host,
    open_error_format: s(c"E484: Can't open file %s: %s"),
    invalid_number_format: s(c"E475: Invalid argument: %s"),
    invalid_cursor_format: s(c"E475: Invalid value for argument %s: %s"),
};

#[unsafe(no_mangle)]
pub static reovim_mapping_reader_host: MappingReaderHost = MappingReaderHost {
    buffers: &raw const reovim_input_buffer_host,
    mappings: &raw const reovim_mapping_host,
    no_zero_mapping: (&raw const crate::startup::globals_retired::no_zero_mapping).cast::<i32>(),
    paste: (&raw const crate::startup::globals_retired::p_paste).cast::<i32>(),
    language_remap: (&raw const crate::startup::globals_retired::p_lrm).cast::<i32>(),
    busy: (&raw mut crate::startup::globals_retired::vgetc_busy).cast::<i32>(),
    maximum_depth: (&raw const crate::startup::globals_retired::p_mmd).cast::<i64>(),
    collect: (&raw mut crate::startup::globals_retired::may_garbage_collect).cast::<bool>(),
    did_error: (&raw const crate::startup::globals_retired::did_emsg).cast::<i32>(),
    message_didout: (&raw mut crate::startup::globals_retired::msg_didout).cast::<bool>(),
    message_row: (&raw mut crate::startup::globals_retired::msg_row).cast::<i32>(),
    command_row: (&raw const crate::startup::globals_retired::cmdline_row).cast::<i32>(),
    error_silent: (&raw const crate::startup::globals_retired::emsg_silent).cast::<i32>(),
    recursive_error_text: s(c"E223: Recursive mapping"),
};

#[unsafe(no_mangle)]
pub static reovim_reader_host: ReaderHost = ReaderHost {
    mapping: &raw const reovim_mapping_reader_host,
    os: &raw const reovim_os_input_host,
    insert_ui: &raw const reovim_insert_ui_host,
    normal_busy: (&raw const crate::startup::globals_retired::ex_normal_busy).cast::<i32>(),
    was_empty: (&raw mut crate::startup::globals_retired::typebuf_was_empty).cast::<bool>(),
    autoindent: (&raw const crate::startup::globals_retired::did_ai).cast::<bool>(),
    mode_displayed: (&raw const crate::startup::globals_retired::mode_displayed).cast::<bool>(),
    timeout: (&raw const crate::startup::globals_retired::p_timeout).cast::<i32>(),
    terminal_timeout: (&raw const crate::startup::globals_retired::p_ttimeout).cast::<i32>(),
    timeout_length: (&raw const crate::startup::globals_retired::p_tm).cast::<i64>(),
    terminal_timeout_length: (&raw const crate::startup::globals_retired::p_ttm).cast::<i64>(),
    command_window: (&raw const crate::startup::globals_retired::cmdwin_type).cast::<i32>(),
    previous_normal_key: &raw mut reovim_reader_previous_normal_key,
    pending_exmode: (&raw const crate::startup::globals_retired::pending_exmode_active)
        .cast::<bool>(),
    exmode: (&raw mut crate::startup::globals_retired::exmode_active).cast::<bool>(),
    lazy_redraw: (&raw const crate::startup::globals_retired::p_lz).cast::<i32>(),
    command_star: (&raw const crate::startup::globals_retired::cmdline_star).cast::<i32>(),
    show_mode: (&raw const crate::startup::globals_retired::p_smd).cast::<i32>(),
    redraw_command: (&raw mut crate::startup::globals_retired::redraw_cmdline).cast::<bool>(),
};

const HOST: *const BufferHost = &raw const reovim_input_buffer_host;
const MAP_HOST: *const MappingReaderHost = &raw const reovim_mapping_reader_host;

// All 59 non-static C entry points of `getchar.c`.

pub unsafe extern "C" fn get_recorded() -> *mut u8 {
    unsafe { reovim_get_recorded(HOST) }
}

pub unsafe extern "C" fn get_inserted() -> OptionString {
    unsafe { reovim_get_inserted(HOST) }
}

#[unsafe(no_mangle)]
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

#[unsafe(no_mangle)]
pub unsafe extern "C" fn saveRedobuff(save_redo: *mut SavedRedo) {
    unsafe { reovim_saveRedobuff(save_redo, HOST) }
}

#[unsafe(no_mangle)]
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

#[unsafe(no_mangle)]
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

#[unsafe(no_mangle)]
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

#[unsafe(no_mangle)]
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

#[unsafe(no_mangle)]
pub unsafe extern "C" fn typebuf_typed() -> i32 {
    unsafe { reovim_typebuf_typed(HOST) }
}

#[unsafe(no_mangle)]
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

#[unsafe(no_mangle)]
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

#[unsafe(no_mangle)]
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

#[unsafe(no_mangle)]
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

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vungetc(c: i32) {
    unsafe { reovim_vungetc(c, HOST) }
}

pub unsafe extern "C" fn check_end_reg_executing(advance: bool) {
    unsafe { reovim_check_end_reg_executing(advance, HOST) }
}

pub unsafe extern "C" fn fix_input_buffer(buf: *mut u8, len: i32) -> i32 {
    unsafe { reovim_fix_input_buffer(buf, len, HOST) }
}

#[unsafe(no_mangle)]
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
