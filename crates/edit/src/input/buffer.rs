//! Stuff, redo and typeahead buffers keep native allocation and byte protocols.
// Native callbacks can change the interrupt flag through raw host pointers.
#![allow(clippy::while_immutable_condition, unused_variables)]
use super::state::reovim_state_no_longer_safe;
use crate::options::OptionString;
use crate::runtime_rs::uv::error::UvError;
pub use crate::value::abi_types::{
    InputBlock as Block, InputBuffer as Buffer, OperatorArguments, SavedRedo, SavedTypeahead,
    TypeBuffer,
};
use crate::value::mbyte::Position;
use core::cell::{Cell, RefCell};
use core::ffi::{CStr, c_void};
use core::ptr;
use reovim_state::typed_refs::win;
pub const WINDOW_CURSOR: usize = 136;
pub(crate) const INITIAL_LENGTH: i32 = 265;
pub(crate) const MAX_MAPPING: i32 = 50;
pub(crate) const MAXIMUM_SCRIPTS: i32 = 15;
pub(crate) const SCRIPT_FILE_STRIDE: usize = 48;
pub(crate) const NAME_CAPACITY: i32 = 4096;
pub(crate) const READ_ONLY: i32 = 1;
pub(crate) const NONBLOCKING: i32 = 128;
pub use retired::buffer_hf;
pub(crate) mod host {
    use super::*;

    /// Private wrapper for read-only scalar globals owned by `buffer_hf`/`state_hf`.
    #[derive(Clone, Copy)]
    pub(super) struct ConstGlobal<T: Copy>(*const T);

    impl<T: Copy> ConstGlobal<T> {
        #[inline(always)]
        pub(super) fn get(self) -> T {
            // SAFETY: `ConstGlobal` is private to `buffer::host` and only built from live globals.
            unsafe { *self.0 }
        }
    }

    /// Private wrapper for mutable thread-local / main-thread globals owned by `buffer_hf`/`state_hf`.
    #[derive(Clone, Copy)]
    pub(super) struct MutGlobal<T>(*mut T);

    impl<T> MutGlobal<T> {
        #[inline]
        pub(super) fn with<R>(self, f: impl FnOnce(&mut T) -> R) -> R {
            // SAFETY: `MutGlobal` is private to `buffer::host` and only built from live
            // main-thread / thread-local slots; callers never nest borrows of the same slot.
            f(unsafe { &mut *self.0 })
        }
    }

    impl<T: Copy> MutGlobal<T> {
        #[inline(always)]
        pub(super) fn get(self) -> T {
            self.with(|v| *v)
        }

        #[inline(always)]
        pub(super) fn set(self, value: T) {
            self.with(|v| *v = value);
        }
    }

    impl MutGlobal<i32> {
        #[inline(always)]
        pub(super) fn add(self, delta: i32) {
            self.with(|v| *v += delta);
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub(super) enum BufferSlot {
        Redo,
        OldRedo,
        Recorded,
        ReadOne,
        ReadTwo,
    }

    impl BufferSlot {
        #[inline(always)]
        pub(super) fn ptr(self) -> *mut Buffer {
            match self {
                Self::Redo => buffer_hf::redo(),
                Self::OldRedo => buffer_hf::old_redo(),
                Self::Recorded => buffer_hf::recorded(),
                Self::ReadOne => buffer_hf::read_one(),
                Self::ReadTwo => buffer_hf::read_two(),
            }
        }

        #[inline]
        pub(super) fn with<R>(self, f: impl FnOnce(&mut Buffer) -> R) -> R {
            MutGlobal(self.ptr()).with(f)
        }

        #[inline(always)]
        pub(super) fn get(self) -> Buffer {
            MutGlobal(self.ptr()).get()
        }

        #[inline(always)]
        pub(super) fn set(self, value: Buffer) {
            MutGlobal(self.ptr()).set(value);
        }
    }

    #[inline(always)]
    pub(super) fn typebuf() -> MutGlobal<TypeBuffer> {
        MutGlobal(buffer_hf::type_buffer())
    }

    #[inline(always)]
    pub(super) fn saved_typebufs() -> MutGlobal<[TypeBuffer; MAXIMUM_SCRIPTS as usize]> {
        MutGlobal(buffer_hf::saved_typebuffers().cast())
    }

    #[inline(always)]
    pub(super) fn filled() -> MutGlobal<bool> {
        MutGlobal(buffer_hf::filled())
    }

    #[inline(always)]
    pub(super) fn no_mapping() -> MutGlobal<i32> {
        MutGlobal(buffer_hf::no_mapping())
    }

    #[inline(always)]
    pub(super) fn allow_keys() -> MutGlobal<i32> {
        MutGlobal(buffer_hf::allow_keys())
    }

    #[inline(always)]
    pub(super) fn repeat_lua() -> MutGlobal<i32> {
        MutGlobal(buffer_hf::repeat_lua())
    }

    #[inline(always)]
    pub(super) fn visual() -> MutGlobal<Position> {
        MutGlobal(buffer_hf::visual())
    }

    #[inline(always)]
    pub(super) fn visual_active() -> MutGlobal<bool> {
        MutGlobal(buffer_hf::visual_active())
    }

    #[inline(always)]
    pub(super) fn visual_select() -> MutGlobal<bool> {
        MutGlobal(buffer_hf::visual_select())
    }

    #[inline(always)]
    pub(super) fn mode() -> MutGlobal<i32> {
        MutGlobal(crate::input::state::state_hf::mode().cast_mut())
    }

    #[inline(always)]
    pub(super) fn interrupted() -> MutGlobal<bool> {
        MutGlobal(crate::input::state::state_hf::interrupted().cast_mut())
    }

    #[inline(always)]
    pub(super) fn finish_operation() -> MutGlobal<bool> {
        MutGlobal(crate::input::state::state_hf::finish_operation().cast_mut())
    }

    #[inline(always)]
    pub(super) fn did_swapwrite_msg() -> MutGlobal<bool> {
        MutGlobal(buffer_hf::input_error_flags()[0])
    }

    #[inline(always)]
    pub(super) fn key_typed() -> ConstGlobal<bool> {
        ConstGlobal(buffer_hf::key_typed())
    }

    #[inline(always)]
    pub(super) fn disable_available() -> ConstGlobal<bool> {
        ConstGlobal(buffer_hf::disable_available())
    }

    #[inline(always)]
    pub(super) fn show_commands() -> ConstGlobal<i32> {
        ConstGlobal(buffer_hf::show_commands())
    }

    #[inline(always)]
    pub(super) fn message_row() -> ConstGlobal<i32> {
        ConstGlobal(buffer_hf::message_row())
    }

    #[inline(always)]
    pub(super) fn script_output() -> ConstGlobal<*mut c_void> {
        ConstGlobal(buffer_hf::script_output())
    }

    #[inline(always)]
    pub(super) fn update_count() -> ConstGlobal<i64> {
        ConstGlobal(buffer_hf::update_count())
    }

    #[inline(always)]
    pub(super) fn fsync() -> ConstGlobal<i32> {
        ConstGlobal(buffer_hf::fsync())
    }

    #[inline(always)]
    pub(super) fn events() -> ConstGlobal<*mut c_void> {
        ConstGlobal(crate::input::state::state_hf::events())
    }

    /// Format a signed 32-bit integer into a NUL-terminated byte buffer, returning the byte count
    /// written (excluding the trailing NUL).
    #[inline]
    pub(crate) fn format_number_buf(out: &mut [u8], number: i32) -> usize {
        use core::fmt::Write;
        struct Buf<'a>(&'a mut [u8], usize);
        impl Write for Buf<'_> {
            fn write_str(&mut self, s: &str) -> core::fmt::Result {
                let bytes = s.as_bytes();
                let avail = self.0.len().saturating_sub(self.1).saturating_sub(1);
                let n = bytes.len().min(avail);
                self.0[self.1..self.1 + n].copy_from_slice(&bytes[..n]);
                self.1 += n;
                Ok(())
            }
        }
        if out.is_empty() {
            return 0;
        }
        let mut buf = Buf(out, 0);
        let _ = write!(buf, "{number}");
        let len = buf.1;
        out[len] = 0;
        len
    }
    pub(crate) use crate::environment::expand::reovim_expand_env as expand_environment;
    #[inline]
    pub(crate) fn open_file(fp: *mut c_void, fname: &CStr, flags: i32, mode: i32) -> i32 {
        // SAFETY: `fp` is a valid `FileDescriptor` slot from `script_files`/`script_file` and `fname` is NUL-terminated.
        unsafe {
            crate::filesystem::buffered::entry_file_open(
                fp.cast(),
                fname.as_ptr().cast(),
                flags,
                mode,
            )
        }
    }
    #[inline]
    pub(crate) fn close_file(fp: *mut c_void) {
        // SAFETY: `fp` is an open `FileDescriptor` slot from `script_file()`.
        unsafe {
            crate::filesystem::buffered::entry_file_close(fp.cast(), false);
        }
    }
    #[inline]
    pub(crate) fn read_script_byte(fp: *mut c_void) -> (isize, u8) {
        let mut byte = 0u8;
        // SAFETY: `fp` is a live open `FileDescriptor` slot from `script_file()`.
        let read = unsafe { crate::filesystem::buffered::entry_file_read(fp.cast(), &mut byte, 1) };
        (read, byte)
    }
    pub(crate) use crate::value::normal_mode::showcmd::reovim_add_to_showcmd as show_character;
    #[inline]
    pub(crate) fn paste_lines(bytes: &mut [u8], count: i32) {
        let text = crate::decoration::ApiString {
            data: if bytes.is_empty() {
                ptr::null_mut()
            } else {
                bytes.as_mut_ptr()
            },
            size: bytes.len(),
        };
        let mut arena = crate::script::api_object::UiArena {
            current_block: ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let mut error = crate::decoration::ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        // SAFETY: `text`, `arena`, and `error` are valid stack-owned structs on the main thread;
        // `cmdline_arena_finish`/`cmdline_arena_free` release any blocks allocated by the paste API.
        unsafe {
            for _ in 0..count {
                crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_buffer_paste(
                    text,
                    (&raw mut arena).cast(),
                    &mut error,
                );
                if error.kind != -1 {
                    break;
                }
            }
            clear_error(&mut error);
            let memory = crate::options::host::cmdline_arena_finish(&mut arena);
            crate::options::host::cmdline_arena_free(memory);
        }
    }
    pub(crate) use crate::storage::memline::lifecycle::reovim_storage_sync_all as file_sync;
    pub(crate) use crate::storage::undo::reovim_undo_sync as undo_sync;
    pub(crate) use crate::value::expression::evaluator::gc::collect;
    #[inline]
    pub(crate) fn open_error(name: &CStr, error: i32) {
        format_error_pair(
            buffer_hf::open_error_format(),
            name.as_ptr().cast(),
            UvError(error).message_ptr(),
        );
    }
    pub(crate) use crate::command::display::reovim_update_topline_cursor as update_topline;
    #[inline]
    pub(crate) fn invalid_number_option() {
        crate::input::argument_error(c"E475: Invalid argument: %s", c"number");
    }
    #[inline]
    pub(crate) fn invalid_cursor_option(value: &CStr) {
        format_error_pair(
            buffer_hf::invalid_cursor_format(),
            c"cursor".as_ptr().cast(),
            value.as_ptr().cast(),
        );
    }

    pub(crate) use crate::message::reovim_internal_error as internal_error;
    #[inline]
    pub(crate) fn error(text: &CStr) -> bool {
        // SAFETY: `text` is NUL-terminated and message translation/output globals are live.
        unsafe {
            crate::message::reovim_emsg((crate::input::prompt::prompt_hf::translate)(
                text.as_ptr().cast(),
            ))
        }
    }
    pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor as set_cursor;
    #[inline]
    pub(crate) fn call_lua_and_report(reference: i32) {
        let mut error = crate::decoration::ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        // SAFETY: Single-threaded editor runtime; `error` is a valid stack `ApiError` and
        // `error.message` (when `error.kind != -1`) is a NUL-terminated C string.
        unsafe {
            crate::upcalls::reovim_lua_call_ref(
                reference,
                ptr::null(),
                crate::decoration::ApiArray {
                    size: 0,
                    capacity: 0,
                    items: ptr::null_mut(),
                },
                1,
                ptr::null_mut(),
                &mut error,
            );
            if error.kind != -1 {
                report_lua_error(CStr::from_ptr(error.message.cast()));
                clear_error(&mut error);
            }
        }
    }
    pub(crate) use crate::decoration::clear_api_error as clear_error;
    pub(crate) use crate::input::mapping::host::report_lua_error;
    #[inline]
    pub(crate) fn read_input(
        bytes: Option<&mut [u8]>,
        wait: i32,
        change: i32,
        events: *mut c_void,
    ) -> i32 {
        let (ptr, len) = match bytes {
            Some(slice) => (slice.as_mut_ptr(), slice.len() as i32),
            None => (ptr::null_mut(), 0),
        };
        // SAFETY: `ptr` (when `Some`) is writable for `len` bytes and `events` is null or live.
        unsafe { super::super::os::reovim_input_get(ptr, len, wait, change, events) }
    }
    #[inline]
    pub(crate) fn on_key(character: i32, typed: &mut [u8]) -> bool {
        // SAFETY: `typed` is a NUL-terminated buffer on the main editor thread.
        unsafe { crate::upcalls::reovim_lua_execute_on_key(character, typed.as_mut_ptr()) }
    }
    pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_flush as flush_ui;
    pub(crate) use crate::value::control::reovim_value_check_optional_dict as check_dictionary_argument;
    #[inline]
    pub(crate) fn busy(busy: bool) {
        // SAFETY: Single-threaded editor runtime; UI busy upcalls are live.
        unsafe {
            if busy {
                crate::upcalls_l6_ui::reovim_upcall_l6u_busy_start();
            } else {
                crate::upcalls_l6_ui::reovim_upcall_l6u_busy_stop();
            }
        }
    }
    pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_goto as cursor;
    pub(crate) use crate::value::expression::evaluator::vars::reovim_vars_set_number as set_variable;
}

fn string_value(text: *const u8) -> crate::value::Value {
    crate::value::Value {
        kind: 2,
        lock: 0,
        data: crate::value::Payload {
            string: text.cast_mut(),
        },
    }
}
fn end_value() -> crate::value::Value {
    crate::value::Value {
        kind: 0,
        lock: 0,
        data: crate::value::Payload { number: 0 },
    }
}
fn format_error_pair(fmt: *const u8, arg1: *const u8, arg2: *const u8) {
    if crate::message::reovim_emsg_not_now() != 0 {
        return;
    }
    let mut args = [string_value(arg1), string_value(arg2), end_value()];
    // SAFETY: `fmt`, `arg1`, and `arg2` are NUL-terminated strings and `error_buffer()` has `IO_CAPACITY` bytes.
    unsafe {
        let fmt = (crate::input::prompt::prompt_hf::translate)(fmt);
        crate::format::output::reovim_vsnprintf_typval(
            crate::message::host::error_buffer(),
            crate::input::IO_CAPACITY,
            fmt,
            ptr::null_mut(),
            args.as_mut_ptr(),
        );
        crate::message::reovim_semsg();
    }
}
use crate::ffi::libc_ext::fputc;
macro_rules! export {
    (safe $name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $_h:ident, $body:block) => {
        #[allow(non_snake_case)]
        pub fn $name($($arg:$typ),*) -> $ret $body
    };
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $_h:ident, $body:block) => {
        /// # Safety
        /// Native buffers, ownership and arguments satisfy the original getchar contract.
        #[allow(non_snake_case)]
        pub unsafe fn $name($($arg:$typ),*) -> $ret {
            // SAFETY: Caller / single-threaded editor runtime upholds the getchar contract.
            unsafe { $body }
        }
    };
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

/// Safe Rust backing store for stuff, redo, and recorded input buffers.
#[derive(Clone, Default)]
struct SafeInputBuffer {
    data: Vec<u8>,
    insert_pos: usize,
    read_pos: usize,
}

impl SafeInputBuffer {
    fn is_empty(&self) -> bool {
        self.read_pos >= self.data.len()
    }

