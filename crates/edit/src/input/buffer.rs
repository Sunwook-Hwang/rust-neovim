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
use core::cell::Cell;
use core::ffi::{CStr, c_void};
use core::ptr;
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
    pub(crate) use crate::value::normal_mode::showcmd::reovim_add_to_showcmd as show_character;
    #[inline]
    pub(crate) fn paste(
        text: crate::decoration::ApiString,
        arena: &mut crate::script::api_object::UiArena,
        error: &mut crate::decoration::ApiError,
    ) {
        // SAFETY: `arena` and `error` are valid mutable references; paste API upcall is live.
        unsafe {
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_buffer_paste(
                text,
                (arena as *mut crate::script::api_object::UiArena).cast(),
                error,
            )
        }
    }
    pub(crate) use crate::storage::memline::lifecycle::reovim_storage_sync_all as file_sync;
    pub(crate) use crate::storage::undo::reovim_undo_sync as undo_sync;
    #[inline]
    pub(crate) fn collect(testing: bool) -> bool {
        // SAFETY: Single-threaded editor runtime; GC state is live.
        unsafe {
            crate::value::expression::evaluator::gc::reovim_gc_collect(
                crate::value::expression::evaluator::eval_host::gc(),
                testing,
            )
        }
    }
    #[inline]
    pub(crate) fn open_error(name: &CStr, error: i32) {
        // SAFETY: `name` is NUL-terminated and error format/message globals are live.
        unsafe {
            if crate::message::reovim_emsg_not_now() != 0 {
                return;
            }
            let detail = UvError(error).message_ptr();
            let mut args = [
                string_value(name.as_ptr().cast()),
                string_value(detail),
                end_value(),
            ];
            format_error(
                CStr::from_ptr(buffer_hf::open_error_format().cast()),
                &mut args,
            );
        }
    }
    pub(crate) use crate::command::display::reovim_update_topline_cursor as update_topline;
    #[inline]
    pub(crate) fn invalid_number_option() {
        // SAFETY: Single-threaded editor runtime; error format global is live.
        unsafe {
            crate::message::typed_error(
                buffer_hf::invalid_number_format(),
                c"number".as_ptr().cast(),
                false,
            )
        }
    }
    #[inline]
    pub(crate) fn invalid_cursor_option(value: &CStr) {
        // SAFETY: `value` is NUL-terminated and error format/message globals are live.
        unsafe {
            if crate::message::reovim_emsg_not_now() != 0 {
                return;
            }
            let mut args = [
                string_value(c"cursor".as_ptr().cast()),
                string_value(value.as_ptr().cast()),
                end_value(),
            ];
            format_error(
                CStr::from_ptr(buffer_hf::invalid_cursor_format().cast()),
                &mut args,
            );
        }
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
    pub(crate) fn call_lua(reference: i32, error: &mut crate::decoration::ApiError) {
        // SAFETY: Single-threaded editor runtime; `error` is a valid mutable `ApiError`.
        unsafe {
            {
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
                    error,
                );
            }
        }
    }
    pub(crate) use crate::decoration::clear_api_error as clear_error;
    pub(crate) use crate::input::mapping::host::report_lua_error;
    #[inline]
    pub(crate) fn read_input(bytes: &mut [u8], wait: i32, change: i32) -> i32 {
        // SAFETY: `bytes` is a writable slice bounded by `bytes.len()` on the main thread.
        unsafe {
            super::super::os::reovim_input_get(
                bytes.as_mut_ptr(),
                bytes.len() as i32,
                wait,
                change,
                ptr::null_mut(),
            )
        }
    }
    pub(crate) use crate::upcalls::reovim_lua_execute_on_key as on_key;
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
fn format_error(fmt: &CStr, args: &mut [crate::value::Value]) {
    // SAFETY: `fmt` is NUL-terminated and `error_buffer()` has `IO_CAPACITY` writable bytes.
    unsafe {
        let fmt = (crate::input::prompt::prompt_hf::translate)(fmt.as_ptr().cast());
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
        export!(@emit [] $name, ($($arg:$typ),*) -> $ret, $body);
    };
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $_h:ident, $body:block) => {
        export!(@emit [unsafe] $name, ($($arg:$typ),*) -> $ret, $body);
    };
    (@emit [$($uns:tt)*] $name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Native buffers, ownership and arguments satisfy the original getchar contract.
        #[allow(non_snake_case)]
        pub $($uns)* fn $name($($arg:$typ),*) -> $ret {
            // SAFETY: Caller / single-threaded editor runtime upholds the getchar contract.
            unsafe { $body }
        }
    };
}
fn free(buffer: &mut Buffer) {
    // SAFETY: `buffer.first.next` is a null-terminated intrusive linked list of heap `Block`s.
    unsafe {
        let mut block = buffer.first.next;
        while !block.is_null() {
            let next = (*block).next;
            crate::input::free(block.cast());
            block = next;
        }
    }
    buffer.first.next = ptr::null_mut();
    buffer.current = ptr::null_mut();
}
export!(reovim_free_buff,(buffer:*mut Buffer)->(),h,{unshare_redo_if(buffer);free(&mut *buffer);});
fn contents(buffer: &Buffer, zero: i32, length: Option<&mut usize>) -> *mut u8 {
    // SAFETY: `buffer.first.next` is a null-terminated intrusive linked list of NUL-terminated `Block`s.
    unsafe {
        let mut count = 0usize;
        let mut block = buffer.first.next;
        while !block.is_null() {
            count += (*block).length;
            block = (*block).next;
        }
        let mut output = ptr::null_mut();
        let mut used = 0usize;
        if count > 0 || zero != 0 {
            output = crate::input::allocate(count + 1).cast::<u8>();
            let out_slice = core::slice::from_raw_parts_mut(output, count + 1);
            block = buffer.first.next;
            while !block.is_null() {
                let string = ptr::addr_of!((*block).string).cast::<u8>();
                let bytes = CStr::from_ptr(string.cast()).to_bytes();
                out_slice[used..used + bytes.len()].copy_from_slice(bytes);
                used += bytes.len();
                block = (*block).next;
            }
            out_slice[used] = 0;
        }
        if let Some(len_out) = length {
            *len_out = used;
        }
        output
    }
}
export!(reovim_get_buffcont,(buffer:*mut Buffer,zero:i32,length:*mut usize)->*mut u8,h,{contents(&*buffer,zero,length.as_mut())});
export!(safe reovim_get_recorded,()->*mut u8,h,{
    let mut length=0;
    let output=contents(&*buffer_hf::recorded(),1,Some(&mut length));
    if output.is_null() { return output; }
    free(&mut *buffer_hf::recorded());
    let trimmed = trimmed_recorded_len(
        core::slice::from_raw_parts(output, length),
        retired::with_getchar_state(|s| s.last_recorded_len),
        reovim_base::editor_globals::restart_edit() != 0,
    );
    *output.add(trimmed) = 0;
    output
});
export!(safe reovim_get_inserted,()->OptionString,h,{
    let mut length=0;
    let data=contents(&*buffer_hf::redo(),0,Some(&mut length));
    OptionString {data,size:length}
});
fn append_bytes(buffer: &mut Buffer, bytes: &[u8]) {
    let length = bytes.len();
    if length == 0 {
        return;
    }
    // SAFETY: `buffer` is a live intrusive `Block` list on the main thread; `unshare_redo_if`
    // only inspects the pointer address before cloning into a separate snapshot.
    unsafe {
        unshare_redo_if(ptr::from_mut(buffer));
        if buffer.first.next.is_null() {
            buffer.current = ptr::addr_of_mut!(buffer.first);
            buffer.create_block = true;
        } else if buffer.current.is_null() {
            crate::message::reovim_iemsg((crate::input::prompt::prompt_hf::translate)(
                c"E222: Add to read buffer".as_ptr().cast(),
            ));
            return;
        } else if buffer.index != 0 {
            let first = buffer.first.next;
            let dst = ptr::addr_of_mut!((*first).string).cast::<u8>();
            let slice = core::slice::from_raw_parts_mut(dst, (*first).length + 1);
            slice.copy_within(buffer.index..=(*first).length, 0);
            (*first).length -= buffer.index;
            buffer.space += buffer.index;
        }
        buffer.index = 0;
        if !buffer.create_block && buffer.space >= length {
            let current = buffer.current;
            let output = ptr::addr_of_mut!((*current).string)
                .cast::<u8>()
                .add((*current).length);
            ptr::copy_nonoverlapping(bytes.as_ptr(), output, length);
            *output.add(length) = 0;
            (*current).length += length;
            buffer.space -= length;
        } else {
            let capacity = length.max(20);
            let block = crate::input::allocate(core::mem::offset_of!(Block, string) + capacity + 1)
                .cast::<Block>();
            let output = ptr::addr_of_mut!((*block).string).cast::<u8>();
            ptr::copy_nonoverlapping(bytes.as_ptr(), output, length);
            *output.add(length) = 0;
            (*block).length = length;
            buffer.space = capacity - length;
            buffer.create_block = false;
            (*block).next = (*buffer.current).next;
            (*buffer.current).next = block;
            buffer.current = block;
        }
    }
}
export!(reovim_add_buff,(buffer:*mut Buffer,string:*const u8,length:isize)->(),h,{
    let bytes = if length < 0 { CStr::from_ptr(string.cast()).to_bytes() } else { core::slice::from_raw_parts(string, length as usize) };
    append_bytes(&mut *buffer, bytes);
});
export!(reovim_delete_buff_tail,(buffer:*mut Buffer,length:i32)->(),_h,{
    let current=(*buffer).current;
    if current.is_null() || (*current).length<length as usize { return; }
    let bytes=ptr::addr_of_mut!((*current).string).cast::<u8>();
    *bytes.add((*current).length-length as usize)=0;
    (*current).length-=length as usize;(*buffer).space+=length as usize;
});
fn append_number(buffer: &mut Buffer, number: i32) {
    let mut text = [0u8; 32];
    let length = host::format_number_buf(&mut text, number);
    append_bytes(buffer, &text[..length]);
}
export!(reovim_add_num_buff,(buffer:*mut Buffer,number:i32)->(),h,{append_number(&mut *buffer,number);});
/// Encode one byte or negative special key code into the 1- or 3-byte stuff/redo representation.
fn encode_buffer_byte(character: i32) -> ([u8; 3], usize) {
    if character < 0 || character == 128 || character == 0 {
        let second = if character == 128 {
            254
        } else if character == 0 {
            255
        } else {
            (-character & 255) as u8
        };
        let third = if character == 128 || character == 0 {
            88
        } else {
            ((-character as u32 >> 8) & 255) as u8
        };
        ([128, second, third], 3)
    } else {
        ([character as u8, 0, 0], 1)
    }
}
fn append_byte(buffer: &mut Buffer, character: i32) {
    let (text, length) = encode_buffer_byte(character);
    append_bytes(buffer, &text[..length]);
}
export!(reovim_add_byte_buff,(buffer:*mut Buffer,character:i32)->(),h,{append_byte(&mut *buffer,character);});
fn append_char(buffer: &mut Buffer, character: i32) {
    if character < 0 {
        append_byte(buffer, character);
        return;
    }
    let mut bytes = [0u8; 7];
    // SAFETY: `bytes` has capacity 7, sufficient for any UTF-8 encoded codepoint.
    let length = unsafe { crate::unicode::reovim_utf_char2bytes(character, bytes.as_mut_ptr()) };
    for index in 0..length {
        append_byte(buffer, bytes[index as usize] as i32);
    }
}
export!(reovim_add_char_buff,(buffer:*mut Buffer,character:i32)->(),h,{append_char(&mut *buffer,character);});
fn read(buffer: &mut Buffer, advance: bool) -> i32 {
    // SAFETY: `buffer.first.next` is a null-terminated intrusive list of NUL-terminated `Block`s.
    unsafe {
        let block = buffer.first.next;
        if block.is_null() {
            return 0;
        }
        let bytes = ptr::addr_of!((*block).string).cast::<u8>();
        let character = *bytes.add(buffer.index);
        if advance {
            buffer.index += 1;
            if *bytes.add(buffer.index) == 0 {
                buffer.first.next = (*block).next;
                crate::input::free(block.cast());
                buffer.index = 0;
            }
        }
        character as i32
    }
}
export!(reovim_read_readbuf,(buffer:*mut Buffer,advance:bool)->i32,h,{read(&mut *buffer,advance)});
fn read_buffers(advance: bool) -> i32 {
    // SAFETY: Single-threaded editor runtime; readbuf globals are live.
    unsafe {
        let first = read(&mut *buffer_hf::read_one(), advance);
        if first == 0 {
            read(&mut *buffer_hf::read_two(), advance)
        } else {
            first
        }
    }
}
pub fn reovim_read_readbuffers(advance: bool) -> i32 {
    read_buffers(advance)
}
fn start() {
    // SAFETY: Single-threaded editor runtime; readbuf globals are live.
    unsafe {
        for buffer in [buffer_hf::read_one(), buffer_hf::read_two()] {
            if !(*buffer).first.next.is_null() {
                (*buffer).current = ptr::addr_of_mut!((*buffer).first);
                (*buffer).create_block = true;
            }
        }
    }
}
pub fn reovim_start_stuff() {
    start();
}
export!(safe reovim_stuff_empty,()->bool,h,{(*buffer_hf::read_one()).first.next.is_null() && (*buffer_hf::read_two()).first.next.is_null()});
export!(safe reovim_readbuf1_empty,()->bool,h,{(*buffer_hf::read_one()).first.next.is_null()});
pub fn reovim_typeahead_noflush(character: i32) {
    retired::with_getchar_state(|s| s.typeahead_char = character);
}
export!(safe reovim_ResetRedobuff,()->(),h,{
    if retired::with_getchar_state(|s| s.block_redo) { return; }
    unshare_redo_pending();
    free(&mut *buffer_hf::old_redo());*buffer_hf::old_redo()= *buffer_hf::redo();(*buffer_hf::redo()).first.next=ptr::null_mut();
});
export!(safe reovim_CancelRedo,()->(),h,{
    if retired::with_getchar_state(|s| s.block_redo) { return; }
    unshare_redo_pending();
    free(&mut *buffer_hf::redo());*buffer_hf::redo()= *buffer_hf::old_redo();(*buffer_hf::old_redo()).first.next=ptr::null_mut();
    start();while read_buffers(true)!=0 {}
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
    // SAFETY: single-threaded editor state; the list is detached before the nested `append`
    // below can re-enter, and each slot is a live stack slot awaiting its LIFO restore.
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
            (*saved).redo = *buffer_hf::redo();
            (*buffer_hf::redo()).first.next = ptr::null_mut();
            (*saved).old = *buffer_hf::old_redo();
            (*buffer_hf::old_redo()).first.next = ptr::null_mut();
            let mut length = 0;
            let text = contents(&(*saved).redo, 0, Some(&mut length));
            if !text.is_null() {
                append_bytes(
                    &mut *buffer_hf::redo(),
                    core::slice::from_raw_parts(text, length),
                );
                crate::input::free(text.cast());
            }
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
    free(&mut *buffer_hf::redo());*buffer_hf::redo()=(*saved).redo;free(&mut *buffer_hf::old_redo());*buffer_hf::old_redo()=(*saved).old;
});
export!(reovim_AppendToRedobuff,(text:*const u8)->(),h,{if !retired::with_getchar_state(|s| s.block_redo) { append_bytes(&mut *buffer_hf::redo(),CStr::from_ptr(text.cast()).to_bytes()); }});
export!(safe reovim_AppendCharToRedobuff,(character:i32)->(),h,{if !retired::with_getchar_state(|s| s.block_redo) { append_char(&mut *buffer_hf::redo(),character); }});
export!(safe reovim_AppendNumberToRedobuff,(number:i32)->(),h,{if !retired::with_getchar_state(|s| s.block_redo) { append_number(&mut *buffer_hf::redo(),number); }});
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
    let redo = buffer_hf::redo();
    emit_redo_lit_chunks(
        bytes,
        ends_at_nul,
        |rest| {
            let mut cursor = rest.as_ptr();
            let ch = crate::text_unicode::reovim_text_char_adv(&mut cursor);
            (ch, cursor.offset_from(rest.as_ptr()) as usize)
        },
        |chunk| match chunk {
            StuffChunk::Slice(s) => append_bytes(&mut *redo, s),
            StuffChunk::Char(ch) => append_char(&mut *redo, ch),
        },
    );
});
fn stuff_special(bytes: &[u8], redo: bool) {
    // SAFETY: Main-thread editor runtime; redo/read buffers are live.
    unsafe {
        let buffer = if redo {
            &mut *buffer_hf::redo()
        } else {
            &mut *buffer_hf::read_one()
        };
        emit_stuff_special_chunks(
            bytes,
            redo,
            |rest| {
                let mut cursor = rest.as_ptr();
                let ch = crate::text_unicode::reovim_text_char_adv(&mut cursor);
                (ch, cursor.offset_from(rest.as_ptr()) as usize)
            },
            |chunk| match chunk {
                StuffChunk::Slice(s) => append_bytes(buffer, s),
                StuffChunk::Char(ch) => append_char(buffer, ch),
            },
        );
    }
}
export!(reovim_AppendToRedobuffSpec,(text:*const u8)->(),h,{if !retired::with_getchar_state(|s| s.block_redo) { stuff_special(CStr::from_ptr(text.cast()).to_bytes(),true); }});
export!(reovim_stuffReadbuffSpec,(text:*const u8)->(),h,{stuff_special(CStr::from_ptr(text.cast()).to_bytes(),false);});
export!(reovim_stuffReadbuff,(text:*const u8)->(),h,{append_bytes(&mut *buffer_hf::read_one(),CStr::from_ptr(text.cast()).to_bytes());});
export!(reovim_stuffRedoReadbuff,(text:*const u8)->(),h,{append_bytes(&mut *buffer_hf::read_two(),CStr::from_ptr(text.cast()).to_bytes());});
export!(reovim_stuffReadbuffLen,(text:*const u8,length:isize)->(),h,{
    let bytes = if length < 0 { CStr::from_ptr(text.cast()).to_bytes() } else { core::slice::from_raw_parts(text, length as usize) };
    append_bytes(&mut *buffer_hf::read_one(), bytes);
});
export!(safe reovim_stuffcharReadbuff,(character:i32)->(),h,{append_char(&mut *buffer_hf::read_one(),character);});
export!(safe reovim_stuffnumReadbuff,(number:i32)->(),h,{append_number(&mut *buffer_hf::read_one(),number);});
export!(reovim_stuffescaped,(text:*const u8,literal:bool)->(),h,{
    let read_one = &mut *buffer_hf::read_one();
    let bytes = CStr::from_ptr(text.cast()).to_bytes();
    emit_stuff_escaped_chunks(
        bytes,
        literal,
        |rest| {
            let mut cursor = rest.as_ptr();
            let ch = crate::text_unicode::reovim_text_char_adv(&mut cursor);
            (ch, cursor.offset_from(rest.as_ptr()) as usize)
        },
        |chunk| match chunk {
            StuffChunk::Slice(s) => append_bytes(read_one, s),
            StuffChunk::Char(ch) => append_char(read_one, ch),
        },
    );
});
fn read_redo(initialize: bool, old: bool) -> i32 {
    // SAFETY: Single-threaded editor runtime; redo buffers are live.
    unsafe {
        if initialize && old {
            unshare_redo_pending();
        }
        if initialize {
            let block = (*if old {
                buffer_hf::old_redo()
            } else {
                buffer_hf::redo()
            })
            .first
            .next;
            let ptr = if block.is_null() {
                ptr::null_mut()
            } else {
                ptr::addr_of_mut!((*block).string).cast::<u8>()
            };
            retired::with_getchar_state(|s| {
                s.redo_block = block;
                if !block.is_null() {
                    s.redo_pointer = ptr;
                }
            });
            return i32::from(!block.is_null());
        }
        let (mut block, mut cur) = retired::with_getchar_state(|s| (s.redo_block, s.redo_pointer));
        let mut character = *cur as i32;
        if character == 0 {
            return 0;
        }
        let length = if character != 128 || *cur.add(1) == 254 {
            crate::utf8::lead_length(character as u8)
        } else {
            1
        };
        let mut bytes = [0u8; 7];
        for index in 0..length {
            if character == 128 {
                let second = *cur.add(1);
                let third = *cur.add(2);
                character = if second == 254 {
                    128
                } else {
                    -(second as i32 + ((third as i32) << 8))
                };
                cur = cur.add(2);
            }
            cur = cur.add(1);
            if *cur == 0 && !(*block).next.is_null() {
                block = (*block).next;
                cur = ptr::addr_of_mut!((*block).string).cast::<u8>();
            }
            bytes[index] = character as u8;
            if index == length - 1 {
                if length != 1 {
                    character = crate::utf8::reovim_utf_ptr2char(bytes.as_ptr());
                }
                break;
            }
            character = *cur as i32;
            if character == 0 {
                break;
            }
        }
        retired::with_getchar_state(|s| {
            s.redo_block = block;
            s.redo_pointer = cur;
        });
        character
    }
}
pub fn reovim_read_redo(initialize: bool, old: bool) -> i32 {
    read_redo(initialize, old)
}
fn copy_redo(old: bool) {
    // SAFETY: Single-threaded editor runtime; redo/readbuf globals are live.
    unsafe {
        loop {
            let character = read_redo(false, old);
            if character == 0 {
                break;
            }
            append_char(&mut *buffer_hf::read_two(), character);
        }
    }
}
pub fn reovim_copy_redo(old: bool) {
    copy_redo(old);
}
export!(safe reovim_start_redo,(count:i32,old:bool)->i32,h,{
    if read_redo(true,old)==0 { return 0; }
    let mut character=read_redo(false,old);
    if character==34 {
        append_bytes(&mut *buffer_hf::read_two(),b"\"");
        character=read_redo(false,old);
        if (49..57).contains(&character) { character+=1; }
        append_char(&mut *buffer_hf::read_two(),character);
        if character==61 { append_char(&mut *buffer_hf::read_two(),13);reovim_base::editor_globals::set_cmd_silent(true); }
        character=read_redo(false,old);
    }
    if character==118 {
        *buffer_hf::visual()= *(*buffer_hf::current_window()).cast::<u8>().add(WINDOW_CURSOR).cast::<Position>();
        *buffer_hf::visual_active()=true;*buffer_hf::visual_select()=false;reovim_base::editor_globals::set_visual_reselect(1);reovim_base::editor_globals::set_redo_visual_busy(1);
        character=read_redo(false,old);
    }
    if count!=0 {
        while (48..=57).contains(&character) { character=read_redo(false,old); }
        append_number(&mut *buffer_hf::read_two(),count);
    }
    append_char(&mut *buffer_hf::read_two(),character);copy_redo(old);1
});
export!(safe reovim_start_redo_ins,()->i32,h,{
    if read_redo(true,false)==0 { return 0; }
    start();
    loop {
        let character=read_redo(false,false);
        if character==0 { break; }
        if [65,97,73,105,82,114,79,111].contains(&character) {
            if character==79 || character==111 { append_bytes(&mut *buffer_hf::read_two(),b"\n"); }
            break;
        }
    }
    copy_redo(false);retired::with_getchar_state(|s| s.block_redo = true);1
});
pub fn reovim_stop_redo_ins() {
    retired::with_getchar_state(|s| s.block_redo = false);
}
fn initialize_type() {
    // SAFETY: Single-threaded editor runtime; typebuf globals are live.
    unsafe {
        let buffer = buffer_hf::type_buffer();
        if !(*buffer).bytes.is_null() {
            return;
        }
        (*buffer).bytes = buffer_hf::initial_bytes();
        (*buffer).noremap = buffer_hf::initial_noremap();
        (*buffer).capacity = INITIAL_LENGTH;
        (*buffer).length = 0;
        (*buffer).offset = MAX_MAPPING + 4;
        (*buffer).changed = 1;
    }
}
pub fn reovim_init_typebuf() {
    initialize_type();
}
fn change_type() {
    // SAFETY: Single-threaded editor runtime; typebuf globals are live.
    unsafe {
        (*buffer_hf::type_buffer()).changed = (*buffer_hf::type_buffer()).changed.wrapping_add(1);
        if (*buffer_hf::type_buffer()).changed == 0 {
            (*buffer_hf::type_buffer()).changed = 1;
        }
    }
}
export!(safe reovim_typebuf_changed,(changed:i32)->bool,h,{changed!=0 && ((*buffer_hf::type_buffer()).changed!=changed || *buffer_hf::filled())});
export!(safe reovim_typebuf_typed,()->i32,h,{i32::from((*buffer_hf::type_buffer()).mapped==0)});
export!(safe reovim_typebuf_maplen,()->i32,h,{(*buffer_hf::type_buffer()).mapped});
pub fn reovim_noremap_keys() -> bool {
    retired::with_getchar_state(|s| s.key_noremap & 3 != 0)
}
fn allocate_type() {
    // SAFETY: Single-threaded editor runtime; typebuf globals are live.
    unsafe {
        let buffer = buffer_hf::type_buffer();
        (*buffer).bytes = crate::input::allocate(INITIAL_LENGTH as usize).cast();
        (*buffer).noremap = crate::input::allocate(INITIAL_LENGTH as usize).cast();
        (*buffer).capacity = INITIAL_LENGTH;
        (*buffer).offset = MAX_MAPPING + 4;
        (*buffer).length = 0;
        (*buffer).mapped = 0;
        (*buffer).silent = 0;
        (*buffer).no_abbreviation = 0;
        change_type();
        *buffer_hf::filled() = false;
    }
}
pub fn reovim_alloc_typebuf() {
    allocate_type();
}
fn free_type() {
    // SAFETY: Single-threaded editor runtime; typebuf globals are live.
    unsafe {
        let buffer = buffer_hf::type_buffer();
        if (*buffer).bytes == buffer_hf::initial_bytes() {
            host::internal_error(c"Free typebuf 1".as_ptr().cast());
        } else {
            crate::input::free((*buffer).bytes.cast());
            (*buffer).bytes = ptr::null_mut();
        }
        if (*buffer).noremap == buffer_hf::initial_noremap() {
            host::internal_error(c"Free typebuf 2".as_ptr().cast());
        } else {
            crate::input::free((*buffer).noremap.cast());
            (*buffer).noremap = ptr::null_mut();
        }
    }
}
pub fn reovim_free_typebuf() {
    free_type();
}
export!(safe reovim_save_typebuf,()->(),h,{
    let script = retired::with_getchar_state(|s| s.curscript);
    debug_assert!(script >= 0);
    initialize_type();*buffer_hf::saved_typebuffers().add(script as usize)= *buffer_hf::type_buffer();allocate_type();
});
export!(safe reovim_can_get_old_char,()->bool,h,{
    let readbufs_empty = (*buffer_hf::read_one()).first.next.is_null() && (*buffer_hf::read_two()).first.next.is_null();
    retired::with_getchar_state(|s| s.unget.can_get(readbufs_empty))
});
export!(reovim_save_typeahead,(saved:*mut SavedTypeahead)->(),h,{
    (*saved).type_buffer= *buffer_hf::type_buffer();allocate_type();(*saved).valid=true;
    let (old_ch, old_mod) = retired::with_getchar_state(|s| s.unget.save_typeahead());
    (*saved).old_character = old_ch;
    (*saved).old_modifiers = old_mod;
    (*saved).read_one= *buffer_hf::read_one();(*buffer_hf::read_one()).first.next=ptr::null_mut();
    (*saved).read_two= *buffer_hf::read_two();(*buffer_hf::read_two()).first.next=ptr::null_mut();
});
export!(reovim_restore_typeahead,(saved:*mut SavedTypeahead)->(),h,{
    if (*saved).valid { free_type();*buffer_hf::type_buffer()=(*saved).type_buffer; }
    let (old_ch, old_mod) = ((*saved).old_character, (*saved).old_modifiers);
    retired::with_getchar_state(|s| s.unget.restore_typeahead(old_ch, old_mod));
    free(&mut *buffer_hf::read_one());*buffer_hf::read_one()=(*saved).read_one;free(&mut *buffer_hf::read_two());*buffer_hf::read_two()=(*saved).read_two;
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

fn insert_type(inserted: &[u8], noremap: i32, offset: i32, not_typed: bool, silent: bool) -> i32 {
    // SAFETY: Main-thread editor runtime; `typebuf` is live and `inserted` is a valid byte slice.
    unsafe {
        initialize_type();
        change_type();
        reovim_state_no_longer_safe(Some(c"ins_typebuf()"));
        let added = inserted.len() as i32;
        let buffer = buffer_hf::type_buffer();
        if offset == 0 && added <= (*buffer).offset {
            (*buffer).offset -= added;
            let cap = (*buffer).capacity as usize;
            let mut planes = TypebufPlanesMut {
                bytes: core::slice::from_raw_parts_mut((*buffer).bytes, cap),
                noremap: core::slice::from_raw_parts_mut((*buffer).noremap, cap),
            };
            planes.write_bytes_at((*buffer).offset as usize, inserted);
        } else if (*buffer).length == 0 && (*buffer).capacity >= added + 3 * (MAX_MAPPING + 4) {
            (*buffer).offset = ((*buffer).capacity - added - 3 * (MAX_MAPPING + 4)) / 2;
            let cap = (*buffer).capacity as usize;
            let mut planes = TypebufPlanesMut {
                bytes: core::slice::from_raw_parts_mut((*buffer).bytes, cap),
                noremap: core::slice::from_raw_parts_mut((*buffer).noremap, cap),
            };
            planes.write_bytes_at((*buffer).offset as usize, inserted);
        } else {
            let new_offset = MAX_MAPPING + 4;
            let extra = added + new_offset + 4 * (MAX_MAPPING + 4);
            if (*buffer).length > i32::MAX - extra {
                host::error(CStr::from_ptr(buffer_hf::complex_error().cast()));
                host::set_cursor();
                return 0;
            }
            let old_cap = (*buffer).capacity as usize;
            let new_length = (*buffer).length + extra;
            let bytes = crate::input::allocate(new_length as usize).cast::<u8>();
            let flags = crate::input::allocate(new_length as usize).cast::<u8>();
            (*buffer).capacity = new_length;
            {
                let old_bytes = core::slice::from_raw_parts((*buffer).bytes, old_cap);
                let old_noremap = core::slice::from_raw_parts((*buffer).noremap, old_cap);
                let mut new_planes = TypebufPlanesMut {
                    bytes: core::slice::from_raw_parts_mut(bytes, new_length as usize),
                    noremap: core::slice::from_raw_parts_mut(flags, new_length as usize),
                };
                new_planes.splice_from_old(TypebufSpliceSpec {
                    old_bytes,
                    old_noremap,
                    old_offset: (*buffer).offset as usize,
                    old_len: (*buffer).length as usize,
                    insert_offset: offset as usize,
                    inserted,
                    new_offset: new_offset as usize,
                });
            }
            if (*buffer).bytes != buffer_hf::initial_bytes() {
                crate::input::free((*buffer).bytes.cast());
            }
            (*buffer).bytes = bytes;
            if (*buffer).noremap != buffer_hf::initial_noremap() {
                crate::input::free((*buffer).noremap.cast());
            }
            (*buffer).noremap = flags;
            (*buffer).offset = new_offset;
        }
        (*buffer).length += added;
        let noremap_slice = core::slice::from_raw_parts_mut(
            (*buffer).noremap.add(((*buffer).offset + offset) as usize),
            added as usize,
        );
        fill_noremap_flags(noremap_slice, noremap);
        if not_typed || (*buffer).mapped > offset {
            (*buffer).mapped += added;
        }
        if silent || (*buffer).silent > offset {
            (*buffer).silent += added;
            reovim_base::editor_globals::set_cmd_silent(true);
        }
        if (*buffer).no_abbreviation != 0 && offset == 0 {
            (*buffer).no_abbreviation += added;
        }
        1
    }
}
export!(reovim_ins_typebuf,(string:*mut u8,noremap:i32,offset:i32,not_typed:bool,silent:bool)->i32,h,{
    insert_type(CStr::from_ptr(string.cast()).to_bytes(),noremap,offset,not_typed,silent)
});
export!(safe reovim_ins_char_typebuf,(character:i32,modifiers:i32,ignore:bool)->i32,h,{
    let mut bytes=[0u8;22];
    let length=crate::keycodes::reovim_special_to_buf(character,modifiers,true,bytes.as_mut_ptr());
    debug_assert!((length as usize)<bytes.len());
    bytes[length as usize]=0;
    let key_noremap = retired::with_getchar_state(|s| s.key_noremap);
    insert_type(&bytes[..length as usize],key_noremap,0,!*buffer_hf::key_typed(),reovim_base::editor_globals::cmd_silent());
    if *buffer_hf::key_typed() && ignore { retired::with_getchar_state(|s| s.on_key_ignore_len += length as usize); }
    length as i32
});
export!(safe reovim_del_typebuf,(length:i32,offset:i32)->(),h,{
    if length==0 { return; }
    let buffer=buffer_hf::type_buffer();
    (*buffer).length-=length;
    if offset==0 && (*buffer).capacity-((*buffer).offset+length)>=3*MAX_MAPPING+3 {
        (*buffer).offset+=length;
    } else {
        let cap = (*buffer).capacity as usize;
        let mut planes = TypebufPlanesMut {
            bytes: core::slice::from_raw_parts_mut((*buffer).bytes, cap),
            noremap: core::slice::from_raw_parts_mut((*buffer).noremap, cap),
        };
        planes.delete_range(&mut (*buffer).offset, (*buffer).length, offset, length, MAX_MAPPING);
    }
    (*buffer).mapped = adjust_typebuf_counter((*buffer).mapped, offset, length);
    (*buffer).silent = adjust_typebuf_counter((*buffer).silent, offset, length);
    (*buffer).no_abbreviation = adjust_typebuf_counter((*buffer).no_abbreviation, offset, length);
    *buffer_hf::filled()=false;change_type();
});
export!(safe reovim_flush_buffers,(flush:i32)->(),h,{
    initialize_type();start();while read_buffers(true)!=0 {}
    let buffer=buffer_hf::type_buffer();
    if flush==0 {
        if (*buffer).offset+(*buffer).mapped>=(*buffer).capacity { (*buffer).offset=MAX_MAPPING;(*buffer).length=0; }
        else { (*buffer).offset+=(*buffer).mapped;(*buffer).length-=(*buffer).mapped; }
        if (*buffer).length==0 { *buffer_hf::filled()=false; }
    } else {
        if flush==2 {
            while reovim_inchar((*buffer).bytes,(*buffer).capacity-1,10)!=0 {}
        }
        (*buffer).offset=MAX_MAPPING;(*buffer).length=0;*buffer_hf::filled()=false;
    }
    (*buffer).mapped=0;(*buffer).silent=0;reovim_base::editor_globals::set_cmd_silent(false);(*buffer).no_abbreviation=0;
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

export!(reovim_gotchars_add_byte,(state:*mut RecordingState,byte:u8)->bool,_h,{recording_byte(&mut *state,byte)});
fn update_script(character: i32) {
    // SAFETY: Single-threaded editor runtime; scriptout file handle is live.
    unsafe {
        if character != 0 && !(*buffer_hf::script_output()).is_null() {
            fputc(character, *buffer_hf::script_output());
        }
        let idle = character == 0;
        let sync = if idle {
            true
        } else {
            let uc = *buffer_hf::update_count();
            retired::with_getchar_state(|s| s.bump_script_count(uc))
        };
        if sync {
            host::file_sync(i32::from(idle), 1, *buffer_hf::fsync() != 0 || idle);
            retired::with_getchar_state(|s| s.script_count = 0);
        }
    }
}
pub fn reovim_updatescript(character: i32) {
    update_script(character);
}
fn sync_undo() {
    // SAFETY: Single-threaded editor runtime; undo/typebuf globals are live.
    unsafe {
        if (*crate::input::state::state_hf::mode() & (16 | 8) == 0
            || reovim_base::editor_globals::arrow_used())
            && retired::with_getchar_state(|s| s.curscript < 0)
        {
            host::undo_sync(false);
        }
    }
}
pub fn reovim_may_sync_undo() {
    sync_undo();
}
fn record(characters: &[u8]) {
    // SAFETY: Main-thread editor runtime; recording buffer and undo state are live.
    unsafe {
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
                append_bytes(&mut *buffer_hf::recorded(), &buf[..len]);
                retired::with_getchar_state(|s| s.last_recorded_len += len);
            }
        }
        sync_undo();
        reovim_base::editor_globals::set_debug_did_msg(0);
        reovim_base::editor_globals::set_maptick(
            reovim_base::editor_globals::maptick().wrapping_add(1),
        );
    }
}
export!(reovim_gotchars,(characters:*const u8,length:usize)->(),h,{
    record(if length == 0 || characters.is_null() { &[] } else { core::slice::from_raw_parts(characters,length) });
});
pub fn reovim_gotchars_ignore() {
    let key = buffer_hf::ignored_keys()[0];
    let bytes = [128, (-key & 255) as u8, ((-key as u32 >> 8) & 255) as u8];
    retired::with_getchar_state(|s| s.on_key_ignore_len += 3);
    record(&bytes);
}
export!(safe reovim_ungetchars,(length:i32)->(),h,{
    if reovim_base::editor_globals::reg_recording()==0 { return; }
    reovim_delete_buff_tail(buffer_hf::recorded(),length);retired::with_getchar_state(|s| s.last_recorded_len -= length as usize);
});
export!(reovim_merge_modifiers,(character:i32,modifiers:*mut i32)->i32,_h,{
    merge_ctrl_modifiers(character,&mut *modifiers)
});
fn safe_get() -> i32 {
    // SAFETY: Single-threaded editor runtime; getchar state is live.
    unsafe {
        let character = reovim_vgetc();
        if character == 0 {
            super::prompt::reovim_get_keystroke(ptr::null_mut())
        } else {
            character
        }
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
    // SAFETY: Single-threaded editor runtime; typebuf/readbuf globals are live.
    unsafe {
        let readbufs_empty = (*buffer_hf::read_one()).first.next.is_null()
            && (*buffer_hf::read_two()).first.next.is_null();
        if let Some(ch) = retired::with_getchar_state(|s| s.unget.peek(readbufs_empty)) {
            ch
        } else {
            super::reader::reovim_vgetorpeek(false)
        }
    }
}
pub fn reovim_vpeekc() -> i32 {
    peek()
}
export!(safe reovim_vpeekc_any,()->i32,h,{
    let character=peek();if character==0 && (*buffer_hf::type_buffer()).length>0 { 27 } else { character }
});
export!(safe reovim_char_avail,()->bool,h,{
    if *buffer_hf::disable_available() { return false; }
    *buffer_hf::no_mapping()+=1;let character=peek();*buffer_hf::no_mapping()-=1;character!=0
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
    if reovim_base::editor_globals::reg_executing()!=0 && ((*buffer_hf::type_buffer()).mapped==0 || reovim_base::editor_globals::pending_end_reg_executing()!=0) {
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

export!(reovim_fix_input_buffer,(buffer:*mut u8,length:i32)->i32,h,{
    if length<=0 || retired::with_getchar_state(|s| s.curscript < 0) {
        if length>=0 { *buffer.add(length as usize)=0; }
        return length;
    }
    let slice=core::slice::from_raw_parts_mut(buffer,length as usize*3+1);
    fix_input_bytes(slice,length as usize) as i32
});
export!(reovim_put_string_in_typebuf,(offset:i32,old_length:i32,string:*mut u8,new_length:i32)->i32,h,{
    let extra=new_length-old_length;*string.add(new_length as usize)=0;
    if extra<0 {reovim_del_typebuf(-extra,offset);}
    else if extra>0 && reovim_ins_typebuf(string.add(old_length as usize),0,offset,false,false)==0 {return 0;}
    let buffer=buffer_hf::type_buffer();
    let cap = (*buffer).capacity as usize;
    let src = core::slice::from_raw_parts(string, new_length as usize);
    let mut planes = TypebufPlanesMut {
        bytes: core::slice::from_raw_parts_mut((*buffer).bytes, cap),
        noremap: core::slice::from_raw_parts_mut((*buffer).noremap, cap),
    };
    planes.write_bytes_at(((*buffer).offset + offset) as usize, src);
    1
});
export!(safe reovim_at_ins_compl_key,()->bool,h,{
    let buffer=buffer_hf::type_buffer();
    let len=(*buffer).length.max(0) as usize;
    let slice=core::slice::from_raw_parts((*buffer).bytes.add((*buffer).offset as usize),len.max(1));
    let key=typebuf_leading_key(slice);
    (super::complete::reovim_ctrl_x_mode_not_default() && super::complete::reovim_vim_is_ctrl_x_key(key)) || (super::complete::reovim_compl_status_local() && matches!(key,14|16))
});

fn script_file() -> *mut c_void {
    let idx = retired::with_getchar_state(|s| s.curscript) as usize;
    // SAFETY: Caller invokes only when `0 <= curscript < NSCRIPT`.
    unsafe {
        buffer_hf::script_files()
            .cast::<u8>()
            .add(idx * SCRIPT_FILE_STRIDE)
            .cast()
    }
}
export!(safe reovim_closescript,()->(),h,{
    let script = retired::with_getchar_state(|s| s.curscript);
    assert!(script >= 0);reovim_free_typebuf();*buffer_hf::type_buffer()= *buffer_hf::saved_typebuffers().add(script as usize);
    crate::filesystem::buffered::entry_file_close(script_file().cast(),false);retired::with_getchar_state(|s| s.curscript -= 1);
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
    if error!=0 {retired::reovim_script_stdin_error(name,error);retired::with_getchar_state(|s| s.curscript -= 1);return false;}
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
        let saved_mode= *crate::input::state::state_hf::mode();let saved_restart= reovim_base::editor_globals::restart_edit();let saved_operation= *crate::input::state::state_hf::finish_operation();let saved_scroll= reovim_base::editor_globals::msg_scroll();
        *crate::input::state::state_hf::mode().cast_mut()=1;reovim_base::editor_globals::set_msg_scroll(0);reovim_base::editor_globals::set_restart_edit(0);
        crate::value::operators::reovim_clear_oparg((&raw mut operator).cast());*crate::input::state::state_hf::finish_operation().cast_mut()=false;
        let old_script = retired::with_getchar_state(|s| s.curscript);
        loop {
            host::update_topline();crate::value::normal_mode::state::reovim_normal_cmd(&mut operator,false);reovim_vpeekc();
            if retired::with_getchar_state(|s| s.curscript < old_script) {break;}
        }
        *crate::input::state::state_hf::mode().cast_mut()=saved_mode;reovim_base::editor_globals::set_msg_scroll(saved_scroll);reovim_base::editor_globals::set_restart_edit(saved_restart);*crate::input::state::state_hf::finish_operation().cast_mut()=saved_operation;
    }
});

/// Pure Safe Rust encoder for `:map <Cmd>...<CR>` key payloads (`reovim_getcmdkeycmd`).
fn push_cmdkey_bytes(out: &mut Vec<u8>, modifiers: i32, character: i32) {
    if modifiers != 0 {
        out.extend_from_slice(&[128, 252, modifiers as u8]);
    }
    if character < 0 {
        let neg = character.wrapping_neg() as u32;
        out.extend_from_slice(&[128, neg as u8, (neg >> 8) as u8]);
    } else {
        out.push(character as u8);
    }
}

export!(reovim_getcmdkeycmd,(_prompt:i32,_cookie:*mut c_void,_indent:i32,_concatenate:bool)->*mut u8,h,{
    let mut line: Vec<u8> = Vec::with_capacity(32);
    let mut character= -1;let mut modifiers=0;let mut aborted=false;*buffer_hf::no_mapping()+=1;*crate::input::state::state_hf::interrupted().cast_mut()=false;
    while character!=0 && !aborted {
        if super::reader::reovim_vgetorpeek(false)==0 {host::error(CStr::from_ptr(buffer_hf::command_errors()[0].cast()));aborted=true;break;}
        character=super::reader::reovim_vgetorpeek(true);
        if character==128 {
            character=super::reader::reovim_vgetorpeek(true);let third=super::reader::reovim_vgetorpeek(true);
            if character==252 {modifiers=third;continue;}
            character=match character {254=>128,255=>buffer_hf::paste_keys()[2],_=>-(character | (third<<8))};
        }
        if *crate::input::state::state_hf::interrupted() {aborted=true;}
        else if matches!(character,10|13) {character=0;}
        else if character==27 {aborted=true;}
        else if character==buffer_hf::command_keys()[0] {host::error(CStr::from_ptr(buffer_hf::command_errors()[1].cast()));aborted=true;}
        else if character==buffer_hf::command_keys()[1] {
            line.extend_from_slice(b"<SNR>");
        } else {
            push_cmdkey_bytes(&mut line, modifiers, character);
        }
        modifiers=0;
    }
    *buffer_hf::no_mapping()-=1;
    if aborted {
        ptr::null_mut()
    } else {
        crate::allocation::reovim_xmemdupz(line.as_ptr().cast(), line.len()).cast::<u8>()
    }
});

export!(safe reovim_check_simplify_modifier,(maximum:i32)->i32,h,{
    if *crate::input::state::state_hf::mode() & 128!=0 || retired::with_getchar_state(|s| s.no_reduce_keys > 0) {return 0;}
    for offset in 0..maximum {
        if offset+3>=(*buffer_hf::type_buffer()).length {break;}
        let text=(*buffer_hf::type_buffer()).bytes.add(((*buffer_hf::type_buffer()).offset+offset) as usize);
        if *text==128 && *text.add(1)==252 {
            let mut modifier= *text.add(2) as i32;let character= *text.add(3) as i32;let merged=reovim_merge_modifiers(character,&mut modifier);
            if merged!=character {
                if offset==0 {reovim_base::editor_globals::set_vgetc_char(character);reovim_base::editor_globals::set_vgetc_mod_mask(*text.add(2) as i32);}
                let mut encoded=[0u8;6];let length=if merged<0 {encoded[0]=128;encoded[1]=merged.wrapping_neg() as u8;encoded[2]=(merged.wrapping_neg() as u32>>8) as u8;3} else {crate::unicode::reovim_utf_char2bytes(merged,encoded.as_mut_ptr())};
                let result=if modifier==0 {reovim_put_string_in_typebuf(offset,4,encoded.as_mut_ptr(),length)} else {*text.add(2)=modifier as u8;reovim_put_string_in_typebuf(offset+3,1,encoded.as_mut_ptr(),length)};
                return if result==0 {-1} else {length};
            }
        }
    }
    0
});
export!(safe reovim_add_byte_to_showcmd,(byte:u8)->(),h,{
    if *buffer_hf::show_commands()==0 || reovim_base::editor_globals::msg_silent()!=0 {return;}
    let completed = retired::with_getchar_state(|s| {
        if !recording_byte(&mut s.showcmd, byte) {
            return None;
        }
        let len = s.showcmd.length;
        let mut buf = s.showcmd.bytes;
        buf[len] = 0;
        s.showcmd.length = 0;
        Some(buf)
    });
    let Some(buf) = completed else { return; };
    let mut modifiers=0;let mut character=0;let mut text=buf.as_ptr();
    if *text==128 && *text.add(1)==252 && *text.add(2)!=0 {modifiers= *text.add(2) as i32;text=text.add(3);}
    if *text!=0 {
        let mut decoded=[0u8;6];let multibyte=crate::text_unicode::reovim_text_mb_unescape(&mut text,decoded.as_mut_ptr(),128,254,88);
        character=if !multibyte.is_null() {crate::utf8::reovim_utf_ptr2char(multibyte)} else {let byte= *text;text=text.add(1);byte as i32};
        if character<=127 {let mut remaining=modifiers;let merged=reovim_merge_modifiers(character,&mut remaining);if remaining==0 {modifiers=0;character=merged;}}
    }
    if modifiers!=0 {host::show_character(128);host::show_character(252);host::show_character(modifiers);}
    if character!=0 {host::show_character(character);}
    while *text!=0 {host::show_character(*text as i32);text=text.add(1);}
});
export!(safe reovim_map_execute_lua,(may_repeat:bool,discard:bool)->bool,h,{
    let mut buf=[0u8;32];let mut len=0usize;
    let mut character= -1;let mut aborted=false;*buffer_hf::no_mapping()+=1;*crate::input::state::state_hf::interrupted().cast_mut()=false;
    while character!=0 && !aborted {
        character=super::reader::reovim_vgetorpeek(true);
        if *crate::input::state::state_hf::interrupted() {aborted=true;}
        else if matches!(character,10|13) {character=0;}
        else if len<31 {buf[len]=character as u8;len+=1;}
    }
    *buffer_hf::no_mapping()-=1;
    if aborted || discard {return !aborted;}
    let reference=parse_c_atoi(&buf[..len]);if may_repeat {*buffer_hf::repeat_lua()=reference;}
    let mut error=crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};host::call_lua(reference,&mut error);
    if error.kind!= -1 {host::report_lua_error(CStr::from_ptr(error.message.cast()));host::clear_error(&mut error);}
    true
});
export!(reovim_paste_store,(channel:u64,state:i32,text:crate::decoration::ApiString,crlf:bool)->(),h,{
    let mode= *crate::input::state::state_hf::mode();if mode & 8!=0 {return;}
    let redo= !retired::with_getchar_state(|s| s.block_redo);let record= reovim_base::editor_globals::reg_recording()!=0 && channel & buffer_hf::internal_call_mask()==0;
    if !redo && !record {return;}
    if state!= -1 {
        let character=if state==0 {buffer_hf::paste_keys()[0]} else {buffer_hf::paste_keys()[1]};
        if redo {if state==0 && mode & 16==0 {reovim_ResetRedobuff();}append_char(&mut *buffer_hf::redo(),character);}
        if record {append_char(&mut *buffer_hf::recorded(),character);}return;
    }
    let mut offset=0;
    while offset<text.size {
        let start=offset;
        while offset<text.size && !matches!(*text.data.add(offset),128|0|10) && !(crlf && *text.data.add(offset)==13) {offset+=1;}
        if offset>start {
            let chunk = core::slice::from_raw_parts(text.data.add(start), offset - start);
            if redo {append_bytes(&mut *buffer_hf::redo(),chunk);}
            if record {append_bytes(&mut *buffer_hf::recorded(),chunk);}
        }
        if offset<text.size {
            let mut character= *text.data.add(offset) as i32;offset+=1;
            if crlf && character==13 {if offset<text.size && *text.data.add(offset)==10 {offset+=1;}character=10;}
            if redo {append_byte(&mut *buffer_hf::redo(),character);}
            if record {append_byte(&mut *buffer_hf::recorded(),character);}
        }
    }
});
export!(safe reovim_paste_repeat,(count:i32)->(),h,{
    let mut line: Vec<u8> = Vec::with_capacity(32);
    let mut aborted=false;*buffer_hf::no_mapping()+=1;*crate::input::state::state_hf::interrupted().cast_mut()=false;
    while !aborted {
        let mut byte=super::reader::reovim_vgetorpeek(true) as u8;
        if byte==128 {
            byte=super::reader::reovim_vgetorpeek(true) as u8;let third=super::reader::reovim_vgetorpeek(true) as u8;
            let character=decode_special_key_pair(i32::from(byte),i32::from(third),buffer_hf::paste_keys()[2]);
            if character==buffer_hf::paste_keys()[1] {break;}
            else if character==buffer_hf::paste_keys()[2] {line.push(0);}
            else if character==128 {line.push(128);}
            else {line.extend_from_slice(&[128,byte,third]);}
        } else {line.push(byte);}
        aborted= *crate::input::state::state_hf::interrupted();
    }
    *buffer_hf::no_mapping()-=1;
    let text=crate::decoration::ApiString{data:if line.is_empty() {ptr::null_mut()} else {line.as_mut_ptr()},size:line.len()};let mut arena=crate::script::api_object::UiArena{current_block:ptr::null_mut(),position:0,size:0};
    let mut error=crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};
    for _ in 0..count {if aborted {break;}host::paste(text,&mut arena,&mut error);aborted=error.kind!= -1;}
    host::clear_error(&mut error);let memory=crate::options::host::cmdline_arena_finish(&mut arena);crate::options::host::cmdline_arena_free(memory);
});
export!(reovim_inchar,(buffer:*mut u8,maximum:i32,wait:isize)->i32,h,{
    let mut length=0;let mut escape=false;let change=(*buffer_hf::type_buffer()).changed;
    if wait== -1 || wait>100 {host::flush_ui();}
    if *crate::input::state::state_hf::mode()!=8193 {reovim_base::editor_globals::set_did_outofmem_msg(false);for flag in buffer_hf::input_error_flags() {*flag=false;}}
    let mut read= -1;
    while retired::with_getchar_state(|s| s.curscript >= 0) && read<=0 && !reovim_base::editor_globals::ignore_script() {
        let mut byte=0u8;
        if *crate::input::state::state_hf::interrupted() || {read=crate::filesystem::buffered::entry_file_read(script_file().cast(),&mut byte,1);read!=1} {
            reovim_closescript();
            if *crate::input::state::state_hf::interrupted() {escape=true;} else {return -1;}
        } else {*buffer=byte;length=1;}
    }
    if read<=0 {
        if *crate::input::state::state_hf::interrupted() {
            let mut discarded=[0u8;154];
            loop {length=host::read_input(&mut discarded[..(MAX_MAPPING*3+3) as usize],0,0);if length==0 || (length==1 && discarded[0]==3) {break;}}
            return i32::from(escape);
        }
        if wait== -1 || wait>10 {host::flush_ui();}
        length=host::read_input(core::slice::from_raw_parts_mut(buffer,(maximum/3) as usize),wait as i32,change);
    }
    if reovim_typebuf_changed(change) {return 0;}
    if length>0 {(*buffer_hf::type_buffer()).changed=(*buffer_hf::type_buffer()).changed.wrapping_add(1);if (*buffer_hf::type_buffer()).changed==0 {(*buffer_hf::type_buffer()).changed=1;}}
    reovim_fix_input_buffer(buffer,length)
});

export!(safe reovim_vgetc,()->i32,h,{
    if reovim_base::editor_globals::may_garbage_collect() && reovim_base::editor_globals::want_garbage_collect() {host::collect(false);}
    let mut character;
    if reovim_can_get_old_char() {
        let (ch, mods, mgrid, mrow, mcol) = retired::with_getchar_state(|s| s.unget.take());
        character = ch;
        reovim_base::editor_globals::set_mod_mask(mods);
        reovim_base::editor_globals::set_mouse_grid(mgrid);
        reovim_base::editor_globals::set_mouse_row(mrow);
        reovim_base::editor_globals::set_mouse_col(mcol);
    } else {
        reovim_base::editor_globals::set_mod_mask(0);reovim_base::editor_globals::set_vgetc_mod_mask(0);reovim_base::editor_globals::set_vgetc_char(0);
        retired::with_getchar_state(|s| s.last_recorded_len -= s.last_get_recorded);
        loop {
            let modified= reovim_base::editor_globals::mod_mask()!=0;if modified {*buffer_hf::no_mapping()+=1;*buffer_hf::allow_keys()+=1;}
            character=super::reader::reovim_vgetorpeek(true);
            if modified {*buffer_hf::no_mapping()-=1;*buffer_hf::allow_keys()-=1;}
            if character==128 {
                let allow= *buffer_hf::allow_keys();*buffer_hf::no_mapping()+=1;*buffer_hf::allow_keys()=0;
                let second=super::reader::reovim_vgetorpeek(true);character=super::reader::reovim_vgetorpeek(true);*buffer_hf::no_mapping()-=1;*buffer_hf::allow_keys()=allow;
                if second==252 {reovim_base::editor_globals::set_mod_mask(character);continue;}
                character=decode_special_key_pair(second,character,buffer_hf::paste_keys()[2]);
            }
            let length=if (0..=255).contains(&character) {crate::utf8::lead_length(character as u8)} else {1};
            if length>1 {
                let mut encoded=[0u8;7];*buffer_hf::no_mapping()+=1;encoded[0]=character as u8;
                for byte in encoded.iter_mut().take(length).skip(1) {
                    *byte=super::reader::reovim_vgetorpeek(true) as u8;
                    if *byte==128 {super::reader::reovim_vgetorpeek(true);super::reader::reovim_vgetorpeek(true);}
                }
                *buffer_hf::no_mapping()-=1;character=crate::utf8::reovim_utf_ptr2char(encoded.as_ptr());
            }
            if *buffer_hf::no_mapping()==0 && *buffer_hf::key_typed() && reovim_base::editor_globals::mod_mask()==buffer_hf::modifier_flags()[0] && *crate::input::state::state_hf::mode() & 128==0 && !crate::cursor::mouse::reovim_is_mouse_key(character) {
                reovim_base::editor_globals::set_mod_mask(0);let length=reovim_ins_char_typebuf(character,0,false);reovim_ins_char_typebuf(27,0,false);
                let old_length=length+3;reovim_ungetchars(old_length);
                retired::on_key_pop_tail(old_length as usize);
                continue;
            }
            if reovim_base::editor_globals::vgetc_char()==0 {reovim_base::editor_globals::set_vgetc_mod_mask(reovim_base::editor_globals::mod_mask());reovim_base::editor_globals::set_vgetc_char(character);}
            let group=if buffer_hf::home_keys()[..2].contains(&character) {Some(buffer_hf::home_keys())} else if buffer_hf::end_keys()[..2].contains(&character) {Some(buffer_hf::end_keys())} else {None};
            if let Some(keys)=group {
                if reovim_base::editor_globals::mod_mask()==buffer_hf::modifier_flags()[1] {character=keys[2];reovim_base::editor_globals::set_mod_mask(0);}
                else if reovim_base::editor_globals::mod_mask()==buffer_hf::modifier_flags()[2] {character=keys[3];reovim_base::editor_globals::set_mod_mask(0);}
                else {character=keys[4];}
            } else if let Some(alias)=buffer_hf::key_aliases().iter().find(|pair|pair[0]==character) {character=alias[1];}
            break;
        }
        retired::with_getchar_state(|s| s.last_get_recorded = s.last_recorded_len);
    }
    reovim_base::editor_globals::set_may_garbage_collect(false);
    let on_key_cstr = retired::on_key_take_cstr();
    if host::on_key(character, on_key_cstr.as_ptr().cast_mut()) {
        if character==buffer_hf::command_keys()[0] {let command=reovim_getcmdkeycmd(0,ptr::null_mut(),0,false);crate::input::free(command.cast());}
        else if character==crate::input::complete::host::deferred_keys()[2] {reovim_map_execute_lua(false,true);}
        else if character==buffer_hf::paste_keys()[0] {reovim_paste_repeat(0);}
        character=buffer_hf::ignored_keys()[0];
    }
    retired::on_key_reset_with(on_key_cstr);
    if character!=buffer_hf::ignored_keys()[0] {reovim_state_no_longer_safe(Some(c"key typed"));}
    character
});

export!(reovim_getchar_common,(arguments:*mut crate::value::Value,result:*mut crate::value::Value,allow_number:bool)->(),h,{
    let mut allow_number=allow_number;let previous_error= reovim_base::editor_globals::called_emsg();let mut error=false;let mut simplify=true;let mut cursor=0u8;
    if (*arguments).kind!=0 && host::check_dictionary_argument(arguments,1)==0 {return;}
    if (*arguments).kind!=0 && (*arguments.add(1)).kind==5 {
        let dictionary=(*arguments.add(1)).data.dict;
        if allow_number {allow_number=crate::value::reovim_tv_dict_get_bool(dictionary,c"number".as_ptr().cast(),1)!=0;}
        else if !crate::value::reovim_tv_dict_find(dictionary,c"number".as_ptr().cast(),-1).is_null() {host::invalid_number_option();}
        simplify=crate::value::reovim_tv_dict_get_bool(dictionary,c"simplify".as_ptr().cast(),1)!=0;
        let setting=crate::input::complete::host::dictionary_string(dictionary,c"cursor".as_ptr().cast(),false);
        if !setting.is_null() {
            let text=CStr::from_ptr(setting.cast()).to_bytes();
            if let Some(mode)=parse_getchar_cursor_option(text) {cursor=mode;} else {host::invalid_cursor_option(CStr::from_ptr(setting.cast()));}
        }
    }
    if reovim_base::editor_globals::called_emsg()!=previous_error {return;}
    if cursor==b'h' {host::busy(true);}
    *buffer_hf::no_mapping()+=1;*buffer_hf::allow_keys()+=1;let _no_reduce = retired::NoReduceGuard::enter(!simplify);
    let number=loop {
        if cursor==b'm' || (cursor==0 && reovim_base::editor_globals::msg_col()>0) {host::cursor(*buffer_hf::message_row(),reovim_base::editor_globals::msg_col());}
        let number=if (*arguments).kind==0 || ((*arguments).kind==1 && (*arguments).data.number== -1) {
            if !reovim_char_avail() {
                host::flush_ui();super::os::reovim_input_get(ptr::null_mut(),0,-1,(*buffer_hf::type_buffer()).changed,*crate::input::state::state_hf::events());
                if super::os::reovim_input_available()==0 && !super::state::queue_empty(*crate::input::state::state_hf::events()) {super::state::reovim_state_handle_k_event();continue;}
            }
            reovim_safe_vgetc()
        } else if crate::input::value_number_checked(arguments,&mut error)==1 {reovim_vpeekc_any()}
        else if error || reovim_vpeekc_any()==0 {0} else {reovim_safe_vgetc()};
        if !buffer_hf::ignored_keys().contains(&number) {break number;}
    };
    *buffer_hf::no_mapping()-=1;*buffer_hf::allow_keys()-=1;drop(_no_reduce);
    if cursor==b'h' {host::busy(false);}
    for variable in buffer_hf::mouse_variables() {host::set_variable(variable,0);}
    if number!=0 && (!allow_number || number<0 || reovim_base::editor_globals::mod_mask()!=0) {
        let mut bytes=[0u8;10];let mut length=0usize;
        if reovim_base::editor_globals::mod_mask()!=0 {bytes[..3].copy_from_slice(&[128,252,reovim_base::editor_globals::mod_mask() as u8]);length=3;}
        if number<0 {let code=number.wrapping_neg() as u32;bytes[length..length+3].copy_from_slice(&[128,code as u8,(code>>8) as u8]);length+=3;}
        else {length+=crate::unicode::reovim_utf_char2bytes(number,bytes.as_mut_ptr().add(length)) as usize;}
        let text=crate::input::allocate(length+1).cast::<u8>();ptr::copy_nonoverlapping(bytes.as_ptr(),text,length+1);
        (*result).kind=2;(*result).data.string=text;
        if crate::cursor::mouse::reovim_is_mouse_key(number) {
            let mut row= reovim_base::editor_globals::mouse_row();let mut column= reovim_base::editor_globals::mouse_col();let mut grid= reovim_base::editor_globals::mouse_grid();
            if row>=0 && column>=0 {
                let window=crate::cursor::mouse::reovim_mouse_find_win_inner(&mut grid,&mut row,&mut column);if window.is_null() {return;}
                let mut line=0;crate::cursor::mouse::reovim_mouse_comp_pos(window,&mut row,&mut column,&mut line);
                let mut index=1i64;let mut current= *crate::input::complete::host::first_window();
                while current!=window {index+=1;current= *current.cast::<u8>().add(buffer_hf::window_mouse_offsets()[0]).cast::<*mut c_void>();}
                let handle= *current.cast::<u8>().add(buffer_hf::window_mouse_offsets()[1]).cast::<i32>();
                for (variable,value) in buffer_hf::mouse_variables().into_iter().zip([index,handle as i64,line as i64,(column+1) as i64]) {host::set_variable(variable,value);}
            }
        }
    } else if !allow_number {(*result).kind=2;} else {(*result).data.number=number as i64;}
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
}
