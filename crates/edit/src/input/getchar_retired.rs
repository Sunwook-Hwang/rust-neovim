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
    input::HistoryFunctionData,
    value::{Value, mbyte::Position},
};
use core::{
    cell::{RefCell, UnsafeCell},
    ffi::{CStr, c_void},
    mem::{size_of, take},
    ptr,
};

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

/// Safe Rust keystroke accumulator for `vim.on_key` (`on_key_buf`), replacing
/// the manual `xmalloc`/`xrealloc`/`xfree` + `kv_roundup32` C dynamic array.
struct OnKeyBuffer {
    buf: Vec<u8>,
}

impl OnKeyBuffer {
    const fn new() -> Self {
        Self { buf: Vec::new() }
    }

    fn append(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        if self.buf.capacity() == 0 {
            self.buf.reserve(ON_KEY_INIT_CAP);
        }
        self.buf.extend_from_slice(bytes);
    }

    fn pop_tail(&mut self, count: usize) {
        if self.buf.len() >= count {
            self.buf.truncate(self.buf.len() - count);
        }
    }

    fn take_cstr(&mut self) -> Vec<u8> {
        self.buf.push(0);
        take(&mut self.buf)
    }

    fn reset_with(&mut self, mut used: Vec<u8>) {
        self.buf.clear();
        if used.capacity() <= ON_KEY_INIT_CAP {
            used.clear();
            self.buf = used;
        } else if self.buf.capacity() > ON_KEY_INIT_CAP {
            self.buf = Vec::new();
        }
    }
}

/// Safe Rust state for the single-character `vungetc` pushback slot
/// (`old_char`, `old_mod_mask`, `old_mouse_grid`, `old_mouse_row`, `old_mouse_col`, `old_KeyStuffed`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct UngetKeyState {
    pub(crate) character: i32,
    pub(crate) mod_mask: i32,
    pub(crate) mouse_grid: i32,
    pub(crate) mouse_row: i32,
    pub(crate) mouse_col: i32,
    pub(crate) stuffed: bool,
}

impl UngetKeyState {
    const fn new() -> Self {
        Self {
            character: -1,
            mod_mask: 0,
            mouse_grid: 0,
            mouse_row: 0,
            mouse_col: 0,
            stuffed: false,
        }
    }

    pub(crate) fn can_get(&self, readbufs_empty: bool) -> bool {
        self.character != -1 && (self.stuffed || readbufs_empty)
    }

    pub(crate) fn peek(&self, readbufs_empty: bool) -> Option<i32> {
        self.can_get(readbufs_empty).then_some(self.character)
    }

    pub(crate) fn save(
        &mut self,
        character: i32,
        mod_mask: i32,
        mouse_grid: i32,
        mouse_row: i32,
        mouse_col: i32,
        stuffed: bool,
    ) {
        self.character = character;
        self.mod_mask = mod_mask;
        self.mouse_grid = mouse_grid;
        self.mouse_row = mouse_row;
        self.mouse_col = mouse_col;
        self.stuffed = stuffed;
    }

    pub(crate) fn take(&mut self) -> (i32, i32, i32, i32, i32) {
        let ch = self.character;
        self.character = -1;
        (
            ch,
            self.mod_mask,
            self.mouse_grid,
            self.mouse_row,
            self.mouse_col,
        )
    }

    pub(crate) fn save_typeahead(&mut self) -> (i32, i32) {
        let pair = (self.character, self.mod_mask);
        self.character = -1;
        pair
    }

    pub(crate) fn restore_typeahead(&mut self, character: i32, mod_mask: i32) {
        self.character = character;
        self.mod_mask = mod_mask;
    }
}

/// Safe Rust runtime state for `getchar` / `input/buffer` / `input/reader`, replacing 18
/// `SyncCell` globals in `getchar_retired.rs`.
pub(crate) struct GetcharRuntimeState {
    pub(crate) curscript: i32,
    pub(crate) on_key_ignore_len: usize,
    pub(crate) typeahead_char: i32,
    pub(crate) block_redo: bool,
    pub(crate) key_noremap: i32,
    pub(crate) last_recorded_len: usize,
    pub(crate) last_get_recorded: usize,
    pub(crate) unget: UngetKeyState,
    pub(crate) no_reduce_keys: i32,
    pub(crate) script_count: i32,
    pub(crate) previous_normal_key: i32,
    pub(crate) recording: RecordingState,
    pub(crate) showcmd: RecordingState,
    pub(crate) redo_block: *mut Block,
    pub(crate) redo_pointer: *mut u8,
}