    fn unread_bytes(&self) -> &[u8] {
        if self.read_pos >= self.data.len() {
            &[]
        } else {
            &self.data[self.read_pos..]
        }
    }

    fn unread_cstr_bytes(&self) -> &[u8] {
        let bytes = self.unread_bytes();
        let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        &bytes[..len]
    }

    fn start_prepend(&mut self) {
        if self.read_pos > 0 {
            if self.read_pos >= self.data.len() {
                self.data.clear();
            } else {
                self.data.drain(..self.read_pos);
            }
            self.read_pos = 0;
        }
        self.insert_pos = 0;
    }

    fn append(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        if self.read_pos >= self.data.len() {
            self.data.clear();
            self.read_pos = 0;
            self.insert_pos = 0;
        } else if self.read_pos > 0 {
            self.data.drain(..self.read_pos);
            self.insert_pos = self.insert_pos.saturating_sub(self.read_pos);
            self.read_pos = 0;
        }
        if self.insert_pos == self.data.len() {
            self.data.extend_from_slice(bytes);
        } else {
            self.data
                .splice(self.insert_pos..self.insert_pos, bytes.iter().copied());
        }
        self.insert_pos += bytes.len();
    }

    fn delete_tail(&mut self, length: i32) {
        if length <= 0 {
            return;
        }
        let n = length as usize;
        let avail = self.insert_pos.saturating_sub(self.read_pos);
        if avail < n {
            return;
        }
        let end = self.insert_pos.min(self.data.len());
        let start = end.saturating_sub(n);
        self.data.drain(start..end);
        self.insert_pos = start;
        if self.read_pos >= self.data.len() {
            self.data.clear();
            self.read_pos = 0;
            self.insert_pos = 0;
        }
    }

    fn read_byte(&mut self, advance: bool) -> Option<u8> {
        let ch = *self.data.get(self.read_pos)?;
        if advance {
            self.read_pos += 1;
            if self.read_pos >= self.data.len() {
                self.data.clear();
                self.read_pos = 0;
                self.insert_pos = 0;
            }
        }
        Some(ch)
    }
}

/// Safe Rust slot table mapping `InputBuffer.index` (1-based; `0` = empty) to `SafeInputBuffer`.
#[derive(Default)]
struct BufferPool {
    slots: Vec<Option<SafeInputBuffer>>,
    free_ids: Vec<usize>,
}

impl BufferPool {
    const fn new() -> Self {
        Self {
            slots: Vec::new(),
            free_ids: Vec::new(),
        }
    }

    fn get(&self, id: usize) -> Option<&SafeInputBuffer> {
        id.checked_sub(1)
            .and_then(|idx| self.slots.get(idx)?.as_ref())
    }

    fn get_mut(&mut self, id: usize) -> Option<&mut SafeInputBuffer> {
        id.checked_sub(1)
            .and_then(|idx| self.slots.get_mut(idx)?.as_mut())
    }

    fn insert(&mut self, buf: SafeInputBuffer) -> usize {
        if let Some(idx) = self.free_ids.pop() {
            self.slots[idx] = Some(buf);
            idx + 1
        } else {
            self.slots.push(Some(buf));
            self.slots.len()
        }
    }

    fn ensure_mut(&mut self, id: &mut usize) -> &mut SafeInputBuffer {
        if *id == 0 || self.get(*id).is_none() {
            *id = self.insert(SafeInputBuffer::default());
        }
        self.get_mut(*id).expect("freshly inserted buffer slot")
    }

