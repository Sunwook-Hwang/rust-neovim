//! Stuff, redo and typeahead buffers keep native allocation and byte protocols.
// Native callbacks can change the interrupt flag through raw host pointers.
#![allow(clippy::while_immutable_condition, unused_variables)]
use super::state::reovim_state_no_longer_safe;
use crate::options::OptionString;
use crate::runtime_rs::uv::error::UvError;
use crate::value::mbyte::Position;
use core::ffi::{CStr, c_void};
use core::ptr;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Block {
    pub next: *mut Block,
    pub length: usize,
    pub string: [u8; 1],
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Buffer {
    pub first: Block,
    pub current: *mut Block,
    pub index: usize,
    pub space: usize,
    pub create_block: bool,
}
#[repr(C)]
pub struct SavedRedo {
    pub redo: Buffer,
    pub old: Buffer,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TypeBuffer {
    pub bytes: *mut u8,
    pub noremap: *mut u8,
    pub capacity: i32,
    pub offset: i32,
    pub length: i32,
    pub mapped: i32,
    pub silent: i32,
    pub no_abbreviation: i32,
    pub changed: i32,
}
#[repr(C)]
pub struct SavedTypeahead {
    pub type_buffer: TypeBuffer,
    pub valid: bool,
    pub old_character: i32,
    pub old_modifiers: i32,
    pub read_one: Buffer,
    pub read_two: Buffer,
    pub input: OptionString,
}
#[repr(C)]
pub struct OperatorArguments {
    pub operation: i32,
    pub register: i32,
    pub motion: i32,
    pub force: i32,
    pub use_register_one: bool,
    pub inclusive: bool,
    pub end_adjusted: bool,
    pub start: Position,
    pub end: Position,
    pub cursor_start: Position,
    pub line_count: i32,
    pub empty: bool,
    pub visual: bool,
    pub start_column: i32,
    pub end_column: i32,
    pub previous_operator_count: i32,
    pub previous_count: i32,
    pub exclude_whitespace: bool,
}
pub(crate) const WINDOW_CURSOR: usize = 136;
pub(crate) const INITIAL_LENGTH: i32 = 265;
pub(crate) const MAX_MAPPING: i32 = 50;
pub(crate) const MAXIMUM_SCRIPTS: i32 = 15;
pub(crate) const SCRIPT_FILE_STRIDE: usize = 48;
pub(crate) const NAME_CAPACITY: i32 = 4096;
pub(crate) const READ_ONLY: i32 = 1;
pub(crate) const NONBLOCKING: i32 = 128;
#[repr(C)]
pub struct BufferHost(pub u8);
pub(crate) use retired::buffer_hf;
impl BufferHost {
    #[inline]
    pub(crate) unsafe fn format_number(&self, out: *mut u8, capacity: usize, number: i32) -> i32 {
        use core::fmt::Write;
        struct Buf<'a>(&'a mut [u8], usize);
        impl Write for Buf<'_> {
            fn write_str(&mut self, s: &str) -> core::fmt::Result {
                let bytes = s.as_bytes();
                let avail = self.0.len().saturating_sub(1).saturating_sub(self.1);
                let n = bytes.len().min(avail);
                self.0[self.1..self.1 + n].copy_from_slice(&bytes[..n]);
                self.1 += n;
                Ok(())
            }
        }
        if capacity == 0 {
            return 0;
        }
        let slice = unsafe { core::slice::from_raw_parts_mut(out, capacity) };
        let mut buf = Buf(slice, 0);
        let _ = write!(buf, "{number}");
        let len = buf.1;
        slice[len] = 0;
        len as i32
    }
    #[inline]
    pub(crate) unsafe fn script_put(&self, character: i32, file: *mut c_void) {
        unsafe {
            fputc(character, file);
        }
    }
    #[inline]
    pub(crate) unsafe fn expand_environment(
        &self,
        src: *mut u8,
        dst: *mut u8,
        dstlen: i32,
    ) -> usize {
        unsafe { crate::environment::expand::reovim_expand_env(src, dst, dstlen) }
    }
    #[inline]
    pub(crate) unsafe fn open_file(
        &self,
        fp: *mut c_void,
        fname: *const u8,
        flags: i32,
        mode: i32,
    ) -> i32 {
        unsafe { crate::filesystem::buffered::entry_file_open(fp.cast(), fname, flags, mode) }
    }
    #[inline]
    pub(crate) unsafe fn open_stdin(&self, fp: *mut c_void) -> i32 {
        unsafe { crate::filesystem::buffered::entry_file_open_stdin(fp.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn close_file(&self, fp: *mut c_void, do_fsync: bool) -> i32 {
        unsafe { crate::filesystem::buffered::entry_file_close(fp.cast(), do_fsync) }
    }
    #[inline]
    pub(crate) unsafe fn read_file(&self, fp: *mut c_void, buf: *mut u8, size: usize) -> isize {
        unsafe { crate::filesystem::buffered::entry_file_read(fp.cast(), buf, size) }
    }
    #[inline]
    pub(crate) unsafe fn clear_operator(&self, oap: *mut OperatorArguments) {
        unsafe {
            crate::value::operators::reovim_clear_oparg(oap.cast(), crate::host_tables::ops())
        }
    }
    #[inline]
    pub(crate) unsafe fn normal_command(&self, oap: *mut OperatorArguments, toplevel: bool) {
        unsafe {
            crate::value::normal_mode::state::reovim_normal_cmd(
                oap.cast(),
                toplevel,
                crate::host_tables::normal_mode(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn show_character(&self, c: i32) -> bool {
        unsafe {
            crate::value::normal_mode::showcmd::reovim_add_to_showcmd(
                c,
                crate::host_tables::normal_mode(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn paste(
        &self,
        text: crate::decoration::ApiString,
        arena: *mut crate::script::api_object::UiArena,
        error: *mut crate::decoration::ApiError,
    ) {
        unsafe {
            crate::api::incoming::reovim_api_indirect_reovim_buffer_paste(text, arena.cast(), error)
        }
    }
    #[inline]
    pub(crate) unsafe fn undo_sync(&self, force: bool) {
        unsafe {
            crate::storage::undo::reovim_undo_sync(force, (*buffer_hf::storage_lifecycle()).undo())
        }
    }
    #[inline]
    pub(crate) unsafe fn file_sync(&self, check_file: i32, check_char: i32, fsync: bool) {
        unsafe {
            crate::storage::memline::lifecycle::reovim_storage_sync_all(
                check_file,
                check_char,
                fsync,
                buffer_hf::storage_lifecycle(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn collect(&self, testing: bool) -> bool {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::value::expression::evaluator::gc::reovim_gc_collect(
                (*(*m).evaluator()).gc(),
                testing,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn open_error(&self, name: *const u8, error: i32) {
        unsafe {
            let m = crate::input::input_hf::messages();
            if crate::message::reovim_emsg_not_now(m) != 0 {
                return;
            }
            let detail = UvError(error).message_ptr();
            let mut args = [string_value(name), string_value(detail), end_value()];
            format_error(buffer_hf::open_error_format(), args.as_mut_ptr(), m)
        }
    }
    #[inline]
    pub(crate) unsafe fn update_topline(&self) {
        unsafe { crate::command::display::reovim_update_topline_cursor(buffer_hf::display_owner()) }
    }
    #[inline]
    pub(crate) unsafe fn invalid_number_option(&self) {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::message::typed_error(
                buffer_hf::invalid_number_format(),
                c"number".as_ptr().cast(),
                false,
                &*m,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn invalid_cursor_option(&self, value: *const u8) {
        unsafe {
            let m = crate::input::input_hf::messages();
            if crate::message::reovim_emsg_not_now(m) != 0 {
                return;
            }
            let mut args = [
                string_value(c"cursor".as_ptr().cast()),
                string_value(value),
                end_value(),
            ];
            format_error(buffer_hf::invalid_cursor_format(), args.as_mut_ptr(), m)
        }
    }

    #[inline]
    pub(crate) unsafe fn internal_message(&self, text: *const u8) {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::message::reovim_iemsg((crate::input::prompt::prompt_hf::translate)(text), m)
        }
    }
    #[inline]
    pub(crate) unsafe fn internal_error(&self, where_: *const u8) {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::message::reovim_internal_error(where_, m)
        }
    }
    #[inline]
    pub(crate) unsafe fn error(&self, text: *const u8) -> bool {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::message::reovim_emsg((crate::input::prompt::prompt_hf::translate)(text), m)
        }
    }
    #[inline]
    pub(crate) unsafe fn set_cursor(&self) {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::screen::reovim_setcursor((*m).screen())
        }
    }
    #[inline]
    pub(crate) unsafe fn call_lua(&self, reference: i32, error: *mut crate::decoration::ApiError) {
        unsafe {
            let m = crate::input::input_hf::messages();
            {
                crate::lua::converter::executor::reovim_lua_call_ref(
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
                    (*(*m).ui()).lua_runtime(),
                );
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn report_lua_error(&self, text: *const u8) {
        unsafe { crate::input::mapping::retired::reovim_mapping_host.report_lua_error(text) }
    }
    #[inline]
    pub(crate) unsafe fn clear_error(&self, error: *mut crate::decoration::ApiError) {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::decoration::clear_api_error(error, (*m).allocation())
        }
    }
    #[inline]
    pub(crate) unsafe fn read_input(
        &self,
        bytes: *mut u8,
        length: i32,
        wait: i32,
        change: i32,
    ) -> i32 {
        unsafe {
            super::os::reovim_input_get(
                bytes,
                length,
                wait,
                change,
                ptr::null_mut(),
                super::reader::rh_hf::os(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn flush_ui(&self) {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::ui::reovim_ui_flush((*m).ui())
        }
    }
    #[inline]
    pub(crate) unsafe fn on_key(&self, key: i32, typed: *mut u8) -> bool {
        unsafe {
            let m = crate::input::input_hf::messages();
            #[allow(unused_mut)]
            let mut discard = crate::lua::converter::executor::reovim_lua_execute_on_key(
                key,
                typed,
                (*(*m).ui()).lua_runtime(),
            );
            #[cfg(feature = "steel")]
            if crate::steel::schedule::execute_on_key(key, typed) {
                discard = true;
            }
            discard
        }
    }
    #[inline]
    pub(crate) unsafe fn check_dictionary_argument(
        &self,
        value: *const crate::value::Value,
        number: i32,
    ) -> i32 {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::value::control::reovim_value_check_optional_dict(
                (*m).value_control(),
                value,
                number,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn busy(&self, busy: bool) {
        unsafe {
            let m = crate::input::input_hf::messages();
            if busy {
                crate::ui::reovim_ui_busy_start((*m).ui());
            } else {
                crate::ui::reovim_ui_busy_stop((*m).ui());
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn cursor(&self, row: i32, column: i32) {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::ui::reovim_ui_cursor_goto(row, column, (*m).ui())
        }
    }
    #[inline]
    pub(crate) unsafe fn set_variable(&self, index: i32, value: i64) {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::value::expression::evaluator::vars::reovim_vars_set_number(
                index,
                value,
                (*m).vars(),
            )
        }
    }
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
unsafe fn format_error(
    fmt: *const u8,
    args: *mut crate::value::Value,
    m: *const crate::message::Host,
) {
    unsafe {
        let fmt = (crate::input::prompt::prompt_hf::translate)(fmt);
        crate::format::output::reovim_vsnprintf_typval(
            (*m).error_buffer(),
            crate::input::IO_CAPACITY,
            fmt,
            ptr::null_mut(),
            args,
        );
        crate::message::reovim_semsg(m);
    }
}
use crate::ffi::libc_ext::{atoi, fputc};
macro_rules! export {
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Native buffers, ownership and arguments satisfy the original getchar contract.
        #[allow(non_snake_case)]
        pub unsafe extern "C" fn $name($($arg:$typ,)* host:*const BufferHost) -> $ret {
            unsafe { let $h = &*host; $body }
        }
    };
}
unsafe fn free(buffer: *mut Buffer, h: &BufferHost) {
    unsafe {
        let mut block = (*buffer).first.next;
        while !block.is_null() {
            let next = (*block).next;
            (*buffer_hf::input()).free(block.cast());
            block = next;
        }
        (*buffer).first.next = ptr::null_mut();
        (*buffer).current = ptr::null_mut();
    }
}
export!(reovim_free_buff,(buffer:*mut Buffer)->(),h,{unshare_redo_if(buffer,h);free(buffer,h);});
unsafe fn contents(buffer: *mut Buffer, zero: i32, length: *mut usize, h: &BufferHost) -> *mut u8 {
    unsafe {
        let mut count = 0usize;
        let mut block = (*buffer).first.next;
        while !block.is_null() {
            count += (*block).length;
            block = (*block).next;
        }
        let mut output = ptr::null_mut();
        let mut used = 0usize;
        if count > 0 || zero != 0 {
            output = (*buffer_hf::input()).allocate(count + 1).cast::<u8>();
            block = (*buffer).first.next;
            while !block.is_null() {
                let string = ptr::addr_of!((*block).string).cast::<u8>();
                let bytes = CStr::from_ptr(string.cast()).to_bytes();
                ptr::copy_nonoverlapping(bytes.as_ptr(), output.add(used), bytes.len());
                used += bytes.len();
                block = (*block).next;
            }
            *output.add(used) = 0;
        }
        if !length.is_null() {
            *length = used;
        }
        output
    }
}
export!(reovim_get_buffcont,(buffer:*mut Buffer,zero:i32,length:*mut usize)->*mut u8,h,{contents(buffer,zero,length,h)});
export!(reovim_get_recorded,()->*mut u8,h,{
    let mut length=0;
    let output=contents(buffer_hf::recorded(),1,&mut length,h);
    if output.is_null() { return output; }
    free(buffer_hf::recorded(),h);
    if length>= *buffer_hf::last_recorded() { length-= *buffer_hf::last_recorded();*output.add(length)=0; }
    if length>0 && *buffer_hf::restart_edit()!=0 && *output.add(length-1)==15 { *output.add(length-1)=0; }
    output
});
export!(reovim_get_inserted,()->OptionString,h,{
    let mut length=0;
    let data=contents(buffer_hf::redo(),0,&mut length,h);
    OptionString {data,size:length}
});
unsafe fn append(buffer: *mut Buffer, string: *const u8, length: isize, h: &BufferHost) {
    unsafe {
        let length = if length < 0 {
            CStr::from_ptr(string.cast()).to_bytes().len()
        } else {
            length as usize
        };
        if length == 0 {
            return;
        }
        unshare_redo_if(buffer, h);
        if (*buffer).first.next.is_null() {
            (*buffer).current = ptr::addr_of_mut!((*buffer).first);
            (*buffer).create_block = true;
        } else if (*buffer).current.is_null() {
            h.internal_message(c"E222: Add to read buffer".as_ptr().cast());
            return;
        } else if (*buffer).index != 0 {
            let first = (*buffer).first.next;
            let bytes = ptr::addr_of_mut!((*first).string).cast::<u8>();
            ptr::copy(
                bytes.add((*buffer).index),
                bytes,
                (*first).length - (*buffer).index + 1,
            );
            (*first).length -= (*buffer).index;
            (*buffer).space += (*buffer).index;
        }
        (*buffer).index = 0;
        if !(*buffer).create_block && (*buffer).space >= length {
            let current = (*buffer).current;
            let output = ptr::addr_of_mut!((*current).string)
                .cast::<u8>()
                .add((*current).length);
            ptr::copy_nonoverlapping(string, output, length);
            *output.add(length) = 0;
            (*current).length += length;
            (*buffer).space -= length;
        } else {
            let capacity = length.max(20);
            let block = (*buffer_hf::input())
                .allocate(core::mem::offset_of!(Block, string) + capacity + 1)
                .cast::<Block>();
            let output = ptr::addr_of_mut!((*block).string).cast::<u8>();
            ptr::copy_nonoverlapping(string, output, length);
            *output.add(length) = 0;
            (*block).length = length;
            (*buffer).space = capacity - length;
            (*buffer).create_block = false;
            (*block).next = (*(*buffer).current).next;
            (*(*buffer).current).next = block;
            (*buffer).current = block;
        }
    }
}
export!(reovim_add_buff,(buffer:*mut Buffer,string:*const u8,length:isize)->(),h,{append(buffer,string,length,h);});
export!(reovim_delete_buff_tail,(buffer:*mut Buffer,length:i32)->(),_h,{
    let current=(*buffer).current;
    if current.is_null() || (*current).length<length as usize { return; }
    let bytes=ptr::addr_of_mut!((*current).string).cast::<u8>();
    *bytes.add((*current).length-length as usize)=0;
    (*current).length-=length as usize;(*buffer).space+=length as usize;
});
unsafe fn append_number(buffer: *mut Buffer, number: i32, h: &BufferHost) {
    unsafe {
        let mut text = [0u8; 32];
        let length = h.format_number(text.as_mut_ptr(), text.len(), number);
        append(buffer, text.as_ptr(), length as isize, h);
    }
}
export!(reovim_add_num_buff,(buffer:*mut Buffer,number:i32)->(),h,{append_number(buffer,number,h);});
unsafe fn append_byte(buffer: *mut Buffer, character: i32, h: &BufferHost) {
    unsafe {
        let mut text = [0u8; 4];
        let length = if character < 0 || character == 128 || character == 0 {
            text[0] = 128;
            text[1] = if character == 128 {
                254
            } else if character == 0 {
                255
            } else {
                (-character & 255) as u8
            };
            text[2] = if character == 128 || character == 0 {
                88
            } else {
                ((-character as u32 >> 8) & 255) as u8
            };
            3
        } else {
            text[0] = character as u8;
            1
        };
        append(buffer, text.as_ptr(), length, h);
    }
}
export!(reovim_add_byte_buff,(buffer:*mut Buffer,character:i32)->(),h,{append_byte(buffer,character,h);});
unsafe fn append_char(buffer: *mut Buffer, character: i32, h: &BufferHost) {
    unsafe {
        if character < 0 {
            append_byte(buffer, character, h);
            return;
        }
        let mut bytes = [0u8; 7];
        let length = crate::unicode::reovim_utf_char2bytes(character, bytes.as_mut_ptr());
        for index in 0..length {
            append_byte(buffer, bytes[index as usize] as i32, h);
        }
    }
}
export!(reovim_add_char_buff,(buffer:*mut Buffer,character:i32)->(),h,{append_char(buffer,character,h);});
unsafe fn read(buffer: *mut Buffer, advance: bool, h: &BufferHost) -> i32 {
    unsafe {
        let block = (*buffer).first.next;
        if block.is_null() {
            return 0;
        }
        let bytes = ptr::addr_of!((*block).string).cast::<u8>();
        let character = *bytes.add((*buffer).index);
        if advance {
            (*buffer).index += 1;
            if *bytes.add((*buffer).index) == 0 {
                (*buffer).first.next = (*block).next;
                (*buffer_hf::input()).free(block.cast());
                (*buffer).index = 0;
            }
        }
        character as i32
    }
}
export!(reovim_read_readbuf,(buffer:*mut Buffer,advance:bool)->i32,h,{read(buffer,advance,h)});
unsafe fn read_buffers(advance: bool, h: &BufferHost) -> i32 {
    unsafe {
        let first = read(buffer_hf::read_one(), advance, h);
        if first == 0 {
            read(buffer_hf::read_two(), advance, h)
        } else {
            first
        }
    }
}
export!(reovim_read_readbuffers,(advance:bool)->i32,h,{read_buffers(advance,h)});
unsafe fn start(h: &BufferHost) {
    unsafe {
        for buffer in [buffer_hf::read_one(), buffer_hf::read_two()] {
            if !(*buffer).first.next.is_null() {
                (*buffer).current = ptr::addr_of_mut!((*buffer).first);
                (*buffer).create_block = true;
            }
        }
    }
}
export!(reovim_start_stuff,()->(),h,{start(h);});
export!(reovim_stuff_empty,()->bool,h,{(*buffer_hf::read_one()).first.next.is_null() && (*buffer_hf::read_two()).first.next.is_null()});
export!(reovim_readbuf1_empty,()->bool,h,{(*buffer_hf::read_one()).first.next.is_null()});
export!(reovim_typeahead_noflush,(character:i32)->(),h,{*buffer_hf::noflush_character()=character;});
export!(reovim_ResetRedobuff,()->(),h,{
    if *buffer_hf::blocked_redo() { return; }
    unshare_redo_pending(h);
    free(buffer_hf::old_redo(),h);*buffer_hf::old_redo()= *buffer_hf::redo();(*buffer_hf::redo()).first.next=ptr::null_mut();
});
export!(reovim_CancelRedo,()->(),h,{
    if *buffer_hf::blocked_redo() { return; }
    unshare_redo_pending(h);
    free(buffer_hf::redo(),h);*buffer_hf::redo()= *buffer_hf::old_redo();(*buffer_hf::old_redo()).first.next=ptr::null_mut();
    start(h);while read_buffers(true,h)!=0 {}
});
/// Innermost save taken while the live redo buffers stayed untouched. Saving is O(1): the
/// snapshot is the live state itself, and `unshare_redo` copies it only before a write. Pending
/// saves form a list through their own `old.current` field, which is unused until unshared.
static mut SHARED_TOP: *mut SavedRedo = ptr::null_mut();
#[inline(always)]
unsafe fn unshare_redo_if(buffer: *mut Buffer, h: &BufferHost) {
    // SAFETY: reads the pending-save pointer and compares addresses before unsharing.
    unsafe {
        if !SHARED_TOP.is_null() && (buffer == buffer_hf::redo() || buffer == buffer_hf::old_redo())
        {
            unshare_redo(h);
        }
    }
}
#[inline(always)]
unsafe fn unshare_redo_pending(h: &BufferHost) {
    // SAFETY: reads the pending-save pointer before unsharing.
    unsafe {
        if !SHARED_TOP.is_null() {
            unshare_redo(h);
        }
    }
}
/// Gives every pending save its own snapshot, outermost first, exactly as an eager save would.
#[inline(never)]
unsafe fn unshare_redo(h: &BufferHost) {
    // SAFETY: single-threaded editor state; the list is detached before the nested `append`
    // below can re-enter, and each slot is a live stack slot awaiting its LIFO restore.
    unsafe {
        let (mut top, mut outer) = (SHARED_TOP, ptr::null_mut::<SavedRedo>());
        SHARED_TOP = ptr::null_mut();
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
            let text = contents(ptr::addr_of_mut!((*saved).redo), 0, &mut length, h);
            if !text.is_null() {
                append(buffer_hf::redo(), text, length as isize, h);
                (*buffer_hf::input()).free(text.cast());
            }
        }
    }
}
export!(reovim_saveRedobuff,(saved:*mut SavedRedo)->(),_h,{
    (*saved).old.current=SHARED_TOP.cast();SHARED_TOP=saved;
});
export!(reovim_restoreRedobuff,(saved:*mut SavedRedo)->(),h,{
    if saved==SHARED_TOP { SHARED_TOP=(*saved).old.current.cast(); return; }
    free(buffer_hf::redo(),h);*buffer_hf::redo()=(*saved).redo;free(buffer_hf::old_redo(),h);*buffer_hf::old_redo()=(*saved).old;
});
export!(reovim_AppendToRedobuff,(text:*const u8)->(),h,{if !*buffer_hf::blocked_redo() { append(buffer_hf::redo(),text,-1,h); }});
export!(reovim_AppendCharToRedobuff,(character:i32)->(),h,{if !*buffer_hf::blocked_redo() { append_char(buffer_hf::redo(),character,h); }});
export!(reovim_AppendNumberToRedobuff,(number:i32)->(),h,{if !*buffer_hf::blocked_redo() { append_number(buffer_hf::redo(),number,h); }});
export!(reovim_AppendToRedobuffLit,(text:*const u8,length:i32)->(),h,{
    if *buffer_hf::blocked_redo() { return; }
    let mut cursor=text;
    while if length<0 { *cursor!=0 } else { cursor.offset_from(text)<length as isize } {
        let start=cursor;
        while (32..127).contains(&*cursor) && (length<0 || cursor.offset_from(text)<length as isize) {
            cursor=cursor.add(1);
        }
        if *cursor==0 && b"0^".contains(&*cursor.sub(1)) { cursor=cursor.sub(1); }
        if cursor>start { append(buffer_hf::redo(),start,cursor.offset_from(start),h); }
        if *cursor==0 || (length>=0 && cursor.offset_from(text)>=length as isize) { break; }
        let character=crate::text_unicode::reovim_text_char_adv(&mut cursor);
        if character<32 || character==127 || (*cursor==0 && [48,94].contains(&character)) { append_char(buffer_hf::redo(),22,h); }
        if *cursor==0 && character==48 { append(buffer_hf::redo(),c"048".as_ptr().cast(),3,h); }
        else { append_char(buffer_hf::redo(),character,h); }
    }
});
unsafe fn stuff_special(text: *const u8, redo: bool, h: &BufferHost) {
    unsafe {
        let buffer = if redo {
            buffer_hf::redo()
        } else {
            buffer_hf::read_one()
        };
        let mut cursor = text;
        while *cursor != 0 {
            if *cursor == 128 && *cursor.add(1) != 0 && *cursor.add(2) != 0 {
                append(buffer, cursor, 3, h);
                cursor = cursor.add(3);
            } else {
                let mut character = crate::text_unicode::reovim_text_char_adv(&mut cursor);
                if !redo && [13, 10, 27].contains(&character) {
                    character = 32;
                }
                append_char(buffer, character, h);
            }
        }
    }
}
export!(reovim_AppendToRedobuffSpec,(text:*const u8)->(),h,{if !*buffer_hf::blocked_redo() { stuff_special(text,true,h); }});
export!(reovim_stuffReadbuffSpec,(text:*const u8)->(),h,{stuff_special(text,false,h);});
export!(reovim_stuffReadbuff,(text:*const u8)->(),h,{append(buffer_hf::read_one(),text,-1,h);});
export!(reovim_stuffRedoReadbuff,(text:*const u8)->(),h,{append(buffer_hf::read_two(),text,-1,h);});
export!(reovim_stuffReadbuffLen,(text:*const u8,length:isize)->(),h,{append(buffer_hf::read_one(),text,length,h);});
export!(reovim_stuffcharReadbuff,(character:i32)->(),h,{append_char(buffer_hf::read_one(),character,h);});
export!(reovim_stuffnumReadbuff,(number:i32)->(),h,{append_number(buffer_hf::read_one(),number,h);});
export!(reovim_stuffescaped,(text:*const u8,literal:bool)->(),h,{
    let mut cursor=text;
    while *cursor!=0 {
        let start=cursor;
        while (32..127).contains(&*cursor) || (*cursor==128 && !literal) { cursor=cursor.add(1); }
        if cursor>start { append(buffer_hf::read_one(),start,cursor.offset_from(start),h); }
        if *cursor!=0 {
            let character=crate::text_unicode::reovim_text_char_adv(&mut cursor);
            if literal && ((character<32 && character!=9) || character==127) { append_char(buffer_hf::read_one(),22,h); }
            append_char(buffer_hf::read_one(),character,h);
        }
    }
});
unsafe fn read_redo(initialize: bool, old: bool, h: &BufferHost) -> i32 {
    unsafe {
        if initialize && old {
            unshare_redo_pending(h);
        }
        if initialize {
            *buffer_hf::redo_block() = (*if old {
                buffer_hf::old_redo()
            } else {
                buffer_hf::redo()
            })
            .first
            .next;
            if (*buffer_hf::redo_block()).is_null() {
                return 0;
            }
            *buffer_hf::redo_pointer() =
                ptr::addr_of_mut!((**buffer_hf::redo_block()).string).cast::<u8>();
            return 1;
        }
        let mut character = **buffer_hf::redo_pointer() as i32;
        if character == 0 {
            return 0;
        }
        let length = if character != 128 || *(*buffer_hf::redo_pointer()).add(1) == 254 {
            crate::utf8::lead_length(character as u8)
        } else {
            1
        };
        let mut bytes = [0u8; 7];
        for index in 0..length {
            if character == 128 {
                let second = *(*buffer_hf::redo_pointer()).add(1);
                let third = *(*buffer_hf::redo_pointer()).add(2);
                character = if second == 254 {
                    128
                } else {
                    -(second as i32 + ((third as i32) << 8))
                };
                *buffer_hf::redo_pointer() = (*buffer_hf::redo_pointer()).add(2);
            }
            *buffer_hf::redo_pointer() = (*buffer_hf::redo_pointer()).add(1);
            if **buffer_hf::redo_pointer() == 0 && !(**buffer_hf::redo_block()).next.is_null() {
                *buffer_hf::redo_block() = (**buffer_hf::redo_block()).next;
                *buffer_hf::redo_pointer() =
                    ptr::addr_of_mut!((**buffer_hf::redo_block()).string).cast::<u8>();
            }
            bytes[index] = character as u8;
            if index == length - 1 {
                if length != 1 {
                    character = crate::utf8::reovim_utf_ptr2char(bytes.as_ptr());
                }
                break;
            }
            character = **buffer_hf::redo_pointer() as i32;
            if character == 0 {
                break;
            }
        }
        character
    }
}
export!(reovim_read_redo,(initialize:bool,old:bool)->i32,h,{read_redo(initialize,old,h)});
unsafe fn copy_redo(old: bool, h: &BufferHost) {
    unsafe {
        loop {
            let character = read_redo(false, old, h);
            if character == 0 {
                break;
            }
            append_char(buffer_hf::read_two(), character, h);
        }
    }
}
export!(reovim_copy_redo,(old:bool)->(),h,{copy_redo(old,h);});
export!(reovim_start_redo,(count:i32,old:bool)->i32,h,{
    if read_redo(true,old,h)==0 { return 0; }
    let mut character=read_redo(false,old,h);
    if character==34 {
        append(buffer_hf::read_two(),c"\"".as_ptr().cast(),1,h);
        character=read_redo(false,old,h);
        if (49..57).contains(&character) { character+=1; }
        append_char(buffer_hf::read_two(),character,h);
        if character==61 { append_char(buffer_hf::read_two(),13,h);*buffer_hf::command_silent()=true; }
        character=read_redo(false,old,h);
    }
    if character==118 {
        *buffer_hf::visual()= *(*buffer_hf::current_window()).cast::<u8>().add(WINDOW_CURSOR).cast::<Position>();
        *buffer_hf::visual_active()=true;*buffer_hf::visual_select()=false;*buffer_hf::visual_reselect()=1;*buffer_hf::redo_visual_busy()=true;
        character=read_redo(false,old,h);
    }
    if count!=0 {
        while (48..=57).contains(&character) { character=read_redo(false,old,h); }
        append_number(buffer_hf::read_two(),count,h);
    }
    append_char(buffer_hf::read_two(),character,h);copy_redo(old,h);1
});
export!(reovim_start_redo_ins,()->i32,h,{
    if read_redo(true,false,h)==0 { return 0; }
    start(h);
    loop {
        let character=read_redo(false,false,h);
        if character==0 { break; }
        if [65,97,73,105,82,114,79,111].contains(&character) {
            if character==79 || character==111 { append(buffer_hf::read_two(),c"\n".as_ptr().cast(),-1,h); }
            break;
        }
    }
    copy_redo(false,h);*buffer_hf::blocked_redo()=true;1
});
export!(reovim_stop_redo_ins,()->(),h,{*buffer_hf::blocked_redo()=false;});
unsafe fn initialize_type(h: &BufferHost) {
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
export!(reovim_init_typebuf,()->(),h,{initialize_type(h);});
unsafe fn change_type(h: &BufferHost) {
    unsafe {
        (*buffer_hf::type_buffer()).changed = (*buffer_hf::type_buffer()).changed.wrapping_add(1);
        if (*buffer_hf::type_buffer()).changed == 0 {
            (*buffer_hf::type_buffer()).changed = 1;
        }
    }
}
export!(reovim_typebuf_changed,(changed:i32)->bool,h,{changed!=0 && ((*buffer_hf::type_buffer()).changed!=changed || *buffer_hf::filled())});
export!(reovim_typebuf_typed,()->i32,h,{i32::from((*buffer_hf::type_buffer()).mapped==0)});
export!(reovim_typebuf_maplen,()->i32,h,{(*buffer_hf::type_buffer()).mapped});
export!(reovim_noremap_keys,()->bool,h,{*buffer_hf::key_noremap() & 3 !=0});
unsafe fn allocate_type(h: &BufferHost) {
    unsafe {
        let buffer = buffer_hf::type_buffer();
        (*buffer).bytes = (*buffer_hf::input())
            .allocate(INITIAL_LENGTH as usize)
            .cast();
        (*buffer).noremap = (*buffer_hf::input())
            .allocate(INITIAL_LENGTH as usize)
            .cast();
        (*buffer).capacity = INITIAL_LENGTH;
        (*buffer).offset = MAX_MAPPING + 4;
        (*buffer).length = 0;
        (*buffer).mapped = 0;
        (*buffer).silent = 0;
        (*buffer).no_abbreviation = 0;
        change_type(h);
        *buffer_hf::filled() = false;
    }
}
export!(reovim_alloc_typebuf,()->(),h,{allocate_type(h);});
unsafe fn free_type(h: &BufferHost) {
    unsafe {
        let buffer = buffer_hf::type_buffer();
        if (*buffer).bytes == buffer_hf::initial_bytes() {
            h.internal_error(c"Free typebuf 1".as_ptr().cast());
        } else {
            (*buffer_hf::input()).free((*buffer).bytes.cast());
            (*buffer).bytes = ptr::null_mut();
        }
        if (*buffer).noremap == buffer_hf::initial_noremap() {
            h.internal_error(c"Free typebuf 2".as_ptr().cast());
        } else {
            (*buffer_hf::input()).free((*buffer).noremap.cast());
            (*buffer).noremap = ptr::null_mut();
        }
    }
}
export!(reovim_free_typebuf,()->(),h,{free_type(h);});
export!(reovim_save_typebuf,()->(),h,{
    debug_assert!(*buffer_hf::current_script()>=0);
    initialize_type(h);*buffer_hf::saved_typebuffers().add(*buffer_hf::current_script() as usize)= *buffer_hf::type_buffer();allocate_type(h);
});
export!(reovim_can_get_old_char,()->bool,h,{
    *buffer_hf::old_character()!= -1 && (*buffer_hf::old_stuffed()!=0 || ((*buffer_hf::read_one()).first.next.is_null() && (*buffer_hf::read_two()).first.next.is_null()))
});
export!(reovim_save_typeahead,(saved:*mut SavedTypeahead)->(),h,{
    (*saved).type_buffer= *buffer_hf::type_buffer();allocate_type(h);(*saved).valid=true;
    (*saved).old_character= *buffer_hf::old_character();(*saved).old_modifiers= *buffer_hf::old_modifiers();*buffer_hf::old_character()= -1;
    (*saved).read_one= *buffer_hf::read_one();(*buffer_hf::read_one()).first.next=ptr::null_mut();
    (*saved).read_two= *buffer_hf::read_two();(*buffer_hf::read_two()).first.next=ptr::null_mut();
});
export!(reovim_restore_typeahead,(saved:*mut SavedTypeahead)->(),h,{
    if (*saved).valid { free_type(h);*buffer_hf::type_buffer()=(*saved).type_buffer; }
    *buffer_hf::old_character()=(*saved).old_character;*buffer_hf::old_modifiers()=(*saved).old_modifiers;
    free(buffer_hf::read_one(),h);*buffer_hf::read_one()=(*saved).read_one;free(buffer_hf::read_two(),h);*buffer_hf::read_two()=(*saved).read_two;
});
unsafe fn insert_type(
    string: *const u8,
    noremap: i32,
    offset: i32,
    not_typed: bool,
    silent: bool,
    h: &BufferHost,
) -> i32 {
    unsafe {
        initialize_type(h);
        change_type(h);
        reovim_state_no_longer_safe(c"ins_typebuf()".as_ptr().cast(), buffer_hf::state());
        let added = CStr::from_ptr(string.cast()).to_bytes().len() as i32;
        let buffer = buffer_hf::type_buffer();
        if offset == 0 && added <= (*buffer).offset {
            (*buffer).offset -= added;
            ptr::copy(
                string,
                (*buffer).bytes.add((*buffer).offset as usize),
                added as usize,
            );
        } else if (*buffer).length == 0 && (*buffer).capacity >= added + 3 * (MAX_MAPPING + 4) {
            (*buffer).offset = ((*buffer).capacity - added - 3 * (MAX_MAPPING + 4)) / 2;
            ptr::copy(
                string,
                (*buffer).bytes.add((*buffer).offset as usize),
                added as usize,
            );
        } else {
            let new_offset = MAX_MAPPING + 4;
            let extra = added + new_offset + 4 * (MAX_MAPPING + 4);
            if (*buffer).length > i32::MAX - extra {
                h.error(buffer_hf::complex_error());
                h.set_cursor();
                return 0;
            }
            let new_length = (*buffer).length + extra;
            let bytes = (*buffer_hf::input())
                .allocate(new_length as usize)
                .cast::<u8>();
            let flags = (*buffer_hf::input())
                .allocate(new_length as usize)
                .cast::<u8>();
            (*buffer).capacity = new_length;
            ptr::copy(
                (*buffer).bytes.add((*buffer).offset as usize),
                bytes.add(new_offset as usize),
                offset as usize,
            );
            ptr::copy(
                string,
                bytes.add((new_offset + offset) as usize),
                added as usize,
            );
            let remaining = (*buffer).length - offset + 1;
            debug_assert!(remaining > 0);
            ptr::copy(
                (*buffer).bytes.add(((*buffer).offset + offset) as usize),
                bytes.add((new_offset + offset + added) as usize),
                remaining as usize,
            );
            if (*buffer).bytes != buffer_hf::initial_bytes() {
                (*buffer_hf::input()).free((*buffer).bytes.cast());
            }
            (*buffer).bytes = bytes;
            ptr::copy(
                (*buffer).noremap.add((*buffer).offset as usize),
                flags.add(new_offset as usize),
                offset as usize,
            );
            ptr::copy(
                (*buffer).noremap.add(((*buffer).offset + offset) as usize),
                flags.add((new_offset + offset + added) as usize),
                ((*buffer).length - offset) as usize,
            );
            if (*buffer).noremap != buffer_hf::initial_noremap() {
                (*buffer_hf::input()).free((*buffer).noremap.cast());
            }
            (*buffer).noremap = flags;
            (*buffer).offset = new_offset;
        }
        (*buffer).length += added;
        let value = if noremap == -2 {
            2
        } else if noremap == -3 {
            4
        } else {
            1
        };
        let mut count = if noremap == -3 {
            1
        } else if noremap < 0 {
            added
        } else {
            noremap
        };
        for index in 0..added {
            count -= 1;
            *(*buffer)
                .noremap
                .add(((*buffer).offset + index + offset) as usize) =
                if count >= 0 { value } else { 0 };
        }
        if not_typed || (*buffer).mapped > offset {
            (*buffer).mapped += added;
        }
        if silent || (*buffer).silent > offset {
            (*buffer).silent += added;
            *buffer_hf::command_silent() = true;
        }
        if (*buffer).no_abbreviation != 0 && offset == 0 {
            (*buffer).no_abbreviation += added;
        }
        1
    }
}
export!(reovim_ins_typebuf,(string:*mut u8,noremap:i32,offset:i32,not_typed:bool,silent:bool)->i32,h,{
    insert_type(string,noremap,offset,not_typed,silent,h)
});
export!(reovim_ins_char_typebuf,(character:i32,modifiers:i32,ignore:bool)->i32,h,{
    let mut bytes=[0u8;22];
    let length=crate::keycodes::reovim_special_to_buf(character,modifiers,true,bytes.as_mut_ptr(),buffer_hf::keys());
    debug_assert!((length as usize)<bytes.len());
    bytes[length as usize]=0;
    insert_type(bytes.as_ptr(),*buffer_hf::key_noremap(),0,!*buffer_hf::key_typed(),*buffer_hf::command_silent(),h);
    if *buffer_hf::key_typed() && ignore { *buffer_hf::on_key_ignore()+=length as usize; }
    length as i32
});
export!(reovim_del_typebuf,(length:i32,offset:i32)->(),h,{
    if length==0 { return; }
    let buffer=buffer_hf::type_buffer();
    (*buffer).length-=length;
    if offset==0 && (*buffer).capacity-((*buffer).offset+length)>=3*MAX_MAPPING+3 {
        (*buffer).offset+=length;
    } else {
        let previous=(*buffer).offset+offset;
        if (*buffer).offset>MAX_MAPPING {
            ptr::copy((*buffer).bytes.add((*buffer).offset as usize),(*buffer).bytes.add(MAX_MAPPING as usize),offset as usize);
            ptr::copy((*buffer).noremap.add((*buffer).offset as usize),(*buffer).noremap.add(MAX_MAPPING as usize),offset as usize);
            (*buffer).offset=MAX_MAPPING;
        }
        let remaining=(*buffer).length-offset+1;
        debug_assert!(remaining>0);
        ptr::copy((*buffer).bytes.add((previous+length) as usize),(*buffer).bytes.add(((*buffer).offset+offset) as usize),remaining as usize);
        ptr::copy((*buffer).noremap.add((previous+length) as usize),(*buffer).noremap.add(((*buffer).offset+offset) as usize),((*buffer).length-offset) as usize);
    }
    for field in [ptr::addr_of_mut!((*buffer).mapped),ptr::addr_of_mut!((*buffer).silent),ptr::addr_of_mut!((*buffer).no_abbreviation)] {
        if *field>offset { *field=if *field<offset+length { offset } else { *field-length }; }
    }
    *buffer_hf::filled()=false;change_type(h);
});
export!(reovim_flush_buffers,(flush:i32)->(),h,{
    initialize_type(h);start(h);while read_buffers(true,h)!=0 {}
    let buffer=buffer_hf::type_buffer();
    if flush==0 {
        if (*buffer).offset+(*buffer).mapped>=(*buffer).capacity { (*buffer).offset=MAX_MAPPING;(*buffer).length=0; }
        else { (*buffer).offset+=(*buffer).mapped;(*buffer).length-=(*buffer).mapped; }
        if (*buffer).length==0 { *buffer_hf::filled()=false; }
    } else {
        if flush==2 {
            while reovim_inchar((*buffer).bytes,(*buffer).capacity-1,10,h)!=0 {}
        }
        (*buffer).offset=MAX_MAPPING;(*buffer).length=0;*buffer_hf::filled()=false;
    }
    (*buffer).mapped=0;(*buffer).silent=0;*buffer_hf::command_silent()=false;(*buffer).no_abbreviation=0;
    change_type(h);
});

#[repr(C)]
pub struct RecordingState {
    pub bytes: [u8; 22],
    pub previous: i32,
    pub length: usize,
    pub special: u32,
    pub multibyte: u32,
}
unsafe fn recording_byte(state: *mut RecordingState, byte: u8) -> bool {
    unsafe {
        let mut character = byte as i32;
        (*state).bytes[(*state).length] = byte;
        (*state).length += 1;
        let special = (*state).special > 0;
        let multibyte = (*state).multibyte > 0;
        if special {
            (*state).special -= 1;
        } else if character == 128 {
            (*state).special = 2;
        }
        if (*state).special > 0 {
            (*state).previous = character;
            return false;
        }
        if multibyte {
            (*state).multibyte -= 1;
        } else {
            if special {
                if (*state).previous == 252 {
                    (*state).previous = character;
                    return false;
                }
                character = if (*state).previous == 254 {
                    128
                } else {
                    -((*state).previous + (character << 8))
                };
            }
            (*state).multibyte = if (0..=255).contains(&character) {
                crate::utf8::lead_length(character as u8) as u32 - 1
            } else {
                0
            };
        }
        (*state).previous = character;
        (*state).multibyte == 0
    }
}
export!(reovim_gotchars_add_byte,(state:*mut RecordingState,byte:u8)->bool,_h,{recording_byte(state,byte)});
unsafe fn update_script(character: i32, h: &BufferHost) {
    unsafe {
        if character != 0 && !(*buffer_hf::script_output()).is_null() {
            h.script_put(character, *buffer_hf::script_output());
        }
        let idle = character == 0;
        let sync = if idle {
            true
        } else if *buffer_hf::update_count() > 0 {
            *buffer_hf::script_count() = (*buffer_hf::script_count()).wrapping_add(1);
            *buffer_hf::script_count() as i64 >= *buffer_hf::update_count()
        } else {
            false
        };
        if sync {
            h.file_sync(i32::from(idle), 1, *buffer_hf::fsync() != 0 || idle);
            *buffer_hf::script_count() = 0;
        }
    }
}
export!(reovim_updatescript,(character:i32)->(),h,{update_script(character,h);});
unsafe fn sync_undo(h: &BufferHost) {
    unsafe {
        if (*crate::input::state::state_hf::mode() & (16 | 8) == 0 || *buffer_hf::arrow_used())
            && *buffer_hf::current_script() < 0
        {
            h.undo_sync(false);
        }
    }
}
export!(reovim_may_sync_undo,()->(),h,{sync_undo(h);});
unsafe fn record(characters: *const u8, length: usize, h: &BufferHost) {
    unsafe {
        let state = buffer_hf::recording_state();
        for index in 0..length {
            if !recording_byte(state, *characters.add(index)) {
                continue;
            }
            for byte in 0..(*state).length {
                update_script((*state).bytes[byte] as i32, h);
            }
            if (*state).length > *buffer_hf::on_key_ignore() {
                retired::reovim_on_key_append(
                    (*state).bytes.as_ptr().add(*buffer_hf::on_key_ignore()),
                    (*state).length - *buffer_hf::on_key_ignore(),
                );
                *buffer_hf::on_key_ignore() = 0;
            } else {
                *buffer_hf::on_key_ignore() -= (*state).length;
            }
            if *buffer_hf::recording_register() != 0 {
                (*state).bytes[(*state).length] = 0;
                append(
                    buffer_hf::recorded(),
                    (*state).bytes.as_ptr(),
                    (*state).length as isize,
                    h,
                );
                *buffer_hf::last_recorded() += (*state).length;
            }
            (*state).length = 0;
        }
        sync_undo(h);
        *buffer_hf::debug_message() = false;
        *buffer_hf::mapping_tick() = (*buffer_hf::mapping_tick()).wrapping_add(1);
    }
}
export!(reovim_gotchars,(characters:*const u8,length:usize)->(),h,{record(characters,length,h);});
export!(reovim_gotchars_ignore,()->(),h,{
    let key=buffer_hf::ignored_keys()[0];
    let bytes=[128,(-key & 255) as u8,((-key as u32>>8)&255) as u8];
    *buffer_hf::on_key_ignore()+=3;record(bytes.as_ptr(),bytes.len(),h);
});
export!(reovim_ungetchars,(length:i32)->(),h,{
    if *buffer_hf::recording_register()==0 { return; }
    reovim_delete_buff_tail(buffer_hf::recorded(),length,h);*buffer_hf::last_recorded()-=length as usize;
});
export!(reovim_merge_modifiers,(character:i32,modifiers:*mut i32)->i32,_h,{
    let mut result=character;
    if *modifiers & 4 !=0 {
        if (64..=127).contains(&result) {
            result &=31;
            if result==0 { result= -(255+(88<<8)); }
        } else if result==54 { result=30; }
        if result!=character { *modifiers &= !4; }
    }
    result
});
unsafe fn safe_get(h: &BufferHost) -> i32 {
    unsafe {
        let character = reovim_vgetc(h);
        if character == 0 {
            super::prompt::reovim_get_keystroke(ptr::null_mut(), buffer_hf::prompt())
        } else {
            character
        }
    }
}
export!(reovim_safe_vgetc,()->i32,h,{safe_get(h)});
export!(reovim_plain_vgetc,()->i32,h,{
    loop { let character=safe_get(h);if !buffer_hf::ignored_keys().contains(&character) { return character; } }
});

pub(crate) unsafe fn plain_vgetc() -> i32 {
    unsafe { reovim_plain_vgetc(crate::runtime::input_buffer_host()) }
}
unsafe fn peek(h: &BufferHost) -> i32 {
    unsafe {
        if *buffer_hf::old_character() != -1
            && (*buffer_hf::old_stuffed() != 0
                || ((*buffer_hf::read_one()).first.next.is_null()
                    && (*buffer_hf::read_two()).first.next.is_null()))
        {
            *buffer_hf::old_character()
        } else {
            super::reader::reovim_vgetorpeek(false, buffer_hf::reader())
        }
    }
}
export!(reovim_vpeekc,()->i32,h,{peek(h)});
export!(reovim_vpeekc_any,()->i32,h,{
    let character=peek(h);if character==0 && (*buffer_hf::type_buffer()).length>0 { 27 } else { character }
});
export!(reovim_char_avail,()->bool,h,{
    if *buffer_hf::disable_available() { return false; }
    *buffer_hf::no_mapping()+=1;let character=peek(h);*buffer_hf::no_mapping()-=1;character!=0
});
export!(reovim_vungetc,(character:i32)->(),h,{
    *buffer_hf::old_character()=character;*buffer_hf::old_modifiers()= *buffer_hf::modifiers();
    *buffer_hf::old_mouse_grid()= *buffer_hf::mouse_grid();*buffer_hf::old_mouse_row()= *buffer_hf::mouse_row();*buffer_hf::old_mouse_column()= *buffer_hf::mouse_column();
    *buffer_hf::old_stuffed().cast_mut()= *buffer_hf::key_stuffed();
});
export!(reovim_check_end_reg_executing,(advance:bool)->(),h,{
    if *buffer_hf::executing_register()!=0 && ((*buffer_hf::type_buffer()).mapped==0 || *buffer_hf::pending_register_end()) {
        if advance { *buffer_hf::executing_register()=0;*buffer_hf::pending_register_end()=false; }
        else { *buffer_hf::pending_register_end()=true; }
    }
});
export!(reovim_before_blocking,()->(),h,{
    update_script(0,h);if *buffer_hf::collect_allowed() { h.collect(false); }
});

export!(reovim_fix_input_buffer,(buffer:*mut u8,length:i32)->i32,h,{
    if *buffer_hf::current_script()<0 {*buffer.add(length as usize)=0;return length;}
    let mut output=buffer;let mut result=length;let mut remaining=length;
    while remaining>0 {
        remaining-=1;
        if *output==0 || (*output==128 && (remaining<2 || *output.add(1)!=253)) {
            ptr::copy(output.add(1),output.add(3),remaining as usize);
            *output.add(2)=88;*output.add(1)=if *output==0 {255} else {254};*output=128;
            output=output.add(2);result+=2;
        }
        output=output.add(1);
    }
    *output=0;result
});
export!(reovim_put_string_in_typebuf,(offset:i32,old_length:i32,string:*mut u8,new_length:i32)->i32,h,{
    let extra=new_length-old_length;*string.add(new_length as usize)=0;
    if extra<0 {reovim_del_typebuf(-extra,offset,h);}
    else if extra>0 && reovim_ins_typebuf(string.add(old_length as usize),0,offset,false,false,h)==0 {return 0;}
    let buffer=buffer_hf::type_buffer();
    ptr::copy(string,(*buffer).bytes.add(((*buffer).offset+offset) as usize),new_length as usize);1
});
export!(reovim_at_ins_compl_key,()->bool,h,{
    let buffer=buffer_hf::type_buffer();let bytes=(*buffer).bytes.add((*buffer).offset as usize);let mut key= *bytes as i32;
    if (*buffer).length>3 && key==128 && *bytes.add(1)==252 && *bytes.add(2) & 4!=0 {key=(*bytes.add(3) & 0x1f) as i32;}
    (super::complete::reovim_ctrl_x_mode_not_default(buffer_hf::completion()) && super::complete::reovim_vim_is_ctrl_x_key(key,buffer_hf::completion())) || (super::complete::reovim_compl_status_local(buffer_hf::completion()) && matches!(key,14|16))
});

unsafe fn script_file(h: &BufferHost) -> *mut c_void {
    unsafe {
        buffer_hf::script_files()
            .cast::<u8>()
            .add(*buffer_hf::current_script() as usize * SCRIPT_FILE_STRIDE)
            .cast()
    }
}
export!(reovim_closescript,()->(),h,{
    assert!(*buffer_hf::current_script()>=0);reovim_free_typebuf(h);*buffer_hf::type_buffer()= *buffer_hf::saved_typebuffers().add(*buffer_hf::current_script() as usize);
    h.close_file(script_file(h),false);*buffer_hf::current_script().cast_mut()-=1;
});
export!(reovim_close_all_scripts,()->(),h,{
    while *buffer_hf::current_script()>=0 {reovim_closescript(h);}
});
export!(reovim_open_scriptin,(name:*mut u8)->bool,h,{
    assert_eq!(*buffer_hf::current_script(),-1);*buffer_hf::current_script().cast_mut()+=1;
    let error=if CStr::from_ptr(name.cast()).to_bytes()==b"-" {h.open_stdin(buffer_hf::script_files())} else {h.open_file(buffer_hf::script_files(),name,READ_ONLY|NONBLOCKING,0)};
    if error!=0 {retired::reovim_script_stdin_error(name,error);*buffer_hf::current_script().cast_mut()-=1;return false;}
    reovim_save_typebuf(h);true
});
export!(reovim_openscript,(name:*mut u8,directly:bool)->(),h,{
    if *buffer_hf::current_script()+1==MAXIMUM_SCRIPTS {h.error(buffer_hf::nesting_error());return;}
    if (*buffer_hf::input()).check_secure() || *buffer_hf::ignore_script() {return;}
    *buffer_hf::current_script().cast_mut()+=1;h.expand_environment(name,buffer_hf::name_buffer(),NAME_CAPACITY);
    let error=h.open_file(script_file(h),buffer_hf::name_buffer(),READ_ONLY,0);
    if error!=0 {h.open_error(name,error);*buffer_hf::current_script().cast_mut()-=1;return;}
    reovim_save_typebuf(h);
    if directly {
        let mut operator=core::mem::MaybeUninit::<OperatorArguments>::uninit();let state=&*buffer_hf::state();
        let saved_mode= *crate::input::state::state_hf::mode();let saved_restart= *buffer_hf::restart_edit();let saved_operation= *crate::input::state::state_hf::finish_operation();let saved_scroll= *buffer_hf::message_scroll();
        *crate::input::state::state_hf::mode().cast_mut()=1;*buffer_hf::message_scroll()=0;*buffer_hf::restart_edit().cast_mut()=0;
        h.clear_operator(operator.as_mut_ptr());*crate::input::state::state_hf::finish_operation().cast_mut()=false;
        let old_script= *buffer_hf::current_script();
        loop {
            h.update_topline();h.normal_command(operator.as_mut_ptr(),false);reovim_vpeekc(h);
            if *buffer_hf::current_script()<old_script {break;}
        }
        *crate::input::state::state_hf::mode().cast_mut()=saved_mode;*buffer_hf::message_scroll()=saved_scroll;*buffer_hf::restart_edit().cast_mut()=saved_restart;*crate::input::state::state_hf::finish_operation().cast_mut()=saved_operation;
    }
});

export!(reovim_getcmdkeycmd,(_prompt:i32,_cookie:*mut c_void,_indent:i32,_concatenate:bool)->*mut u8,h,{
    let arrays=(*crate::input::state::state_hf::values()).array();
    let mut line=crate::garray::GArray{len:0,maxlen:0,itemsize:1,growsize:32,data:ptr::null_mut()};
    let mut character= -1;let mut modifiers=0;let mut aborted=false;*buffer_hf::no_mapping()+=1;*crate::input::state::state_hf::interrupted().cast_mut()=false;
    while character!=0 && !aborted {
        crate::garray::reovim_ga_grow(arrays,&mut line,32);
        if super::reader::reovim_vgetorpeek(false,buffer_hf::reader())==0 {h.error(buffer_hf::command_errors()[0]);aborted=true;break;}
        character=super::reader::reovim_vgetorpeek(true,buffer_hf::reader());
        if character==128 {
            character=super::reader::reovim_vgetorpeek(true,buffer_hf::reader());let third=super::reader::reovim_vgetorpeek(true,buffer_hf::reader());
            if character==252 {modifiers=third;continue;}
            character=match character {254=>128,255=>buffer_hf::paste_keys()[2],_=>-(character | (third<<8))};
        }
        if *crate::input::state::state_hf::interrupted() {aborted=true;}
        else if matches!(character,10|13) {character=0;}
        else if character==27 {aborted=true;}
        else if character==buffer_hf::command_keys()[0] {h.error(buffer_hf::command_errors()[1]);aborted=true;}
        else if character==buffer_hf::command_keys()[1] {
            for byte in b"<SNR>" {crate::garray::reovim_ga_append(arrays,&mut line,*byte);}
        } else {
            if modifiers!=0 {for byte in [128,252,modifiers as u8] {crate::garray::reovim_ga_append(arrays,&mut line,byte);}}
            if character<0 {
                for byte in [128,character.wrapping_neg() as u8,(character.wrapping_neg() as u32>>8) as u8] {crate::garray::reovim_ga_append(arrays,&mut line,byte);}
            } else {crate::garray::reovim_ga_append(arrays,&mut line,character as u8);}
        }
        modifiers=0;
    }
    *buffer_hf::no_mapping()-=1;
    if aborted {crate::garray::reovim_ga_clear(arrays,&mut line);}
    line.data
});

export!(reovim_check_simplify_modifier,(maximum:i32)->i32,h,{
    if *crate::input::state::state_hf::mode() & 128!=0 || *buffer_hf::no_reduce()>0 {return 0;}
    for offset in 0..maximum {
        if offset+3>=(*buffer_hf::type_buffer()).length {break;}
        let text=(*buffer_hf::type_buffer()).bytes.add(((*buffer_hf::type_buffer()).offset+offset) as usize);
        if *text==128 && *text.add(1)==252 {
            let mut modifier= *text.add(2) as i32;let character= *text.add(3) as i32;let merged=reovim_merge_modifiers(character,&mut modifier,h);
            if merged!=character {
                if offset==0 {*buffer_hf::original_character()=character;*buffer_hf::original_modifiers()= *text.add(2) as i32;}
                let mut encoded=[0u8;6];let length=if merged<0 {encoded[0]=128;encoded[1]=merged.wrapping_neg() as u8;encoded[2]=(merged.wrapping_neg() as u32>>8) as u8;3} else {crate::unicode::reovim_utf_char2bytes(merged,encoded.as_mut_ptr())};
                let result=if modifier==0 {reovim_put_string_in_typebuf(offset,4,encoded.as_mut_ptr(),length,h)} else {*text.add(2)=modifier as u8;reovim_put_string_in_typebuf(offset+3,1,encoded.as_mut_ptr(),length,h)};
                return if result==0 {-1} else {length};
            }
        }
    }
    0
});
export!(reovim_add_byte_to_showcmd,(byte:u8)->(),h,{
    if *buffer_hf::show_commands()==0 || *buffer_hf::message_silent()!=0 {return;}
    let state=buffer_hf::show_command_state();if !reovim_gotchars_add_byte(state,byte,h) {return;}
    (*state).bytes[(*state).length]=0;(*state).length=0;
    let mut modifiers=0;let mut character=0;let mut text=(*state).bytes.as_ptr();
    if *text==128 && *text.add(1)==252 && *text.add(2)!=0 {modifiers= *text.add(2) as i32;text=text.add(3);}
    if *text!=0 {
        let mut decoded=[0u8;6];let multibyte=crate::text_unicode::reovim_text_mb_unescape(&mut text,decoded.as_mut_ptr(),128,254,88);
        character=if !multibyte.is_null() {crate::utf8::reovim_utf_ptr2char(multibyte)} else {let byte= *text;text=text.add(1);byte as i32};
        if character<=127 {let mut remaining=modifiers;let merged=reovim_merge_modifiers(character,&mut remaining,h);if remaining==0 {modifiers=0;character=merged;}}
    }
    if modifiers!=0 {h.show_character(128);h.show_character(252);h.show_character(modifiers);}
    if character!=0 {h.show_character(character);}
    while *text!=0 {h.show_character(*text as i32);text=text.add(1);}
});
export!(reovim_map_execute_lua,(may_repeat:bool,discard:bool)->bool,h,{
    let mut buf=[0u8;32];let mut len=0usize;
    let mut character= -1;let mut aborted=false;*buffer_hf::no_mapping()+=1;*crate::input::state::state_hf::interrupted().cast_mut()=false;
    while character!=0 && !aborted {
        character=super::reader::reovim_vgetorpeek(true,buffer_hf::reader());
        if *crate::input::state::state_hf::interrupted() {aborted=true;}
        else if matches!(character,10|13) {character=0;}
        else if len<31 {buf[len]=character as u8;len+=1;}
    }
    *buffer_hf::no_mapping()-=1;
    if aborted || discard {return !aborted;}
    let reference=atoi(buf.as_ptr());if may_repeat {*buffer_hf::repeat_lua()=reference;}
    #[cfg(feature = "steel")]
    if let Some(id)=crate::script::steel_keymap_ref(reference) {
        crate::steel::call_ref_discard(id,&[]);
        return true;
    }
    let mut error=crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};h.call_lua(reference,&mut error);
    if error.kind!= -1 {h.report_lua_error(error.message);h.clear_error(&mut error);}
    true
});
export!(reovim_paste_store,(channel:u64,state:i32,text:crate::decoration::ApiString,crlf:bool)->(),h,{
    let mode= *crate::input::state::state_hf::mode();if mode & 8!=0 {return;}
    let redo= !*buffer_hf::blocked_redo();let record= *buffer_hf::recording_register()!=0 && channel & buffer_hf::internal_call_mask()==0;
    if !redo && !record {return;}
    if state!= -1 {
        let character=if state==0 {buffer_hf::paste_keys()[0]} else {buffer_hf::paste_keys()[1]};
        if redo {if state==0 && mode & 16==0 {reovim_ResetRedobuff(h);}append_char(buffer_hf::redo(),character,h);}
        if record {append_char(buffer_hf::recorded(),character,h);}return;
    }
    let mut offset=0;
    while offset<text.size {
        let start=offset;
        while offset<text.size && !matches!(*text.data.add(offset),128|0|10) && !(crlf && *text.data.add(offset)==13) {offset+=1;}
        if offset>start {if redo {append(buffer_hf::redo(),text.data.add(start),(offset-start) as isize,h);}
    if record {append(buffer_hf::recorded(),text.data.add(start),(offset-start) as isize,h);}}
        if offset<text.size {
            let mut character= *text.data.add(offset) as i32;offset+=1;
            if crlf && character==13 {if offset<text.size && *text.data.add(offset)==10 {offset+=1;}character=10;}
            if redo {append_byte(buffer_hf::redo(),character,h);}
    if record {append_byte(buffer_hf::recorded(),character,h);}
        }
    }
});
export!(reovim_paste_repeat,(count:i32)->(),h,{
    let arrays=(*crate::input::state::state_hf::values()).array();let mut line=crate::garray::GArray{len:0,maxlen:0,itemsize:1,growsize:32,data:ptr::null_mut()};
    let mut aborted=false;*buffer_hf::no_mapping()+=1;*crate::input::state::state_hf::interrupted().cast_mut()=false;
    while !aborted {
        crate::garray::reovim_ga_grow(arrays,&mut line,32);let mut byte=super::reader::reovim_vgetorpeek(true,buffer_hf::reader()) as u8;
        if byte==128 {
            byte=super::reader::reovim_vgetorpeek(true,buffer_hf::reader()) as u8;let third=super::reader::reovim_vgetorpeek(true,buffer_hf::reader()) as u8;
            let character=match byte {254=>128,255=>buffer_hf::paste_keys()[2],_=>-(byte as i32 | ((third as i32)<<8))};
            if character==buffer_hf::paste_keys()[1] {break;}
            else if character==buffer_hf::paste_keys()[2] {crate::garray::reovim_ga_append(arrays,&mut line,0);}
            else if character==128 {crate::garray::reovim_ga_append(arrays,&mut line,128);}
            else {for value in [128,byte,third] {crate::garray::reovim_ga_append(arrays,&mut line,value);}}
        } else {crate::garray::reovim_ga_append(arrays,&mut line,byte);}
        aborted= *crate::input::state::state_hf::interrupted();
    }
    *buffer_hf::no_mapping()-=1;
    let text=crate::decoration::ApiString{data:line.data,size:line.len as usize};let mut arena=crate::script::api_object::UiArena{current_block:ptr::null_mut(),position:0,size:0};
    let mut error=crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};
    for _ in 0..count {if aborted {break;}h.paste(text,&mut arena,&mut error);aborted=error.kind!= -1;}
    h.clear_error(&mut error);let options=&*(*buffer_hf::completion()).options();let memory=options.cmdline_arena_finish(&mut arena);options.cmdline_arena_free(memory);crate::garray::reovim_ga_clear(arrays,&mut line);
});
export!(reovim_inchar,(buffer:*mut u8,maximum:i32,wait:isize)->i32,h,{
    let mut length=0;let mut escape=false;let change=(*buffer_hf::type_buffer()).changed;
    if wait== -1 || wait>100 {h.flush_ui();}
    if *crate::input::state::state_hf::mode()!=8193 {for flag in buffer_hf::input_error_flags() {*flag=false;}}
    let mut read= -1;
    while *buffer_hf::current_script()>=0 && read<=0 && !*buffer_hf::ignore_script() {
        let mut byte=0u8;
        if *crate::input::state::state_hf::interrupted() || {read=h.read_file(script_file(h),&mut byte,1);read!=1} {
            reovim_closescript(h);
            if *crate::input::state::state_hf::interrupted() {escape=true;} else {return -1;}
        } else {*buffer=byte;length=1;}
    }
    if read<=0 {
        if *crate::input::state::state_hf::interrupted() {
            let mut discarded=[0u8;154];
            loop {length=h.read_input(discarded.as_mut_ptr(),MAX_MAPPING*3+3,0,0);if length==0 || (length==1 && discarded[0]==3) {break;}}
            return i32::from(escape);
        }
        if wait== -1 || wait>10 {h.flush_ui();}
        length=h.read_input(buffer,maximum/3,wait as i32,change);
    }
    if reovim_typebuf_changed(change,h) {return 0;}
    if length>0 {(*buffer_hf::type_buffer()).changed=(*buffer_hf::type_buffer()).changed.wrapping_add(1);if (*buffer_hf::type_buffer()).changed==0 {(*buffer_hf::type_buffer()).changed=1;}}
    reovim_fix_input_buffer(buffer,length,h)
});

export!(reovim_vgetc,()->i32,h,{
    if *buffer_hf::collect_allowed() && *buffer_hf::want_collect() {h.collect(false);}
    let mut character;
    if reovim_can_get_old_char(h) {
        character= *buffer_hf::old_character();*buffer_hf::old_character()= -1;*buffer_hf::modifiers().cast_mut()= *buffer_hf::old_modifiers();
        *buffer_hf::mouse_grid().cast_mut()= *buffer_hf::old_mouse_grid();*buffer_hf::mouse_row().cast_mut()= *buffer_hf::old_mouse_row();*buffer_hf::mouse_column().cast_mut()= *buffer_hf::old_mouse_column();
    } else {
        *buffer_hf::modifiers().cast_mut()=0;*buffer_hf::original_modifiers()=0;*buffer_hf::original_character()=0;
        *buffer_hf::last_recorded()-= *buffer_hf::last_get_recorded();
        loop {
            let modified= *buffer_hf::modifiers()!=0;if modified {*buffer_hf::no_mapping()+=1;*buffer_hf::allow_keys()+=1;}
            character=super::reader::reovim_vgetorpeek(true,buffer_hf::reader());
            if modified {*buffer_hf::no_mapping()-=1;*buffer_hf::allow_keys()-=1;}
            if character==128 {
                let allow= *buffer_hf::allow_keys();*buffer_hf::no_mapping()+=1;*buffer_hf::allow_keys()=0;
                let second=super::reader::reovim_vgetorpeek(true,buffer_hf::reader());character=super::reader::reovim_vgetorpeek(true,buffer_hf::reader());*buffer_hf::no_mapping()-=1;*buffer_hf::allow_keys()=allow;
                if second==252 {*buffer_hf::modifiers().cast_mut()=character;continue;}
                character=match second {254=>128,255=>buffer_hf::paste_keys()[2],_=>-(second | (character<<8))};
            }
            let length=if (0..=255).contains(&character) {crate::utf8::lead_length(character as u8)} else {1};
            if length>1 {
                let mut encoded=[0u8;7];*buffer_hf::no_mapping()+=1;encoded[0]=character as u8;
                for byte in encoded.iter_mut().take(length).skip(1) {
                    *byte=super::reader::reovim_vgetorpeek(true,buffer_hf::reader()) as u8;
                    if *byte==128 {super::reader::reovim_vgetorpeek(true,buffer_hf::reader());super::reader::reovim_vgetorpeek(true,buffer_hf::reader());}
                }
                *buffer_hf::no_mapping()-=1;character=crate::utf8::reovim_utf_ptr2char(encoded.as_ptr());
            }
            if *buffer_hf::no_mapping()==0 && *buffer_hf::key_typed() && *buffer_hf::modifiers()==buffer_hf::modifier_flags()[0] && *crate::input::state::state_hf::mode() & 128==0 && !crate::cursor::mouse::reovim_is_mouse_key(character, buffer_hf::mouse()) {
                *buffer_hf::modifiers().cast_mut()=0;let length=reovim_ins_char_typebuf(character,0,false,h);reovim_ins_char_typebuf(27,0,false,h);
                let old_length=length+3;reovim_ungetchars(old_length,h);
                if *buffer_hf::on_key_size()>=old_length as usize {*buffer_hf::on_key_size()-=old_length as usize;}
                continue;
            }
            if *buffer_hf::original_character()==0 {*buffer_hf::original_modifiers()= *buffer_hf::modifiers();*buffer_hf::original_character()=character;}
            let group=if buffer_hf::home_keys()[..2].contains(&character) {Some(buffer_hf::home_keys())} else if buffer_hf::end_keys()[..2].contains(&character) {Some(buffer_hf::end_keys())} else {None};
            if let Some(keys)=group {
                if *buffer_hf::modifiers()==buffer_hf::modifier_flags()[1] {character=keys[2];*buffer_hf::modifiers().cast_mut()=0;}
                else if *buffer_hf::modifiers()==buffer_hf::modifier_flags()[2] {character=keys[3];*buffer_hf::modifiers().cast_mut()=0;}
                else {character=keys[4];}
            } else if let Some(alias)=buffer_hf::key_aliases().iter().find(|pair|pair[0]==character) {character=alias[1];}
            break;
        }
        *buffer_hf::last_get_recorded()= *buffer_hf::last_recorded();
    }
    *buffer_hf::collect_allowed().cast_mut()=false;
    retired::reovim_on_key_append(c"".as_ptr().cast(),1);
    if h.on_key(character,*buffer_hf::on_key_bytes()) {
        if character==buffer_hf::command_keys()[0] {let command=reovim_getcmdkeycmd(0,ptr::null_mut(),0,false,h);(*buffer_hf::input()).free(command.cast());}
        else if character==(*buffer_hf::completion()).deferred_keys()[2] {reovim_map_execute_lua(false,true,h);}
        else if character==buffer_hf::paste_keys()[0] {reovim_paste_repeat(0,h);}
        character=buffer_hf::ignored_keys()[0];
    }
    retired::reovim_buffer_reset_on_key();
    if character!=buffer_hf::ignored_keys()[0] {reovim_state_no_longer_safe(c"key typed".as_ptr().cast(),buffer_hf::state());}
    character
});

export!(reovim_getchar_common,(arguments:*mut crate::value::Value,result:*mut crate::value::Value,allow_number:bool)->(),h,{
    let mut allow_number=allow_number;let previous_error= *buffer_hf::called_error();let mut error=false;let mut simplify=true;let mut cursor=0u8;
    let values=crate::input::state::state_hf::values();
    if (*arguments).kind!=0 && h.check_dictionary_argument(arguments,1)==0 {return;}
    if (*arguments).kind!=0 && (*arguments.add(1)).kind==5 {
        let dictionary=(*arguments.add(1)).data.dict;
        if allow_number {allow_number=crate::value::reovim_tv_dict_get_bool(values,dictionary,c"number".as_ptr().cast(),1)!=0;}
        else if !crate::value::reovim_tv_dict_find(values,dictionary,c"number".as_ptr().cast(),-1).is_null() {h.invalid_number_option();}
        simplify=crate::value::reovim_tv_dict_get_bool(values,dictionary,c"simplify".as_ptr().cast(),1)!=0;
        let setting=(*buffer_hf::completion()).dictionary_string(dictionary,c"cursor".as_ptr().cast(),false);
        if !setting.is_null() {
            let text=CStr::from_ptr(setting.cast()).to_bytes();
            if matches!(text,b"hide"|b"keep"|b"msg") {cursor= *setting;} else {h.invalid_cursor_option(setting);}
        }
    }
    if *buffer_hf::called_error()!=previous_error {return;}
    if cursor==b'h' {h.busy(true);}
    *buffer_hf::no_mapping()+=1;*buffer_hf::allow_keys()+=1;if !simplify {*buffer_hf::no_reduce().cast_mut()+=1;}
    let number=loop {
        if cursor==b'm' || (cursor==0 && *buffer_hf::message_position()[1]>0) {h.cursor(*buffer_hf::message_position()[0],*buffer_hf::message_position()[1]);}
        let number=if (*arguments).kind==0 || ((*arguments).kind==1 && (*arguments).data.number== -1) {
            if !reovim_char_avail(h) {
                let state=&*buffer_hf::state();h.flush_ui();super::os::reovim_input_get(ptr::null_mut(),0,-1,(*buffer_hf::type_buffer()).changed,*crate::input::state::state_hf::events(),super::reader::rh_hf::os());
                if super::os::reovim_input_available(super::reader::rh_hf::os())==0 && !state.queue_empty(*crate::input::state::state_hf::events()) {super::state::reovim_state_handle_k_event(buffer_hf::state());continue;}
            }
            reovim_safe_vgetc(h)
        } else if (*buffer_hf::input()).value_number_checked(arguments,&mut error)==1 {reovim_vpeekc_any(h)}
        else if error || reovim_vpeekc_any(h)==0 {0} else {reovim_safe_vgetc(h)};
        if !buffer_hf::ignored_keys().contains(&number) {break number;}
    };
    *buffer_hf::no_mapping()-=1;*buffer_hf::allow_keys()-=1;if !simplify {*buffer_hf::no_reduce().cast_mut()-=1;}
    if cursor==b'h' {h.busy(false);}
    for variable in buffer_hf::mouse_variables() {h.set_variable(variable,0);}
    if number!=0 && (!allow_number || number<0 || *buffer_hf::modifiers()!=0) {
        let mut bytes=[0u8;10];let mut length=0usize;
        if *buffer_hf::modifiers()!=0 {bytes[..3].copy_from_slice(&[128,252,*buffer_hf::modifiers() as u8]);length=3;}
        if number<0 {let code=number.wrapping_neg() as u32;bytes[length..length+3].copy_from_slice(&[128,code as u8,(code>>8) as u8]);length+=3;}
        else {length+=crate::unicode::reovim_utf_char2bytes(number,bytes.as_mut_ptr().add(length)) as usize;}
        let text=(*buffer_hf::input()).allocate(length+1).cast::<u8>();ptr::copy_nonoverlapping(bytes.as_ptr(),text,length+1);
        (*result).kind=2;(*result).data.string=text;
        if crate::cursor::mouse::reovim_is_mouse_key(number, buffer_hf::mouse()) {
            let mut row= *buffer_hf::mouse_row();let mut column= *buffer_hf::mouse_column();let mut grid= *buffer_hf::mouse_grid();
            if row>=0 && column>=0 {
                let window=crate::cursor::mouse::reovim_mouse_find_win_inner(&mut grid,&mut row,&mut column, buffer_hf::mouse());if window.is_null() {return;}
                let mut line=0;crate::cursor::mouse::reovim_mouse_comp_pos(window,&mut row,&mut column,&mut line, buffer_hf::mouse());
                let mut index=1i64;let mut current= *(*buffer_hf::completion()).first_window();
                while current!=window {index+=1;current= *current.cast::<u8>().add(buffer_hf::window_mouse_offsets()[0]).cast::<*mut c_void>();}
                let handle= *current.cast::<u8>().add(buffer_hf::window_mouse_offsets()[1]).cast::<i32>();
                for (variable,value) in buffer_hf::mouse_variables().into_iter().zip([index,handle as i64,line as i64,(column+1) as i64]) {h.set_variable(variable,value);}
            }
        }
    } else if !allow_number {(*result).kind=2;} else {(*result).data.number=number as i64;}
});
export!(reovim_f_getchar,(arguments:*mut crate::value::Value,result:*mut crate::value::Value,_function:super::HistoryFunctionData)->(),h,{reovim_getchar_common(arguments,result,true,h);});
export!(reovim_f_getcharstr,(arguments:*mut crate::value::Value,result:*mut crate::value::Value,_function:super::HistoryFunctionData)->(),h,{reovim_getchar_common(arguments,result,false,h);});
export!(reovim_f_getcharmod,(_arguments:*mut crate::value::Value,result:*mut crate::value::Value,_function:super::HistoryFunctionData)->(),h,{(*result).data.number= *buffer_hf::modifiers() as i64;});

pub(crate) unsafe fn ins_char_typebuf(character: i32, modifiers: i32, ignore: bool) -> i32 {
    unsafe {
        reovim_ins_char_typebuf(
            character,
            modifiers,
            ignore,
            crate::host_tables::input_buffer(),
        )
    }
}

pub(crate) unsafe fn map_execute_lua(may_repeat: bool, discard: bool) -> bool {
    unsafe { reovim_map_execute_lua(may_repeat, discard, crate::host_tables::input_buffer()) }
}

pub(crate) unsafe fn merge_modifiers(character: i32, modifiers: *mut i32) -> i32 {
    unsafe { reovim_merge_modifiers(character, modifiers, crate::host_tables::input_buffer()) }
}

pub(crate) unsafe fn open_scriptin(name: *mut u8) -> bool {
    unsafe { reovim_open_scriptin(name, crate::host_tables::input_buffer()) }
}

pub(crate) unsafe fn paste_repeat(count: i32) {
    unsafe { reovim_paste_repeat(count, crate::host_tables::input_buffer()) }
}

pub(crate) unsafe fn ungetchars(length: i32) {
    unsafe { reovim_ungetchars(length, crate::host_tables::input_buffer()) }
}

pub(crate) unsafe fn vgetc() -> i32 {
    unsafe { reovim_vgetc(crate::host_tables::input_buffer()) }
}

#[path = "getchar_retired.rs"]
pub mod retired;