impl GetcharRuntimeState {
    const fn new() -> Self {
        Self {
            curscript: -1,
            on_key_ignore_len: 0,
            typeahead_char: 0,
            block_redo: false,
            key_noremap: 0,
            last_recorded_len: 0,
            last_get_recorded: 0,
            unget: UngetKeyState::new(),
            no_reduce_keys: 0,
            script_count: 0,
            previous_normal_key: 0,
            recording: EMPTY_RECORDING,
            showcmd: EMPTY_RECORDING,
            redo_block: ptr::null_mut(),
            redo_pointer: ptr::null_mut(),
        }
    }

    pub(crate) fn take_noflush(&mut self, advance: bool) -> i32 {
        let ch = self.typeahead_char;
        if ch != 0 && advance {
            self.typeahead_char = 0;
        }
        ch
    }

    pub(crate) fn bump_script_count(&mut self, update_count: i64) -> bool {
        if update_count <= 0 {
            return false;
        }
        self.script_count = self.script_count.wrapping_add(1);
        i64::from(self.script_count) >= update_count
    }

    pub(crate) fn consume_on_key_ignore(&mut self, len: usize) -> Option<usize> {
        if len > self.on_key_ignore_len {
            let skip = self.on_key_ignore_len;
            self.on_key_ignore_len = 0;
            Some(skip)
        } else {
            self.on_key_ignore_len -= len;
            None
        }
    }
}

std::thread_local! {
    static ON_KEY_BUF: RefCell<OnKeyBuffer> = const { RefCell::new(OnKeyBuffer::new()) };
    static GETCHAR_STATE: RefCell<GetcharRuntimeState> =
        const { RefCell::new(GetcharRuntimeState::new()) };
}

#[inline]
pub(crate) fn with_getchar_state<R>(f: impl FnOnce(&mut GetcharRuntimeState) -> R) -> R {
    GETCHAR_STATE.with(|cell| f(&mut cell.borrow_mut()))
}

/// Unwind-safe RAII guard for `no_reduce_keys`.
pub(crate) struct NoReduceGuard {
    active: bool,
}

impl NoReduceGuard {
    pub(crate) fn enter(disable_simplify: bool) -> Self {
        if disable_simplify {
            with_getchar_state(|s| s.no_reduce_keys += 1);
        }
        Self {
            active: disable_simplify,
        }
    }
}

impl Drop for NoReduceGuard {
    fn drop(&mut self) {
        if self.active {
            with_getchar_state(|s| s.no_reduce_keys -= 1);
        }
    }
}

pub(super) fn on_key_append(bytes: &[u8]) {
    ON_KEY_BUF.with_borrow_mut(|b| b.append(bytes));
}

pub(super) fn on_key_pop_tail(count: usize) {
    ON_KEY_BUF.with_borrow_mut(|b| b.pop_tail(count));
}

pub(super) fn on_key_take_cstr() -> Vec<u8> {
    ON_KEY_BUF.with_borrow_mut(OnKeyBuffer::take_cstr)
}