    fn release(&mut self, id: usize) {
        if let Some(idx) = id.checked_sub(1)
            && let Some(slot) = self.slots.get_mut(idx)
            && slot.take().is_some()
        {
            self.free_ids.push(idx);
        }
    }
}

thread_local! {
    static BUFFER_POOL: RefCell<BufferPool> = const { RefCell::new(BufferPool::new()) };
    static REDO_CURSOR: Cell<usize> = const { Cell::new(0) };
}

fn is_buffer_empty(buffer: &Buffer) -> bool {
    buffer.index == 0
        || BUFFER_POOL
            .with_borrow(|pool| pool.get(buffer.index).is_none_or(SafeInputBuffer::is_empty))
}

fn clone_buffer(src: &Buffer) -> Buffer {
    if src.index == 0 {
        return EMPTY_BUFFER;
    }
    BUFFER_POOL.with_borrow_mut(|pool| {
        let Some(cloned) = pool.get(src.index).filter(|s| !s.is_empty()).cloned() else {
            return EMPTY_BUFFER;
        };
        let mut out = EMPTY_BUFFER;
        out.index = pool.insert(cloned);
        out
    })
}

fn free(buffer: &mut Buffer) {
    let id = core::mem::take(&mut buffer.index);
    if id != 0 {
        BUFFER_POOL.with_borrow_mut(|pool| pool.release(id));
    }
    *buffer = EMPTY_BUFFER;
}
export!(reovim_free_buff,(buffer:*mut Buffer)->(),h,{unshare_redo_if(buffer);free(&mut *buffer);});
fn contents_vec(
    buffer: &Buffer,
    zero: i32,
    trim_recorded: Option<(usize, bool)>,
) -> Option<Vec<u8>> {
    let mut out = if buffer.index == 0 {
        None
    } else {
        BUFFER_POOL.with_borrow(|pool| {
            let slot = pool.get(buffer.index)?;
            let bytes = slot.unread_cstr_bytes();
            (!bytes.is_empty()).then(|| bytes.to_vec())
        })
    };
    if out.is_none() {
        if zero == 0 {
            return None;
        }
        out = Some(Vec::new());
    }
    let mut vec = out.expect("non-empty or zero-allocated buffer");
    if let Some((last_recorded, restart_edit)) = trim_recorded {
        let new_len = trimmed_recorded_len(&vec, last_recorded, restart_edit);
        vec.truncate(new_len);
    }
    Some(vec)
}
fn contents(
    buffer: &Buffer,
    zero: i32,
    length: Option<&mut usize>,
    trim_recorded: Option<(usize, bool)>,
) -> *mut u8 {
    let Some(bytes) = contents_vec(buffer, zero, trim_recorded) else {
        if let Some(len_out) = length {
            *len_out = 0;
        }
        return ptr::null_mut();
    };
    let used = bytes.len();
    // SAFETY: Caller / `xfree` owns the returned NUL-terminated C allocation of `used + 1` bytes.
    let output = unsafe {
        let out = crate::input::allocate(used + 1).cast::<u8>();
        if !bytes.is_empty() {
            ptr::copy_nonoverlapping(bytes.as_ptr(), out, used);
        }
        *out.add(used) = 0;
        out
    };
    if let Some(len_out) = length {
        *len_out = used;
    }
    output
}
export!(reovim_get_buffcont,(buffer:*mut Buffer,zero:i32,length:*mut usize)->*mut u8,h,{contents(&*buffer,zero,length.as_mut(),None)});
export!(safe reovim_get_recorded,()->*mut u8,h,{
    let last_recorded = retired::with_getchar_state(|s| s.last_recorded_len);
    let restart_edit = reovim_base::editor_globals::restart_edit() != 0;
    let output = host::BufferSlot::Recorded
        .with(|b| contents(b, 1, None, Some((last_recorded, restart_edit))));
    if !output.is_null() {
        host::BufferSlot::Recorded.with(free);
    }
    output
});
export!(safe reovim_get_inserted,()->OptionString,h,{
    let mut length = 0;
    let data = host::BufferSlot::Redo.with(|b| contents(b, 0, Some(&mut length), None));
    OptionString { data, size: length }
});
fn append_bytes(buffer: &mut Buffer, bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    BUFFER_POOL.with_borrow_mut(|pool| {
        pool.ensure_mut(&mut buffer.index).append(bytes);
    });
}
fn append_bytes_to(slot: host::BufferSlot, bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    unshare_redo_if(slot.ptr());
    slot.with(|b| append_bytes(b, bytes));
}
export!(reovim_add_buff,(buffer:*mut Buffer,string:*const u8,length:isize)->(),h,{
    let bytes = if length < 0 { CStr::from_ptr(string.cast()).to_bytes() } else { core::slice::from_raw_parts(string, length as usize) };
    unshare_redo_if(buffer);
    append_bytes(&mut *buffer, bytes);
});
fn delete_tail(buffer: &mut Buffer, length: i32) {
    if buffer.index == 0 || length <= 0 {
        return;
    }
    BUFFER_POOL.with_borrow_mut(|pool| {
        let Some(slot) = pool.get_mut(buffer.index) else {
            return;
        };
        slot.delete_tail(length);
        if slot.is_empty() {
            pool.release(core::mem::take(&mut buffer.index));
        }
    });
}
export!(reovim_delete_buff_tail,(buffer:*mut Buffer,length:i32)->(),_h,{
    delete_tail(&mut *buffer, length);
});
fn append_number(buffer: &mut Buffer, number: i32) {
    let mut text = [0u8; 32];
    let length = host::format_number_buf(&mut text, number);
    append_bytes(buffer, &text[..length]);
}
fn append_number_to(slot: host::BufferSlot, number: i32) {
    let mut text = [0u8; 32];
    let length = host::format_number_buf(&mut text, number);
    append_bytes_to(slot, &text[..length]);
}
export!(reovim_add_num_buff,(buffer:*mut Buffer,number:i32)->(),h,{
    unshare_redo_if(buffer);
    append_number(&mut *buffer,number);
});
/// Encode a negative Neovim special key code into its 3-byte `[K_SPECIAL, low, high]` form.
#[inline]
fn encode_special_key(key: i32) -> [u8; 3] {
    let neg = key.wrapping_neg() as u32;
    [128, neg as u8, (neg >> 8) as u8]
}

/// Encode one byte or negative special key code into the 1- or 3-byte stuff/redo representation.
fn encode_buffer_byte(character: i32) -> ([u8; 3], usize) {
    if character == 128 {
        ([128, 254, 88], 3)
    } else if character == 0 {
        ([128, 255, 88], 3)
    } else if character < 0 {
        (encode_special_key(character), 3)
    } else {
        ([character as u8, 0, 0], 1)
    }
}
fn append_byte(buffer: &mut Buffer, character: i32) {
    let (text, length) = encode_buffer_byte(character);
    append_bytes(buffer, &text[..length]);
}
fn append_byte_to(slot: host::BufferSlot, character: i32) {
    let (text, length) = encode_buffer_byte(character);
    append_bytes_to(slot, &text[..length]);
}
export!(reovim_add_byte_buff,(buffer:*mut Buffer,character:i32)->(),h,{
    unshare_redo_if(buffer);
    append_byte(&mut *buffer,character);
});
fn append_char(buffer: &mut Buffer, character: i32) {
    if character < 0 {
        append_byte(buffer, character);
        return;
    }
    let mut bytes = [0u8; 7];
    let length = crate::unicode::char2bytes_slice(character, &mut bytes);
    for &byte in &bytes[..length] {
        append_byte(buffer, i32::from(byte));
    }
}
fn append_char_to(slot: host::BufferSlot, character: i32) {
    if character < 0 {
        append_byte_to(slot, character);
        return;
    }
    let mut bytes = [0u8; 7];
    let length = crate::unicode::char2bytes_slice(character, &mut bytes);
    for &byte in &bytes[..length] {
        append_byte_to(slot, i32::from(byte));
    }
}
export!(reovim_add_char_buff,(buffer:*mut Buffer,character:i32)->(),h,{
    unshare_redo_if(buffer);
    append_char(&mut *buffer,character);
});
fn read(buffer: &mut Buffer, advance: bool) -> i32 {
    if buffer.index == 0 {
        return 0;
    }
    BUFFER_POOL.with_borrow_mut(|pool| {
        let Some(slot) = pool.get_mut(buffer.index) else {
            return 0;
        };
        let Some(character) = slot.read_byte(advance) else {
            pool.release(core::mem::take(&mut buffer.index));
            return 0;
        };
        if advance && slot.is_empty() {
            pool.release(core::mem::take(&mut buffer.index));
        }
        i32::from(character)
    })
}
export!(reovim_read_readbuf,(buffer:*mut Buffer,advance:bool)->i32,h,{read(&mut *buffer,advance)});
fn read_buffers(advance: bool) -> i32 {
    let first = host::BufferSlot::ReadOne.with(|b| read(b, advance));
    if first == 0 {
        host::BufferSlot::ReadTwo.with(|b| read(b, advance))
    } else {
        first
    }
}
pub fn reovim_read_readbuffers(advance: bool) -> i32 {
    read_buffers(advance)
}
fn start() {
    for slot in [host::BufferSlot::ReadOne, host::BufferSlot::ReadTwo] {
        let id = slot.with(|buffer| buffer.index);
        if id != 0 {
            BUFFER_POOL.with_borrow_mut(|pool| {
                if let Some(buf) = pool.get_mut(id) {
                    buf.start_prepend();
                }
            });
        }
    }
}
pub fn reovim_start_stuff() {
    start();
}
fn readbufs_empty() -> bool {
    host::BufferSlot::ReadOne.with(|b| is_buffer_empty(b))
        && host::BufferSlot::ReadTwo.with(|b| is_buffer_empty(b))
}
export!(safe reovim_stuff_empty,()->bool,h,{readbufs_empty()});
export!(safe reovim_readbuf1_empty,()->bool,h,{host::BufferSlot::ReadOne.with(|b| is_buffer_empty(b))});
pub fn reovim_typeahead_noflush(character: i32) {
    retired::with_getchar_state(|s| s.typeahead_char = character);
}
fn move_redo_buffer(from: host::BufferSlot, to: host::BufferSlot) {
    debug_assert!(from != to);
    let moved = from.get();
    from.with(|b| *b = EMPTY_BUFFER);
    to.with(|b| {
        free(b);
        *b = moved;
    });
}
export!(safe reovim_ResetRedobuff,()->(),h,{
    if retired::with_getchar_state(|s| s.block_redo) { return; }
    unshare_redo_pending();
    move_redo_buffer(host::BufferSlot::Redo, host::BufferSlot::OldRedo);
});
export!(safe reovim_CancelRedo,()->(),h,{
    if retired::with_getchar_state(|s| s.block_redo) { return; }
    unshare_redo_pending();
    move_redo_buffer(host::BufferSlot::OldRedo, host::BufferSlot::Redo);
    start();
    while read_buffers(true) != 0 {}
});
thread_local! {
    /// Innermost save taken while the live redo buffers stayed untouched. Saving is O(1): the
    /// snapshot is the live state itself, and `unshare_redo` copies it only before a write. Pending
    /// saves form a list through their own `old.current` field, which is unused until unshared.
    static SHARED_TOP: Cell<*mut SavedRedo> = const { Cell::new(ptr::null_mut()) };
}
#[inline(always)]
fn shared_top() -> *mut SavedRedo {
    SHARED_TOP.with(Cell::get)
}
#[inline(always)]
fn set_shared_top(ptr: *mut SavedRedo) {
    SHARED_TOP.with(|c| c.set(ptr));
}
#[inline(always)]
fn unshare_redo_if(buffer: *mut Buffer) {
    if !shared_top().is_null() && (buffer == buffer_hf::redo() || buffer == buffer_hf::old_redo()) {
        unshare_redo();
    }
}
#[inline(always)]
fn unshare_redo_pending() {
    if !shared_top().is_null() {
        unshare_redo();
    }
}
/// Gives every pending save its own snapshot, outermost first, exactly as an eager save would.
#[inline(never)]
fn unshare_redo() {
    // SAFETY: single-threaded editor state; the list is detached before the clone
    // below runs, and each `SavedRedo` slot is a live stack slot awaiting its LIFO restore.
    unsafe {
        let (mut top, mut outer) = (shared_top(), ptr::null_mut::<SavedRedo>());
        set_shared_top(ptr::null_mut());
        while !top.is_null() {
            let next = (*top).old.current.cast::<SavedRedo>();
            (*top).old.current = outer.cast();
            (outer, top) = (top, next);
        }
        while !outer.is_null() {
            let saved = outer;
            outer = (*saved).old.current.cast();
            (*saved).redo = host::BufferSlot::Redo.get();
            host::BufferSlot::Redo.with(|b| *b = EMPTY_BUFFER);
            (*saved).old = host::BufferSlot::OldRedo.get();
            host::BufferSlot::OldRedo.with(|b| *b = EMPTY_BUFFER);
            let cloned = clone_buffer(&(*saved).redo);
            host::BufferSlot::Redo.set(cloned);
        }
    }
}
export!(reovim_saveRedobuff,(saved:*mut SavedRedo)->(),_h,{
    (*saved).old.current = shared_top().cast();
    set_shared_top(saved);
});
export!(reovim_restoreRedobuff,(saved:*mut SavedRedo)->(),h,{
    if saved == shared_top() {
        set_shared_top((*saved).old.current.cast());
        return;
    }
    host::BufferSlot::Redo.with(|b| {
        free(b);
        *b = (*saved).redo;
    });
    (*saved).redo = EMPTY_BUFFER;
    host::BufferSlot::OldRedo.with(|b| {
        free(b);
        *b = (*saved).old;
    });
    (*saved).old = EMPTY_BUFFER;
});
export!(reovim_AppendToRedobuff,(text:*const u8)->(),h,{if !retired::with_getchar_state(|s| s.block_redo) { append_bytes_to(host::BufferSlot::Redo, CStr::from_ptr(text.cast()).to_bytes()); }});
export!(safe reovim_AppendCharToRedobuff,(character:i32)->(),h,{if !retired::with_getchar_state(|s| s.block_redo) { append_char_to(host::BufferSlot::Redo, character); }});
export!(safe reovim_AppendNumberToRedobuff,(number:i32)->(),h,{if !retired::with_getchar_state(|s| s.block_redo) { append_number_to(host::BufferSlot::Redo, number); }});
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StuffChunk<'a> {
    Slice(&'a [u8]),
    Char(i32),
}

/// Pure Safe Rust chunker for `AppendToRedobuffLit`: emits printable ASCII runs as slices and
/// escapes control bytes / trailing `0` or `^` at NUL boundary with Ctrl-V (`22`) / `"048"`.
fn emit_redo_lit_chunks(
    bytes: &[u8],
    ends_at_nul: bool,
    mut decode_char: impl FnMut(&[u8]) -> (i32, usize),
    mut emit: impl FnMut(StuffChunk<'_>),
) {
    let mut i = 0usize;
    while i < bytes.len() {
        let start = i;
        while i < bytes.len() && (32..127).contains(&bytes[i]) {
            i += 1;
        }
        if i == bytes.len() && ends_at_nul && i > start && matches!(bytes[i - 1], b'0' | b'^') {
            i -= 1;
        }
        if i > start {
            emit(StuffChunk::Slice(&bytes[start..i]));
        }
        if i >= bytes.len() {
            break;
        }
        let (character, step) = decode_char(&bytes[i..]);
        i = (i + step.max(1)).min(bytes.len());
        let at_nul = i == bytes.len() && ends_at_nul;
        if character < 32 || character == 127 || (at_nul && matches!(character, 48 | 94)) {
            emit(StuffChunk::Char(22));
        }
        if at_nul && character == 48 {
            emit(StuffChunk::Slice(b"048"));
        } else {
            emit(StuffChunk::Char(character));
        }
    }
}

/// Pure Safe Rust chunker for `stuff_special`: preserves 3-byte K_SPECIAL sequences and
/// replaces CR/LF/ESC with space when `redo` is false.
fn emit_stuff_special_chunks(
    bytes: &[u8],
    redo: bool,
    mut decode_char: impl FnMut(&[u8]) -> (i32, usize),
    mut emit: impl FnMut(StuffChunk<'_>),
) {
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == 128 && i + 2 < bytes.len() {
            emit(StuffChunk::Slice(&bytes[i..i + 3]));
            i += 3;
        } else {
            let (mut character, step) = decode_char(&bytes[i..]);
            i = (i + step.max(1)).min(bytes.len());
            if !redo && matches!(character, 13 | 10 | 27) {
                character = 32;
            }
            emit(StuffChunk::Char(character));
        }
    }
}

/// Pure Safe Rust chunker for `stuffescaped`: emits printable ASCII runs (plus K_SPECIAL when
/// `!literal`) and escapes non-tab control characters / DEL with Ctrl-V (`22`) when `literal`.
fn emit_stuff_escaped_chunks(
    bytes: &[u8],
    literal: bool,
    mut decode_char: impl FnMut(&[u8]) -> (i32, usize),
    mut emit: impl FnMut(StuffChunk<'_>),
) {
    let mut i = 0usize;
    while i < bytes.len() {
        let start = i;
        while i < bytes.len() && ((32..127).contains(&bytes[i]) || (bytes[i] == 128 && !literal)) {
            i += 1;
        }
        if i > start {
            emit(StuffChunk::Slice(&bytes[start..i]));
        }
        if i < bytes.len() {
            let (character, step) = decode_char(&bytes[i..]);
            i = (i + step.max(1)).min(bytes.len());
            if literal && ((character < 32 && character != 9) || character == 127) {
                emit(StuffChunk::Char(22));
            }
            emit(StuffChunk::Char(character));
        }
    }
}

export!(reovim_AppendToRedobuffLit,(text:*const u8,length:i32)->(),h,{
    if retired::with_getchar_state(|s| s.block_redo) { return; }
    let full = CStr::from_ptr(text.cast()).to_bytes();
    let bytes = if length < 0 {
        full
    } else {
        &full[..full.len().min(length as usize)]
    };
    let ends_at_nul = bytes.len() == full.len();
    emit_redo_lit_chunks(
        bytes,
        ends_at_nul,
        |rest| {
            let (step, ch) = crate::utf8::decode_with_length_slice(rest);
            (ch, step)
        },
        |chunk| match chunk {
            StuffChunk::Slice(s) => append_bytes_to(host::BufferSlot::Redo, s),
            StuffChunk::Char(ch) => append_char_to(host::BufferSlot::Redo, ch),
        },
    );
});
fn stuff_special(bytes: &[u8], redo: bool) {
    let slot = if redo {
        host::BufferSlot::Redo
    } else {
        host::BufferSlot::ReadOne
    };
    emit_stuff_special_chunks(
        bytes,
        redo,
        |rest| {
            let (step, ch) = crate::utf8::decode_with_length_slice(rest);
            (ch, step)
        },
        |chunk| match chunk {
            StuffChunk::Slice(s) => append_bytes_to(slot, s),
            StuffChunk::Char(ch) => append_char_to(slot, ch),
        },
    );
}
export!(reovim_AppendToRedobuffSpec,(text:*const u8)->(),h,{if !retired::with_getchar_state(|s| s.block_redo) { stuff_special(CStr::from_ptr(text.cast()).to_bytes(),true); }});
export!(reovim_stuffReadbuffSpec,(text:*const u8)->(),h,{stuff_special(CStr::from_ptr(text.cast()).to_bytes(),false);});
export!(reovim_stuffReadbuff,(text:*const u8)->(),h,{append_bytes_to(host::BufferSlot::ReadOne, CStr::from_ptr(text.cast()).to_bytes());});
export!(reovim_stuffRedoReadbuff,(text:*const u8)->(),h,{append_bytes_to(host::BufferSlot::ReadTwo, CStr::from_ptr(text.cast()).to_bytes());});
export!(reovim_stuffReadbuffLen,(text:*const u8,length:isize)->(),h,{
    let bytes = if length < 0 { CStr::from_ptr(text.cast()).to_bytes() } else { core::slice::from_raw_parts(text, length as usize) };
    append_bytes_to(host::BufferSlot::ReadOne, bytes);
});
export!(safe reovim_stuffcharReadbuff,(character:i32)->(),h,{append_char_to(host::BufferSlot::ReadOne, character);});
export!(safe reovim_stuffnumReadbuff,(number:i32)->(),h,{append_number_to(host::BufferSlot::ReadOne, number);});
export!(reovim_stuffescaped,(text:*const u8,literal:bool)->(),h,{
    let bytes = CStr::from_ptr(text.cast()).to_bytes();
    emit_stuff_escaped_chunks(
        bytes,
        literal,
        |rest| {
            let (step, ch) = crate::utf8::decode_with_length_slice(rest);
            (ch, step)
        },
        |chunk| match chunk {
            StuffChunk::Slice(s) => append_bytes_to(host::BufferSlot::ReadOne, s),
            StuffChunk::Char(ch) => append_char_to(host::BufferSlot::ReadOne, ch),
        },
    );
});
/// Decode one key/UTF-8 character from a redo byte slice, advancing `pos`.
fn read_redo_step(bytes: &[u8], pos: &mut usize) -> i32 {
    let mut character = i32::from(bytes.get(*pos).copied().unwrap_or(0));
    if character == 0 {
        return 0;
    }
    let length = if character != 128 || bytes.get(*pos + 1).copied() == Some(254) {
        crate::utf8::lead_length(character as u8)
    } else {
        1
    };
    let mut decoded = [0u8; 7];
    for index in 0..length {
        if character == 128 {
            let second = i32::from(bytes.get(*pos + 1).copied().unwrap_or(0));
            let third = i32::from(bytes.get(*pos + 2).copied().unwrap_or(0));
            character = if second == 254 {
                128
            } else {
                -(second + (third << 8))
            };
            *pos += 2;
        }
        *pos += 1;
        decoded[index] = character as u8;
        if index == length - 1 {
            if length != 1 {
                character = crate::utf8::decode_with_length_slice(&decoded[..length]).1;
            }
            break;
        }
        character = i32::from(bytes.get(*pos).copied().unwrap_or(0));
        if character == 0 {
            break;
        }
    }
    character
}

fn read_redo(initialize: bool, old: bool) -> i32 {
    if initialize && old {
        unshare_redo_pending();
    }
    let slot = if old {
        host::BufferSlot::OldRedo
    } else {
        host::BufferSlot::Redo
    };
    if initialize {
        REDO_CURSOR.with(|c| c.set(0));
        return i32::from(!slot.with(|b| is_buffer_empty(b)));
    }
    let buffer_id = slot.with(|b| b.index);
    if buffer_id == 0 {
        return 0;
    }
    BUFFER_POOL.with_borrow(|pool| {
        let Some(buf) = pool.get(buffer_id) else {
            return 0;
        };
        let mut pos = REDO_CURSOR.with(Cell::get);
        let ch = read_redo_step(buf.unread_bytes(), &mut pos);
        REDO_CURSOR.with(|c| c.set(pos));
        ch
    })
}
pub fn reovim_read_redo(initialize: bool, old: bool) -> i32 {
    read_redo(initialize, old)
}
fn copy_redo(old: bool) {
    loop {
        let character = read_redo(false, old);
        if character == 0 {
            break;
        }
        append_char_to(host::BufferSlot::ReadTwo, character);
    }
}
pub fn reovim_copy_redo(old: bool) {
    copy_redo(old);
}
export!(safe reovim_start_redo,(count:i32,old:bool)->i32,h,{
    if read_redo(true,old)==0 { return 0; }
    let mut character=read_redo(false,old);
    if character==34 {
        append_bytes_to(host::BufferSlot::ReadTwo, b"\"");
        character=read_redo(false,old);
        if (49..57).contains(&character) { character+=1; }
        append_char_to(host::BufferSlot::ReadTwo, character);
        if character==61 { append_char_to(host::BufferSlot::ReadTwo, 13);reovim_base::editor_globals::set_cmd_silent(true); }
        character=read_redo(false,old);
    }
    if character==118 {
        let cursor = crate::value::window::host::curwin_live()
            .expect("live curwin")
            .read(win::CURSOR);
        host::visual().set(cursor);
        host::visual_active().set(true);
        host::visual_select().set(false);
        reovim_base::editor_globals::set_visual_reselect(1);
        reovim_base::editor_globals::set_redo_visual_busy(1);
        character=read_redo(false,old);
    }
    if count!=0 {
        while (48..=57).contains(&character) { character=read_redo(false,old); }
        append_number_to(host::BufferSlot::ReadTwo, count);
    }
    append_char_to(host::BufferSlot::ReadTwo, character);copy_redo(old);1
});
export!(safe reovim_start_redo_ins,()->i32,h,{
    if read_redo(true,false)==0 { return 0; }
    start();
    loop {
        let character=read_redo(false,false);
        if character==0 { break; }
        if [65,97,73,105,82,114,79,111].contains(&character) {
            if character==79 || character==111 { append_bytes_to(host::BufferSlot::ReadTwo, b"\n"); }
            break;
        }
    }
    copy_redo(false);retired::with_getchar_state(|s| s.block_redo = true);1
});
pub fn reovim_stop_redo_ins() {
    retired::with_getchar_state(|s| s.block_redo = false);
}
fn initialize_type() {
    host::typebuf().with(|buffer| {
        if !buffer.bytes.is_null() {
            return;
        }
        buffer.bytes = buffer_hf::initial_bytes();
        buffer.noremap = buffer_hf::initial_noremap();
        buffer.capacity = INITIAL_LENGTH;
        buffer.length = 0;
        buffer.offset = MAX_MAPPING + 4;
        buffer.changed = 1;
    });
}
pub fn reovim_init_typebuf() {
    initialize_type();
}
fn change_type() {
    host::typebuf().with(|buffer| {
        buffer.changed = buffer.changed.wrapping_add(1);
        if buffer.changed == 0 {
            buffer.changed = 1;
        }
    });
}
export!(safe reovim_typebuf_changed,(changed:i32)->bool,h,{
    changed != 0 && (host::typebuf().with(|tb| tb.changed) != changed || host::filled().get())
});
export!(safe reovim_typebuf_typed,()->i32,h,{i32::from(host::typebuf().with(|tb| tb.mapped) == 0)});
export!(safe reovim_typebuf_maplen,()->i32,h,{host::typebuf().with(|tb| tb.mapped)});
pub fn reovim_noremap_keys() -> bool {
    retired::with_getchar_state(|s| s.key_noremap & 3 != 0)
}
fn alloc_typebuf_planes(capacity: usize) -> (*mut u8, *mut u8) {
    // SAFETY: Main-thread editor allocator returns valid `capacity`-byte buffers for `TypeBuffer`.
    unsafe {
        (
            crate::input::allocate(capacity).cast(),
            crate::input::allocate(capacity).cast(),
        )
    }
}
fn free_typebuf_planes(buffer: &mut TypeBuffer, report_initial: bool) {
    // SAFETY: `buffer.bytes` and `buffer.noremap` are either the static initial buffers or live
    // heap allocations from `crate::input::allocate`.
    unsafe {
        if buffer.bytes == buffer_hf::initial_bytes() {
            if report_initial {
                host::internal_error(c"Free typebuf 1".as_ptr().cast());
            }
        } else {
            crate::input::free(buffer.bytes.cast());
            if report_initial {
                buffer.bytes = ptr::null_mut();
            }
        }
        if buffer.noremap == buffer_hf::initial_noremap() {
            if report_initial {
                host::internal_error(c"Free typebuf 2".as_ptr().cast());
            }
        } else {
            crate::input::free(buffer.noremap.cast());
            if report_initial {
                buffer.noremap = ptr::null_mut();
            }
        }
    }
}
fn allocate_type() {
    let (bytes, noremap) = alloc_typebuf_planes(INITIAL_LENGTH as usize);
    host::typebuf().with(|buffer| {
        buffer.bytes = bytes;
        buffer.noremap = noremap;
        buffer.capacity = INITIAL_LENGTH;
        buffer.offset = MAX_MAPPING + 4;
        buffer.length = 0;
        buffer.mapped = 0;
        buffer.silent = 0;
        buffer.no_abbreviation = 0;
    });
    change_type();
    host::filled().set(false);
}
pub fn reovim_alloc_typebuf() {
    allocate_type();
}
fn free_type() {
    host::typebuf().with(|buffer| {
        free_typebuf_planes(buffer, true);
    });
}
pub fn reovim_free_typebuf() {
    free_type();
}
export!(safe reovim_save_typebuf,()->(),h,{
    let script = retired::with_getchar_state(|s| s.curscript);
    assert!((0..MAXIMUM_SCRIPTS).contains(&script));
    initialize_type();
    let current = host::typebuf().get();
    host::saved_typebufs().with(|slots| slots[script as usize] = current);
    allocate_type();
});
export!(safe reovim_can_get_old_char,()->bool,h,{
    let empty = readbufs_empty();
    retired::with_getchar_state(|s| s.unget.can_get(empty))
});
export!(reovim_save_typeahead,(saved:*mut SavedTypeahead)->(),h,{
    (*saved).type_buffer = host::typebuf().get();
    allocate_type();
    (*saved).valid = true;
    let (old_ch, old_mod) = retired::with_getchar_state(|s| s.unget.save_typeahead());
    (*saved).old_character = old_ch;
    (*saved).old_modifiers = old_mod;
    (*saved).read_one = host::BufferSlot::ReadOne.get();
    host::BufferSlot::ReadOne.with(|b| *b = EMPTY_BUFFER);
    (*saved).read_two = host::BufferSlot::ReadTwo.get();
    host::BufferSlot::ReadTwo.with(|b| *b = EMPTY_BUFFER);
});
export!(reovim_restore_typeahead,(saved:*mut SavedTypeahead)->(),h,{
    if (*saved).valid {
        free_type();
        host::typebuf().set((*saved).type_buffer);
    }
    let (old_ch, old_mod) = ((*saved).old_character, (*saved).old_modifiers);
    retired::with_getchar_state(|s| s.unget.restore_typeahead(old_ch, old_mod));
    host::BufferSlot::ReadOne.with(free);
    host::BufferSlot::ReadOne.set((*saved).read_one);
    (*saved).read_one = EMPTY_BUFFER;
    host::BufferSlot::ReadTwo.with(free);
    host::BufferSlot::ReadTwo.set((*saved).read_two);
    (*saved).read_two = EMPTY_BUFFER;
});
/// Pure Safe Rust mutable view over the parallel `typebuf` byte and `noremap` planes.
struct TypebufPlanesMut<'a> {
    bytes: &'a mut [u8],
    noremap: &'a mut [u8],
}

/// Parameters for splicing an inserted byte slice into newly allocated `typebuf` planes.
struct TypebufSpliceSpec<'a> {
    old_bytes: &'a [u8],
    old_noremap: &'a [u8],
    old_offset: usize,
    old_len: usize,
    insert_offset: usize,
    inserted: &'a [u8],
    new_offset: usize,
}

impl<'a> TypebufPlanesMut<'a> {
    fn write_bytes_at(&mut self, pos: usize, src: &[u8]) {
        self.bytes[pos..pos + src.len()].copy_from_slice(src);
    }

    fn splice_from_old(&mut self, spec: TypebufSpliceSpec<'_>) {
        let added = spec.inserted.len();
        let dst_prefix = spec.new_offset;
        let dst_insert = dst_prefix + spec.insert_offset;
        let dst_tail = dst_insert + added;

        let src_prefix = spec.old_offset;
        let src_tail = src_prefix + spec.insert_offset;

        self.bytes[dst_prefix..dst_insert].copy_from_slice(&spec.old_bytes[src_prefix..src_tail]);
        self.bytes[dst_insert..dst_tail].copy_from_slice(spec.inserted);
        let tail_with_nul = spec.old_len - spec.insert_offset + 1;
        debug_assert!(tail_with_nul > 0);
        self.bytes[dst_tail..dst_tail + tail_with_nul]
            .copy_from_slice(&spec.old_bytes[src_tail..src_tail + tail_with_nul]);

        self.noremap[dst_prefix..dst_insert]
            .copy_from_slice(&spec.old_noremap[src_prefix..src_tail]);
        let tail_flags = spec.old_len - spec.insert_offset;
        self.noremap[dst_tail..dst_tail + tail_flags]
            .copy_from_slice(&spec.old_noremap[src_tail..src_tail + tail_flags]);
    }

    fn delete_range(
        &mut self,
        cur_offset: &mut i32,
        new_length: i32,
        del_offset: i32,
        del_len: i32,
        max_mapping: i32,
    ) {
        let previous = *cur_offset + del_offset;
        if *cur_offset > max_mapping {
            let src = *cur_offset as usize;
            let dst = max_mapping as usize;
            let n = del_offset as usize;
            self.bytes.copy_within(src..src + n, dst);
            self.noremap.copy_within(src..src + n, dst);
            *cur_offset = max_mapping;
        }
        let src_tail = (previous + del_len) as usize;
        let dst_tail = (*cur_offset + del_offset) as usize;
        let rem_bytes = (new_length - del_offset + 1) as usize;
        debug_assert!(rem_bytes > 0);
        let rem_flags = (new_length - del_offset) as usize;
        self.bytes
            .copy_within(src_tail..src_tail + rem_bytes, dst_tail);
        self.noremap
            .copy_within(src_tail..src_tail + rem_flags, dst_tail);
    }
}

fn with_typebuf_planes_mut<R>(
    buffer: &mut TypeBuffer,
    f: impl FnOnce(i32, i32, &mut TypebufPlanesMut<'_>) -> R,
) -> R {
    let cap = buffer.capacity as usize;
    // SAFETY: `buffer.bytes` and `buffer.noremap` each point to `buffer.capacity` writable bytes.
    let mut planes = unsafe {
        TypebufPlanesMut {
            bytes: core::slice::from_raw_parts_mut(buffer.bytes, cap),
            noremap: core::slice::from_raw_parts_mut(buffer.noremap, cap),
        }
    };
    f(buffer.offset, buffer.length, &mut planes)
}

fn realloc_and_splice_typebuf(
    buffer: &mut TypeBuffer,
    new_capacity: i32,
    new_offset: i32,
    insert_offset: i32,
    inserted: &[u8],
) {
    let old_cap = buffer.capacity as usize;
    let (bytes, flags) = alloc_typebuf_planes(new_capacity as usize);
    buffer.capacity = new_capacity;
    // SAFETY: `buffer.bytes`/`noremap` have `old_cap` readable bytes and `bytes`/`flags`
    // have `new_capacity` writable bytes freshly allocated above.
    unsafe {
        let old_bytes = core::slice::from_raw_parts(buffer.bytes, old_cap);
        let old_noremap = core::slice::from_raw_parts(buffer.noremap, old_cap);
        let mut new_planes = TypebufPlanesMut {
            bytes: core::slice::from_raw_parts_mut(bytes, new_capacity as usize),
            noremap: core::slice::from_raw_parts_mut(flags, new_capacity as usize),
        };
        new_planes.splice_from_old(TypebufSpliceSpec {
            old_bytes,
            old_noremap,
            old_offset: buffer.offset as usize,
            old_len: buffer.length as usize,
            insert_offset: insert_offset as usize,
            inserted,
            new_offset: new_offset as usize,
        });
    }
    free_typebuf_planes(buffer, false);
    buffer.bytes = bytes;
    buffer.noremap = flags;
    buffer.offset = new_offset;
}

fn insert_type(inserted: &[u8], noremap: i32, offset: i32, not_typed: bool, silent: bool) -> i32 {
    initialize_type();
    change_type();
    reovim_state_no_longer_safe(Some(c"ins_typebuf()"));
    let added = inserted.len() as i32;
    let ok = host::typebuf().with(|buffer| {
        if offset == 0 && added <= buffer.offset {
            buffer.offset -= added;
            with_typebuf_planes_mut(buffer, |off, _, planes| {
                planes.write_bytes_at(off as usize, inserted);
            });
        } else if buffer.length == 0 && buffer.capacity >= added + 3 * (MAX_MAPPING + 4) {
            buffer.offset = (buffer.capacity - added - 3 * (MAX_MAPPING + 4)) / 2;
            with_typebuf_planes_mut(buffer, |off, _, planes| {
                planes.write_bytes_at(off as usize, inserted);
            });
        } else {
            let new_offset = MAX_MAPPING + 4;
            let extra = added + new_offset + 4 * (MAX_MAPPING + 4);
            if buffer.length > i32::MAX - extra {
                host::error(c"E74: Command too complex");
                // SAFETY: `reovim_upcall_l6s_setcursor` runs on the main editor thread.
                unsafe { host::set_cursor() };
                return false;
            }
            let new_length = buffer.length + extra;
            realloc_and_splice_typebuf(buffer, new_length, new_offset, offset, inserted);
        }
        buffer.length += added;
        with_typebuf_planes_mut(buffer, |off, _, planes| {
            let start = (off + offset) as usize;
            fill_noremap_flags(&mut planes.noremap[start..start + added as usize], noremap);
        });
        if not_typed || buffer.mapped > offset {
            buffer.mapped += added;
        }
        if silent || buffer.silent > offset {
            buffer.silent += added;
            reovim_base::editor_globals::set_cmd_silent(true);
        }
        if buffer.no_abbreviation != 0 && offset == 0 {
            buffer.no_abbreviation += added;
        }
        true
    });
    i32::from(ok)
}
export!(reovim_ins_typebuf,(string:*mut u8,noremap:i32,offset:i32,not_typed:bool,silent:bool)->i32,h,{
    insert_type(CStr::from_ptr(string.cast()).to_bytes(),noremap,offset,not_typed,silent)
});
export!(safe reovim_ins_char_typebuf,(character:i32,modifiers:i32,ignore:bool)->i32,h,{
    let mut bytes = [0u8; 24];
    let length = crate::keycodes::special_to_buf_slice(character, modifiers, true, &mut bytes);
    debug_assert!(length < bytes.len());
    let key_noremap = retired::with_getchar_state(|s| s.key_noremap);
    let typed = host::key_typed().get();
    insert_type(&bytes[..length], key_noremap, 0, !typed, reovim_base::editor_globals::cmd_silent());
    if typed && ignore { retired::with_getchar_state(|s| s.on_key_ignore_len += length); }
    length as i32
});
export!(safe reovim_del_typebuf,(length:i32,offset:i32)->(),h,{
    if length==0 { return; }
    host::typebuf().with(|buffer| {
        buffer.length -= length;
        if offset == 0 && buffer.capacity - (buffer.offset + length) >= 3 * MAX_MAPPING + 3 {
            buffer.offset += length;
        } else {
            let mut cur_offset = buffer.offset;
            let new_length = buffer.length;
            with_typebuf_planes_mut(buffer, |_, _, planes| {
                planes.delete_range(&mut cur_offset, new_length, offset, length, MAX_MAPPING);
            });
            buffer.offset = cur_offset;
        }
        buffer.mapped = adjust_typebuf_counter(buffer.mapped, offset, length);
        buffer.silent = adjust_typebuf_counter(buffer.silent, offset, length);
        buffer.no_abbreviation = adjust_typebuf_counter(buffer.no_abbreviation, offset, length);
    });
    host::filled().set(false);
    change_type();
});
export!(safe reovim_flush_buffers,(flush:i32)->(),h,{
    initialize_type();
    start();
    while read_buffers(true) != 0 {}
    if flush == 2 {
        let mut discard = [0u8; INITIAL_LENGTH as usize];
        while inchar_slice(&mut discard, 10) != 0 {}
    }
    let clear_filled = host::typebuf().with(|buffer| {
        let clear = if flush == 0 {
            if buffer.offset + buffer.mapped >= buffer.capacity {
                buffer.offset = MAX_MAPPING;
                buffer.length = 0;
            } else {
                buffer.offset += buffer.mapped;
                buffer.length -= buffer.mapped;
            }
            buffer.length == 0
        } else {
            buffer.offset = MAX_MAPPING;
            buffer.length = 0;
            true
        };
        buffer.mapped = 0;
        buffer.silent = 0;
        buffer.no_abbreviation = 0;
        clear
    });
    if clear_filled {
        host::filled().set(false);
    }
    reovim_base::editor_globals::set_cmd_silent(false);
    change_type();
});

#[repr(C)]
pub struct RecordingState {
    pub bytes: [u8; 22],
    pub previous: i32,
    pub length: usize,
    pub special: u32,
    pub multibyte: u32,
}
/// Feed one input byte into `RecordingState`, returning `true` when a complete key/character
/// (including `K_SPECIAL` 3-byte sequences, `KS_MODIFIER` prefixes, and multibyte UTF-8) finishes.
fn recording_byte(state: &mut RecordingState, byte: u8) -> bool {
    let mut character = i32::from(byte);
    state.bytes[state.length] = byte;
    state.length += 1;
    let special = state.special > 0;
    let multibyte = state.multibyte > 0;
    if special {
        state.special -= 1;
    } else if character == 128 {
        state.special = 2;
    }
    if state.special > 0 {
        state.previous = character;
        return false;
    }
    if multibyte {
        state.multibyte -= 1;
    } else {
        if special {
            if state.previous == 252 {
                state.previous = character;
                return false;
            }
            character = if state.previous == 254 {
                128
            } else {
                -(state.previous + (character << 8))
            };
        }
        state.multibyte = if (0..=255).contains(&character) {
            crate::utf8::lead_length(character as u8) as u32 - 1
        } else {
            0
        };
    }
    state.previous = character;
    state.multibyte == 0
}

/// Merge `MOD_MASK_CTRL` (bit `4`) into ASCII `character`, clearing the Ctrl bit when folded.
fn merge_ctrl_modifiers(character: i32, modifiers: &mut i32) -> i32 {
    let mut result = character;
    if *modifiers & 4 != 0 {
        if (64..=127).contains(&result) {
            result &= 31;
            if result == 0 {
                result = -(255 + (88 << 8));
            }
        } else if result == 54 {
            result = 30;
        }
        if result != character {
            *modifiers &= !4;
        }
    }
    result
}

/// Decode the 2nd and 3rd bytes following `K_SPECIAL` (`128`) into a Neovim key code.
fn decode_special_key_pair(second: i32, third: i32, zero_key: i32) -> i32 {
    match second {
        254 => 128,
        255 => zero_key,
        _ => -(second | (third << 8)),
    }
}

/// Trim trailing `last_recorded` bytes and an optional trailing `Ctrl-O` (when `restart_edit`)
/// from a recorded macro buffer, returning the new byte length.
fn trimmed_recorded_len(bytes: &[u8], last_recorded: usize, restart_edit: bool) -> usize {
    let mut len = bytes.len();
    if len >= last_recorded {
        len -= last_recorded;
    }
    if len > 0 && restart_edit && bytes[len - 1] == 15 {
        len -= 1;
    }
    len
}

/// Fill a typeahead `noremap` flag slice for `dest.len()` newly inserted bytes.
fn fill_noremap_flags(dest: &mut [u8], noremap: i32) {
    let value: u8 = match noremap {
        -2 => 2,
        -3 => 4,
        _ => 1,
    };
    let count: usize = if noremap == -3 {
        1
    } else if noremap < 0 {
        dest.len()
    } else {
        noremap as usize
    };
    let marked = count.min(dest.len());
    dest[..marked].fill(value);
    dest[marked..].fill(0);
}

/// Adjust a typeahead tracking counter (`mapped`, `silent`, `no_abbreviation`) after deleting
/// `length` bytes starting at `offset`.
fn adjust_typebuf_counter(value: i32, offset: i32, length: i32) -> i32 {
    if value > offset {
        if value < offset + length {
            offset
        } else {
            value - length
        }
    } else {
        value
    }
}

/// Escape NUL (`0`) and unescaped `K_SPECIAL` (`128`, when not followed by `KS_EXTRA` `253`)
/// bytes in-place inside `buf`, which must have capacity at least `length * 3 + 1`.
fn fix_input_bytes(buf: &mut [u8], length: usize) -> usize {
    let mut pos = 0usize;
    let mut len = length;
    while pos < len {
        let remaining = len - pos - 1;
        let b = buf[pos];
        if b == 0 || (b == 128 && (remaining < 2 || buf[pos + 1] != 253)) {
            buf.copy_within(pos + 1..len, pos + 3);
            buf[pos] = 128;
            buf[pos + 1] = if b == 0 { 255 } else { 254 };
            buf[pos + 2] = 88;
            pos += 3;
            len += 2;
        } else {
            pos += 1;
        }
    }
    buf[len] = 0;
    len
}

/// Extract the leading key from typeahead bytes, folding a `K_SPECIAL + KS_MODIFIER + Ctrl`
/// prefix into its control-key byte when present.
fn typebuf_leading_key(bytes: &[u8]) -> i32 {
    if bytes.is_empty() {
        return 0;
    }
    let key = i32::from(bytes[0]);
    if bytes.len() > 3 && key == 128 && bytes[1] == 252 && bytes[2] & 4 != 0 {
        i32::from(bytes[3] & 0x1f)
    } else {
        key
    }
}

/// Pure-Rust equivalent of libc `atoi` for parsing Lua callback reference IDs.
fn parse_c_atoi(bytes: &[u8]) -> i32 {
    let mut i = 0;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        i += 1;
    }
    let mut neg = false;
    if i < bytes.len() {
        match bytes[i] {
            b'-' => {
                neg = true;
                i += 1;
            }
            b'+' => {
                i += 1;
            }
            _ => {}
        }
    }
    let mut acc: i32 = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        acc = acc
            .wrapping_mul(10)
            .wrapping_add(i32::from(bytes[i] - b'0'));
        i += 1;
    }
    if neg { acc.wrapping_neg() } else { acc }
}