pub(super) fn on_key_reset_with(used: Vec<u8>) {
    ON_KEY_BUF.with_borrow_mut(|b| b.reset_with(used));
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

// Thread-local input/redo/script buffer storage replacing all 9 `SyncCell`s in
// `getchar_retired.rs` (0 `SyncCell`s remaining in `getchar_retired.rs`).
thread_local! {
    static SCRIPTIN: UnsafeCell<[FileDescriptor; NSCRIPT]> =
        const { UnsafeCell::new([FileDescriptor([0; FILE_DESCRIPTOR_SIZE]); NSCRIPT]) };
    static REDOBUFF: UnsafeCell<Buffer> = const { UnsafeCell::new(EMPTY_BUFFER) };
    static OLD_REDOBUFF: UnsafeCell<Buffer> = const { UnsafeCell::new(EMPTY_BUFFER) };
    static RECORDBUFF: UnsafeCell<Buffer> = const { UnsafeCell::new(EMPTY_BUFFER) };
    static READBUF1: UnsafeCell<Buffer> = const { UnsafeCell::new(EMPTY_BUFFER) };
    static READBUF2: UnsafeCell<Buffer> = const { UnsafeCell::new(EMPTY_BUFFER) };
    static TYPEBUF_INIT: UnsafeCell<[u8; TYPELEN_INIT]> = const { UnsafeCell::new([0; TYPELEN_INIT]) };
    static NOREMAPBUF_INIT: UnsafeCell<[u8; TYPELEN_INIT]> =
        const { UnsafeCell::new([0; TYPELEN_INIT]) };
    static SAVED_TYPEBUF: UnsafeCell<[TypeBuffer; NSCRIPT]> =
        const { UnsafeCell::new([EMPTY_TYPE_BUFFER; NSCRIPT]) };
}

pub(super) unsafe fn reovim_script_stdin_error(name: *const u8, error: i32) {
    // SAFETY: Caller passes a valid NUL-terminated path `name` and libuv error code.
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
        REDOBUFF.with(UnsafeCell::get)
    }
    #[inline(always)]
    pub(crate) fn old_redo() -> *mut Buffer {
        OLD_REDOBUFF.with(UnsafeCell::get)
    }
    #[inline(always)]
    pub(crate) fn recorded() -> *mut Buffer {
        RECORDBUFF.with(UnsafeCell::get)
    }
    #[inline(always)]
    pub(crate) fn read_one() -> *mut Buffer {
        READBUF1.with(UnsafeCell::get)
    }
    #[inline(always)]
    pub(crate) fn read_two() -> *mut Buffer {
        READBUF2.with(UnsafeCell::get)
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
    pub fn type_buffer() -> *mut TypeBuffer {
        crate::startup::globals_retired::typebuf
            .get()
            .cast::<TypeBuffer>()
    }
    #[inline(always)]
    pub(crate) fn initial_bytes() -> *mut u8 {
        TYPEBUF_INIT.with(|cell| cell.get().cast())
    }
    #[inline(always)]
    pub(crate) fn initial_noremap() -> *mut u8 {
        NOREMAPBUF_INIT.with(|cell| cell.get().cast())
    }
    #[inline(always)]
    pub fn filled() -> *mut bool {
        crate::startup::globals_retired::typebuf_was_filled
            .get()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn key_typed() -> *const bool {
        crate::startup::globals_retired::KeyTyped
            .get()
            .cast_const()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn saved_typebuffers() -> *mut TypeBuffer {
        SAVED_TYPEBUF.with(|cell| cell.get().cast())
    }
    #[inline(always)]
    pub(crate) fn complex_error() -> *const u8 {
        s(c"E74: Command too complex")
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
    pub(crate) fn ignored_keys() -> [i32; 4] {
        [-13821, -22777, -22776, -25853]
    }
    #[inline(always)]
    pub(crate) fn script_files() -> *mut c_void {
        SCRIPTIN.with(|cell| cell.get().cast())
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
    pub(crate) fn show_commands() -> *const i32 {
        crate::startup::globals_retired::p_sc
            .get()
            .cast_const()
            .cast::<i32>()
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
    pub(crate) fn input_error_flags() -> [*mut bool; 1] {
        [crate::startup::globals_retired::did_swapwrite_msg
            .get()
            .cast::<bool>()]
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
    pub(crate) fn message_row() -> *const i32 {
        crate::startup::globals_retired::msg_row
            .get()
            .cast_const()
            .cast::<i32>()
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

#[cfg(test)]
mod on_key_buffer_tests {
    use super::{ON_KEY_INIT_CAP, OnKeyBuffer};

    #[test]
    fn on_key_buffer_append_pop_tail_take_cstr_and_reset() {
        let mut buf = OnKeyBuffer::new();
        buf.append(b"");
        assert_eq!(buf.buf.len(), 0);
        buf.append(b"abc");
        buf.append(b"de");
        buf.pop_tail(2);
        assert_eq!(&buf.buf, b"abc");
        // Popping more than current length is a no-op (matches original guard).
        buf.pop_tail(10);
        assert_eq!(&buf.buf, b"abc");

        let cstr = buf.take_cstr();
        assert_eq!(&cstr, b"abc\0");
        assert!(buf.buf.is_empty());

        // Reentrant append during callback is cleared by reset_with.
        buf.append(b"stale");
        buf.reset_with(cstr);
        assert!(buf.buf.is_empty());
        assert!(buf.buf.capacity() <= ON_KEY_INIT_CAP);

        // Oversized buffer is dropped on reset rather than retained.
        let mut big = OnKeyBuffer::new();
        big.append(&[b'x'; ON_KEY_INIT_CAP * 2]);
        let big_cstr = big.take_cstr();
        assert!(big_cstr.capacity() > ON_KEY_INIT_CAP);
        big.reset_with(big_cstr);
        assert_eq!(big.buf.capacity(), 0);
    }

    #[test]
    fn getchar_runtime_state_unget_and_no_reduce_guard_unwind() {
        use super::{GetcharRuntimeState, NoReduceGuard, UngetKeyState, with_getchar_state};

        let mut u = UngetKeyState::new();
        assert!(!u.can_get(true));
        assert_eq!(u.peek(true), None);

        u.save(b'x' as i32, 4, 1, 2, 3, false);
        assert!(!u.can_get(false));
        assert!(u.can_get(true));
        assert_eq!(u.peek(true), Some(b'x' as i32));
        assert_eq!(u.take(), (b'x' as i32, 4, 1, 2, 3));
        assert!(!u.can_get(true));

        u.save(b'y' as i32, 8, 0, 0, 0, true);
        assert!(u.can_get(false));
        assert_eq!(u.save_typeahead(), (b'y' as i32, 8));
        assert_eq!(u.character, -1);
        u.restore_typeahead(b'z' as i32, 2);
        assert_eq!((u.character, u.mod_mask), (b'z' as i32, 2));

        let mut st = GetcharRuntimeState::new();
        st.typeahead_char = b'q' as i32;
        assert_eq!(st.take_noflush(false), b'q' as i32);
        assert_eq!(st.take_noflush(true), b'q' as i32);
        assert_eq!(st.take_noflush(true), 0);

        st.on_key_ignore_len = 5;
        assert_eq!(st.consume_on_key_ignore(3), None);
        assert_eq!(st.on_key_ignore_len, 2);
        assert_eq!(st.consume_on_key_ignore(4), Some(2));
        assert_eq!(st.on_key_ignore_len, 0);

        assert!(!st.bump_script_count(0));
        assert!(!st.bump_script_count(2));
        assert!(st.bump_script_count(2));
        assert!(st.redo_block.is_null());
        assert!(st.redo_pointer.is_null());

        let _ = std::panic::catch_unwind(|| {
            let _guard = NoReduceGuard::enter(true);
            assert_eq!(with_getchar_state(|s| s.no_reduce_keys), 1);
            panic!("simulated getchar panic");
        });
        assert_eq!(with_getchar_state(|s| s.no_reduce_keys), 0);
    }

    #[test]
    fn getchar_buffer_slots_are_disjoint_and_stable() {
        let ptrs = [
            super::buffer_hf::redo() as usize,
            super::buffer_hf::old_redo() as usize,
            super::buffer_hf::recorded() as usize,
            super::buffer_hf::read_one() as usize,
            super::buffer_hf::read_two() as usize,
            super::buffer_hf::initial_bytes() as usize,
            super::buffer_hf::initial_noremap() as usize,
            super::buffer_hf::saved_typebuffers() as usize,
            super::buffer_hf::script_files() as usize,
        ];
        for (i, &p) in ptrs.iter().enumerate() {
            assert_ne!(p, 0);
            for &q in &ptrs[i + 1..] {
                assert_ne!(p, q);
            }
        }
        assert_eq!(super::buffer_hf::redo() as usize, ptrs[0]);
        assert_eq!(super::buffer_hf::script_files() as usize, ptrs[8]);
    }
}