/// Validate `getchar()`/`getcharstr()` `"cursor"` option values (`"hide"`, `"keep"`, `"msg"`).
fn parse_getchar_cursor_option(text: &[u8]) -> Option<u8> {
    match text {
        b"hide" | b"keep" | b"msg" => Some(text[0]),
        _ => None,
    }
}

/// Pure Safe Rust chunker for `reovim_paste_store`: yields contiguous literal byte runs and
/// individual special/newline bytes (folding CRLF into LF when `crlf` is set).
fn emit_paste_chunks(bytes: &[u8], crlf: bool, mut emit: impl FnMut(StuffChunk<'_>)) {
    let mut offset = 0usize;
    while offset < bytes.len() {
        let start = offset;
        while offset < bytes.len()
            && !matches!(bytes[offset], 128 | 0 | 10)
            && !(crlf && bytes[offset] == 13)
        {
            offset += 1;
        }
        if offset > start {
            emit(StuffChunk::Slice(&bytes[start..offset]));
        }
        if offset < bytes.len() {
            let mut character = i32::from(bytes[offset]);
            offset += 1;
            if crlf && character == 13 {
                if offset < bytes.len() && bytes[offset] == 10 {
                    offset += 1;
                }
                character = 10;
            }
            emit(StuffChunk::Char(character));
        }
    }
}

/// Pure Safe Rust decoder for `reovim_add_byte_to_showcmd`: strips leading `KS_MODIFIER`
/// (`[128, 252, mods]`), unescapes multibyte UTF-8 if present, folds Ctrl into ASCII, and
/// emits the modifier/character/trailing bytes for `:set showcmd`.
fn decode_showcmd_sequence(bytes: &[u8], mut emit: impl FnMut(i32)) {
    let cstr_len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let mut rest = &bytes[..cstr_len];
    let mut modifiers = 0i32;
    if rest.len() >= 3 && rest[0] == 128 && rest[1] == 252 && rest[2] != 0 {
        modifiers = i32::from(rest[2]);
        rest = &rest[3..];
    }
    let mut character = 0i32;
    if !rest.is_empty() {
        if let Some((consumed, decoded, used)) =
            crate::text_unicode::mb_unescape_slice(rest, 128, 254, 88)
        {
            character = crate::utf8::decode_with_length_slice(&decoded[..used]).1;
            rest = &rest[consumed..];
        } else {
            character = i32::from(rest[0]);
            rest = &rest[1..];
        }
        if character <= 127 {
            let mut remaining = modifiers;
            let merged = merge_ctrl_modifiers(character, &mut remaining);
            if remaining == 0 {
                modifiers = 0;
                character = merged;
            }
        }
    }
    if modifiers != 0 {
        emit(128);
        emit(252);
        emit(modifiers);
    }
    if character != 0 {
        emit(character);
    }
    for &b in rest {
        emit(i32::from(b));
    }
}

export!(reovim_gotchars_add_byte,(state:*mut RecordingState,byte:u8)->bool,_h,{recording_byte(&mut *state,byte)});
fn update_script(character: i32) {
    let scriptout = host::script_output().get();
    let idle = character == 0;
    let sync = if idle {
        true
    } else {
        let uc = host::update_count().get();
        retired::with_getchar_state(|s| s.bump_script_count(uc))
    };
    let do_fsync = host::fsync().get() != 0 || idle;
    // SAFETY: Single-threaded editor runtime; `scriptout` is null or a live `FILE*` handle.
    unsafe {
        if character != 0 && !scriptout.is_null() {
            fputc(character, scriptout);
        }
        if sync {
            host::file_sync(i32::from(idle), 1, do_fsync);
        }
    }
    if sync {
        retired::with_getchar_state(|s| s.script_count = 0);
    }
}
pub fn reovim_updatescript(character: i32) {
    update_script(character);
}
fn sync_undo() {
    if (host::mode().get() & (16 | 8) == 0 || reovim_base::editor_globals::arrow_used())
        && retired::with_getchar_state(|s| s.curscript < 0)
    {
        // SAFETY: Single-threaded editor runtime; current buffer undo state is live.
        unsafe {
            host::undo_sync(false);
        }
    }
}
pub fn reovim_may_sync_undo() {
    sync_undo();
}
fn record(characters: &[u8]) {
    for &ch in characters {
        let completed = retired::with_getchar_state(|s| {
            if !recording_byte(&mut s.recording, ch) {
                return None;
            }
            let len = s.recording.length;
            let mut buf = s.recording.bytes;
            buf[len] = 0;
            s.recording.length = 0;
            let on_key_skip = s.consume_on_key_ignore(len);
            Some((buf, len, on_key_skip))
        });
        let Some((buf, len, on_key_skip)) = completed else {
            continue;
        };
        for &byte in &buf[..len] {
            update_script(i32::from(byte));
        }
        if let Some(skip) = on_key_skip {
            retired::on_key_append(&buf[skip..len]);
        }
        if reovim_base::editor_globals::reg_recording() != 0 {
            append_bytes_to(host::BufferSlot::Recorded, &buf[..len]);
            retired::with_getchar_state(|s| s.last_recorded_len += len);
        }
    }
    sync_undo();
    reovim_base::editor_globals::set_debug_did_msg(0);
    reovim_base::editor_globals::set_maptick(
        reovim_base::editor_globals::maptick().wrapping_add(1),
    );
}
export!(reovim_gotchars,(characters:*const u8,length:usize)->(),h,{
    record(if length == 0 || characters.is_null() { &[] } else { core::slice::from_raw_parts(characters,length) });
});
pub fn reovim_gotchars_ignore() {
    let bytes = encode_special_key(buffer_hf::ignored_keys()[0]);
    retired::with_getchar_state(|s| s.on_key_ignore_len += 3);
    record(&bytes);
}
export!(safe reovim_ungetchars,(length:i32)->(),h,{
    if reovim_base::editor_globals::reg_recording() == 0 {
        return;
    }
    host::BufferSlot::Recorded.with(|b| delete_tail(b, length));
    retired::with_getchar_state(|s| s.last_recorded_len -= length as usize);
});
export!(reovim_merge_modifiers,(character:i32,modifiers:*mut i32)->i32,_h,{
    merge_ctrl_modifiers(character,&mut *modifiers)
});
fn safe_get() -> i32 {
    let character = reovim_vgetc();
    if character == 0 {
        // SAFETY: Single-threaded editor runtime; passing null events uses the default wait loop.
        unsafe { super::prompt::reovim_get_keystroke(ptr::null_mut()) }
    } else {
        character
    }
}
pub fn reovim_safe_vgetc() -> i32 {
    safe_get()
}
pub fn reovim_plain_vgetc() -> i32 {
    loop {
        let character = safe_get();
        if !buffer_hf::ignored_keys().contains(&character) {
            return character;
        }
    }
}

pub(crate) use reovim_plain_vgetc as plain_vgetc;
fn peek() -> i32 {
    let empty = readbufs_empty();
    if let Some(ch) = retired::with_getchar_state(|s| s.unget.peek(empty)) {
        ch
    } else {
        super::reader::reovim_vgetorpeek(false)
    }
}
pub fn reovim_vpeekc() -> i32 {
    peek()
}
export!(safe reovim_vpeekc_any,()->i32,h,{
    let character = peek();
    if character == 0 && host::typebuf().with(|tb| tb.length) > 0 { 27 } else { character }
});
export!(safe reovim_char_avail,()->bool,h,{
    if host::disable_available().get() { return false; }
    host::no_mapping().add(1);
    let character = peek();
    host::no_mapping().add(-1);
    character != 0
});
pub fn reovim_vungetc(character: i32) {
    retired::with_getchar_state(|s| {
        s.unget.save(
            character,
            reovim_base::editor_globals::mod_mask(),
            reovim_base::editor_globals::mouse_grid(),
            reovim_base::editor_globals::mouse_row(),
            reovim_base::editor_globals::mouse_col(),
            reovim_base::editor_globals::key_stuffed(),
        );
    });
}
export!(safe reovim_check_end_reg_executing,(advance:bool)->(),h,{
    if reovim_base::editor_globals::reg_executing()!=0 && (host::typebuf().with(|tb| tb.mapped)==0 || reovim_base::editor_globals::pending_end_reg_executing()!=0) {
        if advance { reovim_base::editor_globals::set_reg_executing(0);reovim_base::editor_globals::set_pending_end_reg_executing(0); }
        else { reovim_base::editor_globals::set_pending_end_reg_executing(1); }
    }
});
pub fn reovim_before_blocking() {
    update_script(0);
    if reovim_base::editor_globals::may_garbage_collect() {
        host::collect(false);
    }
}

fn fix_input_buffer_slice(buf: &mut [u8], length: i32) -> i32 {
    if length <= 0 || retired::with_getchar_state(|s| s.curscript < 0) {
        if length >= 0
            && let Some(slot) = buf.get_mut(length as usize)
        {
            *slot = 0;
        }
        return length;
    }
    fix_input_bytes(buf, length as usize) as i32
}

export!(reovim_fix_input_buffer,(buffer:*mut u8,length:i32)->i32,h,{
    let slice = if buffer.is_null() || length < 0 {
        &mut []
    } else {
        core::slice::from_raw_parts_mut(buffer, length as usize * 3 + 1)
    };
    fix_input_buffer_slice(slice, length)
});
fn put_string_in_typebuf(offset: i32, old_length: i32, src: &[u8]) -> i32 {
    let new_length = src.len() as i32;
    let extra = new_length - old_length;
    if extra < 0 {
        reovim_del_typebuf(-extra, offset);
    } else if extra > 0 && insert_type(&src[old_length as usize..], 0, offset, false, false) == 0 {
        return 0;
    }
    host::typebuf().with(|buffer| {
        with_typebuf_planes_mut(buffer, |tb_offset, _, planes| {
            planes.write_bytes_at((tb_offset + offset) as usize, src);
        });
    });
    1
}
export!(reovim_put_string_in_typebuf,(offset:i32,old_length:i32,string:*mut u8,new_length:i32)->i32,h,{
    *string.add(new_length as usize)=0;
    let src = core::slice::from_raw_parts(string, new_length as usize);
    put_string_in_typebuf(offset, old_length, src)
});
export!(safe reovim_at_ins_compl_key,()->bool,h,{
    let key = host::typebuf().with(|buffer| {
        with_typebuf_planes_mut(buffer, |offset, length, planes| {
            let start = offset as usize;
            let len = length.max(0) as usize;
            let end = (start + len).min(planes.bytes.len());
            typebuf_leading_key(&planes.bytes[start..end])
        })
    });
    (super::complete::reovim_ctrl_x_mode_not_default() && super::complete::reovim_vim_is_ctrl_x_key(key)) || (super::complete::reovim_compl_status_local() && matches!(key,14|16))
});

fn script_file() -> *mut c_void {
    let idx = retired::with_getchar_state(|s| s.curscript) as usize;
    assert!(idx < MAXIMUM_SCRIPTS as usize);
    buffer_hf::script_files()
        .cast::<u8>()
        .wrapping_add(idx * SCRIPT_FILE_STRIDE)
        .cast()
}
export!(safe reovim_closescript,()->(),h,{
    let script = retired::with_getchar_state(|s| s.curscript);
    assert!((0..MAXIMUM_SCRIPTS).contains(&script));
    reovim_free_typebuf();
    let saved = host::saved_typebufs().with(|slots| slots[script as usize]);
    host::typebuf().set(saved);
    host::close_file(script_file());
    retired::with_getchar_state(|s| s.curscript -= 1);
});
pub fn reovim_close_all_scripts() {
    while retired::with_getchar_state(|s| s.curscript >= 0) {
        reovim_closescript();
    }
}
export!(reovim_open_scriptin,(name:*mut u8)->bool,h,{
    assert_eq!(retired::with_getchar_state(|s| s.curscript), -1);retired::with_getchar_state(|s| s.curscript += 1);
    let name_cstr = CStr::from_ptr(name.cast());
    let error=if name_cstr.to_bytes()==b"-" {crate::filesystem::buffered::entry_file_open_stdin(buffer_hf::script_files().cast())} else {host::open_file(buffer_hf::script_files(),name_cstr,READ_ONLY|NONBLOCKING,0)};
    if error!=0 {retired::reovim_script_stdin_error(name_cstr,error);retired::with_getchar_state(|s| s.curscript -= 1);return false;}
    reovim_save_typebuf();true
});
export!(reovim_openscript,(name:*mut u8,directly:bool)->(),h,{
    if retired::with_getchar_state(|s| s.curscript + 1 == MAXIMUM_SCRIPTS) {host::error(CStr::from_ptr(buffer_hf::nesting_error().cast()));return;}
    if crate::input::check_secure() || reovim_base::editor_globals::ignore_script() {return;}
    retired::with_getchar_state(|s| s.curscript += 1);host::expand_environment(name,buffer_hf::name_buffer(),NAME_CAPACITY);
    let error=host::open_file(script_file(),CStr::from_ptr(buffer_hf::name_buffer().cast()),READ_ONLY,0);
    if error!=0 {host::open_error(CStr::from_ptr(name.cast()),error);retired::with_getchar_state(|s| s.curscript -= 1);return;}
    reovim_save_typebuf();
    if directly {
        let mut operator = crate::cursor::mouse::control::empty_operator_arguments();
        let saved_mode = host::mode().get();
        let saved_restart = reovim_base::editor_globals::restart_edit();
        let saved_operation = host::finish_operation().get();
        let saved_scroll = reovim_base::editor_globals::msg_scroll();
        host::mode().set(1);
        reovim_base::editor_globals::set_msg_scroll(0);
        reovim_base::editor_globals::set_restart_edit(0);
        crate::value::operators::reovim_clear_oparg((&raw mut operator).cast());
        host::finish_operation().set(false);
        let old_script = retired::with_getchar_state(|s| s.curscript);
        loop {
            host::update_topline();crate::value::normal_mode::state::reovim_normal_cmd(&mut operator,false);reovim_vpeekc();
            if retired::with_getchar_state(|s| s.curscript < old_script) {break;}
        }
        host::mode().set(saved_mode);
        reovim_base::editor_globals::set_msg_scroll(saved_scroll);
        reovim_base::editor_globals::set_restart_edit(saved_restart);
        host::finish_operation().set(saved_operation);
    }
});

/// Pure Safe Rust encoder for `:map <Cmd>...<CR>` key payloads (`reovim_getcmdkeycmd`).
fn push_cmdkey_bytes(out: &mut Vec<u8>, modifiers: i32, character: i32) {
    if modifiers != 0 {
        out.extend_from_slice(&[128, 252, modifiers as u8]);
    }
    if character < 0 {
        out.extend_from_slice(&encode_special_key(character));
    } else {
        out.push(character as u8);
    }
}

/// Pure Safe Rust reader for `:map <Cmd>...<CR>` key payloads, returning `None` if aborted.
fn read_cmdkey_line() -> Option<Vec<u8>> {
    let mut line: Vec<u8> = Vec::with_capacity(32);
    let mut character = -1;
    let mut modifiers = 0;
    let mut aborted = false;
    host::no_mapping().add(1);
    host::interrupted().set(false);
    while character != 0 && !aborted {
        if super::reader::reovim_vgetorpeek(false) == 0 {
            host::error(c"E1255: <Cmd> mapping must end with <CR>");
            aborted = true;
            break;
        }
        character = super::reader::reovim_vgetorpeek(true);
        if character == 128 {
            character = super::reader::reovim_vgetorpeek(true);
            let third = super::reader::reovim_vgetorpeek(true);
            if character == 252 {
                modifiers = third;
                continue;
            }
            character = decode_special_key_pair(character, third, buffer_hf::paste_keys()[2]);
        }
        if host::interrupted().get() {
            aborted = true;
        } else if matches!(character, 10 | 13) {
            character = 0;
        } else if character == 27 {
            aborted = true;
        } else if character == buffer_hf::command_keys()[0] {
            host::error(c"E1136: <Cmd> mapping must end with <CR> before second <Cmd>");
            aborted = true;
        } else if character == buffer_hf::command_keys()[1] {
            line.extend_from_slice(b"<SNR>");
        } else {
            push_cmdkey_bytes(&mut line, modifiers, character);
        }
        modifiers = 0;
    }
    host::no_mapping().add(-1);
    (!aborted).then_some(line)
}

export!(reovim_getcmdkeycmd,(_prompt:i32,_cookie:*mut c_void,_indent:i32,_concatenate:bool)->*mut u8,h,{
    match read_cmdkey_line() {
        Some(line) => crate::allocation::reovim_xmemdupz(line.as_ptr().cast(), line.len()).cast::<u8>(),
        None => ptr::null_mut(),
    }
});

export!(safe reovim_check_simplify_modifier,(maximum:i32)->i32,h,{
    if host::mode().get() & 128 != 0 || retired::with_getchar_state(|s| s.no_reduce_keys > 0) {
        return 0;
    }
    let found = host::typebuf().with(|buffer| {
        with_typebuf_planes_mut(buffer, |tb_offset, tb_len, planes| {
            for offset in 0..maximum {
                if offset + 3 >= tb_len {
                    break;
                }
                let idx = (tb_offset + offset) as usize;
                if planes.bytes[idx] == 128 && planes.bytes[idx + 1] == 252 {
                    let orig_mod = i32::from(planes.bytes[idx + 2]);
                    let mut modifier = orig_mod;
                    let character = i32::from(planes.bytes[idx + 3]);
                    let merged = merge_ctrl_modifiers(character, &mut modifier);
                    if merged != character {
                        if offset == 0 {
                            reovim_base::editor_globals::set_vgetc_char(character);
                            reovim_base::editor_globals::set_vgetc_mod_mask(orig_mod);
                        }
                        let mut encoded = [0u8; 6];
                        let length = if merged < 0 {
                            encoded[..3].copy_from_slice(&encode_special_key(merged));
                            3
                        } else {
                            crate::unicode::char2bytes_slice(merged, &mut encoded)
                        };
                        if modifier != 0 {
                            planes.bytes[idx + 2] = modifier as u8;
                        }
                        return Some((offset, modifier == 0, encoded, length));
                    }
                }
            }
            None
        })
    });
    if let Some((offset, replace_prefix, encoded, length)) = found {
        let result = if replace_prefix {
            put_string_in_typebuf(offset, 4, &encoded[..length])
        } else {
            put_string_in_typebuf(offset + 3, 1, &encoded[..length])
        };
        if result == 0 { -1 } else { length as i32 }
    } else {
        0
    }
});
export!(safe reovim_add_byte_to_showcmd,(byte:u8)->(),h,{
    if host::show_commands().get() == 0 || reovim_base::editor_globals::msg_silent() != 0 {
        return;
    }
    let completed = retired::with_getchar_state(|s| {
        if !recording_byte(&mut s.showcmd, byte) {
            return None;
        }
        let len = s.showcmd.length;
        let mut buf = s.showcmd.bytes;
        buf[len] = 0;
        s.showcmd.length = 0;
        Some((buf, len))
    });
    let Some((buf, len)) = completed else { return; };
    decode_showcmd_sequence(&buf[..len], |c| {
        let _ = host::show_character(c);
    });
});
export!(safe reovim_map_execute_lua,(may_repeat:bool,discard:bool)->bool,h,{
    let mut buf = [0u8; 32];
    let mut len = 0usize;
    let mut character = -1;
    let mut aborted = false;
    host::no_mapping().add(1);
    host::interrupted().set(false);
    while character != 0 && !aborted {
        character = super::reader::reovim_vgetorpeek(true);
        if host::interrupted().get() {
            aborted = true;
        } else if matches!(character, 10 | 13) {
            character = 0;
        } else if len < 31 {
            buf[len] = character as u8;
            len += 1;
        }
    }
    host::no_mapping().add(-1);
    if aborted || discard {
        return !aborted;
    }
    let reference = parse_c_atoi(&buf[..len]);
    if may_repeat {
        host::repeat_lua().set(reference);
    }
    host::call_lua_and_report(reference);
    true
});
export!(reovim_paste_store,(channel:u64,state:i32,text:crate::decoration::ApiString,crlf:bool)->(),h,{
    let mode = host::mode().get();
    if mode & 8 != 0 {
        return;
    }
    let redo = !retired::with_getchar_state(|s| s.block_redo);
    let record = reovim_base::editor_globals::reg_recording() != 0
        && channel & buffer_hf::internal_call_mask() == 0;
    if !redo && !record {
        return;
    }
    if state != -1 {
        let character = if state == 0 {
            buffer_hf::paste_keys()[0]
        } else {
            buffer_hf::paste_keys()[1]
        };
        if redo {
            if state == 0 && mode & 16 == 0 {
                reovim_ResetRedobuff();
            }
            append_char_to(host::BufferSlot::Redo, character);
        }
        if record {
            append_char_to(host::BufferSlot::Recorded, character);
        }
        return;
    }
    let bytes = if text.size == 0 || text.data.is_null() {
        &[][..]
    } else {
        core::slice::from_raw_parts(text.data, text.size)
    };
    emit_paste_chunks(bytes, crlf, |chunk| match chunk {
        StuffChunk::Slice(chunk) => {
            if redo {
                append_bytes_to(host::BufferSlot::Redo, chunk);
            }
            if record {
                append_bytes_to(host::BufferSlot::Recorded, chunk);
            }
        }
        StuffChunk::Char(character) => {
            if redo {
                append_byte_to(host::BufferSlot::Redo, character);
            }
            if record {
                append_byte_to(host::BufferSlot::Recorded, character);
            }
        }
    });
});
export!(safe reovim_paste_repeat,(count:i32)->(),h,{
    let mut line: Vec<u8> = Vec::with_capacity(32);
    let mut aborted = false;
    host::no_mapping().add(1);
    host::interrupted().set(false);
    while !aborted {
        let mut byte = super::reader::reovim_vgetorpeek(true) as u8;
        if byte == 128 {
            byte = super::reader::reovim_vgetorpeek(true) as u8;
            let third = super::reader::reovim_vgetorpeek(true) as u8;
            let character = decode_special_key_pair(
                i32::from(byte),
                i32::from(third),
                buffer_hf::paste_keys()[2],
            );
            if character == buffer_hf::paste_keys()[1] {
                break;
            } else if character == buffer_hf::paste_keys()[2] {
                line.push(0);
            } else if character == 128 {
                line.push(128);
            } else {
                line.extend_from_slice(&[128, byte, third]);
            }
        } else {
            line.push(byte);
        }
        aborted = host::interrupted().get();
    }
    host::no_mapping().add(-1);
    if !aborted && count > 0 {
        host::paste_lines(&mut line, count);
    }
});
/// Drain pending raw input bytes after an interrupt until input empties or a bare Ctrl-C arrives.
fn drain_interrupted_input() {
    let mut discarded = [0u8; 154];
    loop {
        let count = host::read_input(
            Some(&mut discarded[..(MAX_MAPPING * 3 + 3) as usize]),
            0,
            0,
            ptr::null_mut(),
        );
        if count == 0 || (count == 1 && discarded[0] == 3) {
            break;
        }
    }
}

fn inchar_slice(buf: &mut [u8], wait: isize) -> i32 {
    let mut length = 0;
    let mut escape = false;
    let change = host::typebuf().with(|tb| tb.changed);
    if wait == -1 || wait > 100 {
        // SAFETY: Single-threaded editor runtime; UI flush is safe before blocking input wait.
        unsafe { host::flush_ui() };
    }
    if host::mode().get() != 8193 {
        reovim_base::editor_globals::set_did_outofmem_msg(false);
        host::did_swapwrite_msg().set(false);
    }
    let mut read = -1;
    while retired::with_getchar_state(|s| s.curscript >= 0)
        && read <= 0
        && !reovim_base::editor_globals::ignore_script()
    {
        let (nread, byte) = if host::interrupted().get() {
            (-1, 0)
        } else {
            host::read_script_byte(script_file())
        };
        read = nread;
        if host::interrupted().get() || read != 1 {
            reovim_closescript();
            if host::interrupted().get() {
                escape = true;
            } else {
                return -1;
            }
        } else {
            if let Some(first) = buf.first_mut() {
                *first = byte;
            }
            length = 1;
        }
    }
    if read <= 0 {
        if host::interrupted().get() {
            drain_interrupted_input();
            return i32::from(escape);
        }
        if wait == -1 || wait > 10 {
            // SAFETY: Single-threaded editor runtime; UI flush is safe before input read.
            unsafe { host::flush_ui() };
        }
        let max_read = (buf.len().saturating_sub(1)) / 3;
        length = host::read_input(
            Some(&mut buf[..max_read]),
            wait as i32,
            change,
            ptr::null_mut(),
        );
    }
    if reovim_typebuf_changed(change) {
        return 0;
    }
    if length > 0 {
        change_type();
    }
    fix_input_buffer_slice(buf, length)
}

export!(reovim_inchar,(buffer:*mut u8,maximum:i32,wait:isize)->i32,h,{
    let slice = if buffer.is_null() || maximum < 0 {
        &mut []
    } else {
        core::slice::from_raw_parts_mut(buffer, maximum as usize + 1)
    };
    inchar_slice(slice, wait)
});

/// Normalize keypad/Home/End keys and aliases in `vgetc`, clearing `mod_mask` when folded.
fn normalize_vgetc_key(character: i32, mod_mask: &mut i32) -> i32 {
    let group = if buffer_hf::home_keys()[..2].contains(&character) {
        Some(buffer_hf::home_keys())
    } else if buffer_hf::end_keys()[..2].contains(&character) {
        Some(buffer_hf::end_keys())
    } else {
        None
    };
    if let Some(keys) = group {
        if *mod_mask == buffer_hf::modifier_flags()[1] {
            *mod_mask = 0;
            keys[2]
        } else if *mod_mask == buffer_hf::modifier_flags()[2] {
            *mod_mask = 0;
            keys[3]
        } else {
            keys[4]
        }
    } else if let Some(alias) = buffer_hf::key_aliases()
        .iter()
        .find(|pair| pair[0] == character)
    {
        alias[1]
    } else {
        character
    }
}

export!(safe reovim_vgetc,()->i32,h,{
    if reovim_base::editor_globals::may_garbage_collect()
        && reovim_base::editor_globals::want_garbage_collect()
    {
        host::collect(false);
    }
    let mut character;
    if reovim_can_get_old_char() {
        let (ch, mods, mgrid, mrow, mcol) = retired::with_getchar_state(|s| s.unget.take());
        character = ch;
        reovim_base::editor_globals::set_mod_mask(mods);
        reovim_base::editor_globals::set_mouse_grid(mgrid);
        reovim_base::editor_globals::set_mouse_row(mrow);
        reovim_base::editor_globals::set_mouse_col(mcol);
    } else {
        reovim_base::editor_globals::set_mod_mask(0);
        reovim_base::editor_globals::set_vgetc_mod_mask(0);
        reovim_base::editor_globals::set_vgetc_char(0);
        retired::with_getchar_state(|s| s.last_recorded_len -= s.last_get_recorded);
        loop {
            let modified = reovim_base::editor_globals::mod_mask() != 0;
            if modified {
                host::no_mapping().add(1);
                host::allow_keys().add(1);
            }
            character = super::reader::reovim_vgetorpeek(true);
            if modified {
                host::no_mapping().add(-1);
                host::allow_keys().add(-1);
            }
            if character == 128 {
                let allow = host::allow_keys().get();
                host::no_mapping().add(1);
                host::allow_keys().set(0);
                let second = super::reader::reovim_vgetorpeek(true);
                character = super::reader::reovim_vgetorpeek(true);
                host::no_mapping().add(-1);
                host::allow_keys().set(allow);
                if second == 252 {
                    reovim_base::editor_globals::set_mod_mask(character);
                    continue;
                }
                character = decode_special_key_pair(second, character, buffer_hf::paste_keys()[2]);
            }
            let length = if (0..=255).contains(&character) {
                crate::utf8::lead_length(character as u8)
            } else {
                1
            };
            if length > 1 {
                let mut encoded = [0u8; 7];
                host::no_mapping().add(1);
                encoded[0] = character as u8;
                for byte in encoded.iter_mut().take(length).skip(1) {
                    *byte = super::reader::reovim_vgetorpeek(true) as u8;
                    if *byte == 128 {
                        super::reader::reovim_vgetorpeek(true);
                        super::reader::reovim_vgetorpeek(true);
                    }
                }
                host::no_mapping().add(-1);
                character = crate::utf8::decode_with_length_slice(&encoded[..length]).1;
            }
            if host::no_mapping().get() == 0
                && host::key_typed().get()
                && reovim_base::editor_globals::mod_mask() == buffer_hf::modifier_flags()[0]
                && host::mode().get() & 128 == 0
                && !crate::cursor::mouse::reovim_is_mouse_key(character)
            {
                reovim_base::editor_globals::set_mod_mask(0);
                let length = reovim_ins_char_typebuf(character, 0, false);
                reovim_ins_char_typebuf(27, 0, false);
                let old_length = length + 3;
                reovim_ungetchars(old_length);
                retired::on_key_pop_tail(old_length as usize);
                continue;
            }
            if reovim_base::editor_globals::vgetc_char() == 0 {
                reovim_base::editor_globals::set_vgetc_mod_mask(
                    reovim_base::editor_globals::mod_mask(),
                );
                reovim_base::editor_globals::set_vgetc_char(character);
            }
            let mut mods = reovim_base::editor_globals::mod_mask();
            character = normalize_vgetc_key(character, &mut mods);
            reovim_base::editor_globals::set_mod_mask(mods);
            break;
        }
        retired::with_getchar_state(|s| s.last_get_recorded = s.last_recorded_len);
    }
    reovim_base::editor_globals::set_may_garbage_collect(false);
    let mut on_key_cstr = retired::on_key_take_cstr();
    if host::on_key(character, &mut on_key_cstr) {
        if character == buffer_hf::command_keys()[0] {
            let _ = read_cmdkey_line();
        } else if character == crate::input::complete::host::deferred_keys()[2] {
            reovim_map_execute_lua(false, true);
        } else if character == buffer_hf::paste_keys()[0] {
            reovim_paste_repeat(0);
        }
        character = buffer_hf::ignored_keys()[0];
    }
    retired::on_key_reset_with(on_key_cstr);
    if character != buffer_hf::ignored_keys()[0] {
        reovim_state_no_longer_safe(Some(c"key typed"));
    }
    character
});

/// Encode a `getchar()`/`getcharstr()` key and optional modifier mask into a NUL-terminated byte array.
fn encode_getchar_result(number: i32, mod_mask: i32) -> ([u8; 10], usize) {
    let mut bytes = [0u8; 10];
    let mut length = 0usize;
    if mod_mask != 0 {
        bytes[..3].copy_from_slice(&[128, 252, mod_mask as u8]);
        length = 3;
    }
    if number < 0 {
        bytes[length..length + 3].copy_from_slice(&encode_special_key(number));
        length += 3;
    } else {
        length += crate::unicode::char2bytes_slice(number, &mut bytes[length..]);
    }
    (bytes, length)
}

export!(reovim_getchar_common,(arguments:*mut crate::value::Value,result:*mut crate::value::Value,allow_number:bool)->(),h,{
    let mut allow_number = allow_number;
    let previous_error = reovim_base::editor_globals::called_emsg();
    let mut error = false;
    let mut simplify = true;
    let mut cursor = 0u8;
    if (*arguments).kind != 0 && host::check_dictionary_argument(arguments, 1) == 0 {
        return;
    }
    if (*arguments).kind != 0 && (*arguments.add(1)).kind == 5 {
        let dictionary = (*arguments.add(1)).data.dict;
        if allow_number {
            allow_number =
                crate::value::reovim_tv_dict_get_bool(dictionary, c"number".as_ptr().cast(), 1)
                    != 0;
        } else if !crate::value::reovim_tv_dict_find(dictionary, c"number".as_ptr().cast(), -1)
            .is_null()
        {
            host::invalid_number_option();
        }
        simplify =
            crate::value::reovim_tv_dict_get_bool(dictionary, c"simplify".as_ptr().cast(), 1) != 0;
        let setting = crate::input::complete::host::dictionary_string(&*dictionary, c"cursor", false);
        if !setting.is_null() {
            let text = CStr::from_ptr(setting.cast()).to_bytes();
            if let Some(mode) = parse_getchar_cursor_option(text) {
                cursor = mode;
            } else {
                host::invalid_cursor_option(CStr::from_ptr(setting.cast()));
            }
        }
    }
    if reovim_base::editor_globals::called_emsg() != previous_error {
        return;
    }
    if cursor == b'h' {
        host::busy(true);
    }
    host::no_mapping().add(1);
    host::allow_keys().add(1);
    let _no_reduce = retired::NoReduceGuard::enter(!simplify);
    let number = loop {
        if cursor == b'm' || (cursor == 0 && reovim_base::editor_globals::msg_col() > 0) {
            host::cursor(
                host::message_row().get(),
                reovim_base::editor_globals::msg_col(),
            );
        }
        let number = if (*arguments).kind == 0
            || ((*arguments).kind == 1 && (*arguments).data.number == -1)
        {
            if !reovim_char_avail() {
                host::flush_ui();
                host::read_input(
                    None,
                    -1,
                    host::typebuf().with(|tb| tb.changed),
                    host::events().get(),
                );
                if super::os::reovim_input_available() == 0 && !super::state::main_queue_empty() {
                    super::state::reovim_state_handle_k_event();
                    continue;
                }
            }
            reovim_safe_vgetc()
        } else if crate::input::value_number_checked(arguments, &mut error) == 1 {
            reovim_vpeekc_any()
        } else if error || reovim_vpeekc_any() == 0 {
            0
        } else {
            reovim_safe_vgetc()
        };
        if !buffer_hf::ignored_keys().contains(&number) {
            break number;
        }
    };
    host::no_mapping().add(-1);
    host::allow_keys().add(-1);
    drop(_no_reduce);
    if cursor == b'h' {
        host::busy(false);
    }
    for variable in buffer_hf::mouse_variables() {
        host::set_variable(variable, 0);
    }
    if number != 0 && (!allow_number || number < 0 || reovim_base::editor_globals::mod_mask() != 0) {
        let (bytes, length) = encode_getchar_result(number, reovim_base::editor_globals::mod_mask());
        let text = crate::input::allocate(length + 1).cast::<u8>();
        ptr::copy_nonoverlapping(bytes.as_ptr(), text, length + 1);
        (*result).kind = 2;
        (*result).data.string = text;
        if crate::cursor::mouse::reovim_is_mouse_key(number) {
            let mut row = reovim_base::editor_globals::mouse_row();
            let mut column = reovim_base::editor_globals::mouse_col();
            let mut grid = reovim_base::editor_globals::mouse_grid();
            if row >= 0 && column >= 0 {
                let window =
                    crate::cursor::mouse::reovim_mouse_find_win_inner(&mut grid, &mut row, &mut column);
                if window.is_null() {
                    return;
                }
                let mut line = 0;
                crate::cursor::mouse::reovim_mouse_comp_pos(
                    window,
                    &mut row,
                    &mut column,
                    &mut line,
                );
                if let Some((zero_idx, win)) = crate::value::window::host::windows_live_iter()
                    .enumerate()
                    .find(|(_, w)| w.raw().as_ptr() == window.cast())
                {
                    let index = (zero_idx + 1) as i64;
                    let handle = win.handle();
                    for (variable, value) in buffer_hf::mouse_variables().into_iter().zip([
                        index,
                        i64::from(handle),
                        i64::from(line),
                        i64::from(column + 1),
                    ]) {
                        host::set_variable(variable, value);
                    }
                }
            }
        }
    } else if !allow_number {
        (*result).kind = 2;
    } else {
        (*result).data.number = number as i64;
    }
});
export!(reovim_f_getchar,(arguments:*mut crate::value::Value,result:*mut crate::value::Value,_function:super::HistoryFunctionData)->(),h,{reovim_getchar_common(arguments,result,true);});
export!(reovim_f_getcharstr,(arguments:*mut crate::value::Value,result:*mut crate::value::Value,_function:super::HistoryFunctionData)->(),h,{reovim_getchar_common(arguments,result,false);});
export!(reovim_f_getcharmod,(_arguments:*mut crate::value::Value,result:*mut crate::value::Value,_function:super::HistoryFunctionData)->(),h,{(*result).data.number= reovim_base::editor_globals::mod_mask() as i64;});

pub use reovim_ins_char_typebuf as ins_char_typebuf;
pub use reovim_map_execute_lua as map_execute_lua;
pub use reovim_merge_modifiers as merge_modifiers;
pub(crate) use reovim_open_scriptin as open_scriptin;
pub use reovim_paste_repeat as paste_repeat;
pub use reovim_ungetchars as ungetchars;
pub(crate) use reovim_vgetc as vgetc;

#[path = "getchar_retired.rs"]
pub mod retired;

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_recording_state() -> RecordingState {
        RecordingState {
            bytes: [0; 22],
            previous: 0,
            length: 0,
            special: 0,
            multibyte: 0,
        }
    }

    #[test]
    fn recording_byte_ascii_and_utf8_sequences() {
        let mut st = empty_recording_state();
        assert!(recording_byte(&mut st, b'a'));
        assert_eq!(&st.bytes[..st.length], b"a");

        st.length = 0;
        // 3-byte UTF-8 '한' = [0xED, 0x95, 0x9C]
        assert!(!recording_byte(&mut st, 0xED));
        assert!(!recording_byte(&mut st, 0x95));
        assert!(recording_byte(&mut st, 0x9C));
        assert_eq!(&st.bytes[..st.length], &[0xED, 0x95, 0x9C]);
    }

    #[test]
    fn recording_byte_special_and_modifier_sequences() {
        let mut st = empty_recording_state();
        // K_SPECIAL (128), KS_MODIFIER (252), modmask (4), then 'a'
        assert!(!recording_byte(&mut st, 128));
        assert!(!recording_byte(&mut st, 252));
        assert!(!recording_byte(&mut st, 4));
        assert!(recording_byte(&mut st, b'a'));
        assert_eq!(&st.bytes[..st.length], &[128, 252, 4, b'a']);

        // K_SPECIAL (128), KS_SPECIAL (254), KE_FILLER (88) -> literal 0x80 (1-byte lead)
        st.length = 0;
        assert!(!recording_byte(&mut st, 128));
        assert!(!recording_byte(&mut st, 254));
        assert!(recording_byte(&mut st, 88));
        assert_eq!(st.previous, 128);
    }

    #[test]
    fn merge_ctrl_modifiers_folds_and_clears_ctrl_bit() {
        let mut mods = 4;
        assert_eq!(merge_ctrl_modifiers(i32::from(b'a'), &mut mods), 1);
        assert_eq!(mods, 0);

        let mut mods = 4 | 8;
        assert_eq!(
            merge_ctrl_modifiers(i32::from(b'@'), &mut mods),
            -(255 + (88 << 8))
        );
        assert_eq!(mods, 8);

        let mut mods = 4;
        assert_eq!(merge_ctrl_modifiers(i32::from(b'6'), &mut mods), 30);
        assert_eq!(mods, 0);

        // Non-foldable character leaves Ctrl bit intact
        let mut mods = 4;
        assert_eq!(
            merge_ctrl_modifiers(i32::from(b'1'), &mut mods),
            i32::from(b'1')
        );
        assert_eq!(mods, 4);
    }

    #[test]
    fn decode_special_key_pair_cases() {
        assert_eq!(decode_special_key_pair(254, 88, -999), 128);
        assert_eq!(decode_special_key_pair(255, 88, -999), -999);
        assert_eq!(
            decode_special_key_pair(b'k' as i32, b'u' as i32, -999),
            -((b'k' as i32) | ((b'u' as i32) << 8))
        );
    }

    #[test]
    fn parse_getchar_cursor_option_cases() {
        assert_eq!(parse_getchar_cursor_option(b"hide"), Some(b'h'));
        assert_eq!(parse_getchar_cursor_option(b"keep"), Some(b'k'));
        assert_eq!(parse_getchar_cursor_option(b"msg"), Some(b'm'));
        assert_eq!(parse_getchar_cursor_option(b""), None);
        assert_eq!(parse_getchar_cursor_option(b"show"), None);
    }

    #[test]
    fn format_number_buf_formats_and_truncates_with_nul() {
        let mut buf = [0xAAu8; 16];
        assert_eq!(host::format_number_buf(&mut buf, -42), 3);
        assert_eq!(&buf[..4], b"-42\0");

        let mut tiny = [0xAAu8; 3];
        assert_eq!(host::format_number_buf(&mut tiny, 12345), 2);
        assert_eq!(&tiny, b"12\0");

        assert_eq!(host::format_number_buf(&mut [], 7), 0);
    }

    #[test]
    fn encode_buffer_byte_handles_ascii_nul_csi_and_specials() {
        assert_eq!(encode_buffer_byte(i32::from(b'x')), ([b'x', 0, 0], 1));
        assert_eq!(encode_buffer_byte(0), ([128, 255, 88], 3));
        assert_eq!(encode_buffer_byte(128), ([128, 254, 88], 3));
        let key = -((b'k' as i32) | ((b'u' as i32) << 8));
        assert_eq!(encode_buffer_byte(key), ([128, b'k', b'u'], 3));
    }

    #[test]
    fn fill_noremap_flags_and_adjust_counter_behavior() {
        let mut flags = [9u8; 5];
        fill_noremap_flags(&mut flags, -1);
        assert_eq!(flags, [1, 1, 1, 1, 1]);

        fill_noremap_flags(&mut flags, -2);
        assert_eq!(flags, [2, 2, 2, 2, 2]);

        fill_noremap_flags(&mut flags, -3);
        assert_eq!(flags, [4, 0, 0, 0, 0]);

        fill_noremap_flags(&mut flags, 2);
        assert_eq!(flags, [1, 1, 0, 0, 0]);

        assert_eq!(adjust_typebuf_counter(10, 2, 3), 7);
        assert_eq!(adjust_typebuf_counter(4, 2, 3), 2);
        assert_eq!(adjust_typebuf_counter(2, 2, 3), 2);
    }

    #[test]
    fn fix_input_bytes_escapes_nul_and_non_extra_kspecial() {
        let mut buf = [0u8; 32];
        // Input: [b'a', 0, 128, 253, 9, 128, b'b']
        // - 0 -> [128, 255, 88]
        // - 128, 253, 9 -> preserved (KS_EXTRA)
        // - 128, b'b' -> [128, 254, 88, b'b']
        let src = [b'a', 0, 128, 253, 9, 128, b'b'];
        buf[..src.len()].copy_from_slice(&src);
        let new_len = fix_input_bytes(&mut buf, src.len());
        assert_eq!(
            &buf[..new_len],
            &[b'a', 128, 255, 88, 128, 253, 9, 128, 254, 88, b'b']
        );
        assert_eq!(buf[new_len], 0);
    }

    #[test]
    fn typebuf_leading_key_and_parse_c_atoi_and_trimmed_recorded() {
        assert_eq!(typebuf_leading_key(b"x"), i32::from(b'x'));
        // K_SPECIAL + KS_MODIFIER + Ctrl(4) + 'n' -> Ctrl-N (14)
        assert_eq!(typebuf_leading_key(&[128, 252, 4, b'n']), 14);
        // Too short to fold
        assert_eq!(typebuf_leading_key(&[128, 252, 4]), 128);

        assert_eq!(parse_c_atoi(b"  -123abc"), -123);
        assert_eq!(parse_c_atoi(b"+45"), 45);
        assert_eq!(parse_c_atoi(b""), 0);

        assert_eq!(trimmed_recorded_len(b"abc\x0fxy", 2, true), 3);
        assert_eq!(trimmed_recorded_len(b"abc\x0fxy", 2, false), 4);
    }

    #[test]
    fn redo_lit_stuff_special_and_stuff_escaped_chunkers() {
        let ascii_decode = |rest: &[u8]| (i32::from(rest[0]), 1usize);
        let fmt_chunk = |chunk: StuffChunk<'_>| match chunk {
            StuffChunk::Slice(s) => format!("S:{}", String::from_utf8_lossy(s)),
            StuffChunk::Char(c) => format!("C:{c}"),
        };

        let mut redo_events: Vec<String> = Vec::new();
        emit_redo_lit_chunks(b"ab\x01c0", true, ascii_decode, |ch| {
            redo_events.push(fmt_chunk(ch));
        });
        assert_eq!(
            redo_events,
            vec!["S:ab", "C:22", "C:1", "S:c", "C:22", "S:048"]
        );

        let mut redo_not_nul: Vec<String> = Vec::new();
        emit_redo_lit_chunks(b"abc0", false, ascii_decode, |ch| {
            redo_not_nul.push(fmt_chunk(ch));
        });
        assert_eq!(redo_not_nul, vec!["S:abc0"]);

        let mut special_events: Vec<String> = Vec::new();
        emit_stuff_special_chunks(
            &[128, 253, 9, b'\r', b'\n', 27, b'x'],
            false,
            ascii_decode,
            |ch| match ch {
                StuffChunk::Slice(s) => special_events.push(format!("S:{s:?}")),
                StuffChunk::Char(c) => special_events.push(format!("C:{c}")),
            },
        );
        assert_eq!(
            special_events,
            vec!["S:[128, 253, 9]", "C:32", "C:32", "C:32", "C:120"]
        );

        let mut esc_events: Vec<String> = Vec::new();
        emit_stuff_escaped_chunks(b"hi\t\x01\x7f", true, ascii_decode, |ch| {
            esc_events.push(fmt_chunk(ch));
        });
        assert_eq!(
            esc_events,
            vec!["S:hi", "C:9", "C:22", "C:1", "C:22", "C:127"]
        );
    }

    #[test]
    fn typebuf_planes_mut_splice_write_and_delete_preserve_nul_and_flags() {
        let mut old_bytes = [0u8; 24];
        let mut old_noremap = [0u8; 24];
        // Existing content "abcdef\0" at offset 4, length 6.
        old_bytes[4..11].copy_from_slice(b"abcdef\0");
        old_noremap[4..10].copy_from_slice(&[1, 2, 3, 4, 5, 6]);

        let mut new_bytes = [0u8; 32];
        let mut new_noremap = [0u8; 32];
        let mut planes = TypebufPlanesMut {
            bytes: &mut new_bytes,
            noremap: &mut new_noremap,
        };
        planes.splice_from_old(TypebufSpliceSpec {
            old_bytes: &old_bytes,
            old_noremap: &old_noremap,
            old_offset: 4,
            old_len: 6,
            insert_offset: 2,
            inserted: b"XY",
            new_offset: 6,
        });
        assert_eq!(&planes.bytes[6..15], b"abXYcdef\0");
        assert_eq!(&planes.noremap[6..8], &[1, 2]);
        assert_eq!(&planes.noremap[10..14], &[3, 4, 5, 6]);

        // Delete 2 bytes at offset 3 ("Yc") while rebasing offset from 6 down to max_mapping=2.
        let mut cur_off = 6i32;
        planes.delete_range(&mut cur_off, 6, 3, 2, 2);
        assert_eq!(cur_off, 2);
        assert_eq!(&planes.bytes[2..9], b"abXdef\0");
        assert_eq!(&planes.noremap[2..4], &[1, 2]);
        assert_eq!(&planes.noremap[5..8], &[4, 5, 6]);

        // Direct write_bytes_at updates a slice in place.
        planes.write_bytes_at(3, b"ZZ");
        assert_eq!(&planes.bytes[2..9], b"aZZdef\0");
    }

    #[test]
    fn push_cmdkey_bytes_encodes_plain_modified_and_special_keys() {
        let mut out = Vec::new();
        push_cmdkey_bytes(&mut out, 0, b'a' as i32);
        push_cmdkey_bytes(&mut out, 4, b'x' as i32);
        push_cmdkey_bytes(&mut out, 0, -((0x01 << 8) | 0x23));
        push_cmdkey_bytes(&mut out, 0, 0);
        assert_eq!(out, vec![b'a', 128, 252, 4, b'x', 128, 0x23, 0x01, 0]);
    }

    #[test]
    fn emit_paste_chunks_splits_specials_and_folds_crlf() {
        let mut events: Vec<String> = Vec::new();
        emit_paste_chunks(b"hi\r\nthere\x00\x80!", true, |chunk| match chunk {
            StuffChunk::Slice(s) => events.push(format!("S:{}", String::from_utf8_lossy(s))),
            StuffChunk::Char(c) => events.push(format!("C:{c}")),
        });
        assert_eq!(
            events,
            vec!["S:hi", "C:10", "S:there", "C:0", "C:128", "S:!"]
        );

        let mut raw_cr: Vec<String> = Vec::new();
        emit_paste_chunks(b"a\r\nb", false, |chunk| match chunk {
            StuffChunk::Slice(s) => raw_cr.push(format!("S:{}", String::from_utf8_lossy(s))),
            StuffChunk::Char(c) => raw_cr.push(format!("C:{c}")),
        });
        assert_eq!(raw_cr, vec!["S:a\r", "C:10", "S:b"]);
    }

    #[test]
    fn decode_showcmd_sequence_handles_modifiers_utf8_and_ctrl_fold() {
        let mut out = Vec::new();
        // K_SPECIAL + KS_MODIFIER + Ctrl(4) + 'a' -> folded Ctrl-A (1) with no modifier prefix
        decode_showcmd_sequence(&[128, 252, 4, b'a'], |ch| out.push(ch));
        assert_eq!(out, vec![1]);

        // K_SPECIAL + KS_MODIFIER + Alt(8) + 'x' -> modifier prefix preserved
        out.clear();
        decode_showcmd_sequence(&[128, 252, 8, b'x'], |ch| out.push(ch));
        assert_eq!(out, vec![128, 252, 8, b'x' as i32]);

        // 3-byte UTF-8 '한' = [0xED, 0x95, 0x9C]
        out.clear();
        decode_showcmd_sequence(&[0xED, 0x95, 0x9C], |ch| out.push(ch));
        assert_eq!(out, vec!['한' as i32]);
    }

    #[test]
    fn encode_special_key_and_getchar_result_cases() {
        let key = -((0x12 << 8) | 0x34);
        assert_eq!(encode_special_key(key), [128, 0x34, 0x12]);

        let (buf, len) = encode_getchar_result(b'a' as i32, 4);
        assert_eq!(len, 4);
        assert_eq!(&buf[..=len], &[128, 252, 4, b'a', 0]);

        let (buf, len) = encode_getchar_result(key, 0);
        assert_eq!(len, 3);
        assert_eq!(&buf[..=len], &[128, 0x34, 0x12, 0]);
    }

    #[test]
    fn normalize_vgetc_key_resolves_home_end_modifiers_and_aliases() {
        let mut mods = buffer_hf::modifier_flags()[1];
        assert_eq!(
            normalize_vgetc_key(buffer_hf::home_keys()[0], &mut mods),
            buffer_hf::home_keys()[2]
        );
        assert_eq!(mods, 0);

        let mut mods = buffer_hf::modifier_flags()[2];
        assert_eq!(
            normalize_vgetc_key(buffer_hf::end_keys()[1], &mut mods),
            buffer_hf::end_keys()[3]
        );
        assert_eq!(mods, 0);

        let mut mods = 1;
        assert_eq!(
            normalize_vgetc_key(buffer_hf::home_keys()[0], &mut mods),
            buffer_hf::home_keys()[4]
        );
        assert_eq!(mods, 1);

        let alias = buffer_hf::key_aliases()[0];
        assert_eq!(normalize_vgetc_key(alias[0], &mut mods), alias[1]);
        assert_eq!(normalize_vgetc_key(b'z' as i32, &mut mods), b'z' as i32);
    }

    #[test]
    fn safe_input_buffer_append_prepend_read_and_delete_tail() {
        let mut buf = EMPTY_BUFFER;
        assert!(is_buffer_empty(&buf));
        assert_eq!(read(&mut buf, false), 0);

        append_bytes(&mut buf, b"abc");
        assert!(!is_buffer_empty(&buf));
        assert_eq!(read(&mut buf, false), i32::from(b'a'));
        assert_eq!(read(&mut buf, true), i32::from(b'a'));
        assert_eq!(read(&mut buf, false), i32::from(b'b'));

        // Prepending inserts before remaining unread bytes ("bc") while preserving order.
        if buf.index != 0 {
            BUFFER_POOL.with_borrow_mut(|pool| {
                if let Some(slot) = pool.get_mut(buf.index) {
                    slot.start_prepend();
                }
            });
        }
        append_bytes(&mut buf, b"X");
        append_bytes(&mut buf, b"Y");
        assert_eq!(
            contents_vec(&buf, 0, None).as_deref(),
            Some(b"XYbc".as_slice())
        );

        delete_tail(&mut buf, 1);
        assert_eq!(
            contents_vec(&buf, 0, None).as_deref(),
            Some(b"XYb".as_slice())
        );

        free(&mut buf);
        assert!(is_buffer_empty(&buf));
        assert_eq!(buf.index, 0);
    }

    #[test]
    fn read_redo_step_decodes_ascii_special_and_utf8() {
        // 'a', literal 0x80 ([128, 254, 88]), special key, and 3-byte UTF-8 '한'
        let key = -((b'k' as i32) | ((b'u' as i32) << 8));
        let mut bytes = Vec::from(&b"a"[..]);
        bytes.extend_from_slice(&[128, 254, 88]);
        bytes.extend_from_slice(&encode_special_key(key));
        bytes.extend_from_slice("한".as_bytes());

        let mut pos = 0;
        assert_eq!(read_redo_step(&bytes, &mut pos), i32::from(b'a'));
        assert_eq!(read_redo_step(&bytes, &mut pos), 128);
        assert_eq!(read_redo_step(&bytes, &mut pos), key);
        assert_eq!(read_redo_step(&bytes, &mut pos), '한' as i32);
        assert_eq!(read_redo_step(&bytes, &mut pos), 0);
    }

    #[test]
    fn fix_input_buffer_slice_handles_empty_and_non_script() {
        let mut buf = [b'x', b'y', 99];
        assert_eq!(fix_input_buffer_slice(&mut buf, 2), 2);
        assert_eq!(buf[2], 0);
        assert_eq!(fix_input_buffer_slice(&mut buf, 0), 0);
        assert_eq!(buf[0], 0);
    }
}
