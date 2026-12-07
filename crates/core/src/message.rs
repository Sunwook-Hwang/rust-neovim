//! Message history and scrollback borrow Native state and allocator ownership.
pub mod retired;
use crate::script::api_object::ApiString;
use core::{ffi::c_void, ptr};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Chunk {
    pub text: ApiString,
    pub highlight: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Highlighted {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut Chunk,
}
#[repr(C)]
pub struct History {
    pub next: *mut History,
    pub previous: *mut History,
    pub message: Highlighted,
    pub kind: *mut u8,
    pub temporary: bool,
    pub append: bool,
}
#[repr(C)]
pub struct Scroll {
    pub next: *mut Scroll,
    pub previous: *mut Scroll,
    pub eol: i8,
    pub column: i32,
    pub highlight: i32,
    pub text: [u8; 0],
}
#[repr(C)]
pub struct SourceFrame {
    pub line: i32,
    pub name: *mut u8,
    pub kind: i32,
    pub info: *mut c_void,
}
#[repr(C)]
pub struct MessageData {
    pub source: ApiString,
    pub percent: i64,
    pub title: ApiString,
    pub status: ApiString,
    pub data: crate::script::api_object::ApiDict,
}
unsafe fn free_highlighted(message: Highlighted) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        for i in 0..message.size {
            reovim_base::allocation::ops::free((*message.items.add(i)).text.data.cast());
        }
        reovim_base::allocation::ops::free(message.items.cast());
    }
}
unsafe fn free_history(entry: *mut History) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if (*entry).next.is_null() {
            *host::last() = (*entry).previous;
        } else {
            (*(*entry).next).previous = (*entry).previous;
        }
        if (*entry).previous.is_null() {
            *host::first() = (*entry).next;
        } else {
            (*(*entry).previous).next = (*entry).next;
        }
        if entry == *host::temporary() {
            *host::temporary() = (*entry).next;
        }
        free_highlighted((*entry).message);
        reovim_base::allocation::ops::free((*entry).kind.cast());
        reovim_base::allocation::ops::free(entry.cast());
    }
}
unsafe fn clear_history(keep: i32) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        while *host::length() > keep || (keep == 0 && !(*host::first()).is_null()) {
            *host::length() -= i32::from(!(**host::first()).temporary);
            free_history(*host::first());
        }
    }
}
unsafe fn clear_temporary() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        while !(*host::temporary()).is_null() {
            let next = (**host::temporary()).next;
            if (**host::temporary()).temporary {
                free_history(*host::temporary());
            }
            *host::temporary() = next;
        }
    }
}
unsafe fn add_highlighted(message: Highlighted, temporary: bool) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if *host::clear_temporary() {
            clear_temporary();
            *host::clear_temporary() = false;
        }
        if reovim_base::editor_globals::msg_hist_off()
            || reovim_base::editor_globals::msg_silent() != 0
        {
            free_highlighted(message);
            return;
        }
        let entry =
            reovim_base::allocation::ops::malloc(core::mem::size_of::<History>()).cast::<History>();
        (*entry).message = message;
        (*entry).temporary = temporary;
        (*entry).kind = if (*host::kind()).is_null() {
            ptr::null_mut()
        } else {
            crate::allocation::reovim_xstrdup(*host::kind())
        };
        (*entry).previous = *host::last();
        (*entry).next = ptr::null_mut();
        (*entry).append = *host::append();
        if (*host::first()).is_null() {
            *host::first() = entry;
        }
        if !(*host::last()).is_null() {
            (**host::last()).next = entry;
        }
        if (*host::temporary()).is_null() {
            *host::temporary() = entry;
        }
        *host::length() += i32::from(!temporary);
        *host::last() = entry;
        *host::history_added() = true;
        clear_history(*host::maximum());
    }
}
#[inline]
fn trim_history_newlines(mut bytes: &[u8]) -> &[u8] {
    while let Some(rest) = bytes.strip_prefix(b"\n") {
        bytes = rest;
    }
    while let Some(rest) = bytes.strip_suffix(b"\n") {
        bytes = rest;
    }
    bytes
}

#[inline]
fn scroll_advance_leading_newline(scroll_clear: i32, bytes: &[u8]) -> usize {
    usize::from(scroll_clear == 3 && bytes.first() == Some(&b'\n'))
}

unsafe fn add_history(text: *const u8, len: i32, highlight: i32) {
    // SAFETY: Caller passes a valid byte buffer of length `len` (or NUL-terminated when `len < 0`).
    unsafe {
        let size = if len < 0 {
            crate::garray::string_len(text)
        } else {
            len as usize
        };
        let trimmed = trim_history_newlines(core::slice::from_raw_parts(text, size));
        if trimmed.is_empty() {
            return;
        }
        let data =
            crate::allocation::reovim_xmemdupz(trimmed.as_ptr().cast(), trimmed.len()).cast();
        let items = reovim_base::allocation::ops::realloc(
            ptr::null_mut(),
            8 * core::mem::size_of::<Chunk>(),
        )
        .cast::<Chunk>();
        items.write(Chunk {
            text: ApiString {
                data,
                size: trimmed.len(),
            },
            highlight,
        });
        add_highlighted(
            Highlighted {
                size: 1,
                capacity: 8,
                items,
            },
            false,
        );
    }
}
unsafe fn line_start(mut chunk: *mut Scroll) -> *mut Scroll {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        while !chunk.is_null() && !(*chunk).previous.is_null() && (*(*chunk).previous).eol == 0 {
            chunk = (*chunk).previous;
        }
        chunk
    }
}
unsafe fn end_line() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if !(*host::scroll_last()).is_null() {
            (**host::scroll_last()).eol = 1;
        }
    }
}
unsafe fn clear_scroll(all: bool) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let last = if all {
            host::scroll_last()
        } else {
            if (*host::scroll_last()).is_null() {
                return;
            }
            ptr::addr_of_mut!((*line_start(*host::scroll_last())).previous)
        };
        while !(*last).is_null() {
            let previous = (**last).previous;
            reovim_base::allocation::ops::free((*last).cast());
            *last = previous;
        }
    }
}
unsafe fn restart_scroll() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        *host::scroll_clear() = 2;
        if (*host::scroll_last()).is_null() || (**host::scroll_last()).eol != 0 {
            return;
        }
        let mut chunk = line_start(*host::scroll_last());
        *host::scroll_last() = (*chunk).previous;
        if !(*host::scroll_last()).is_null() {
            (**host::scroll_last()).next = ptr::null_mut();
        }
        while !chunk.is_null() {
            let next = (*chunk).next;
            reovim_base::allocation::ops::free(chunk.cast());
            chunk = next;
        }
    }
}
unsafe fn start_scroll() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if *host::scroll_clear() == 2 {
            restart_scroll();
        } else {
            end_line();
            *host::scroll_clear() = 2;
        }
    }
}
unsafe fn store_scroll(
    start: *mut *const u8,
    end: *const u8,
    highlight: i32,
    column: *mut i32,
    finish: i32,
) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if *host::scroll_clear() == 1 || *host::scroll_clear() == 3 {
            let clear_mode = *host::scroll_clear();
            clear_scroll(clear_mode == 1);
            end_line();
            if end > *start {
                let pending = core::slice::from_raw_parts(*start, end.offset_from(*start) as usize);
                let skip = scroll_advance_leading_newline(clear_mode, pending);
                if skip > 0 {
                    *start = (*start).add(skip);
                }
            }
            *host::scroll_clear() = 0;
        }
        if end > *start {
            let size = end.offset_from(*start) as usize;
            let chunk = reovim_base::allocation::ops::malloc(
                core::mem::offset_of!(Scroll, text) + size + 1,
            )
            .cast::<Scroll>();
            (*chunk).eol = finish as i8;
            (*chunk).column = *column;
            (*chunk).highlight = highlight;
            let data = ptr::addr_of_mut!((*chunk).text).cast::<u8>();
            ptr::copy_nonoverlapping(*start, data, size);
            *data.add(size) = 0;
            (*chunk).previous = *host::scroll_last();
            if !(*host::scroll_last()).is_null() {
                (**host::scroll_last()).next = chunk;
            }
            *host::scroll_last() = chunk;
            (*chunk).next = ptr::null_mut();
        } else if finish != 0 && !(*host::scroll_last()).is_null() {
            (**host::scroll_last()).eol = 1;
        }
        *start = end;
        *column = 0;
    }
}
macro_rules! export {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
 /// # Safety
 /// Native message storage and allocator lifetimes obey the original message contract.
 // SAFETY: Caller upholds the C-unwind ABI and message subsystem invariants.
 pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret {unsafe {$body}}
 };
}
export!(reovim_hl_msg_free,(message:Highlighted)->(), {free_highlighted(message)});
export!(reovim_msg_hist_add,(text:*const u8,len:i32,highlight:i32)->(), {add_history(text,len,highlight)});
export!(reovim_msg_hist_add_multihl,(message:Highlighted,temporary:bool,data:*mut c_void)->(), {let _=data;add_highlighted(message,temporary)});
export!(reovim_msg_hist_free_msg,(entry:*mut History)->(), {free_history(entry)});
export!(reovim_msg_hist_clear,(keep:i32)->(), {clear_history(keep)});
export!(reovim_msg_hist_clear_temp,()->(), {clear_temporary()});
export!(reovim_store_sb_text,(start:*mut *const u8,end:*const u8,highlight:i32,column:*mut i32,finish:i32)->(), {store_scroll(start,end,highlight,column,finish)});
export!(reovim_may_clear_sb_text,()->(), {flush_external();*host::scroll_clear()=1;*host::clear_temporary()=true;});
export!(reovim_sb_text_start_cmdline,()->(), {start_scroll()});
export!(reovim_sb_text_restart_cmdline,()->(), {restart_scroll()});
export!(reovim_sb_text_end_cmdline,()->(), {*host::scroll_clear()=3;});
export!(reovim_clear_sb_text,(all:bool)->(), {clear_scroll(all)});
export!(reovim_msg_sb_start,(chunk:*mut Scroll)->*mut Scroll, {line_start(chunk)});
export!(reovim_msg_sb_eol,()->(), {end_line()});

/// Decodes a leading `K_SPECIAL` / `KS_MODIFIER` sequence from a NUL-free byte slice.
/// Returns `(code, modifiers, offset, is_special)` where `offset` is the byte offset of
/// the final consumed byte before the trailing advance in `special_text`.
fn decode_special_prefix(bytes: &[u8]) -> (i32, i32, usize, bool) {
    let mut offset = 0usize;
    let mut code = bytes.first().copied().map_or(0, i32::from);
    let mut modifiers = 0i32;
    let mut special = false;
    if code == 128 && bytes.len() >= 3 {
        if bytes[1] == 252 {
            modifiers = i32::from(bytes[2]);
            offset = 3;
            code = bytes.get(offset).copied().map_or(0, i32::from);
        }
        if code == 128 && offset + 2 < bytes.len() {
            let a = i32::from(bytes[offset + 1]);
            let b = i32::from(bytes[offset + 2]);
            code = if a == 254 {
                128
            } else if a == 255 {
                -(255 + (88 << 8))
            } else {
                -(a + (b << 8))
            };
            offset += 2;
        }
        special = code < 0 || modifiers != 0;
    }
    (code, modifiers, offset, special)
}

#[inline]
fn needs_special_key_name(code: i32, special: bool, spaces: bool, less: bool) -> bool {
    special || code < 32 || (spaces && code == 32) || (less && code == 60)
}

unsafe fn special_text(cursor: *mut *const u8, spaces: bool, less: bool) -> *const u8 {
    // SAFETY: Caller passes a valid pointer to a NUL-terminated C-string cursor.
    unsafe {
        let unescaped = crate::text_unicode::reovim_text_mb_unescape(
            cursor,
            host::unescape_buffer(),
            128,
            254,
            88,
        );
        if !unescaped.is_null() {
            return unescaped;
        }
        let mut text = *cursor;
        let mut prefix_len = 0usize;
        while prefix_len < 6 && *text.add(prefix_len) != 0 {
            prefix_len += 1;
        }
        let (mut code, modifiers, offset, special) =
            decode_special_prefix(core::slice::from_raw_parts(text, prefix_len));
        text = text.add(offset);
        if code >= 0 && crate::utf8::lead_length(code as u8) > 1 {
            *cursor = text;
            let decoded = crate::text_unicode::reovim_text_mb_unescape(
                cursor,
                host::unescape_buffer(),
                128,
                254,
                88,
            );
            if !decoded.is_null() {
                code = crate::utf8::reovim_utf_ptr2char(decoded);
            } else {
                *cursor = text.add(1);
            }
        } else {
            *cursor = text.add(usize::from(*text != 0));
        }
        if needs_special_key_name(code, special, spaces, less) {
            return crate::keycodes::reovim_get_special_key_name(code, modifiers);
        }
        *host::special_buffer() = code as u8;
        *host::special_buffer().add(1) = 0;
        host::special_buffer()
    }
}
unsafe fn special_save(text: *const u8, spaces: bool, less: bool) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated C string.
    unsafe {
        let mut array = crate::garray::GArray {
            len: 0,
            maxlen: 0,
            itemsize: 1,
            growsize: 40,
            data: ptr::null_mut(),
        };
        let mut cursor = text;
        while *cursor != 0 {
            let part = special_text(&mut cursor, spaces, less);
            crate::garray::reovim_ga_concat(&mut array, part);
        }
        crate::garray::reovim_ga_append(&mut array, 0);
        array.data
    }
}
#[inline(always)]
fn is_plain_special_ascii(b: u8, spaces: bool, less: bool) -> bool {
    (32..128).contains(&b) && !(spaces && b == b' ') && !(less && b == b'<')
}

#[inline]
fn is_plain_special_ascii_slice(bytes: &[u8], spaces: bool, less: bool) -> bool {
    bytes
        .iter()
        .all(|&b| is_plain_special_ascii(b, spaces, less))
}

unsafe fn special_arena(
    text: *const u8,
    spaces: bool,
    less: bool,
    arena: *mut crate::allocation::Arena,
) -> *mut u8 {
    // SAFETY: Caller guarantees `text` is a valid NUL-terminated byte string and `arena` is valid.
    unsafe {
        // Fast path: plain ASCII without any special-escaped bytes -> single memcpy into arena.
        let bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
        if is_plain_special_ascii_slice(bytes, spaces, less) {
            return crate::allocation::reovim_arena_memdupz(arena, bytes.as_ptr(), bytes.len());
        }

        // Single-pass stack buffer for typical key sequences (avoids calling `special_text` twice).
        let mut stack_buf = [0u8; 256];
        let mut pos = 0usize;
        let mut cursor = text;
        let mut overflow = false;
        while *cursor != 0 {
            let b = *cursor;
            if is_plain_special_ascii(b, spaces, less) {
                if pos >= stack_buf.len() {
                    overflow = true;
                    break;
                }
                stack_buf[pos] = b;
                pos += 1;
                cursor = cursor.add(1);
            } else {
                let part = special_text(&mut cursor, spaces, less);
                let size = crate::garray::string_len(part);
                if pos + size > stack_buf.len() {
                    overflow = true;
                    break;
                }
                ptr::copy_nonoverlapping(part, stack_buf.as_mut_ptr().add(pos), size);
                pos += size;
            }
        }
        if !overflow {
            return crate::allocation::reovim_arena_memdupz(arena, stack_buf.as_ptr(), pos);
        }

        // Slow fallback for outputs > 256 bytes.
        let mut cursor = text;
        let mut length = 0;
        while *cursor != 0 {
            if is_plain_special_ascii(*cursor, spaces, less) {
                length += 1;
                cursor = cursor.add(1);
            } else {
                length += crate::garray::string_len(special_text(&mut cursor, spaces, less));
            }
        }
        let output = crate::allocation::reovim_arena_alloc(arena, length + 1, false).cast::<u8>();
        let mut position = 0;
        cursor = text;
        while *cursor != 0 {
            let b = *cursor;
            if is_plain_special_ascii(b, spaces, less) {
                *output.add(position) = b;
                position += 1;
                cursor = cursor.add(1);
            } else {
                let part = special_text(&mut cursor, spaces, less);
                let size = crate::garray::string_len(part);
                ptr::copy_nonoverlapping(part, output.add(position), size);
                position += size;
            }
        }
        *output.add(position) = 0;
        output
    }
}
/// Pure Safe Rust bounded writer for translated special-key fragments into `out`.
/// Always NUL-terminates when `out` is non-empty; returns bytes written excluding NUL.
fn copy_special_parts_into<'a>(
    out: &mut [u8],
    mut next_part: impl FnMut() -> Option<&'a [u8]>,
) -> usize {
    if out.is_empty() {
        return 0;
    }
    let mut written = 0usize;
    while let Some(part) = next_part() {
        if out.len() - written <= part.len() {
            break;
        }
        out[written..written + part.len()].copy_from_slice(part);
        written += part.len();
    }
    out[written] = 0;
    written
}

unsafe fn special_buffer(mut text: *const u8, output: *mut u8, length: usize) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if length == 0 {
            return;
        }
        let out = core::slice::from_raw_parts_mut(output, length);
        let _ = copy_special_parts_into(out, || {
            if *text == 0 {
                None
            } else {
                let part = special_text(&mut text, false, false);
                let size = crate::garray::string_len(part);
                Some(core::slice::from_raw_parts(part, size))
            }
        });
    }
}
export!(reovim_str2special,(cursor:*mut *const u8,spaces:bool,less:bool)->*const u8, {special_text(cursor,spaces,less)});
export!(reovim_str2special_save,(text:*const u8,spaces:bool,less:bool)->*mut u8, {special_save(text,spaces,less)});
export!(reovim_str2special_arena,(text:*const u8,spaces:bool,less:bool,arena:*mut crate::allocation::Arena)->*mut u8, {special_arena(text,spaces,less,arena)});
export!(reovim_str2specialbuf,(text:*const u8,output:*mut u8,length:usize)->(), {special_buffer(text,output,length)});

unsafe fn set_kind(kind: *const u8) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        flush_external();
        *host::kind() = kind;
        if !*host::append() {
            *host::redirection_column() = 0;
        }
    }
}
unsafe fn verbose_enter() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if **host::verbose_file() != 0 {
            reovim_base::editor_globals::add_msg_silent(1);
        }
        if !reovim_base::editor_globals::msg_ext_skip_verbose() {
            if *host::kind() != *host::verbose_kind() {
                *host::previous_verbose_kind() = *host::kind();
            }
            set_kind(c"verbose".as_ptr().cast());
        }
        reovim_base::editor_globals::set_msg_ext_skip_verbose(false);
    }
}
unsafe fn verbose_leave() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if **host::verbose_file() != 0 {
            reovim_base::editor_globals::add_msg_silent(-(1));
            if reovim_base::editor_globals::msg_silent() < 0 {
                reovim_base::editor_globals::set_msg_silent(0);
            }
        }
        if !(*host::previous_verbose_kind()).is_null() {
            set_kind(*host::previous_verbose_kind());
            *host::previous_verbose_kind() = ptr::null();
        }
    }
}
export!(reovim_msg_ext_set_kind,(kind:*const u8)->(), {set_kind(kind)});
export!(reovim_msg_ext_set_append,(append:bool)->(), {flush_external();*host::append()=append;});
export!(reovim_msg_ext_set_trigger,(trigger:*const u8)->(), {flush_external();*host::trigger()=trigger;});
export!(reovim_verbose_enter,()->(), {verbose_enter()});
export!(reovim_verbose_leave,()->(), {verbose_leave()});
export!(reovim_verbose_enter_scroll,()->(), {verbose_enter();if **host::verbose_file()==0 {reovim_base::editor_globals::set_msg_scroll(1);}});
export!(reovim_verbose_leave_scroll,()->(), {verbose_leave();if **host::verbose_file()==0 {*host::command_row()= *host::message_row();}});

unsafe fn puts(text: *const u8, highlight: i32, history: bool) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        deliver(text, -1, highlight, history);
    }
}
unsafe fn cluster(text: *const u8, size: i32, bounded: bool) -> i32 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        crate::grapheme::reovim_cluster_len(
            text,
            size,
            bounded,
            host::breaks(),
            *host::arabic() != 0 && *host::bidi() == 0,
        )
    }
}
pub unsafe fn translated(code: i32, byte: bool) -> *mut u8 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let buf = crate::upcalls_l4_eval::reovim_upcall_l4e_t_transchar_buf();
        let uhex = *host::display_flags() & host::uhex_mask() != 0;
        if byte && code >= 128 {
            crate::text::reovim_text_nonprint(buf, code, false, uhex);
            buf
        } else {
            crate::text::reovim_text_translate(
                code,
                buf,
                crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab(),
                crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab_init(),
                false,
                uhex,
            )
        }
    }
}
unsafe fn unicode_cells(text: *const u8) -> i32 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let widths = crate::value::mbyte::retired::reovim_width_options();
        crate::unicode::reovim_unicode_ptr2cells(
            text,
            &widths,
            crate::options::host::unicode_property(),
        )
    }
}
unsafe fn string_cells(text: *const u8) -> i32 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let widths = crate::value::mbyte::retired::reovim_width_options();
        crate::unicode::reovim_string_cells(
            text,
            usize::MAX,
            false,
            &widths,
            crate::options::host::unicode_property(),
            host::breaks(),
            *host::arabic() != 0 && *host::bidi() == 0,
        ) as i32
    }
}
unsafe fn outtrans_len(text: *const u8, mut length: i32, highlight: i32, history: bool) -> i32 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let mut result = 0;
        let mut cursor = text;
        let mut plain = text;
        let saved = *host::interrupt();
        *host::interrupt() = false;
        if history {
            add_history(cursor, length, highlight);
        }
        if reovim_base::editor_globals::msg_silent() == 0
            && length > 0
            && *host::message_row() >= *host::command_row()
            && reovim_base::editor_globals::msg_col() == 0
        {
            reovim_base::editor_globals::set_clear_cmdline(false);
            reovim_base::editor_globals::set_mode_displayed(false);
        }
        loop {
            length -= 1;
            if length < 0 || *host::interrupt() {
                break;
            }
            let size = cluster(cursor, length + 1, true);
            if size > 1 {
                let code = crate::utf8::reovim_utf_ptr2char(cursor);
                if crate::unicode::reovim_isprint(
                    code,
                    crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab(),
                ) {
                    result += unicode_cells(cursor);
                } else {
                    if cursor > plain {
                        deliver(plain, cursor.offset_from(plain), highlight, history);
                    }
                    plain = cursor.add(size as usize);
                    puts(
                        translated(code, false),
                        if highlight == 0 {
                            host::highlights()[0]
                        } else {
                            highlight
                        },
                        false,
                    );
                    let widths = crate::value::mbyte::retired::reovim_width_options();
                    result += crate::unicode::reovim_utf_char2cells(
                        code,
                        &widths,
                        crate::options::host::unicode_property(),
                    );
                }
                length -= size - 1;
                cursor = cursor.add(size as usize);
            } else {
                let part = translated(i32::from(*cursor), true);
                if *part.add(1) != 0 {
                    if cursor > plain {
                        deliver(plain, cursor.offset_from(plain), highlight, history);
                    }
                    plain = cursor.add(1);
                    puts(
                        part,
                        if highlight == 0 {
                            host::highlights()[0]
                        } else {
                            highlight
                        },
                        false,
                    );
                    result += crate::garray::string_len(part) as i32;
                } else {
                    result += 1;
                }
                cursor = cursor.add(1);
            }
        }
        if (cursor > plain || plain == text) && !*host::interrupt() {
            deliver(plain, cursor.offset_from(plain), highlight, history);
        }
        *host::interrupt() |= saved;
        result
    }
}
unsafe fn put_character(code: i32, highlight: i32) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let mut buffer = [0u8; 7];
        if code < 0 {
            let key = code.wrapping_neg();
            buffer[0] = 128;
            buffer[1] = key as u8;
            buffer[2] = (key >> 8) as u8;
        } else {
            let n = crate::unicode::reovim_utf_char2bytes(code, buffer.as_mut_ptr());
            buffer[n as usize] = 0;
        }
        puts(buffer.as_ptr(), highlight, false);
    }
}
/// Pure Safe Rust decimal `i32` formatter into a 20-byte NUL-terminated buffer.
/// Returns the starting index of the formatted string within `buffer`.
fn format_i32_cstr(number: i32, buffer: &mut [u8; 20]) -> usize {
    buffer[19] = 0;
    let mut index = 19;
    let mut value = number.unsigned_abs();
    loop {
        index -= 1;
        buffer[index] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    if number < 0 {
        index -= 1;
        buffer[index] = b'-';
    }
    index
}

unsafe fn out_number(number: i32) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let mut buffer = [0u8; 20];
        let index = format_i32_cstr(number, &mut buffer);
        puts(buffer.as_ptr().add(index), 0, false);
    }
}
#[inline]
fn should_use_space_label(at_start: bool, cur: u8, next: u8) -> bool {
    cur == b' ' && (at_start || next == 0)
}

#[inline]
fn special_part_highlight(cells: i32, cluster_len: i32, special_hl: i32) -> i32 {
    if cells > 1 && cluster_len <= 1 {
        special_hl
    } else {
        0
    }
}

unsafe fn out_special(text: *const u8, spaces: bool, maximum: i32) -> i32 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if text.is_null() {
            return 0;
        }
        let mut cursor = text;
        let mut result = 0;
        while *cursor != 0 {
            let mut part = if should_use_space_label(cursor == text, *cursor, *cursor.add(1)) {
                cursor = cursor.add(1);
                c"<Space>".as_ptr().cast()
            } else {
                special_text(&mut cursor, spaces, false)
            };
            if *part != 0 && *part.add(1) == 0 {
                part = translated(i32::from(*part), true);
            }
            let cells = string_cells(part);
            if maximum > 0 && result + cells >= maximum {
                break;
            }
            puts(
                part,
                special_part_highlight(
                    cells,
                    cluster(part, i32::MAX, false),
                    host::highlights()[0],
                ),
                false,
            );
            result += cells;
        }
        result
    }
}
unsafe fn out_long(text: *const u8, highlight: i32) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let length = crate::garray::string_len(text) as i32;
        let mut shown = length;
        let room = *host::columns() - reovim_base::editor_globals::msg_col();
        if !*host::ui_ext().add(4) && length > room && room >= 20 {
            shown = (room - 3) / 2;
            outtrans_len(text, shown, highlight, false);
            puts(c"...".as_ptr().cast(), host::highlights()[0], false);
        }
        outtrans_len(text.add((length - shown) as usize), shown, highlight, false);
    }
}
export!(reovim_msg_puts,(text:*const u8)->(), {puts(text,0,false)});
export!(reovim_msg_puts_hl,(text:*const u8,highlight:i32,history:bool)->(), {puts(text,highlight,history)});
export!(reovim_msg_puts_title,(text:*const u8)->(), {puts(text.add(usize::from(*host::ui_ext().add(4) && *text==b'\n')),host::highlights()[1],false)});
export!(reovim_msg_putchar,(code:i32)->(), {put_character(code,0)});
export!(reovim_msg_putchar_hl,(code:i32,highlight:i32)->(), {put_character(code,highlight)});
export!(reovim_msg_outnum,(number:i32)->(), {out_number(number)});
export!(reovim_msg_outtrans,(text:*const u8,highlight:i32,history:bool)->i32, {outtrans_len(text,crate::garray::string_len(text) as i32,highlight,history)});
export!(reovim_msg_outtrans_len,(text:*const u8,length:i32,highlight:i32,history:bool)->i32, {outtrans_len(text,length,highlight,history)});
export!(reovim_msg_outtrans_one,(text:*const u8,highlight:i32,history:bool)->*const u8, {let n=cluster(text,i32::MAX,false);if n>1 {outtrans_len(text,n,highlight,history);text.add(n as usize)}else {puts(translated(i32::from(*text),true),highlight,history);text.add(1)}});
export!(reovim_msg_outtrans_special,(text:*const u8,spaces:bool,maximum:i32)->i32, {out_special(text,spaces,maximum)});
export!(reovim_msg_outtrans_long,(text:*const u8,highlight:i32)->(), {out_long(text,highlight)});

fn empty_array() -> crate::script::api_object::ApiArray {
    crate::script::api_object::ApiArray {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    }
}
unsafe fn array_push(
    array: *mut crate::script::api_object::ApiArray,
    value: crate::script::api_object::ApiObject,
) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if (*array).size == (*array).capacity {
            (*array).capacity = if (*array).capacity == 0 {
                8
            } else {
                (*array).capacity * 2
            };
            (*array).items = reovim_base::allocation::ops::realloc(
                (*array).items.cast(),
                (*array).capacity * core::mem::size_of::<crate::script::api_object::ApiObject>(),
            )
            .cast();
        }
        (*array).items.add((*array).size).write(value);
        (*array).size += 1;
    }
}
fn integer(value: i64) -> crate::script::api_object::ApiObject {
    crate::script::api_object::ApiObject {
        kind: 2,
        data: crate::script::api_object::ApiData { integer: value },
    }
}
unsafe fn api_string(text: *const u8) -> ApiString {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        ApiString {
            data: text.cast_mut(),
            size: if text.is_null() {
                0
            } else {
                crate::garray::string_len(text)
            },
        }
    }
}
unsafe fn init_chunks() -> *mut crate::script::api_object::ApiArray {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let previous = *host::chunks();
        *host::chunks() = reovim_base::allocation::ops::calloc(
            1,
            core::mem::size_of::<crate::script::api_object::ApiArray>(),
        )
        .cast();
        reovim_base::editor_globals::set_msg_col(0);
        previous
    }
}
unsafe fn emit_chunk() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if (*host::chunks()).is_null() {
            init_chunks();
        }
        if *host::last_attribute() == -1 {
            return;
        }
        let mut chunk = empty_array();
        array_push(&mut chunk, integer(i64::from(*host::last_attribute())));
        *host::last_attribute() = -1;
        let ga = host::last_chunk();
        let text = ApiString {
            data: (*ga).data,
            size: (*ga).len as usize,
        };
        (*ga).data = ptr::null_mut();
        (*ga).len = 0;
        (*ga).maxlen = 0;
        array_push(
            &mut chunk,
            crate::script::api_object::ApiObject {
                kind: 4,
                data: crate::script::api_object::ApiData { string: text },
            },
        );
        array_push(&mut chunk, integer(i64::from(*host::last_highlight())));
        array_push(
            *host::chunks(),
            crate::script::api_object::ApiObject {
                kind: 5,
                data: crate::script::api_object::ApiData { array: chunk },
            },
        );
    }
}
unsafe fn flush_external() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if !*host::ui_ext().add(4) {
            *host::kind() = ptr::null();
            return;
        }
        if reovim_base::editor_globals::msg_ext_skip_flush() {
            return;
        }
        emit_chunk();
        if (**host::chunks()).size > 0 {
            let previous = init_chunks();
            retired::ui_call_msg_show(
                api_string(*host::kind()),
                *previous,
                reovim_base::editor_globals::msg_ext_overwrite(),
                *host::history_added(),
                *host::append(),
                *host::message_id(),
                api_string(*host::trigger()),
            );
            if *host::history_added() {
                retired::reovim_api_direct_api_free_array(*previous);
            } else {
                let mut message = Highlighted {
                    size: 0,
                    capacity: 0,
                    items: ptr::null_mut(),
                };
                for i in 0..(*previous).size {
                    let chunk = (*(*previous).items.add(i)).data.array.items;
                    if message.size == message.capacity {
                        message.capacity = if message.capacity == 0 {
                            8
                        } else {
                            message.capacity * 2
                        };
                        message.items = reovim_base::allocation::ops::realloc(
                            message.items.cast(),
                            message.capacity * core::mem::size_of::<Chunk>(),
                        )
                        .cast();
                    }
                    message.items.add(message.size).write(Chunk {
                        text: (*chunk.add(1)).data.string,
                        highlight: (*chunk.add(2)).data.integer as i32,
                    });
                    message.size += 1;
                    reovim_base::allocation::ops::free(chunk.cast());
                }
                reovim_base::allocation::ops::free((*previous).items.cast());
                add_highlighted(message, true);
            }
            reovim_base::allocation::ops::free(previous.cast());
            reovim_base::editor_globals::set_msg_ext_overwrite(false);
            *host::history_added() = false;
            *host::append() = false;
            *host::kind() = ptr::null();
            *host::next_id() += i64::from((*host::message_id()).data.integer == *host::next_id());
            *host::message_id() = integer(*host::next_id());
        }
    }
}
unsafe fn flush_showmode() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if *host::ui_ext().add(4) && (*host::last_attribute() != -1 || *host::showmode_clear()) {
            *host::showmode_clear() = *host::last_attribute() != -1;
            emit_chunk();
            let previous = init_chunks();
            retired::ui_call_msg_showmode(*previous);
            retired::reovim_api_direct_api_free_array(*previous);
            reovim_base::allocation::ops::free(previous.cast());
        }
    }
}
unsafe fn use_printf() -> bool {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        !reovim_base::editor_globals::embedded_mode()
            && *host::ui_count() == 0
            && !*host::ui_ext().add(4)
    }
}
unsafe fn deliver(text: *const u8, length: isize, highlight: i32, history: bool) {
    unsafe {
        debug_assert!(length < 0 || !(0..length as usize).any(|i| *text.add(i) == 0));
        redirect(text, length);
        if reovim_base::editor_globals::msg_silent() != 0 || *text == 0 {
            if *text == 0 && *host::ui_ext().add(4) {
                flush_external();
                retired::ui_call_msg_show(
                    api_string(c"empty".as_ptr().cast()),
                    empty_array(),
                    false,
                    false,
                    false,
                    integer(-1),
                    ApiString {
                        data: ptr::null_mut(),
                        size: 0,
                    },
                );
                reovim_base::editor_globals::set_cmdline_was_last_drawn(false);
            }
            return;
        }
        if history {
            add_history(text, length as i32, highlight);
        }
        let overflow =
            !*host::ui_ext().add(4) && *host::scrolled() > i32::from(*host::command_height() == 0);
        if overflow
            && !reovim_base::editor_globals::msg_scrolled_ign()
            && !(*text == b'\r' && *text.add(1) == 0)
        {
            *host::wait_return() = true;
        }
        reovim_base::editor_globals::set_msg_didany(true);
        if use_printf() {
            let column = reovim_base::editor_globals::msg_col();
            console(text, length);
            if reovim_base::editor_globals::headless_mode() {
                reovim_base::editor_globals::set_msg_col(column);
            }
        }
        if !use_printf()
            || (reovim_base::editor_globals::headless_mode()
                && !(*host::default_grid()).chars.is_null())
        {
            display(text, length as i32, highlight, false);
        }
        reovim_base::editor_globals::set_need_fileinfo(false);
    }
}
export!(reovim_msg_ext_init_chunks,()->*mut crate::script::api_object::ApiArray, {init_chunks()});
export!(reovim_msg_ext_emit_chunk,()->(), {emit_chunk()});
export!(reovim_msg_ext_ui_flush,()->(), {flush_external()});
export!(reovim_msg_ext_flush_showmode,()->(), {flush_showmode()});
export!(reovim_msg_puts_len,(text:*const u8,length:isize,highlight:i32,history:bool)->(), {deliver(text,length,highlight,history)});
export!(reovim_msg_use_printf,()->i32, {i32::from(use_printf())});

unsafe fn verbose_open() -> i32 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if (*host::verbose_stream()).is_null() && !*host::verbose_opened() {
            *host::verbose_opened() = true;
            *host::verbose_stream() =
                retired::os_fopen(*host::verbose_file(), c"a".as_ptr().cast());
            if (*host::verbose_stream()).is_null() {
                typed_error(
                    (&raw const retired::e_notopen).cast(),
                    *host::verbose_file(),
                    false,
                );
                return 0;
            }
        }
        1
    }
}
unsafe fn verbose_stop() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if !(*host::verbose_stream()).is_null() {
            retired::fclose(*host::verbose_stream());
            *host::verbose_stream() = ptr::null_mut();
        }
        *host::verbose_opened() = false;
    }
}
unsafe fn redirecting() -> bool {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        !(*host::redirect_file()).is_null()
            || **host::verbose_file() != 0
            || reovim_base::editor_globals::redir_reg() != 0
            || (reovim_base::editor_globals::redir_vname() != 0)
            || !(*host::capture()).is_null()
    }
}
unsafe fn redirect(text: *const u8, maximum: isize) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if maximum == 0 || *host::redirect_off() {
            return;
        }
        if **host::verbose_file() != 0 && (*host::verbose_stream()).is_null() {
            verbose_open();
        }
        if !redirecting() {
            return;
        }
        let mut cursor = text;
        if *cursor != b'\n' && *cursor != b'\r' {
            while *host::redirection_column() < reovim_base::editor_globals::msg_col() {
                if !(*host::capture()).is_null() {
                    crate::garray::reovim_ga_concat_len(*host::capture(), c" ".as_ptr().cast(), 1);
                }
                if reovim_base::editor_globals::redir_reg() != 0 {
                    crate::upcalls_l5_input::reovim_upcall_l5i_reg_write_contents(
                        reovim_base::editor_globals::redir_reg(),
                        c" ".as_ptr().cast(),
                        1,
                        1,
                    );
                } else if reovim_base::editor_globals::redir_vname() != 0 {
                    crate::upcalls_l4_eval::reovim_upcall_l4e_p_var_redir_str(
                        c" ".as_ptr().cast(),
                        -1,
                    );
                } else if !(*host::redirect_file()).is_null() {
                    retired::fputs(c" ".as_ptr().cast(), *host::redirect_file());
                }
                if !(*host::verbose_stream()).is_null() {
                    retired::fputs(c" ".as_ptr().cast(), *host::verbose_stream());
                }
                *host::redirection_column() += 1;
            }
        }
        let length = if maximum == -1 {
            crate::garray::string_len(cursor)
        } else {
            maximum as usize
        };
        if !(*host::capture()).is_null() {
            crate::garray::reovim_ga_concat_len(*host::capture(), text, length);
        }
        if reovim_base::editor_globals::redir_reg() != 0 {
            crate::upcalls_l5_input::reovim_upcall_l5i_reg_write_contents(
                reovim_base::editor_globals::redir_reg(),
                cursor,
                length as isize,
                1,
            );
        }
        if reovim_base::editor_globals::redir_vname() != 0 {
            crate::upcalls_l4_eval::reovim_upcall_l4e_p_var_redir_str(cursor, maximum as i32);
        }
        while *cursor != 0 && (maximum < 0 || (cursor.offset_from(text) as i32 as isize) < maximum)
        {
            if reovim_base::editor_globals::redir_reg() == 0
                && !(reovim_base::editor_globals::redir_vname() != 0)
                && (*host::capture()).is_null()
                && !(*host::redirect_file()).is_null()
            {
                retired::fputc((*cursor as i8) as i32, *host::redirect_file());
            }
            if !(*host::verbose_stream()).is_null() {
                retired::fputc((*cursor as i8) as i32, *host::verbose_stream());
            }
            if *cursor == b'\r' || *cursor == b'\n' {
                *host::redirection_column() = 0;
            } else if *cursor == b'\t' {
                *host::redirection_column() += 8 - *host::redirection_column() % 8;
            } else {
                *host::redirection_column() += 1;
            }
            cursor = cursor.add(1);
        }
        if reovim_base::editor_globals::msg_silent() != 0 {
            reovim_base::editor_globals::set_msg_col(*host::redirection_column());
        }
    }
}
unsafe fn console(text: *const u8, maximum: isize) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if (*host::print_callback()).kind != 0 {
            let mut argument = crate::value::Value {
                kind: 2,
                lock: 0,
                data: crate::value::Payload {
                    string: text.cast_mut(),
                },
            };
            let mut result = crate::value::Value {
                kind: 0,
                lock: 0,
                data: crate::value::Payload { number: 0 },
            };
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_call(
                host::print_callback(),
                1,
                &mut argument,
                &mut result,
            );
            let cleared = crate::value::control::reovim_value_clear_full(&mut result);
            debug_assert_eq!(cleared, 1);
            return;
        }
        let mut cursor = text;
        while (maximum < 0 || cursor.offset_from(text) < maximum) && *cursor != 0 {
            let length = crate::utf8::byte_length(cursor, usize::MAX);
            if !(reovim_base::editor_globals::silent_mode() && *host::verbose_level() == 0) {
                let mut buffer = [0u8; 7];
                let offset = usize::from(
                    *cursor == b'\n'
                        && !reovim_base::editor_globals::info_message()
                        && !reovim_base::editor_globals::silent_mode()
                        && !reovim_base::editor_globals::headless_mode(),
                );
                if offset != 0 {
                    buffer[0] = b'\r';
                }
                ptr::copy_nonoverlapping(cursor, buffer.as_mut_ptr().add(offset), length);
                buffer[offset + length] = 0;
                retired::fputs(
                    buffer.as_ptr(),
                    if reovim_base::editor_globals::info_message() {
                        *host::standard_out()
                    } else {
                        *host::standard_error()
                    },
                );
            }
            let code = crate::utf8::reovim_utf_ptr2char(cursor);
            let width = crate::value::mbyte::retired::reovim_width_options();
            let cells = crate::unicode::reovim_utf_char2cells(
                code,
                &width,
                crate::options::host::unicode_property(),
            );
            if *cursor == b'\r' || *cursor == b'\n' {
                reovim_base::editor_globals::set_msg_col(0);
                reovim_base::editor_globals::set_msg_didout(false);
            } else {
                reovim_base::editor_globals::set_msg_col(
                    reovim_base::editor_globals::msg_col() + (cells),
                );
                reovim_base::editor_globals::set_msg_didout(true);
            }
            cursor = cursor.add(length);
        }
    }
}
export!(reovim_verbose_open,()->i32, {verbose_open()});
export!(reovim_verbose_stop,()->(), {verbose_stop()});
export!(reovim_redirecting,()->i32, {i32::from(redirecting())});
export!(reovim_redir_write,(text:*const u8,maximum:isize)->(), {redirect(text,maximum)});
export!(reovim_msg_puts_printf,(text:*const u8,maximum:isize)->(), {console(text,maximum)});

unsafe fn grid_highlight() -> i32 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe { *(*host::default_hl()).add(retired::HLF_MSG as usize) }
}
unsafe fn position_event(row: i32, scrolled: bool) {
    unsafe {
        let g = host::message_grid();
        let window = *crate::value::window::host::current_win();
        let separator = window
            .cast::<u8>()
            .add(retired::OFF_WIN_MSGSEP)
            .cast::<u32>()
            .read();
        let mut bytes = [0u8; 32];
        let size =
            crate::upcalls_l6_grid::reovim_upcall_l6g_schar_get(bytes.as_mut_ptr(), separator);
        retired::ui_call_msg_set_pos(
            i64::from((*g).handle),
            i64::from(row),
            scrolled,
            ApiString {
                data: bytes.as_mut_ptr(),
                size,
            },
            i64::from((*g).zindex),
            (*g).comp_index as i32 as i64,
        );
        (*g).pending_comp_index_update = false;
    }
}
unsafe fn set_position(row: i32, scrolled: bool) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let g = host::message_grid();
        if !(*g).throttled {
            position_event(row, scrolled);
            *host::position_flushed() = row;
        }
        *host::position() = row;
        if !(*g).chars.is_null() {
            (*host::view()).row = -row;
        }
    }
}
unsafe fn use_grid() -> bool {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe { !(*host::default_grid()).chars.is_null() && !*host::ui_ext().add(4) }
}
unsafe fn validate_grid() {
    unsafe {
        let g = host::message_grid();
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_assign_handle(g);
        let allocate = use_grid();
        let maximum = *host::rows() - *host::command_height() as i32;
        if allocate
            && ((*g).rows != *host::rows() || (*g).cols != *host::columns() || (*g).chars.is_null())
        {
            crate::upcalls_l6_grid::reovim_upcall_l6g_grid_alloc(
                g,
                *host::rows(),
                *host::columns(),
                false,
                true,
            );
            (*g).zindex = retired::K_ZINDEX_MESSAGES;
            reovim_base::allocation::ops::free((*g).dirty_col.cast());
            (*g).dirty_col = reovim_base::allocation::ops::calloc(
                *host::rows() as usize,
                core::mem::size_of::<i32>(),
            )
            .cast();
            let position = if *host::state() & retired::MODE_ASKMORE != 0 {
                0
            } else {
                (maximum - *host::scrolled()).max(0)
            };
            (*g).throttled = false;
            set_position(position, *host::scrolled() != 0);
            crate::upcalls_l6_grid::reovim_upcall_l6g_ui_comp_put_grid(
                g,
                position,
                0,
                (*g).rows,
                (*g).cols,
                false,
                true,
            );
            crate::upcalls_l6_ui::reovim_upcall_l6u_c_grid_resize(
                i64::from((*g).handle),
                i64::from((*g).cols),
                i64::from((*g).rows),
            );
            reovim_base::editor_globals::set_msg_scrolled_at_flush(*host::scrolled());
            (*g).mouse_enabled = false;
            (*host::view()).target = g;
        } else if !allocate && !(*g).chars.is_null() {
            crate::upcalls_l6_grid::reovim_upcall_l6g_ui_comp_remove_grid(g);
            crate::upcalls_l6_grid::reovim_upcall_l6g_grid_free(g);
            reovim_base::allocation::ops::free((*g).dirty_col.cast());
            (*g).dirty_col = ptr::null_mut();
            retired::ui_call_grid_destroy(i64::from((*g).handle));
            (*g).throttled = false;
            (*host::view()).row = 0;
            (*host::view()).target = host::default_grid().cast_mut();
            reovim_base::editor_globals::set_redraw_cmdline(true);
        } else if !(*g).chars.is_null() && *host::scrolled() == 0 && *host::position() != maximum {
            let diff = *host::position() - maximum;
            set_position(maximum, false);
            if diff > 0 {
                crate::upcalls_l6_grid::reovim_upcall_l6g_grid_clear(
                    host::view(),
                    *host::rows() - diff,
                    *host::rows(),
                    0,
                    *host::columns(),
                    grid_highlight(),
                );
            }
        }
        if !(*g).chars.is_null()
            && *host::scrolled() == 0
            && *host::command_row() < *host::position()
        {
            *host::command_row() = *host::position();
        }
    }
}
unsafe fn scroll_size() -> i32 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        *host::scrolled()
            + *host::command_height() as i32
            + i32::from(*host::command_height() > 0 || *host::scrolled() > 1)
    }
}
unsafe fn throttle() -> bool {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe { use_grid() && *host::redraw_flags() & retired::K_OPT_RDB_FLAG_NOTHROTTLE == 0 }
}
unsafe fn scroll_up(may_throttle: bool, zero: bool) {
    unsafe {
        let g = host::message_grid();
        if may_throttle && throttle() {
            (*g).throttled = true;
        }
        *host::did_scroll() = true;
        if *host::position() > 0 {
            set_position(*host::position() - 1, !zero);
            if zero && !(*g).chars.is_null() {
                crate::upcalls_l6_grid::reovim_upcall_l6g_grid_clear_line(
                    g,
                    *(*g).line_offset,
                    (*g).cols,
                    false,
                );
            }
        } else {
            crate::upcalls_l6_grid::reovim_upcall_l6g_grid_del_lines(
                g,
                0,
                1,
                (*g).rows,
                0,
                (*g).cols,
            );
            ptr::copy(
                (*g).dirty_col.add(1),
                (*g).dirty_col,
                ((*g).rows - 1) as usize,
            );
            *(*g).dirty_col.add(((*g).rows - 1) as usize) = 0;
        }
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_clear(
            host::view(),
            *host::rows() - 1,
            *host::rows(),
            0,
            *host::columns(),
            grid_highlight(),
        );
    }
}
unsafe fn scroll_flush() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let g = host::message_grid();
        if (*g).throttled {
            (*g).throttled = false;
            let position_delta = *host::position_flushed() - *host::position();
            debug_assert!(position_delta >= 0);
            let delta = (*host::scrolled() - reovim_base::editor_globals::msg_scrolled_at_flush())
                .min((*g).rows);
            if position_delta > 0 {
                position_event(*host::position(), true);
            }
            let scroll =
                delta - position_delta - reovim_base::editor_globals::msg_grid_scroll_discount();
            debug_assert!(scroll >= 0);
            if scroll > 0 && *host::position() == 0 {
                crate::upcalls_l6_ui::reovim_upcall_l6u_c_grid_scroll(
                    i64::from((*g).handle),
                    0,
                    i64::from(*host::rows()),
                    0,
                    i64::from(*host::columns()),
                    i64::from(scroll),
                    0,
                );
            }
            for i in (*host::rows() - delta.max(1)).max(0)..*host::rows() {
                let row = i - *host::position();
                debug_assert!(row >= 0);
                crate::upcalls_l6_ui::reovim_upcall_l6u_line(
                    g.cast(),
                    row,
                    false,
                    0,
                    *(*g).dirty_col.add(row as usize),
                    (*g).cols,
                    grid_highlight(),
                    false,
                );
                *(*g).dirty_col.add(row as usize) = 0;
            }
        }
        reovim_base::editor_globals::set_msg_scrolled_at_flush(*host::scrolled());
        reovim_base::editor_globals::set_msg_grid_scroll_discount(0);
        *host::position_flushed() = *host::position();
    }
}
unsafe fn reset_scroll() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if *host::ui_ext().add(4) {
            return;
        }
        let g = host::message_grid();
        (*g).throttled = false;
        set_position(*host::rows() - *host::command_height() as i32, false);
        reovim_base::editor_globals::set_clear_cmdline(true);
        if !(*g).chars.is_null() {
            for i in 0..scroll_size().min((*g).rows) {
                crate::upcalls_l6_grid::reovim_upcall_l6g_grid_clear_line(
                    g,
                    *(*g).line_offset.add(i as usize),
                    (*g).cols,
                    false,
                );
            }
        }
        *host::scrolled() = 0;
        reovim_base::editor_globals::set_msg_scrolled_at_flush(0);
        reovim_base::editor_globals::set_msg_grid_scroll_discount(0);
    }
}
export!(reovim_ui_ext_msg_set_pos,(row:i32,scrolled:bool)->(), {position_event(row,scrolled)});
export!(reovim_msg_grid_set_pos,(row:i32,scrolled:bool)->(), {set_position(row,scrolled)});
export!(reovim_msg_use_grid,()->bool, {use_grid()});
export!(reovim_msg_grid_validate,()->(), {validate_grid()});
export!(reovim_msg_line_flush,()->(), {line_flush()});
export!(reovim_msg_cursor_goto,(row:i32,col:i32)->(), {cursor_goto(row,col)});
export!(reovim_msg_scrollsize,()->i32, {scroll_size()});
export!(reovim_msg_do_throttle,()->bool, {throttle()});
export!(reovim_msg_scroll_up,(may_throttle:bool,zero:bool)->(), {scroll_up(may_throttle,zero)});
export!(reovim_msg_scroll_flush,()->(), {scroll_flush()});
export!(reovim_msg_reset_scroll,()->(), {reset_scroll()});
export!(reovim_msg_ui_refresh,()->(), {let g=host::message_grid();if *host::ui_ext().add(6) && !(*g).chars.is_null() {crate::upcalls_l6_ui::reovim_upcall_l6u_c_grid_resize(i64::from((*g).handle),i64::from((*g).cols),i64::from((*g).rows));position_event(*host::position(),*host::scrolled()!=0);}});
export!(reovim_msg_ui_flush,()->(), {let g=host::message_grid();if *host::ui_ext().add(6) && !(*g).chars.is_null() && (*g).pending_comp_index_update {position_event(*host::position(),*host::scrolled()!=0);}});

unsafe fn line_flush() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if reovim_base::editor_globals::cmdmsg_rl() {
            crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_mirror(
                (*host::message_grid()).cols,
            );
        }
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_flush_if_valid_row();
    }
}
unsafe fn cursor_goto(row: i32, col: i32) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let mut row = row;
        let mut col = if reovim_base::editor_globals::cmdmsg_rl() {
            *host::columns() - 1 - col
        } else {
            col
        };
        let grid =
            crate::upcalls_l6_grid::reovim_upcall_l6g_grid_adjust(host::view(), &mut row, &mut col);
        crate::upcalls_l6_ui::reovim_upcall_l6u_grid_cursor_goto((*grid).handle, row, col);
    }
}
unsafe fn check() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if !*host::ui_ext().add(4)
            && *host::message_row() == *host::rows() - 1
            && reovim_base::editor_globals::msg_col() >= reovim_base::editor_globals::sc_col()
        {
            *host::wait_return() = true;
            reovim_base::editor_globals::set_redraw_cmdline(true);
        }
    }
}
unsafe fn display(text: *const u8, mut maximum: i32, highlight: i32, recurse: bool) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let mut cursor = text;
        let mut saved_text = text;
        let mut saved_column = reovim_base::editor_globals::msg_col();
        let attr = if highlight != 0 {
            crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_id2attr(highlight)
        } else {
            0
        };
        reovim_base::editor_globals::set_did_wait_return(false);
        if *host::ui_ext().add(4) {
            if attr != *host::last_attribute() {
                emit_chunk();
                *host::last_attribute() = attr;
                *host::last_highlight() = highlight;
            }
            let mut len = 0;
            while (maximum < 0 || len < maximum as usize) && *text.add(len) != 0 {
                len += 1;
            }
            crate::garray::concat(host::last_chunk(), text, len);
            let mut last = None;
            for i in 0..len {
                if *text.add(i) == b'\n' {
                    last = Some(i);
                }
            }
            if let Some(i) = last {
                maximum -= i as i32;
            }
            let tail = last.map_or(text, |i| text.add(i + 1));
            let width = crate::value::mbyte::retired::reovim_width_options();
            let col = crate::unicode::reovim_string_cells(
                tail,
                maximum as usize,
                maximum >= 0,
                &width,
                crate::options::host::unicode_property(),
                host::breaks(),
                *host::arabic() != 0 && *host::bidi() == 0,
            ) as i32;
            reovim_base::editor_globals::set_msg_col(
                if last.is_some() {
                    0
                } else {
                    reovim_base::editor_globals::msg_col()
                } + col,
            );
            return;
        }
        let print_attr =
            crate::upcalls_l4_display::reovim_upcall_l4d_hl_combine_attr(grid_highlight(), attr);
        validate_grid();
        reovim_base::editor_globals::set_cmdline_was_last_drawn(
            reovim_base::editor_globals::redrawing_cmdline(),
        );
        let mut pending = -1;
        loop {
            if reovim_base::editor_globals::msg_col() >= *host::columns() {
                if *host::more() != 0 && !recurse {
                    store_scroll(&mut saved_text, cursor, highlight, &mut saved_column, 1);
                }
                if *host::no_more() && reovim_base::editor_globals::lines_left() == 0 {
                    break;
                }
                reovim_base::editor_globals::set_msg_col(0);
                *host::message_row() += 1;
                reovim_base::editor_globals::set_msg_didout(false);
            }
            if *host::message_row() >= *host::rows() {
                *host::message_row() = *host::rows() - 1;
                if *host::no_more() && reovim_base::editor_globals::lines_left() == 0 {
                    break;
                }
                if !recurse {
                    if pending >= 0 {
                        line_flush();
                        pending = -1;
                    }
                    scroll_up(true, false);
                    increment_scrolled();
                    *host::wait_return() = true;
                    reovim_base::editor_globals::set_redraw_cmdline(true);
                    if *host::command_row() > 0 && !reovim_base::editor_globals::exmode_active() {
                        *host::command_row() -= 1;
                    }
                    if reovim_base::editor_globals::lines_left() > 0 {
                        reovim_base::editor_globals::set_lines_left(
                            reovim_base::editor_globals::lines_left() - 1,
                        );
                    }
                    if *host::more() != 0
                        && reovim_base::editor_globals::lines_left() == 0
                        && *host::state() != retired::MODE_HITRETURN
                        && !*host::no_more()
                        && !reovim_base::editor_globals::exmode_active()
                    {
                        if more_prompt(0) {
                            cursor = *host::confirm_buttons();
                        }
                        if *host::quit_more() {
                            return;
                        }
                    }
                }
            }
            if !((maximum < 0
                || (cursor.addr().wrapping_sub(text.addr()) as isize) < maximum as isize)
                && *cursor != 0)
            {
                break;
            }
            if *host::message_row() != pending && (*cursor >= 0x20 || *cursor == b'\t') {
                if pending >= 0 {
                    line_flush();
                }
                crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_start(
                    host::view(),
                    *host::message_row(),
                );
                pending = *host::message_row();
            }
            if *cursor >= 0x20 {
                let width = crate::value::mbyte::retired::reovim_width_options();
                let mut cells = crate::unicode::reovim_unicode_ptr2cells(
                    cursor,
                    &width,
                    crate::options::host::unicode_property(),
                );
                let len = cluster(
                    cursor,
                    if maximum >= 0 {
                        maximum - (cursor.addr().wrapping_sub(text.addr()) as isize) as i32
                    } else {
                        0
                    },
                    maximum >= 0,
                );
                if cells > 1 && reovim_base::editor_globals::msg_col() == *host::columns() - 1 {
                    let attr = *(*host::default_hl()).add(retired::HLF_AT as usize);
                    crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_puts(
                        reovim_base::editor_globals::msg_col(),
                        c">".as_ptr().cast(),
                        1,
                        attr,
                    );
                    cells = 1;
                } else {
                    crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_puts(
                        reovim_base::editor_globals::msg_col(),
                        cursor,
                        len,
                        print_attr,
                    );
                    cursor = cursor.add(len as usize);
                }
                reovim_base::editor_globals::set_msg_didout(true);
                reovim_base::editor_globals::set_msg_col(
                    reovim_base::editor_globals::msg_col() + (cells),
                );
            } else {
                let code = *cursor;
                cursor = cursor.add(1);
                match code {
                    b'\n' => {
                        reovim_base::editor_globals::set_msg_didout(false);
                        reovim_base::editor_globals::set_msg_col(0);
                        *host::message_row() += 1;
                        if *host::more() != 0 && !recurse {
                            store_scroll(&mut saved_text, cursor, highlight, &mut saved_column, 1);
                        }
                    }
                    b'\r' => reovim_base::editor_globals::set_msg_col(0),
                    8 => {
                        if reovim_base::editor_globals::msg_col() != 0 {
                            reovim_base::editor_globals::set_msg_col(
                                reovim_base::editor_globals::msg_col() - 1,
                            );
                        }
                    }
                    b'\t' => loop {
                        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_puts(
                            reovim_base::editor_globals::msg_col(),
                            c" ".as_ptr().cast(),
                            1,
                            print_attr,
                        );
                        reovim_base::editor_globals::set_msg_col(
                            reovim_base::editor_globals::msg_col() + (1),
                        );
                        if reovim_base::editor_globals::msg_col() == *host::columns()
                            || reovim_base::editor_globals::msg_col() & 7 == 0
                        {
                            break;
                        }
                    },
                    7 => crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(host::shell_bell()),
                    _ => {}
                }
            }
        }
        if pending >= 0 {
            line_flush();
        }
        cursor_goto(*host::message_row(), reovim_base::editor_globals::msg_col());
        if *host::more() != 0 && !recurse {
            store_scroll(&mut saved_text, cursor, highlight, &mut saved_column, 0);
        }
        check();
    }
}
export!(reovim_msg_puts_display,(text:*const u8,maximum:i32,highlight:i32,recurse:i32)->(), {display(text,maximum,highlight,recurse!=0)});
export!(reovim_msg_check,()->(), {check()});

unsafe fn clear_eos() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if *host::ui_ext().add(4) {
            return;
        }
        let start = if reovim_base::editor_globals::cmdmsg_rl() {
            0
        } else {
            reovim_base::editor_globals::msg_col()
        };
        let end = if reovim_base::editor_globals::cmdmsg_rl() {
            *host::columns() - reovim_base::editor_globals::msg_col()
        } else {
            *host::columns()
        };
        if !(*host::message_grid()).chars.is_null() && *host::message_row() < *host::position() {
            validate_grid();
            if *host::message_row() < *host::position() {
                *host::message_row() = *host::position();
            }
        }
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_clear(
            host::view(),
            *host::message_row(),
            *host::message_row() + 1,
            start,
            end,
            grid_highlight(),
        );
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_clear(
            host::view(),
            *host::message_row() + 1,
            *host::rows(),
            0,
            *host::columns(),
            grid_highlight(),
        );
        reovim_base::editor_globals::set_redraw_cmdline(true);
        if *host::message_row() < *host::rows() - 1 || reovim_base::editor_globals::msg_col() == 0 {
            reovim_base::editor_globals::set_clear_cmdline(false);
            reovim_base::editor_globals::set_mode_displayed(false);
            reovim_base::editor_globals::set_cmdline_was_last_drawn(false);
        }
    }
}
unsafe fn keep_message(text: *const u8, highlight: i32) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if *host::ui_ext().add(4) {
            return;
        }
        reovim_base::allocation::ops::free((*host::kept()).cast());
        *host::kept() = if !text.is_null() && reovim_base::editor_globals::msg_silent() == 0 {
            let len = crate::garray::string_len(text) + 1;
            let copy = reovim_base::allocation::ops::malloc(len).cast::<u8>();
            ptr::copy_nonoverlapping(text, copy, len);
            copy
        } else {
            ptr::null_mut()
        };
        *host::kept_more() = false;
        reovim_base::editor_globals::set_keep_msg_hl_id(highlight);
    }
}
unsafe fn display_scroll_line(row: i32, mut chunk: *mut Scroll) -> *mut Scroll {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        loop {
            *host::message_row() = row;
            reovim_base::editor_globals::set_msg_col((*chunk).column);
            display(
                ptr::addr_of!((*chunk).text).cast(),
                -1,
                (*chunk).highlight,
                true,
            );
            if (*chunk).eol != 0 || (*chunk).next.is_null() {
                break;
            }
            chunk = (*chunk).next;
        }
        (*chunk).next
    }
}
export!(reovim_msg_clr_eos_force,()->(), {clear_eos()});
export!(reovim_msg_clr_eos,()->(), {if reovim_base::editor_globals::msg_silent()==0 {clear_eos();}});
export!(reovim_msg_clr_cmdline,()->(), {*host::message_row()= *host::command_row();reovim_base::editor_globals::set_msg_col(0);clear_eos();});
export!(reovim_msg_starthere,()->(), {reovim_base::editor_globals::set_lines_left(*host::command_row());reovim_base::editor_globals::set_msg_didany(false);});
export!(reovim_msg_advance,(column:i32)->(), {if reovim_base::editor_globals::msg_silent()!=0 {reovim_base::editor_globals::set_msg_col(column);}else{let target=column.min(*host::columns()-1);loop {if reovim_base::editor_globals::msg_col()>=target {break;}put_character(32,0);}}});
export!(reovim_set_keep_msg,(text:*const u8,highlight:i32)->(), {keep_message(text,highlight)});
export!(reovim_msg_id_exists,(id:i64)->bool, {id>0 && id<*host::next_id()});
export!(reovim_disp_sb_line,(row:i32,chunk:*mut Scroll)->*mut Scroll, {display_scroll_line(row,chunk)});

unsafe fn more_message(full: bool) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let attr = *(*host::default_hl()).add(retired::HLF_M as usize);
        let attr =
            crate::upcalls_l4_display::reovim_upcall_l4d_hl_combine_attr(grid_highlight(), attr);
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_start(host::view(), *host::rows() - 1);
        let mut len = crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_puts(
            0,
            c"-- More --".as_ptr().cast(),
            -1,
            attr,
        );
        if full {
            len += crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_puts(
                len,
                c" SPACE/d/j: screen/page/line down, b/u/k: up, q: quit "
                    .as_ptr()
                    .cast(),
                -1,
                attr,
            );
        }
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_cursor_goto(len);
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_flush();
    }
}
unsafe fn pager_clear(start: i32, end: i32) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_clear(
            host::view(),
            start,
            end,
            0,
            *host::columns(),
            grid_highlight(),
        );
    }
}
unsafe fn more_prompt(typed: i32) -> bool {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let old_state = *host::state();
        let no_input = reovim_base::editor_globals::headless_mode()
            && !reovim_base::editor_globals::embedded_mode()
            && *host::ui_count() == 0;
        if no_input
            || *host::pager_entered()
            || (*host::state() == retired::MODE_HITRETURN && typed == 0)
        {
            return false;
        }
        *host::pager_entered() = true;
        let mut used = typed;
        let mut result = false;
        let mut redraw = false;
        let mut last = ptr::null_mut::<Scroll>();
        if typed == i32::from(b'G') {
            last = line_start(*host::scroll_last());
            let mut i = 0;
            while i < *host::rows() - 2 && !last.is_null() && !(*last).previous.is_null() {
                last = line_start((*last).previous);
                i += 1;
            }
        }
        *host::state() = retired::MODE_ASKMORE;
        host::set_mouse();
        if typed == 0 {
            more_message(false);
        }
        loop {
            let code = if used != 0 {
                let c = used;
                used = 0;
                c
            } else {
                crate::upcalls_l5_input::reovim_upcall_l5i_prompt_get_keystroke(
                    *host::resize_events(),
                )
            };
            let mut scroll;
            if code == 8
                || code == retired::PAGER_KEYS[0]
                || code == i32::from(b'k')
                || code == retired::PAGER_KEYS[1]
            {
                scroll = -1;
            } else if code == 13
                || code == 10
                || code == i32::from(b'j')
                || code == retired::PAGER_KEYS[2]
            {
                scroll = 1;
            } else if code == i32::from(b'u') {
                scroll = -(*host::rows() / 2);
            } else if code == i32::from(b'd') {
                scroll = *host::rows() / 2;
            } else if code == i32::from(b'b') || code == 2 || code == retired::PAGER_KEYS[3] {
                scroll = -(*host::rows() - 1);
            } else if code == 32
                || code == i32::from(b'f')
                || code == 6
                || code == retired::PAGER_KEYS[4]
                || code == retired::PAGER_KEYS[5]
            {
                scroll = *host::rows() - 1;
            } else if code == i32::from(b'g') {
                scroll = -999999;
            } else if code == i32::from(b'G') {
                scroll = 999999;
                reovim_base::editor_globals::set_lines_left(999999);
            } else if code == i32::from(b':') || code == i32::from(b'q') || code == 3 || code == 27
            {
                scroll = 0;
                if code == i32::from(b':') && *host::confirm_used() == 0 {
                    crate::upcalls_l5_input::reovim_upcall_l5i_buf_typeahead_noflush(i32::from(
                        b':',
                    ));
                    *host::command_row() = *host::rows() - 1;
                    reovim_base::editor_globals::set_skip_redraw(true);
                    *host::wait_return() = false;
                }
                if *host::confirm_used() != 0 {
                    result = true;
                } else {
                    *host::interrupt() = true;
                    *host::quit_more() = true;
                }
                reovim_base::editor_globals::set_lines_left(*host::rows() - 1);
            } else if code == retired::PAGER_KEYS[6] {
                retired::multiqueue_process_events((*host::resize_events()).cast());
                redraw = true;
                scroll = 0;
            } else {
                more_message(true);
                continue;
            }
            debug_assert!(scroll == 0 || !redraw);
            if scroll != 0 || redraw {
                if scroll < 0 || redraw {
                    let mut chunk = if last.is_null() {
                        line_start(*host::scroll_last())
                    } else if !(*last).previous.is_null() {
                        line_start((*last).previous)
                    } else {
                        ptr::null_mut()
                    };
                    let mut i = 0;
                    while i < *host::rows() - 2 && !chunk.is_null() && !(*chunk).previous.is_null()
                    {
                        chunk = line_start((*chunk).previous);
                        i += 1;
                    }
                    if !chunk.is_null() && (!(*chunk).previous.is_null() || redraw) {
                        let mut i = 0;
                        while i > scroll {
                            if chunk.is_null() || (*chunk).previous.is_null() {
                                break;
                            }
                            chunk = line_start((*chunk).previous);
                            last = if last.is_null() {
                                line_start(*host::scroll_last())
                            } else {
                                line_start((*last).previous)
                            };
                            i -= 1;
                        }
                        if scroll == -1 && !redraw {
                            crate::upcalls_l6_grid::reovim_upcall_l6g_grid_ins_lines(
                                host::message_grid(),
                                0,
                                1,
                                *host::rows(),
                                0,
                                *host::columns(),
                            );
                            pager_clear(0, 1);
                            display_scroll_line(0, chunk);
                        } else {
                            pager_clear(0, *host::rows());
                            let mut row = 0;
                            while !chunk.is_null() && row < *host::rows() - 1 {
                                chunk = display_scroll_line(row, chunk);
                                *host::scrolled() += 1;
                                row += 1;
                            }
                            redraw = false;
                        }
                        scroll = 0;
                    }
                } else {
                    if *host::command_row() >= *host::rows() && !*host::ui_ext().add(4) {
                        scroll_up(true, false);
                        *host::scrolled() += 1;
                    }
                    while scroll > 0 && !last.is_null() {
                        if throttle() && !(*host::message_grid()).throttled {
                            reovim_base::editor_globals::set_msg_scrolled_at_flush(
                                reovim_base::editor_globals::msg_scrolled_at_flush() - 1,
                            );
                            reovim_base::editor_globals::set_msg_grid_scroll_discount(
                                reovim_base::editor_globals::msg_grid_scroll_discount() + 1,
                            );
                        }
                        scroll_up(true, false);
                        increment_scrolled();
                        pager_clear(*host::rows() - 2, *host::rows() - 1);
                        last = display_scroll_line(*host::rows() - 2, last);
                        scroll -= 1;
                    }
                }
                if scroll <= 0 {
                    pager_clear(*host::rows() - 1, *host::rows());
                    more_message(false);
                    continue;
                }
                reovim_base::editor_globals::set_lines_left(scroll);
            }
            break;
        }
        pager_clear(*host::rows() - 1, *host::rows());
        reovim_base::editor_globals::set_redraw_cmdline(true);
        reovim_base::editor_globals::set_clear_cmdline(false);
        reovim_base::editor_globals::set_mode_displayed(false);
        *host::state() = old_state;
        host::set_mouse();
        if *host::quit_more() {
            *host::message_row() = *host::rows() - 1;
            reovim_base::editor_globals::set_msg_col(0);
        }
        *host::pager_entered() = false;
        result
    }
}
export!(reovim_do_more_prompt,(typed:i32)->bool, {more_prompt(typed)});
export!(reovim_msg_moremsg,(full:bool)->(), {more_message(full)});

unsafe fn start() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let mut returned = false;
        *host::message_row() = (*host::message_row()).max(*host::command_row());
        if reovim_base::editor_globals::msg_silent() == 0 {
            reovim_base::allocation::ops::free((*host::kept()).cast());
            *host::kept() = ptr::null_mut();
            reovim_base::editor_globals::set_need_fileinfo(false);
        }
        if reovim_base::editor_globals::need_highlight_changed() {
            crate::upcalls_l2::reovim_upcall_l2_highlight_changed();
        }
        if *host::need_clear()
            || (*host::command_height() == 0 && reovim_base::editor_globals::redrawing_cmdline())
        {
            *host::need_clear() = false;
            if reovim_base::editor_globals::msg_silent() == 0 {
                clear_eos();
            }
        }
        if *host::command_height() == 0 && !*host::ui_ext().add(4) && *host::scrolled() == 0 {
            validate_grid();
            scroll_up(false, true);
            *host::scrolled() += 1;
            *host::command_row() = *host::rows() - 1;
        }
        if reovim_base::editor_globals::msg_scroll() == 0
            && reovim_base::editor_globals::full_screen()
        {
            *host::message_row() = *host::command_row();
            reovim_base::editor_globals::set_msg_col(0);
        } else if (reovim_base::editor_globals::msg_didout() || *host::command_height() == 0)
            && !*host::ui_ext().add(4)
        {
            if *host::command_height() == 0
                && !reovim_base::editor_globals::msg_didout()
                && use_printf()
            {
                display(c"\n".as_ptr().cast(), 1, 0, false);
            } else {
                put_character(10, 0);
            }
            returned = true;
            *host::command_row() = *host::message_row();
        }
        if !reovim_base::editor_globals::msg_didany()
            || reovim_base::editor_globals::lines_left() < 0
        {
            reovim_base::editor_globals::set_lines_left(*host::command_row());
            reovim_base::editor_globals::set_msg_didany(false);
        }
        if reovim_base::editor_globals::msg_silent() == 0 {
            reovim_base::editor_globals::set_msg_didout(false);
        }
        if *host::ui_ext().add(4) {
            flush_external();
        }
        if !returned {
            redirect(c"\n".as_ptr().cast(), 1);
        }
    }
}
unsafe fn end() -> bool {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if !*host::exiting() && *host::wait_return() && *host::state() & host::command_mode() == 0 {
            wait_return(0);
            return false;
        }
        flush_external();
        true
    }
}
unsafe fn delay(mut milliseconds: u64, ignore: bool) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if *host::ui_ext().add(4) {
            return;
        }
        if *host::testing() {
            milliseconds = 100;
        }
        retired::reovim_message_delay_log(milliseconds);
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
        retired::os_delay(milliseconds, ignore);
    }
}
export!(reovim_msg_start,()->(), {start()});
export!(reovim_msg_end,()->bool, {end()});
export!(reovim_msg_end_prompt,()->(), {*host::wait_return()=false;reovim_base::editor_globals::set_emsg_on_display(false);*host::command_row()= *host::message_row();reovim_base::editor_globals::set_msg_col(0);if reovim_base::editor_globals::msg_silent()==0 {clear_eos();}reovim_base::editor_globals::set_lines_left(-1);});
export!(reovim_messaging,()->bool, {!(*crate::startup::globals_retired::p_lz.get().cast_const().cast::<i32>()!=0 && crate::upcalls_l5_input::reovim_upcall_l5i_buf_char_avail() && !*crate::startup::globals_retired::KeyTyped.get().cast_const().cast::<bool>()) && (*host::command_height()>0 || *host::ui_ext().add(4))});
export!(reovim_msg_delay,(milliseconds:u64,ignore:bool)->(), {delay(milliseconds,ignore)});
export!(reovim_msg_check_for_delay,(scroll:bool)->(), {if (reovim_base::editor_globals::emsg_on_display() || (scroll && reovim_base::editor_globals::msg_scroll()!=0)) && !reovim_base::editor_globals::did_wait_return() && *host::error_silent()==0 && !*host::assert_fails() && !*host::ui_ext().add(4) {delay(1006,true);reovim_base::editor_globals::set_emsg_on_display(false);if scroll {reovim_base::editor_globals::set_msg_scroll(0);}}});

unsafe fn screen_size(text: *const u8) -> i32 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let width = crate::value::mbyte::retired::reovim_width_options();
        crate::text::reovim_text_screen_size(
            text,
            i32::MAX,
            &width,
            crate::options::host::unicode_property(),
            host::breaks(),
            *host::arabic() != 0 && *host::bidi() == 0,
        )
    }
}
unsafe fn pointer_cells(text: *const u8) -> i32 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if *text >= 128 {
            unicode_cells(text)
        } else {
            i32::from(
                *crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab().add(*text as usize) & 7,
            )
        }
    }
}
unsafe fn truncate(text: *const u8, output: *mut u8, room_in: i32, capacity: i32) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let mut room = room_in - 3;
        let mut length = 0;
        if *text == 0 {
            if capacity > 0 {
                *output = 0;
            }
            return;
        }
        if room_in < 3 {
            room = 0;
        }
        let mut half = room / 2;
        let mut end = 0;
        while length < half && end < capacity {
            if *text.add(end as usize) == 0 {
                *output.add(end as usize) = 0;
                return;
            }
            let cells = pointer_cells(text.add(end as usize));
            if length + cells > half {
                break;
            }
            length += cells;
            *output.add(end as usize) = *text.add(end as usize);
            let current = text.add(end as usize);
            let mut n = if (32..127).contains(&*current) && *current.add(1) < 128 {
                1
            } else {
                cluster(current, 0, false)
            };
            loop {
                n -= 1;
                if n <= 0 {
                    break;
                }
                end += 1;
                if end == capacity {
                    break;
                }
                *output.add(end as usize) = *text.add(end as usize);
            }
            end += 1;
        }
        half = crate::garray::string_len(text) as i32;
        let mut tail = half;
        loop {
            half = half
                - crate::value::mbyte::reovim_utf_head_off(text, text.offset((half - 1) as isize))
                - 1;
            let cells = pointer_cells(text.add(half as usize));
            if length + cells > room || half == 0 {
                break;
            }
            length += cells;
            tail = half;
        }
        if tail <= end + 3 {
            if text != output.cast_const() {
                length = crate::garray::string_len(text) as i32;
                if length >= capacity {
                    length = capacity - 1;
                }
                length = length - end + 1;
                if length < 1 {
                    *output.offset((end - 1) as isize) = 0;
                } else {
                    ptr::copy(
                        text.add(end as usize),
                        output.add(end as usize),
                        length as usize,
                    );
                }
            }
        } else if end + 3 < capacity {
            ptr::copy(c"...".as_ptr().cast::<u8>(), output.add(end as usize), 3);
            length = crate::garray::string_len(text.add(tail as usize)) as i32 + 1;
            if length >= capacity - end - 3 {
                length = capacity - end - 3 - 1;
            }
            ptr::copy(
                text.add(tail as usize),
                output.add((end + 3) as usize),
                length as usize,
            );
            *output.offset((end + 3 + length - 1) as isize) = 0;
        } else {
            *output.offset((capacity - 1) as isize) = 0;
        }
    }
}
unsafe fn string_truncate(text: *const u8, force: bool) -> *mut u8 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if (reovim_base::editor_globals::msg_scroll() == 0
            && !*host::wait_return()
            && crate::options::reovim_shortmess(retired::TRUNCATE_FLAGS[0])
            && !reovim_base::editor_globals::exmode_active()
            && reovim_base::editor_globals::msg_silent() == 0
            && !*host::ui_ext().add(4))
            || force
        {
            let mut len = screen_size(text);
            let room = if *host::scrolled() != 0 {
                (*host::rows() - *host::message_row()) * *host::columns() - 1
            } else {
                (*host::rows() - *host::message_row() - 1) * *host::columns()
                    + reovim_base::editor_globals::sc_col()
                    - 1
            };
            if len > room && room > 0 {
                len = (room + 2) * 18;
                let buffer = reovim_base::allocation::ops::malloc(len as usize).cast::<u8>();
                truncate(text, buffer, room, len);
                return buffer;
            }
        }
        ptr::null_mut()
    }
}
/// Computes the leading truncation offset in `buf` when `total_cells > room`,
/// writes `b'<'` at that offset, and returns the offset.
fn truncate_prefix_offset(
    buf: &mut [u8],
    room: i32,
    mut size: i32,
    cells_at: impl Fn(&[u8]) -> i32,
    cluster_at: impl Fn(&[u8]) -> usize,
) -> usize {
    if size <= room || buf.is_empty() {
        return 0;
    }
    let mut n = 0usize;
    while size >= room && n < buf.len() {
        size -= cells_at(&buf[n..]);
        n += cluster_at(&buf[n..]).max(1);
    }
    let offset = n.saturating_sub(1).min(buf.len() - 1);
    buf[offset] = b'<';
    offset
}

unsafe fn may_truncate(force: bool, mut text: *mut u8) -> *mut u8 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if *host::ui_ext().add(4) {
            return text;
        }
        let room = (*host::rows() - *host::command_row() - 1) * *host::columns()
            + reovim_base::editor_globals::sc_col()
            - 1;
        let len = crate::garray::string_len(text);
        if room > 0
            && (force
                || (crate::options::reovim_shortmess(retired::TRUNCATE_FLAGS[1])
                    && !reovim_base::editor_globals::exmode_active()))
            && len as i32 - room > 0
        {
            let size = screen_size(text);
            if size <= room {
                return text;
            }
            let buf = core::slice::from_raw_parts_mut(text, len);
            let offset = truncate_prefix_offset(
                buf,
                room,
                size,
                |s| unicode_cells(s.as_ptr()),
                |s| cluster(s.as_ptr(), 0, false) as usize,
            );
            text = text.add(offset);
        }
        text
    }
}
unsafe fn multiline(
    text: ApiString,
    highlight: i32,
    interrupt: bool,
    history: bool,
    clear: *mut bool,
) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let mut cursor = text.data.cast_const();
        let mut chunk = cursor;
        while cursor.offset_from(text.data) < text.size as isize {
            if interrupt && *host::interrupt() {
                return;
            }
            if matches!(*cursor, b'\n' | b'\t' | b'\r' | 7) {
                outtrans_len(chunk, cursor.offset_from(chunk) as i32, highlight, history);
                if *cursor != b'\t' && *clear {
                    if reovim_base::editor_globals::msg_silent() == 0 {
                        clear_eos();
                    }
                    *clear = false;
                }
                if *cursor == 7 {
                    crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(host::shell_bell());
                } else {
                    put_character(i32::from(*cursor), highlight);
                }
                chunk = cursor.add(1);
            }
            cursor = cursor.add(1);
        }
        if *chunk != 0 || chunk == text.data {
            outtrans_len(
                chunk,
                (text.size as isize - chunk.offset_from(text.data)) as i32,
                highlight,
                history,
            );
        }
    }
}
unsafe fn message(mut text: *const u8, highlight: i32, keep: bool, multiple: bool) -> bool {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if keep && multiple {
            std::process::abort();
        }
        if !reovim_base::editor_globals::emsg_on_display() && filtered(text) {
            return true;
        }
        if highlight == 0 {
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(retired::VV_STATUSMSG, text, -1);
        }
        if *host::message_entered() >= 3 {
            return true;
        }
        *host::message_entered() += 1;
        if *host::multihl() == 0 {
            let changed = text != (*host::kept()).cast_const()
                || (*text != b'<'
                    && !(*host::last()).is_null()
                    && core::ffi::CStr::from_ptr(text.cast())
                        != core::ffi::CStr::from_ptr(
                            (*(*(*host::last())).message.items).text.data.cast(),
                        ));
            if changed {
                add_history(text, -1, highlight);
            }
        }
        if *host::multihl() == 0 {
            start();
        }
        let buffer = string_truncate(text, false);
        if !buffer.is_null() {
            text = buffer;
        }
        let mut clear = true;
        if multiple {
            multiline(
                ApiString {
                    data: text.cast_mut(),
                    size: crate::garray::string_len(text),
                },
                highlight,
                false,
                false,
                &mut clear,
            );
        } else {
            outtrans_len(
                text,
                crate::garray::string_len(text) as i32,
                highlight,
                false,
            );
        }
        if clear && reovim_base::editor_globals::msg_silent() == 0 {
            clear_eos();
        }
        let result = if *host::multihl() == 0 { end() } else { true };
        if keep
            && result
            && screen_size(text)
                < (*host::rows() - *host::command_row() - 1) * *host::columns()
                    + reovim_base::editor_globals::sc_col()
        {
            keep_message(text, 0);
        }
        reovim_base::editor_globals::set_need_fileinfo(false);
        reovim_base::allocation::ops::free(buffer.cast());
        *host::message_entered() -= 1;
        result
    }
}
export!(reovim_trunc_string,(text:*const u8,output:*mut u8,room:i32,capacity:i32)->(), {truncate(text,output,room,capacity)});
export!(reovim_msg_strtrunc,(text:*const u8,force:i32)->*mut u8, {string_truncate(text,force!=0)});
export!(reovim_msg_may_trunc,(force:bool,text:*mut u8)->*mut u8, {may_truncate(force,text)});
export!(reovim_msg_multiline,(text:ApiString,highlight:i32,interrupt:bool,history:bool,clear:*mut bool)->(), {multiline(text,highlight,interrupt,history,clear)});
export!(reovim_msg_keep,(text:*const u8,highlight:i32,keep:bool,multiple:bool)->bool, {message(text,highlight,keep,multiple)});
export!(reovim_msg,(text:*const u8,highlight:i32)->bool, {message(text,highlight,false,false)});
export!(reovim_verb_msg,(text:*const u8)->i32, {verbose_enter();let result=message(text,0,false,false);verbose_leave();i32::from(result)});
export!(reovim_msg_trunc,(text:*mut u8,force:bool,highlight:i32)->*mut u8, {add_history(text,-1,highlight);let text=may_truncate(force,text);reovim_base::editor_globals::set_msg_hist_off(true);let ok=message(text,highlight,false,false);reovim_base::editor_globals::set_msg_hist_off(false);if ok{text}else{ptr::null_mut()}});

unsafe fn reset_source() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        reovim_base::allocation::ops::free((*host::last_source()).cast());
        *host::last_source() = ptr::null_mut();
        *host::last_source_line() = 0;
    }
}
unsafe fn hit_return(newline: bool) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let saved = *host::more();
        if !newline {
            *host::more() = 0;
        }
        if reovim_base::editor_globals::msg_didout() {
            put_character(10, 0);
        }
        *host::more() = 0;
        if *host::interrupt() {
            puts(c"Interrupt: ".as_ptr().cast(), 0, false);
        }
        puts(
            c"Press ENTER or type command to continue".as_ptr().cast(),
            retired::HLF_R,
            false,
        );
        if !use_printf() && reovim_base::editor_globals::msg_silent() == 0 {
            clear_eos();
        }
        *host::more() = saved;
    }
}
unsafe fn wait_return(redraw: i32) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if redraw == 1 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(retired::REDRAW_KINDS[1]);
        }
        if *host::ui_ext().add(4) {
            crate::upcalls_l5_input::reovim_upcall_l5i_prompt_for_input(
                c"Press any key to continue".as_ptr().cast_mut().cast(),
                retired::HLF_M,
                true,
                ptr::null_mut(),
            );
            return;
        }
        if reovim_base::editor_globals::msg_silent() != 0
            || (reovim_base::editor_globals::headless_mode() && *host::ui_count() == 0)
        {
            return;
        }
        if reovim_base::editor_globals::vgetc_busy() > 0 {
            return;
        }
        *host::wait_return() = true;
        if *crate::startup::globals_retired::no_wait_return
            .get()
            .cast::<i32>()
            != 0
        {
            if !reovim_base::editor_globals::exmode_active() {
                *host::command_row() = *host::message_row();
            }
            return;
        }
        *host::redirect_off() = true;
        let old_state = *host::state();
        let mut code;
        if *host::quit_more() {
            code = 13;
            *host::quit_more() = false;
            *host::interrupt() = false;
        } else if reovim_base::editor_globals::exmode_active() {
            puts(c" ".as_ptr().cast(), 0, false);
            code = 13;
            *host::interrupt() = false;
        } else if !crate::upcalls_l5_input::reovim_upcall_l5i_buf_stuff_empty() {
            code = 13;
        } else {
            *host::state() = retired::MODE_HITRETURN;
            host::set_mouse();
            *host::command_row() = *host::message_row();
            if reovim_base::editor_globals::need_check_timestamps() {
                crate::upcalls_l2::reovim_upcall_l2_check_timestamps(0);
            }
            if *host::command_height() == 0 && !*host::ui_ext().add(4) && *host::scrolled() == 0 {
                validate_grid();
                scroll_up(false, true);
                *host::scrolled() += 1;
                *host::command_row() = *host::rows() - 1;
            }
            if *host::message_flags() & retired::K_OPT_MOPT_FLAG_HIT_ENTER != 0 {
                hit_return(true);
                loop {
                    let interrupted = *host::interrupt();
                    *crate::startup::globals_retired::no_mapping
                        .get()
                        .cast::<i32>() += 1;
                    *crate::startup::globals_retired::allow_keys
                        .get()
                        .cast::<i32>() += 1;
                    let saved_recording = reovim_base::editor_globals::reg_recording();
                    let saved_output = *crate::startup::globals_retired::scriptout
                        .get()
                        .cast_const()
                        .cast::<*mut c_void>();
                    reovim_base::editor_globals::set_reg_recording(0);
                    *crate::startup::globals_retired::scriptout
                        .get()
                        .cast_const()
                        .cast::<*mut c_void>()
                        .cast_mut() = ptr::null_mut();
                    code = crate::upcalls_l5_input::reovim_upcall_l5i_buf_safe_vgetc();
                    if interrupted && reovim_base::editor_globals::global_busy() == 0 {
                        *host::interrupt() = false;
                    }
                    *crate::startup::globals_retired::no_mapping
                        .get()
                        .cast::<i32>() -= 1;
                    *crate::startup::globals_retired::allow_keys
                        .get()
                        .cast::<i32>() -= 1;
                    reovim_base::editor_globals::set_reg_recording(saved_recording);
                    *crate::startup::globals_retired::scriptout
                        .get()
                        .cast_const()
                        .cast::<*mut c_void>()
                        .cast_mut() = saved_output;
                    if *host::more() != 0 {
                        if matches!(code, 98 | 2 | 107 | 117 | 103)
                            || code == retired::PAGER_KEYS[1]
                            || code == retired::PAGER_KEYS[3]
                        {
                            if *host::scrolled() > *host::rows() {
                                more_prompt(code);
                            } else {
                                reovim_base::editor_globals::set_msg_didout(false);
                                code = host::ignored_keys()[0];
                                reovim_base::editor_globals::set_msg_col(0);
                            }
                            if *host::quit_more() {
                                code = 13;
                                *host::quit_more() = false;
                                *host::interrupt() = false;
                            } else if code != host::ignored_keys()[0] {
                                code = host::ignored_keys()[0];
                                hit_return(false);
                            }
                        } else if *host::scrolled() > *host::rows() - 2
                            && (matches!(code, 106 | 100 | 102 | 6)
                                || code == retired::PAGER_KEYS[2]
                                || code == retired::PAGER_KEYS[4])
                        {
                            code = host::ignored_keys()[0];
                        }
                    }
                    if !((interrupted && code == 3) || host::ignored_keys().contains(&code)) {
                        break;
                    }
                }
                crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck();
                if retired::CLICK_KEYS.contains(&code) {
                    host::mouse_position();
                } else if !matches!(code, 13 | 10 | 32 | 3 | 113) {
                    crate::upcalls_l5_input::reovim_upcall_l5i_buf_ins_char_typebuf(
                        reovim_base::editor_globals::vgetc_char(),
                        reovim_base::editor_globals::vgetc_mod_mask(),
                        true,
                    );
                    reovim_base::editor_globals::set_do_redraw(true);
                }
            } else {
                code = 13;
                crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_sleep(
                    i64::from(*host::message_wait()),
                    true,
                );
            }
        }
        *host::redirect_off() = false;
        if matches!(code, 58 | 63 | 47) {
            if !reovim_base::editor_globals::exmode_active() {
                *host::command_row() = *host::message_row();
            }
            reovim_base::editor_globals::set_skip_redraw(true);
            reovim_base::editor_globals::set_do_redraw(false);
        }
        let temporary_state = *host::state();
        *host::state() = old_state;
        host::set_mouse();
        check();
        *host::wait_return() = false;
        reovim_base::editor_globals::set_did_wait_return(true);
        reovim_base::editor_globals::set_emsg_on_display(false);
        reovim_base::editor_globals::set_lines_left(-1);
        reset_source();
        if !(*host::kept()).is_null()
            && screen_size(*host::kept())
                >= (*host::rows() - *host::command_row() - 1) * *host::columns()
                    + reovim_base::editor_globals::sc_col()
        {
            reovim_base::allocation::ops::free((*host::kept()).cast());
            *host::kept() = ptr::null_mut();
        }
        if temporary_state == retired::MODE_SETWSIZE {
            crate::upcalls_l6_ui::reovim_upcall_l6u_refresh();
        } else if !reovim_base::editor_globals::skip_redraw()
            && (redraw == 1 || (*host::scrolled() != 0 && redraw != -1))
        {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(
                *crate::value::window::host::current_win(),
                retired::REDRAW_KINDS[0],
            );
        }
    }
}
export!(reovim_reset_last_sourcing,()->(), {reset_source()});
export!(reovim_hit_return_msg,(newline:bool)->(), {hit_return(newline)});
export!(reovim_wait_return,(redraw:i32)->(), {wait_return(redraw)});

unsafe fn source_frame() -> *const SourceFrame {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let stack = &*host::source_stack();
        stack
            .data
            .cast::<SourceFrame>()
            .add((stack.len - 1) as usize)
    }
}
unsafe fn other_source() -> bool {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let stack = &*host::source_stack();
        if !stack.data.is_null() && stack.len > 0 {
            let name = (*source_frame()).name;
            if !name.is_null() {
                return (*host::last_source()).is_null()
                    || core::ffi::CStr::from_ptr(name.cast())
                        != core::ffi::CStr::from_ptr((*host::last_source()).cast());
            }
        }
        false
    }
}
unsafe fn error_source() -> *mut u8 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let stack = &*host::source_stack();
        if !stack.data.is_null()
            && stack.len > 0
            && !(*source_frame()).name.is_null()
            && other_source()
        {
            let owned = retired::estack_sfile(0);
            let name = if owned.is_null() {
                (*source_frame()).name
            } else {
                owned
            };
            let name_bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
            let capacity = name_bytes.len() + b"Error in :".len() + 1;
            let buffer = reovim_base::allocation::ops::malloc(capacity).cast::<u8>();
            let out = core::slice::from_raw_parts_mut(buffer, capacity);
            let _ = format_error_in_name(name_bytes, out);
            reovim_base::allocation::ops::free(owned.cast());
            return buffer;
        }
        ptr::null_mut()
    }
}
unsafe fn error_line() -> *mut u8 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if !(*source_frame()).name.is_null()
            && (other_source() || (*source_frame()).line != *host::last_source_line())
            && (*source_frame()).line != 0
        {
            let capacity = 32usize;
            let buffer = reovim_base::allocation::ops::malloc(capacity).cast::<u8>();
            let out = core::slice::from_raw_parts_mut(buffer, capacity);
            let _ = format_error_line_num((*source_frame()).line, out);
            return buffer;
        }
        ptr::null_mut()
    }
}
unsafe fn source(highlight: i32) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if *host::source_recursive() {
            return;
        }
        *host::source_recursive() = true;
        *crate::startup::globals_retired::no_wait_return
            .get()
            .cast::<i32>() += 1;
        let text = error_source();
        if !text.is_null() {
            reovim_base::editor_globals::set_msg_scroll(1);
            message(text, highlight, false, false);
            reovim_base::allocation::ops::free(text.cast());
        }
        let text = error_line();
        if !text.is_null() {
            message(text, retired::HLF_N, false, false);
            reovim_base::allocation::ops::free(text.cast());
            *host::last_source_line() = (*source_frame()).line;
        }
        if (*source_frame()).name.is_null() || other_source() {
            reovim_base::allocation::ops::free((*host::last_source()).cast());
            *host::last_source() = ptr::null_mut();
            let name = (*source_frame()).name;
            if !name.is_null() {
                *host::last_source() = crate::allocation::reovim_xstrdup(name);
                if !redirecting() {
                    put_character(10, highlight);
                }
            }
        }
        *crate::startup::globals_retired::no_wait_return
            .get()
            .cast::<i32>() -= 1;
        *host::source_recursive() = false;
    }
}
export!(reovim_other_sourcing_name,()->bool, {other_source()});
export!(reovim_get_emsg_source,()->*mut u8, {error_source()});
export!(reovim_get_emsg_lnum,()->*mut u8, {error_line()});
export!(reovim_msg_source,(highlight:i32)->(), {source(highlight)});

unsafe fn error_not_now() -> bool {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let debug = *host::debug_option();
        (reovim_base::editor_globals::emsg_off() > 0
            && crate::text_unicode::entry_vim_strchr(debug, 109).is_null()
            && crate::text_unicode::entry_vim_strchr(debug, 116).is_null())
            || reovim_base::editor_globals::emsg_skip() > 0
    }
}
unsafe fn error(text: *const u8, kind: *const u8, highlight: i32, multiple: bool) -> bool {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if error_not_now() {
            return true;
        }
        reovim_base::editor_globals::add_called_emsg(1);
        let severe = reovim_base::editor_globals::emsg_severe() != 0;
        reovim_base::editor_globals::set_emsg_severe(0);
        if reovim_base::editor_globals::emsg_off() == 0
            || !crate::text_unicode::entry_vim_strchr(*host::debug_option(), 116).is_null()
        {
            let mut ignore = false;
            if crate::upcalls_l4_eval::reovim_upcall_l4e_cause_errthrow(
                text,
                multiple,
                *host::multihl() > 1,
                severe,
                &raw mut ignore,
            ) {
                if !ignore {
                    *host::did_error() += 1;
                }
                return true;
            }
            if *host::assert_fails() && (*host::assert_message()).is_null() {
                *host::assert_message() = crate::allocation::reovim_xstrdup(text);
                reovim_base::editor_globals::set_emsg_assert_fails_lnum(i64::from(
                    (*source_frame()).line,
                ));
                reovim_base::allocation::ops::free((*host::assert_context()).cast());
                let name = (*source_frame()).name;
                *host::assert_context() = crate::allocation::reovim_xstrdup(if name.is_null() {
                    c"".as_ptr().cast()
                } else {
                    name
                });
            }
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(retired::VV_ERRMSG, text, -1);
            if *host::error_silent() != 0 {
                if !reovim_base::editor_globals::emsg_noredir() {
                    start();
                    let p = error_source();
                    if !p.is_null() {
                        let len = crate::garray::string_len(p);
                        *p.add(len) = 10;
                        redirect(p, (len + 1) as isize);
                        reovim_base::allocation::ops::free(p.cast());
                    }
                    let p = error_line();
                    if !p.is_null() {
                        let len = crate::garray::string_len(p);
                        *p.add(len) = 10;
                        redirect(p, (len + 1) as isize);
                        reovim_base::allocation::ops::free(p.cast());
                    }
                    redirect(text, crate::garray::string_len(text) as isize);
                }
                retired::reovim_message_error_log(
                    true,
                    text,
                    (*source_frame()).name,
                    (*source_frame()).line,
                );
                return true;
            }
            retired::reovim_message_error_log(
                false,
                text,
                (*source_frame()).name,
                (*source_frame()).line,
            );
            reovim_base::editor_globals::set_ex_exitval(1);
            reovim_base::editor_globals::set_msg_silent(0);
            reovim_base::editor_globals::set_cmd_silent(false);
            if reovim_base::editor_globals::global_busy() != 0 {
                reovim_base::editor_globals::set_global_busy(
                    reovim_base::editor_globals::global_busy() + 1,
                );
            }
            if *host::error_bell() != 0 {
                crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
            } else {
                crate::upcalls_l5_input::reovim_upcall_l5i_buf_flush_buffers(
                    retired::FLUSH_MINIMAL,
                );
            }
            *host::did_error() += 1;
        }
        reovim_base::editor_globals::set_emsg_on_display(true);
        if *host::scrolled() != 0 {
            *host::wait_return() = true;
        }
        set_kind(kind);
        reovim_base::editor_globals::set_msg_scroll(1);
        let saved = reovim_base::editor_globals::msg_ext_skip_flush();
        reovim_base::editor_globals::set_msg_ext_skip_flush(true);
        source(highlight);
        *host::nowait() = false;
        let result = message(text, highlight, false, multiple);
        reovim_base::editor_globals::set_msg_ext_skip_flush(saved);
        result
    }
}
unsafe fn internal_message(text: *const u8) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if error_not_now() {
            return;
        }
        error(
            text,
            c"emsg".as_ptr().cast(),
            host::error_highlight(),
            false,
        );
        if retired::ABORT_INTERNAL {
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(retired::VV_ERRMSG, text, -1);
            put_character(10, 0);
            crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
            std::process::abort();
        }
    }
}
export!(reovim_emsg_not_now,()->i32, {i32::from(error_not_now())});
export!(reovim_emsg_multiline,(text:*const u8,kind:*const u8,highlight:i32,multiple:bool)->bool, {error(text,kind,highlight,multiple)});
export!(reovim_emsg,(text:*const u8)->bool, {error(text,c"emsg".as_ptr().cast(),host::error_highlight(),false)});
export!(reovim_iemsg,(text:*const u8)->(), {internal_message(text)});
export!(reovim_msg_semsg_event,(args:*mut *mut c_void)->(), {let text=(*args).cast::<u8>();error(text,c"emsg".as_ptr().cast(),host::error_highlight(),false);reovim_base::allocation::ops::free(text.cast());});
export!(reovim_msg_semsg_multiline_event,(args:*mut *mut c_void)->(), {let text=(*args).cast::<u8>();error(text,c"emsg".as_ptr().cast(),host::error_highlight(),true);reovim_base::allocation::ops::free(text.cast());});

unsafe fn filtered(text: *const u8) -> bool {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if (*host::filter_match()).prog.is_null() {
            return false;
        }
        let matched = crate::upcalls_l3::reovim_upcall_l3_vim_regexec_string(
            host::filter_match(),
            text,
            0,
            false,
        );
        if *host::filter_force() {
            matched
        } else {
            !matched
        }
    }
}
unsafe fn increment_scrolled() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if *crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_str(retired::VV_SCROLLSTART) == 0 {
            let mut text = (*source_frame()).name;
            let mut owned = ptr::null_mut::<u8>();
            let length;
            if text.is_null() {
                text = c"Unknown".as_ptr().cast::<u8>().cast_mut();
                length = crate::garray::string_len(text);
            } else {
                let capacity = crate::garray::string_len(text) + 40;
                owned = reovim_base::allocation::ops::malloc(capacity).cast();
                let format = c"%s line %lld".as_ptr().cast();
                let mut args = [
                    crate::value::Value {
                        kind: 2,
                        lock: 0,
                        data: crate::value::Payload { string: text },
                    },
                    crate::value::Value {
                        kind: 1,
                        lock: 0,
                        data: crate::value::Payload {
                            number: i64::from((*source_frame()).line),
                        },
                    },
                    crate::value::Value {
                        kind: 0,
                        lock: 0,
                        data: crate::value::Payload { number: 0 },
                    },
                ];
                let written = crate::format::output::reovim_vsnprintf_typval(
                    owned,
                    capacity,
                    format,
                    ptr::null_mut(),
                    args.as_mut_ptr(),
                );
                length = if written < 0 {
                    *owned = 0;
                    0
                } else {
                    (written as usize).min(capacity - 1)
                };
                text = owned;
            }
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(
                retired::VV_SCROLLSTART,
                text,
                length as isize,
            );
            reovim_base::allocation::ops::free(owned.cast());
        }
        *host::scrolled() += 1;
        crate::upcalls_l6_screen::reovim_upcall_l6s_set_must_redraw(retired::REDRAW_KINDS[0]);
    }
}
export!(reovim_message_filtered,(text:*const u8)->bool, {filtered(text)});
export!(reovim_inc_msg_scrolled,()->(), {increment_scrolled()});

unsafe fn copied_string(text: ApiString) -> ApiString {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if text.data.is_null() {
            return ApiString {
                data: ptr::null_mut(),
                size: 0,
            };
        }
        let data = reovim_base::allocation::ops::malloc(text.size + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text.data, data, text.size);
        *data.add(text.size) = 0;
        ApiString {
            data,
            size: text.size,
        }
    }
}
unsafe fn highlighted_push(message: *mut Highlighted, chunk: Chunk) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if (*message).size == (*message).capacity {
            (*message).capacity = if (*message).capacity == 0 {
                8
            } else {
                (*message).capacity * 2
            };
            (*message).items = reovim_base::allocation::ops::realloc(
                (*message).items.cast(),
                (*message).capacity * core::mem::size_of::<Chunk>(),
            )
            .cast();
        }
        (*message).items.add((*message).size).write(chunk);
        (*message).size += 1;
    }
}
unsafe fn equals(text: *const u8, wanted: &core::ffi::CStr) -> bool {
    // SAFETY: Caller guarantees pointer is a valid NUL-terminated C string.
    unsafe { !text.is_null() && core::ffi::CStr::from_ptr(text.cast()) == wanted }
}
unsafe fn progress_format(message: Highlighted, data: *mut MessageData) -> Highlighted {
    unsafe {
        let mut updated = Highlighted {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        if (*data).title.size != 0 {
            let status = (*data).status.data;
            let name = if equals(status, c"success") {
                Some(c"OkMsg")
            } else if equals(status, c"failed") {
                Some(c"ErrorMsg")
            } else if equals(status, c"running") {
                Some(c"MoreMsg")
            } else if equals(status, c"cancel") {
                Some(c"WarningMsg")
            } else {
                None
            };
            let highlight = name.map_or(0, |name| {
                crate::upcalls_l2::reovim_upcall_l2_syn_check_group(
                    name.as_ptr().cast(),
                    name.to_bytes().len(),
                )
            });
            highlighted_push(
                &mut updated,
                Chunk {
                    text: copied_string((*data).title),
                    highlight,
                },
            );
            highlighted_push(
                &mut updated,
                Chunk {
                    text: copied_string(api_string(c": ".as_ptr().cast())),
                    highlight: 0,
                },
            );
        }
        if (*data).percent > 0 {
            let mut buffer = [0u8; 10];
            let _ = format_progress_percent((*data).percent, &mut buffer);
            let text = copied_string(api_string(buffer.as_ptr()));
            let highlight = crate::upcalls_l2::reovim_upcall_l2_syn_check_group(
                c"WarningMsg".as_ptr().cast(),
                10,
            );
            highlighted_push(&mut updated, Chunk { text, highlight });
        }
        if updated.size != 0 {
            for i in 0..message.size {
                let chunk = *message.items.add(i);
                highlighted_push(
                    &mut updated,
                    Chunk {
                        text: copied_string(chunk.text),
                        highlight: chunk.highlight,
                    },
                );
            }
            updated
        } else {
            message
        }
    }
}
#[allow(clippy::too_many_arguments)] // Preserve the connected Native message contract.
unsafe fn multihl(
    mut id: crate::script::api_object::ApiObject,
    mut chunks: Highlighted,
    kind: *const u8,
    history: bool,
    err: bool,
    data: *mut MessageData,
    clear: *mut bool,
) -> crate::script::api_object::ApiObject {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if id.kind == 0 {
            id = integer(*host::next_id());
            *host::next_id() += 1;
        } else if id.kind == 2 && !(id.data.integer > 0 && id.data.integer < *host::next_id()) {
            std::process::abort();
        }
        let progress = equals(kind, c"progress");
        if progress && *host::progress_target() & 1 == 0 {
            *clear = true;
            return id;
        }
        *crate::startup::globals_retired::no_wait_return
            .get()
            .cast::<i32>() += 1;
        start();
        if reovim_base::editor_globals::msg_silent() == 0 {
            clear_eos();
        }
        let mut need_clear = false;
        let mut updated = false;
        if !kind.is_null() {
            set_kind(kind);
        }
        reovim_base::editor_globals::set_msg_ext_skip_flush(true);
        *host::message_id() = id;
        if progress && !data.is_null() {
            let formatted = progress_format(chunks, data);
            if formatted.items != chunks.items {
                *clear = true;
                updated = true;
                chunks = formatted;
            }
        }
        for i in 0..chunks.size {
            let chunk = *chunks.items.add(i);
            *host::multihl() += 1;
            if err {
                error(chunk.text.data, kind, chunk.highlight, true);
            } else {
                multiline(chunk.text, chunk.highlight, true, false, &mut need_clear);
            }
            debug_assert!(!*host::ui_ext().add(4) || kind.is_null() || *host::kind() == kind);
        }
        if history && chunks.size != 0 {
            add_highlighted(chunks, false);
        }
        reovim_base::editor_globals::set_msg_ext_skip_flush(false);
        *host::multihl() = 0;
        *crate::startup::globals_retired::no_wait_return
            .get()
            .cast::<i32>() -= 1;
        end();
        if updated && !(history && chunks.size != 0) {
            free_highlighted(chunks);
        }
        id
    }
}
unsafe fn prefix(text: *const u8, wanted: &[u8]) -> bool {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        for (i, byte) in wanted.iter().enumerate() {
            if *text.add(i) != *byte {
                return false;
            }
        }
        true
    }
}
unsafe fn parse_nonneg_i32(cursor: &mut *mut u8) -> i32 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let mut p = *cursor;
        let mut val: i32 = 0;
        let mut overflow = false;
        while (*p).is_ascii_digit() {
            let d = i32::from(*p - b'0');
            if let Some(next) = val.checked_mul(10).and_then(|v| v.checked_add(d)) {
                val = next;
            } else {
                overflow = true;
            }
            p = p.add(1);
        }
        *cursor = p;
        if overflow { i32::MAX } else { val }
    }
}
unsafe fn policy() -> i32 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let mut flags = 0;
        let mut wait = 0;
        let mut history = 0;
        let mut target = 0;
        let mut text = *host::messages_option();
        while *text != 0 {
            if prefix(text, b"hit-enter") {
                text = text.add(9);
                flags |= retired::POLICY_FLAGS[0];
            } else if prefix(text, b"wait:") && (*text.add(5)).is_ascii_digit() {
                text = text.add(5);
                wait = parse_nonneg_i32(&mut text);
                flags |= retired::POLICY_FLAGS[1];
            } else if prefix(text, b"history:") && (*text.add(8)).is_ascii_digit() {
                text = text.add(8);
                history = parse_nonneg_i32(&mut text);
                flags |= retired::POLICY_FLAGS[2];
            } else if prefix(text, b"progress:") {
                text = text.add(9);
                flags |= retired::POLICY_FLAGS[3];
                if *text == b'c' {
                    target |= 1;
                    text = text.add(1);
                }
            }
            if !matches!(*text, 0 | b',') {
                return 0;
            }
            if *text == b',' {
                text = text.add(1);
            }
        }
        if flags & (retired::POLICY_FLAGS[0] | retired::POLICY_FLAGS[1]) == 0
            || flags & retired::POLICY_FLAGS[2] == 0
        {
            return 0;
        }
        debug_assert!(history >= 0);
        if history > 10000 {
            return 0;
        }
        debug_assert!(wait >= 0);
        if wait > 10000 {
            return 0;
        }
        *host::message_flags() = flags;
        *host::message_wait() = wait;
        *host::progress_target() = target;
        *host::maximum() = history;
        clear_history(history);
        1
    }
}
unsafe fn string_object(text: ApiString) -> crate::script::api_object::ApiObject {
    crate::script::api_object::ApiObject {
        kind: 4,
        data: crate::script::api_object::ApiData { string: text },
    }
}
unsafe fn array_object(
    array: crate::script::api_object::ApiArray,
) -> crate::script::api_object::ApiObject {
    crate::script::api_object::ApiObject {
        kind: 5,
        data: crate::script::api_object::ApiData { array },
    }
}
unsafe fn history_command(command: *mut crate::value::abi_types::ExCommand) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if equals((*command).arg, c"clear") {
            clear_history(if (*command).address_count != 0 {
                (*command).lastline
            } else {
                0
            });
            return;
        }
        if *(*command).arg != 0 {
            error(
                host::invalid_argument(),
                c"emsg".as_ptr().cast(),
                host::error_highlight(),
                false,
            );
            return;
        }
        let mut entries = empty_array();
        let mut item = if (*command).skip != 0 {
            *host::temporary()
        } else {
            *host::first()
        };
        let mut skip = if (*command).address_count != 0 {
            *host::length() - (*command).lastline
        } else {
            0
        };
        while !item.is_null() {
            if (*item).temporary && (*command).skip == 0 {
                item = (*item).next;
                continue;
            }
            let before = skip;
            skip -= 1;
            if before > 0 {
                item = (*item).next;
                continue;
            }
            if *host::ui_ext().add(4) && reovim_base::editor_globals::msg_silent() == 0 {
                let mut entry = empty_array();
                array_push(
                    &mut entry,
                    string_object(copied_string(api_string((*item).kind))),
                );
                let mut content = empty_array();
                for i in 0..(*item).message.size {
                    let chunk = *(*item).message.items.add(i);
                    let mut part = empty_array();
                    let attr = if chunk.highlight != 0 {
                        crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_id2attr(chunk.highlight)
                    } else {
                        0
                    };
                    array_push(&mut part, integer(i64::from(attr)));
                    array_push(&mut part, string_object(copied_string(chunk.text)));
                    array_push(&mut part, integer(i64::from(chunk.highlight)));
                    array_push(&mut content, array_object(part));
                }
                array_push(&mut entry, array_object(content));
                array_push(
                    &mut entry,
                    crate::script::api_object::ApiObject {
                        kind: 1,
                        data: crate::script::api_object::ApiData {
                            boolean: (*item).append,
                        },
                    },
                );
                array_push(&mut entries, array_object(entry));
            }
            if redirecting() || !*host::ui_ext().add(4) {
                reovim_base::editor_globals::add_msg_silent(i32::from(*host::ui_ext().add(4)));
                let mut clear = false;
                multihl(
                    crate::script::api_object::ApiObject {
                        kind: 0,
                        data: crate::script::api_object::ApiData { integer: 0 },
                    },
                    (*item).message,
                    (*item).kind,
                    false,
                    false,
                    ptr::null_mut(),
                    &mut clear,
                );
                reovim_base::editor_globals::add_msg_silent(-(i32::from(*host::ui_ext().add(4))));
            }
            item = (*item).next;
        }
        if entries.size > 0 {
            retired::ui_call_msg_history_show(entries, (*command).skip != 0);
            retired::reovim_api_direct_api_free_array(entries);
        }
    }
}
export!(reovim_format_progress_message,(message:Highlighted,data:*mut MessageData)->Highlighted, {progress_format(message,data)});
export!(reovim_msg_multihl,(id:crate::script::api_object::ApiObject,chunks:Highlighted,kind:*const u8,history:bool,err:bool,data:*mut MessageData,clear:*mut bool)->crate::script::api_object::ApiObject, {multihl(id,chunks,kind,history,err,data,clear)});
export!(reovim_messagesopt_changed,()->i32, {policy()});
export!(reovim_ex_messages,(command:*mut crate::value::abi_types::ExCommand)->(), {history_command(command)});
#[inline]
fn is_coffee_make_arg(arg: &[u8]) -> bool {
    arg.starts_with(b"coffee")
}

export!(reovim_msg_make,(text:*const u8)->(), {
    let trimmed = crate::text::reovim_text_skipwhite(text);
    let arg = core::ffi::CStr::from_ptr(trimmed.cast()).to_bytes();
    if is_coffee_make_arg(arg) {
        put_character(10, 0);
        for &byte in b"Plon#dqg#vxjduB" {
            put_character(i32::from(byte) - 3, 0);
        }
    }
});

unsafe fn warning(text: *const u8, highlight: bool, history: bool) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if reovim_base::editor_globals::msg_silent() != 0 {
            return;
        }
        let saved = reovim_base::editor_globals::msg_hist_off();
        reovim_base::editor_globals::set_msg_hist_off(!history);
        *crate::startup::globals_retired::no_wait_return
            .get()
            .cast::<i32>() += 1;
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(host::warning_index(), text, -1);
        reovim_base::allocation::ops::free((*host::kept()).cast());
        *host::kept() = ptr::null_mut();
        reovim_base::editor_globals::set_keep_msg_hl_id(if highlight {
            host::warning_highlight()
        } else {
            0
        });
        if (*host::kind()).is_null() {
            set_kind(c"wmsg".as_ptr().cast());
        }
        if message(
            text,
            reovim_base::editor_globals::keep_msg_hl_id(),
            false,
            false,
        ) && *host::scrolled() == 0
        {
            keep_message(text, reovim_base::editor_globals::keep_msg_hl_id());
        }
        reovim_base::editor_globals::set_msg_didout(false);
        *host::nowait() = true;
        reovim_base::editor_globals::set_msg_col(0);
        *crate::startup::globals_retired::no_wait_return
            .get()
            .cast::<i32>() -= 1;
        reovim_base::editor_globals::set_msg_hist_off(saved);
    }
}
unsafe fn confirm_message() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        *host::confirm_used() += 1;
        if !(*host::confirm_text()).is_null() {
            set_kind(c"confirm".as_ptr().cast());
            puts(*host::confirm_text(), retired::HLF_M, false);
        }
        *host::confirm_used() -= 1;
    }
}
unsafe fn repeat() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if *host::ui_ext().add(4) {
            return;
        }
        if *host::state() == retired::MODE_ASKMORE {
            more_message(true);
            *host::message_row() = *host::rows() - 1;
        } else if *host::state() & host::command_mode() != 0 && !(*host::confirm_text()).is_null() {
            confirm_message();
            *host::message_row() = *host::rows() - 1;
        } else if *host::state() == retired::MODE_EXTERNCMD {
            crate::upcalls_l6_ui::reovim_upcall_l6u_grid_cursor_goto(
                1,
                *host::message_row(),
                reovim_base::editor_globals::msg_col(),
            );
        } else if *host::state() == retired::MODE_HITRETURN
            || *host::state() == retired::MODE_SETWSIZE
        {
            if *host::message_row() == *host::rows() - 1 {
                reovim_base::editor_globals::set_msg_didout(false);
                reovim_base::editor_globals::set_msg_col(0);
                if reovim_base::editor_globals::msg_silent() == 0 {
                    clear_eos();
                }
            }
            hit_return(false);
            *host::message_row() = *host::rows() - 1;
        }
    }
}
unsafe fn show_scroll() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if *host::ui_ext().add(4) {
            let mut command: crate::value::abi_types::ExCommand = core::mem::zeroed();
            command.arg = c"".as_ptr().cast_mut().cast();
            command.skip = 1;
            history_command(&mut command);
            return;
        }
        let chunk = line_start(*host::scroll_last());
        if chunk.is_null() || (*chunk).previous.is_null() {
            crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(retired::K_OPT_BO_FLAG_MESS);
        } else {
            more_prompt(i32::from(b'G'));
            wait_return(0);
        }
    }
}
export!(reovim_give_warning,(text:*const u8,highlight:bool,history:bool)->(), {warning(text,highlight,history)});
export!(reovim_display_confirm_msg,()->(), {confirm_message()});
export!(reovim_repeat_message,()->(), {repeat()});
export!(reovim_show_sb_text,()->(), {show_scroll()});

unsafe fn copy_character(text: *const u8, output: *mut u8, lower: bool) -> i32 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if lower {
            let code =
                crate::value::mbyte::reovim_mb_tolower(crate::utf8::reovim_utf_ptr2char(text));
            crate::unicode::reovim_utf_char2bytes(code, output)
        } else {
            let len = cluster(text, 0, false);
            ptr::copy(text, output, len as usize);
            len
        }
    }
}
/// Pure Safe Rust measurement of `:confirm` dialog button and hotkey buffer sizes,
/// recording which button slots (up to 30) declare an explicit `&` hotkey.
fn measure_dialog_buttons(
    buttons: &[u8],
    hotkeys: &mut [bool; 30],
    mb_maxbytes: usize,
    char_len: impl Fn(&[u8]) -> usize,
) -> (usize, usize) {
    let mut hotkey_length = mb_maxbytes;
    hotkeys[0] = false;
    let mut button_length = 0usize;
    let mut index = 0usize;
    let mut pos = 0usize;
    while pos < buttons.len() {
        if buttons[pos] == b'\n' {
            button_length += 3;
            hotkey_length += mb_maxbytes;
            if index < 29 {
                index += 1;
                hotkeys[index] = false;
            }
        } else if buttons[pos] == b'&' {
            pos += 1;
            button_length += 1;
            if index < 29 {
                hotkeys[index] = true;
            }
            if pos >= buttons.len() {
                break;
            }
        }
        let step = char_len(&buttons[pos..]).clamp(1, buttons.len() - pos);
        pos += step;
    }
    button_length += buttons.len() + 3;
    hotkey_length += 1;
    if !hotkeys[0] {
        button_length += 2;
    }
    (button_length, hotkey_length)
}

unsafe fn dialog_alloc(text: *const u8, buttons: *const u8, hotkeys: *mut bool) -> *mut u8 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let buttons_bytes = core::ffi::CStr::from_ptr(buttons.cast()).to_bytes();
        let hotkeys_arr = &mut *hotkeys.cast::<[bool; 30]>();
        let (button_length, hotkey_length) = measure_dialog_buttons(
            buttons_bytes,
            hotkeys_arr,
            retired::MB_MAXBYTES as usize,
            |s| crate::utf8::reovim_utf_ptr2len(s.as_ptr()) as usize,
        );
        let text_bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
        let text_length = text_bytes.len() + 3;
        let confirm_buf = reovim_base::allocation::ops::malloc(text_length).cast::<u8>();
        *host::confirm_text() = confirm_buf;
        let out = core::slice::from_raw_parts_mut(confirm_buf, text_length);
        let _ = format_confirm_text(text_bytes, *host::ui_ext().add(4), out);
        reovim_base::allocation::ops::free((*host::confirm_buttons()).cast());
        *host::confirm_buttons() = reovim_base::allocation::ops::malloc(button_length).cast();
        reovim_base::allocation::ops::malloc(hotkey_length).cast()
    }
}
unsafe fn confirm_hotkeys(
    buttons: *const u8,
    mut default: i32,
    hotkeys: *const bool,
    mut output: *mut u8,
) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        *output.add(copy_character(buttons, output, true) as usize) = 0;
        let mut first = !*hotkeys;
        let mut message = *host::confirm_buttons();
        let mut index = 0;
        let mut cursor = buttons;
        while *cursor != 0 {
            if *cursor == 10 {
                *message = b',';
                message = message.add(1);
                *message = b' ';
                message = message.add(1);
                output = output.add(crate::garray::string_len(output));
                *output.add(copy_character(cursor.add(1), output, true) as usize) = 0;
                if default != 0 {
                    default -= 1;
                }
                if index < 29 {
                    index += 1;
                    if !*hotkeys.add(index) {
                        first = true;
                    }
                }
            } else if *cursor == b'&' || first {
                if *cursor == b'&' {
                    cursor = cursor.add(1);
                }
                first = false;
                if *cursor == b'&' {
                    *message = *cursor;
                    message = message.add(1);
                } else {
                    *message = if default == 1 { b'[' } else { b'(' };
                    message = message.add(1);
                    message = message.add(copy_character(cursor, message, false) as usize);
                    *message = if default == 1 { b']' } else { b')' };
                    message = message.add(1);
                    *output.add(copy_character(cursor, output, true) as usize) = 0;
                }
            } else {
                message = message.add(copy_character(cursor, message, false) as usize);
            }
            cursor = cursor.add(crate::utf8::reovim_utf_ptr2len(cursor) as usize);
        }
        *message = b':';
        *message.add(1) = b' ';
        *message.add(2) = 0;
    }
}
unsafe fn show_dialog(text: *const u8, buttons: *const u8, default: i32) -> *mut u8 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let mut hotkeys = [false; 30];
        let output = dialog_alloc(text, buttons, hotkeys.as_mut_ptr());
        confirm_hotkeys(buttons, default, hotkeys.as_ptr(), output);
        confirm_message();
        output
    }
}
unsafe fn dialog(text: *const u8, buttons: *const u8, default: i32, ex_command: bool) -> i32 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if reovim_base::editor_globals::silent_mode() {
            return default;
        }
        let saved_silent = reovim_base::editor_globals::msg_silent();
        let old_state = *host::state();
        reovim_base::editor_globals::set_msg_silent(0);
        *crate::startup::globals_retired::no_wait_return
            .get()
            .cast::<i32>() += 1;
        let hotkeys = show_dialog(text, buttons, default);
        let result;
        loop {
            if *host::ui_count() == 0
                && crate::upcalls_l5_input::reovim_upcall_l5i_os_input_available() == 0
            {
                result = default;
                break;
            }
            let code = crate::upcalls_l5_input::reovim_upcall_l5i_prompt_for_input(
                *host::confirm_buttons(),
                retired::HLF_M,
                true,
                ptr::null_mut(),
            );
            if matches!(code, 13 | 0) {
                result = default;
                break;
            }
            if matches!(code, 3 | 27) {
                result = 0;
                break;
            }
            if code < 0 {
                reovim_base::editor_globals::set_msg_didout(false);
                reovim_base::editor_globals::set_msg_didany(false);
                continue;
            }
            if code == 58 && ex_command {
                result = default;
                crate::upcalls_l5_input::reovim_upcall_l5i_buf_ins_char_typebuf(58, 0, false);
                break;
            }
            let code = crate::value::mbyte::reovim_mb_tolower(code);
            let hotkeys_bytes = core::ffi::CStr::from_ptr(hotkeys.cast()).to_bytes();
            if let Some(selected) = find_dialog_hotkey(
                hotkeys_bytes,
                code,
                |s| crate::utf8::reovim_utf_ptr2char(s.as_ptr()),
                |s| cluster(s.as_ptr(), 0, false) as usize,
            ) {
                result = selected;
                break;
            }
            reovim_base::editor_globals::set_msg_didout(false);
            reovim_base::editor_globals::set_msg_didany(false);
        }
        reovim_base::allocation::ops::free(hotkeys.cast());
        reovim_base::allocation::ops::free((*host::confirm_text()).cast());
        *host::confirm_text() = ptr::null_mut();
        reovim_base::editor_globals::set_msg_silent(saved_silent);
        *host::state() = old_state;
        host::set_mouse();
        *crate::startup::globals_retired::no_wait_return
            .get()
            .cast::<i32>() -= 1;
        *host::wait_return() = false;
        reovim_base::editor_globals::set_emsg_on_display(false);
        *host::command_row() = *host::message_row();
        reovim_base::editor_globals::set_msg_col(0);
        if reovim_base::editor_globals::msg_silent() == 0 {
            clear_eos();
        }
        reovim_base::editor_globals::set_lines_left(-1);
        result
    }
}
unsafe fn yesno(text: *const u8, default: i32, kind: usize) -> i32 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let labels = match kind {
            0 => c"&Yes\n&No",
            1 => c"&Yes\n&No\n&Cancel",
            _ => c"&Yes\n&No\nSave &All\n&Discard All\n&Cancel",
        };
        let result = dialog(text, labels.as_ptr().cast(), default, false);
        match result {
            1 => retired::DIALOG_RESULTS[0],
            2 => retired::DIALOG_RESULTS[1],
            3 if kind == 2 => retired::DIALOG_RESULTS[3],
            4 if kind == 2 => retired::DIALOG_RESULTS[4],
            _ if kind == 0 => retired::DIALOG_RESULTS[1],
            _ => retired::DIALOG_RESULTS[2],
        }
    }
}
export!(reovim_copy_char,(text:*const u8,output:*mut u8,lower:bool)->i32, {copy_character(text,output,lower)});
export!(reovim_console_dialog_alloc,(text:*const u8,buttons:*const u8,hotkeys:*mut bool)->*mut u8, {dialog_alloc(text,buttons,hotkeys)});
export!(reovim_copy_confirm_hotkeys,(buttons:*const u8,default:i32,hotkeys:*const bool,output:*mut u8)->(), {confirm_hotkeys(buttons,default,hotkeys,output)});
export!(reovim_msg_show_console_dialog,(text:*const u8,buttons:*const u8,default:i32)->*mut u8, {show_dialog(text,buttons,default)});
export!(reovim_do_dialog,(_kind:i32,_title:*const u8,text:*const u8,buttons:*const u8,default:i32,_field:*const u8,ex_command:i32)->i32, {dialog(text,buttons,default,ex_command!=0)});
export!(reovim_vim_dialog_yesno,(_kind:i32,_title:*mut u8,text:*mut u8,default:i32)->i32, {yesno(text,default,0)});
export!(reovim_vim_dialog_yesnocancel,(_kind:i32,_title:*mut u8,text:*mut u8,default:i32)->i32, {yesno(text,default,1)});
export!(reovim_vim_dialog_yesnoallcancel,(_kind:i32,_title:*mut u8,text:*mut u8,default:i32)->i32, {yesno(text,default,2)});

unsafe fn list_chars() -> *const crate::options::ListChars {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        (*crate::value::window::host::current_win())
            .cast::<u8>()
            .add(retired::LIST_OFFSETS[1])
            .cast()
    }
}
fn ascii_character(byte: u8) -> u32 {
    u32::from_ne_bytes([byte, 0, 0, 0])
}
unsafe fn print_line(mut text: *const u8, mut list: bool) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let mut col = 0;
        let mut extra = 0;
        let mut extra_char = 0;
        let mut final_char = 0;
        let mut extra_text = ptr::null::<u8>();
        let mut highlight = 0;
        let mut lead = ptr::null::<u8>();
        let mut spaces = false;
        let mut space_position = 0;
        let mut trail = ptr::null::<u8>();
        let window = *crate::value::window::host::current_win();
        if window
            .cast::<u8>()
            .add(retired::LIST_OFFSETS[0])
            .cast::<i32>()
            .read()
            != 0
        {
            list = true;
        }
        if list {
            let chars = &*list_chars();
            if chars.trail != 0 {
                trail = text.add(crate::garray::string_len(text));
                while trail > text && matches!(*trail.sub(1), b' ' | b'\t') {
                    trail = trail.sub(1);
                }
            }
            if chars.lead != 0 || !chars.leadmultispace.is_null() || chars.leadtab1 != 0 {
                lead = text;
                while matches!(*lead, b' ' | b'\t') {
                    lead = lead.add(1);
                }
                if *lead == 0 {
                    lead = ptr::null();
                }
            }
        }
        if *text == 0 && !(list && (*list_chars()).eol != 0) {
            put_character(32, 0);
        }
        loop {
            if *host::interrupt() {
                break;
            }
            let sc;
            if extra > 0 {
                extra -= 1;
                if extra == 0 && final_char != 0 {
                    sc = final_char;
                } else if extra_char != 0 {
                    sc = extra_char;
                } else {
                    debug_assert!(!extra_text.is_null());
                    sc = ascii_character(*extra_text);
                    extra_text = extra_text.add(1);
                }
            } else {
                let length = cluster(text, 0, false);
                if length > 1 {
                    col += unicode_cells(text);
                    let mut buffer = [0u8; 22];
                    let chars = &*list_chars();
                    if length >= retired::MB_MAXBYTES {
                        buffer[0] = b'?';
                    } else if chars.nbsp != 0
                        && list
                        && matches!(crate::utf8::reovim_utf_ptr2char(text), 160 | 0x202f)
                    {
                        crate::upcalls_l6_grid::reovim_upcall_l6g_schar_get(
                            buffer.as_mut_ptr(),
                            chars.nbsp,
                        );
                    } else {
                        ptr::copy(text, buffer.as_mut_ptr(), length as usize);
                        buffer[length as usize] = 0;
                    }
                    puts(buffer.as_ptr(), 0, false);
                    text = text.add(length as usize);
                    continue;
                }
                highlight = 0;
                let code = *text;
                text = text.add(1);
                if code >= 128 {
                    let width = crate::value::mbyte::retired::reovim_width_options();
                    col += crate::unicode::reovim_utf_char2cells(
                        i32::from(code),
                        &width,
                        crate::options::host::unicode_property(),
                    );
                    put_character(i32::from(code), 0);
                    continue;
                }
                extra_char = 0;
                final_char = 0;
                if list {
                    spaces = code == b' ' && (*text == b' ' || (col > 0 && *text.sub(2) == b' '));
                    if !spaces {
                        space_position = 0;
                    }
                }
                let chars = &*list_chars();
                if code == b'\t' && (!list || chars.tab1 != 0) {
                    let buffer = *crate::value::window::host::current_buf();
                    let ts = buffer
                        .cast::<u8>()
                        .add(retired::LIST_OFFSETS[2])
                        .cast::<i64>()
                        .read();
                    let vts = buffer
                        .cast::<u8>()
                        .add(retired::LIST_OFFSETS[3])
                        .cast::<*const i32>()
                        .read();
                    extra = crate::render::reovim_tabstop_padding(col, ts, vts) - 1;
                    if !list {
                        sc = ascii_character(b' ');
                        extra_char = sc;
                    } else {
                        let (first, second, last) =
                            if !lead.is_null() && text <= lead && chars.leadtab1 != 0 {
                                (chars.leadtab1, chars.leadtab2, chars.leadtab3)
                            } else {
                                (chars.tab1, chars.tab2, chars.tab3)
                            };
                        sc = if extra == 0 && last != 0 { last } else { first };
                        extra_char = second;
                        final_char = last;
                        highlight = retired::HLF_0;
                    }
                } else if code == 0 && list && chars.eol != 0 {
                    extra_text = c"".as_ptr().cast();
                    extra = 1;
                    sc = chars.eol;
                    highlight = retired::HLF_AT;
                    text = text.sub(1);
                } else if code != 0
                    && *crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab().add(code as usize) & 7
                        > 1
                {
                    extra = i32::from(
                        *crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab().add(code as usize)
                            & 7,
                    ) - 1;
                    extra_text = translated(i32::from(code), true);
                    sc = ascii_character(*extra_text);
                    extra_text = extra_text.add(1);
                    highlight = retired::HLF_0;
                } else if code == b' ' {
                    if !lead.is_null() && text <= lead && spaces && !chars.leadmultispace.is_null()
                    {
                        sc = *chars.leadmultispace.add(space_position);
                        space_position += 1;
                        if *chars.leadmultispace.add(space_position) == 0 {
                            space_position = 0;
                        }
                        highlight = retired::HLF_0;
                    } else if !lead.is_null() && text <= lead && chars.lead != 0 {
                        sc = chars.lead;
                        highlight = retired::HLF_0;
                    } else if !trail.is_null() && text > trail {
                        sc = chars.trail;
                        highlight = retired::HLF_0;
                    } else if spaces && !chars.multispace.is_null() {
                        sc = *chars.multispace.add(space_position);
                        space_position += 1;
                        if *chars.multispace.add(space_position) == 0 {
                            space_position = 0;
                        }
                        highlight = retired::HLF_0;
                    } else if list && chars.space != 0 {
                        sc = chars.space;
                        highlight = retired::HLF_0;
                    } else {
                        sc = ascii_character(b' ');
                    }
                } else {
                    sc = ascii_character(code);
                }
            }
            if sc == 0 {
                break;
            }
            let mut buffer = [0u8; 32];
            crate::upcalls_l6_grid::reovim_upcall_l6g_schar_get(buffer.as_mut_ptr(), sc);
            puts(buffer.as_ptr(), highlight, false);
            col += 1;
        }
        if reovim_base::editor_globals::msg_silent() == 0 {
            clear_eos();
        }
    }
}
unsafe fn home_message(name: *const u8, highlight: i32) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let text = retired::home_replace_save(ptr::null_mut(), name);
        outtrans_len(
            text,
            crate::garray::string_len(text) as i32,
            highlight,
            false,
        );
        reovim_base::allocation::ops::free(text.cast());
    }
}
export!(reovim_msg_prt_line,(text:*const u8,list:bool)->(), {print_line(text,list)});
export!(reovim_msg_home_replace,(name:*const u8)->(), {home_message(name,0)});
export!(reovim_msg_home_replace_hl,(name:*const u8,highlight:i32)->(), {home_message(name,highlight)});

unsafe fn abort_formatted() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if retired::ABORT_INTERNAL {
            put_character(10, 0);
            crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
            std::process::abort();
        }
    }
}
unsafe fn schedule_error(multiple: bool) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let text = crate::allocation::reovim_xstrdup(host::io_buffer());
        retired::reovim_message_schedule(text, multiple);
    }
}
export!(reovim_message_format,(output:*mut u8,capacity:usize,format:*const u8,context:*mut c_void)->(), {crate::format::output::reovim_vsnprintf_typval(output,capacity,format,context,ptr::null_mut());});
export!(reovim_smsg,(highlight:i32)->i32, {i32::from(message(host::io_buffer(),highlight,false,false))});
export!(reovim_smsg_keep,(highlight:i32)->i32, {i32::from(message(host::io_buffer(),highlight,true,false))});
export!(reovim_swmsg,(highlight:bool)->(), {warning(host::io_buffer(),highlight,true)});
export!(reovim_semsg,()->bool, {error(host::error_buffer(),c"emsg".as_ptr().cast(),host::error_highlight(),false)});
export!(reovim_semsgv,()->bool, {error(host::error_buffer(),c"emsg".as_ptr().cast(),host::error_highlight(),false)});
export!(reovim_semsg_multiline,(kind:*const u8)->bool, {error(host::multiline_buffer(),kind,host::error_highlight(),true)});
export!(reovim_siemsg,()->(), {error(host::error_buffer(),c"emsg".as_ptr().cast(),host::error_highlight(),false);abort_formatted();});
export!(reovim_msg_schedule_semsg,()->(), {schedule_error(false)});
export!(reovim_msg_schedule_semsg_multiline,()->(), {schedule_error(true)});

unsafe fn typed_format(
    output: *mut u8,
    capacity: usize,
    format: *const u8,
    value: crate::value::Value,
) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let mut args = [
            value,
            crate::value::Value {
                kind: 0,
                lock: 0,
                data: crate::value::Payload { number: 0 },
            },
        ];
        crate::format::output::reovim_vsnprintf_typval(
            output,
            capacity,
            format,
            ptr::null_mut(),
            args.as_mut_ptr(),
        );
    }
}
pub unsafe fn typed_error(format: *const u8, text: *const u8, internal: bool) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        typed_error_value(
            format,
            crate::value::Value {
                kind: 2,
                lock: 0,
                data: crate::value::Payload {
                    string: text.cast_mut(),
                },
            },
            internal,
        )
    }
}
pub unsafe fn typed_error_value(format: *const u8, value: crate::value::Value, internal: bool) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if error_not_now() {
            return;
        }
        typed_format(host::error_buffer(), host::io_capacity(), format, value);
        error(
            host::error_buffer(),
            c"emsg".as_ptr().cast(),
            host::error_highlight(),
            false,
        );
        if internal {
            abort_formatted();
        }
    }
}

unsafe fn more_lines(n: i32) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if reovim_base::editor_globals::global_busy() != 0
            || !reovim_messaging()
            || (!(*host::kept()).is_null() && !*host::kept_more())
        {
            return;
        }
        let count = n.wrapping_abs();
        if i64::from(count) <= *host::report() {
            return;
        }
        let (one, many) = if n > 0 {
            (c"%d more line", c"%d more lines")
        } else {
            (c"%d line less", c"%d fewer lines")
        };
        let format =
            retired::reovim_message_plural(one.as_ptr().cast(), many.as_ptr().cast(), count);
        typed_format(
            host::line_buffer(),
            retired::MSG_BUF_LEN,
            format,
            crate::value::Value {
                kind: 1,
                lock: 0,
                data: crate::value::Payload {
                    number: i64::from(count),
                },
            },
        );
        if *host::interrupt() {
            let suffix = c" (Interrupted)".as_ptr().cast();
            let used = crate::garray::string_len(host::line_buffer());
            let copied = crate::garray::string_len(suffix).min(retired::MSG_BUF_LEN - 1 - used);
            ptr::copy_nonoverlapping(suffix, host::line_buffer().add(used), copied);
            *host::line_buffer().add(used + copied) = 0;
        }
        if message(host::line_buffer(), 0, false, false) {
            keep_message(host::line_buffer(), 0);
            *host::kept_more() = true;
        }
    }
}
unsafe fn progress(
    mut text: *mut u8,
    id: *const u8,
    status: *const u8,
    highlight: i32,
    history: bool,
    trunc: bool,
) -> *mut u8 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if history && (!trunc || *host::ui_ext().add(4)) {
            add_history(text, -1, 0);
        }
        if trunc {
            text = may_truncate(false, text);
        }
        let mut chunk = [
            string_object(api_string(text)),
            integer(i64::from(highlight)),
        ];
        let mut chunks = [array_object(crate::script::api_object::ApiArray {
            size: 2,
            capacity: 2,
            items: chunk.as_mut_ptr(),
        })];
        retired::reovim_api_indirect_reovim_message_echo(
            crate::script::api_object::ApiArray {
                size: 1,
                capacity: 1,
                items: chunks.as_mut_ptr(),
            },
            id,
            status,
        );
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
        text
    }
}
unsafe fn progress_autocmd(
    id: crate::script::api_object::ApiObject,
    message: Highlighted,
    data: *mut MessageData,
) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if !retired::reovim_message_has_progress() {
            return;
        }
        let mut messages = crate::script::api_object::ApiArray {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        for i in 0..message.size {
            array_push(&mut messages, string_object((*message.items.add(i)).text));
        }
        let nil = crate::script::api_object::ApiObject {
            kind: 0,
            data: crate::script::api_object::ApiData { integer: 0 },
        };
        let mut pairs = [crate::script::api_object::ApiPair {
            key: api_string(c"".as_ptr().cast()),
            value: nil,
        }; 7];
        pairs[0] = crate::script::api_object::ApiPair {
            key: api_string(c"id".as_ptr().cast()),
            value: id,
        };
        pairs[1] = crate::script::api_object::ApiPair {
            key: api_string(c"text".as_ptr().cast()),
            value: array_object(messages),
        };
        let mut size = 2;
        let mut source = c"".as_ptr().cast();
        if !data.is_null() {
            let d = &*data;
            let values = [
                integer(d.percent),
                string_object(d.source),
                string_object(d.status),
                string_object(d.title),
                crate::script::api_object::ApiObject {
                    kind: 6,
                    data: crate::script::api_object::ApiData { dict: d.data },
                },
            ];
            let keys = [c"percent", c"source", c"status", c"title", c"data"];
            for i in 0..5 {
                pairs[i + 2] = crate::script::api_object::ApiPair {
                    key: api_string(keys[i].as_ptr().cast()),
                    value: values[i],
                };
            }
            size = 7;
            if d.source.size > 0 {
                source = d.source.data;
            }
        }
        let mut event = crate::script::api_object::ApiObject {
            kind: 6,
            data: crate::script::api_object::ApiData {
                dict: crate::script::api_object::ApiDict {
                    size,
                    capacity: 7,
                    items: pairs.as_mut_ptr(),
                },
            },
        };
        retired::reovim_message_progress_event(source, &mut event);
        reovim_base::allocation::ops::free(messages.items.cast());
    }
}
export!(reovim_emsg_invreg,(name:i32)->(), {let text=translated(name,false);typed_error(c"E354: Invalid register name: '%s'".as_ptr().cast(),text,false)});
export!(reovim_internal_error,(where_:*const u8)->(), {typed_error((&raw const retired::e_intern2).cast(),where_,true)});
export!(reovim_msgmore,(n:i32)->(), {more_lines(n)});
export!(reovim_msg_progress,(text:*mut u8,id:*const u8,status:*const u8,highlight:i32,history:bool,trunc:bool)->*mut u8, {progress(text,id,status,highlight,history,trunc)});
export!(reovim_do_autocmd_progress,(id:crate::script::api_object::ApiObject,message:Highlighted,data:*mut MessageData)->(), {progress_autocmd(id,message,data)});

pub unsafe fn schedule_typed(format: *const u8, args: *mut crate::value::Value, multiple: bool) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        crate::format::output::reovim_vsnprintf_typval(
            host::io_buffer(),
            host::io_capacity(),
            format,
            ptr::null_mut(),
            args,
        );
        schedule_error(multiple);
    }
}

// The fixed "%s" scheduling bridge only copies bytes into IOSIZE before queueing.
// Preserve its truncation and owned queue payload without invoking a formatter.
pub unsafe fn schedule_text(text: *const u8, multiple: bool) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let length = crate::garray::string_len(text).min(host::io_capacity() - 1);
        ptr::copy(text, host::io_buffer(), length);
        *host::io_buffer().add(length) = 0;
        schedule_error(multiple);
    }
}

pub mod host {
    pub use super::retired::host_fns::*;
    #[inline]
    pub(crate) unsafe fn mouse_position() {
        // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
        unsafe {
            let _ = crate::upcalls_l5_cursor::reovim_upcall_l5c_jump_to_mouse(
                8,
                core::ptr::null_mut(),
                0,
            );
        }
    }
}

/// Copies literal message bytes into `dst` as a NUL-terminated string,
/// truncating to `dst.len() - 1` without interpreting any `%` format specifiers.
pub fn copy_fixed_message(dst: &mut [u8], text: &[u8]) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let len = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    let copied = len.min(dst.len() - 1);
    dst[..copied].copy_from_slice(&text[..copied]);
    dst[copied] = 0;
    copied
}

pub enum FormatArg {
    Str(*const u8),
    Signed(i64),
    Unsigned(u64),
    Float(f64),
}

pub unsafe fn format_values(
    dst: *mut u8,
    capacity: usize,
    format: *const u8,
    args: &[FormatArg],
) -> i32 {
    debug_assert!(args.len() < 8);
    let mut values = [crate::value::Value {
        kind: 0,
        lock: 0,
        data: crate::value::Payload { number: 0 },
    }; 8];
    for (slot, arg) in values.iter_mut().zip(args) {
        *slot = match *arg {
            FormatArg::Str(text) => crate::value::Value {
                kind: 2,
                lock: 0,
                data: crate::value::Payload {
                    string: if text.is_null() {
                        c"[NULL]".as_ptr().cast_mut().cast()
                    } else {
                        text.cast_mut()
                    },
                },
            },
            FormatArg::Signed(number) => crate::value::Value {
                kind: 1,
                lock: 0,
                data: crate::value::Payload { number },
            },
            FormatArg::Unsigned(number) => crate::value::Value {
                kind: 1,
                lock: 0,
                data: crate::value::Payload {
                    number: number as i64,
                },
            },
            FormatArg::Float(number) => crate::value::Value {
                kind: 6,
                lock: 0,
                data: crate::value::Payload { float: number },
            },
        };
    }
    // SAFETY: `format` is a NUL-terminated format string, as every caller passes.
    let format_bytes = unsafe { core::ffi::CStr::from_ptr(format.cast()) }.to_bytes();
    for index in null_string_star_precisions(format_bytes, args) {
        values[index].data = crate::value::Payload { number: 6 };
    }
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        crate::format::output::reovim_vsnprintf_typval(
            dst,
            capacity,
            format,
            ptr::null_mut(),
            values.as_mut_ptr(),
        )
    }
}

/// Argument indexes of `*` precisions that belong to a `%.*s` whose string argument is NULL.
///
/// C's `vim_vsnprintf` prints the whole `"[NULL]"` for a NULL `%s` whatever the precision
/// (`strings.c`: `str_arg_l = 6`). `format_values` substitutes the text up front, so the
/// precision argument has to be widened to keep it from truncating the substitute.
/// Positional (`%1$s`) formats are left alone; no internal message with a NULL string uses them.
fn null_string_star_precisions(format: &[u8], args: &[FormatArg]) -> impl Iterator<Item = usize> {
    let mut found = [usize::MAX; 8];
    let mut count = 0;
    let mut arg = 0;
    let mut i = 0;
    while i < format.len() {
        if format[i] != b'%' {
            i += 1;
            continue;
        }
        i += 1;
        let mut precision_arg = None;
        while i < format.len() && matches!(format[i], b'-' | b'+' | b' ' | b'#' | b'0') {
            i += 1;
        }
        if i < format.len() && format[i] == b'*' {
            arg += 1;
            i += 1;
        }
        while i < format.len() && format[i].is_ascii_digit() {
            i += 1;
        }
        if i < format.len() && format[i] == b'$' {
            return found.into_iter().take(0);
        }
        if i < format.len() && format[i] == b'.' {
            i += 1;
            if i < format.len() && format[i] == b'*' {
                precision_arg = Some(arg);
                arg += 1;
                i += 1;
            }
            while i < format.len() && format[i].is_ascii_digit() {
                i += 1;
            }
        }
        while i < format.len() && matches!(format[i], b'h' | b'l' | b'L' | b'z' | b'j' | b't') {
            i += 1;
        }
        let Some(&spec) = format.get(i) else { break };
        i += 1;
        if spec == b'%' {
            continue;
        }
        if matches!(spec, b's' | b'S')
            && let (Some(precision), Some(FormatArg::Str(text))) = (precision_arg, args.get(arg))
            && text.is_null()
            && count < found.len()
        {
            found[count] = precision;
            count += 1;
        }
        arg += 1;
    }
    found.into_iter().take(count)
}

pub unsafe fn copy_bytes_to_buf(dst: *mut u8, capacity: usize, text: &[u8]) -> usize {
    if capacity == 0 || dst.is_null() {
        return 0;
    }
    // SAFETY: Caller guarantees pointer is non-null and valid for the given capacity.
    let slice = unsafe { core::slice::from_raw_parts_mut(dst, capacity) };
    copy_fixed_message(slice, text)
}

pub unsafe fn append_bytes_to_buf(dst: *mut u8, capacity: usize, text: &[u8]) -> usize {
    if capacity == 0 || dst.is_null() {
        return 0;
    }
    // SAFETY: Caller guarantees pointer is a valid NUL-terminated C string.
    let len = unsafe { core::ffi::CStr::from_ptr(dst.cast()).count_bytes() };
    let remaining = capacity.saturating_sub(len);
    if remaining == 0 {
        return 0;
    }
    // SAFETY: Caller guarantees pointer is non-null and valid for the given capacity.
    let slice = unsafe { core::slice::from_raw_parts_mut(dst.add(len), remaining) };
    copy_fixed_message(slice, text)
}

pub use self::format_values as format_to_buf;

pub unsafe fn format_to_buf_safelen(
    dst: *mut u8,
    capacity: usize,
    format: *const u8,
    args: &[FormatArg],
) -> usize {
    if capacity == 0 {
        return 0;
    }
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    let printed = unsafe { format_values(dst, capacity, format, args) };
    if printed < 0 {
        unsafe { *dst = 0 };
        0
    } else {
        (printed as usize).min(capacity - 1)
    }
}

pub use reovim_emsg as emsg;
pub use reovim_msg_putchar as msg_putchar;

pub unsafe fn semsg_bytes(text: &[u8]) -> bool {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if error_not_now() {
            return true;
        }
        let dst = core::slice::from_raw_parts_mut(host::error_buffer(), host::io_capacity());
        copy_fixed_message(dst, text);
        error(
            host::error_buffer(),
            c"emsg".as_ptr().cast(),
            host::error_highlight(),
            false,
        )
    }
}

pub unsafe fn siemsg_bytes(text: &[u8]) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if error_not_now() {
            return;
        }
        let dst = core::slice::from_raw_parts_mut(host::error_buffer(), host::io_capacity());
        copy_fixed_message(dst, text);
        error(
            host::error_buffer(),
            c"emsg".as_ptr().cast(),
            host::error_highlight(),
            false,
        );
        abort_formatted();
    }
}

pub unsafe fn smsg_bytes(highlight: i32, text: &[u8]) -> i32 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let dst = core::slice::from_raw_parts_mut(host::io_buffer(), host::io_capacity());
        copy_fixed_message(dst, text);
        i32::from(message(host::io_buffer(), highlight, false, false))
    }
}

pub(crate) unsafe fn smsg_keep_bytes(highlight: i32, text: &[u8]) -> i32 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let dst = core::slice::from_raw_parts_mut(host::io_buffer(), host::io_capacity());
        copy_fixed_message(dst, text);
        i32::from(message(host::io_buffer(), highlight, true, false))
    }
}

pub unsafe fn semsg_fmt(format: *const u8, args: &[FormatArg]) -> bool {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if error_not_now() {
            return true;
        }
        format_values(host::error_buffer(), host::io_capacity(), format, args);
        error(
            host::error_buffer(),
            c"emsg".as_ptr().cast(),
            host::error_highlight(),
            false,
        )
    }
}

pub unsafe fn smsg_fmt(highlight: i32, format: *const u8, args: &[FormatArg]) -> i32 {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        format_values(host::io_buffer(), host::io_capacity(), format, args);
        i32::from(message(host::io_buffer(), highlight, false, false))
    }
}

pub unsafe fn semsg_multiline_bytes(kind: *const u8, text: &[u8]) -> bool {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if error_not_now() {
            return true;
        }
        let dst =
            core::slice::from_raw_parts_mut(host::multiline_buffer(), host::multiline_capacity());
        copy_fixed_message(dst, text);
        error(
            host::multiline_buffer(),
            kind,
            host::error_highlight(),
            true,
        )
    }
}

pub unsafe fn semsg_multiline_fmt(kind: *const u8, format: *const u8, args: &[FormatArg]) -> bool {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if error_not_now() {
            return true;
        }
        format_values(
            host::multiline_buffer(),
            host::multiline_capacity(),
            format,
            args,
        );
        error(
            host::multiline_buffer(),
            kind,
            host::error_highlight(),
            true,
        )
    }
}

#[allow(dead_code)]
pub(crate) unsafe fn swmsg_bytes(highlight: bool, text: &[u8]) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let dst = core::slice::from_raw_parts_mut(host::io_buffer(), host::io_capacity());
        copy_fixed_message(dst, text);
        warning(host::io_buffer(), highlight, true);
    }
}

pub(crate) unsafe fn msg_schedule_semsg_bytes(text: &[u8]) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let dst = core::slice::from_raw_parts_mut(host::io_buffer(), host::io_capacity());
        copy_fixed_message(dst, text);
        schedule_error(false);
    }
}

#[allow(dead_code)]
pub(crate) unsafe fn msg_schedule_semsg_multiline_bytes(text: &[u8]) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let dst = core::slice::from_raw_parts_mut(host::io_buffer(), host::io_capacity());
        copy_fixed_message(dst, text);
        schedule_error(true);
    }
}

/// Zero-allocation stack formatter for OOM and small fixed-buffer messages.
/// Truncates cleanly at `N - 1` bytes, stops at any embedded NUL, and always NUL-terminates.
pub fn format_into_stack_buf<const N: usize>(
    buf: &mut [u8; N],
    args: core::fmt::Arguments<'_>,
) -> usize {
    struct Writer<'a> {
        buf: &'a mut [u8],
        len: usize,
    }
    impl core::fmt::Write for Writer<'_> {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            let max = self.buf.len().saturating_sub(1);
            let avail = max.saturating_sub(self.len);
            if avail == 0 {
                return Ok(());
            }
            let bytes = s.as_bytes();
            let nul = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            let take = nul.min(avail);
            self.buf[self.len..self.len + take].copy_from_slice(&bytes[..take]);
            self.len += take;
            Ok(())
        }
    }
    if N == 0 {
        return 0;
    }
    let mut w = Writer { buf, len: 0 };
    let _ = core::fmt::Write::write_fmt(&mut w, args);
    let written = w.len;
    buf[written] = 0;
    written
}

// Phase 5 Final-3 Retirement Readiness (`src/nvim/message.c`, 107 exported symbols):
// - 95 non-variadic functions: 100% implemented above as `reovim_*` exports.
// - 8 variadic functions (`smsg`, `smsg_keep`, `swmsg`, `semsg`, `semsg_multiline`,
//   `siemsg`, `msg_schedule_semsg`, `msg_schedule_semsg_multiline`): all 8 now have
//   non-variadic Rust equivalents (`smsg_bytes`/`smsg_fmt`, `smsg_keep_bytes`,
//   `swmsg_bytes`, `semsg_bytes`/`semsg_fmt`, `semsg_multiline_bytes`, `siemsg_bytes`,
//   `msg_schedule_semsg_bytes`, `msg_schedule_semsg_multiline_bytes`).
// - 1 exported data symbol: `msg_hist_last` (move to `message/retired.rs` on C removal).
// - 1 host table: `reovim_message_core_host` (move to `message/retired.rs` on C removal).
// - 2 internal helpers (`reovim_semsgv`, `reovim_message_format`): drop with `message.c`.

/// Pure Safe Rust formatter for `"Error in <name>:\0"`.
fn format_error_in_name(name: &[u8], out: &mut [u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    let cap = out.len() - 1;
    let mut pos = 0usize;
    for part in [b"Error in ".as_slice(), name, b":".as_slice()] {
        let n = part.len().min(cap - pos);
        out[pos..pos + n].copy_from_slice(&part[..n]);
        pos += n;
    }
    out[pos] = 0;
    pos
}

/// Pure Safe Rust formatter for `"line %4d:\0"`.
fn format_error_line_num(line: i32, out: &mut [u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    let cap = out.len() - 1;
    let mut cursor = std::io::Cursor::new(&mut out[..cap]);
    let _ = std::io::Write::write_fmt(&mut cursor, format_args!("line {line:>4}:"));
    let pos = (cursor.position() as usize).min(cap);
    out[pos] = 0;
    pos
}

/// Pure Safe Rust formatter for `"%3ld%% \0"`.
fn format_progress_percent(percent: i64, out: &mut [u8; 10]) -> usize {
    let cap = out.len() - 1;
    let mut cursor = std::io::Cursor::new(&mut out[..cap]);
    let _ = std::io::Write::write_fmt(&mut cursor, format_args!("{percent:>3}% "));
    let pos = (cursor.position() as usize).min(cap);
    out[pos] = 0;
    pos
}

/// Pure Safe Rust formatter for `:confirm` text (`"<text>\0"` or `"\n<text>\n\0"`).
fn format_confirm_text(text: &[u8], ext_messages: bool, out: &mut [u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    let cap = out.len() - 1;
    let mut pos = 0usize;
    if !ext_messages && pos < cap {
        out[pos] = b'\n';
        pos += 1;
    }
    let n = text.len().min(cap - pos);
    out[pos..pos + n].copy_from_slice(&text[..n]);
    pos += n;
    if !ext_messages && pos < cap {
        out[pos] = b'\n';
        pos += 1;
    }
    out[pos] = 0;
    pos
}

/// Pure Safe Rust 1-based hotkey lookup in a `:confirm` dialog hotkey string.
fn find_dialog_hotkey(
    hotkeys: &[u8],
    target: i32,
    read_char: impl Fn(&[u8]) -> i32,
    step: impl Fn(&[u8]) -> usize,
) -> Option<i32> {
    let mut selected = 1i32;
    let mut index = 0usize;
    while index < hotkeys.len() {
        let rest = &hotkeys[index..];
        if read_char(rest) == target {
            return Some(selected);
        }
        index += step(rest).clamp(1, rest.len());
        selected += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_trim_history_newlines_and_scroll_advance() {
        assert_eq!(trim_history_newlines(b""), b"");
        assert_eq!(trim_history_newlines(b"\n\n\n"), b"");
        assert_eq!(
            trim_history_newlines(b"\n\nhello\nworld\n\n"),
            b"hello\nworld"
        );
        assert_eq!(trim_history_newlines(b"plain"), b"plain");

        assert_eq!(scroll_advance_leading_newline(3, b"\nrest"), 1);
        assert_eq!(scroll_advance_leading_newline(3, b"rest"), 0);
        assert_eq!(scroll_advance_leading_newline(3, b""), 0);
        assert_eq!(scroll_advance_leading_newline(1, b"\nrest"), 0);
    }

    #[test]
    fn test_decode_special_prefix_and_plain_ascii_slice() {
        assert_eq!(decode_special_prefix(b""), (0, 0, 0, false));
        assert_eq!(
            decode_special_prefix(b"abc"),
            (i32::from(b'a'), 0, 0, false)
        );
        assert_eq!(decode_special_prefix(&[128, 5]), (128, 0, 0, false));
        assert_eq!(decode_special_prefix(&[128, 254, 88]), (128, 0, 2, false));
        assert_eq!(
            decode_special_prefix(&[128, 255, 88]),
            (-(255 + (88 << 8)), 0, 2, true)
        );
        assert_eq!(decode_special_prefix(&[128, 252, 8]), (0, 8, 3, true));
        assert_eq!(
            decode_special_prefix(&[128, 252, 8, 128, 107, 117]),
            (-(107 + (117 << 8)), 8, 5, true)
        );

        assert!(!needs_special_key_name(
            i32::from(b'a'),
            false,
            false,
            false
        ));
        assert!(needs_special_key_name(i32::from(b' '), false, true, false));
        assert!(!needs_special_key_name(
            i32::from(b' '),
            false,
            false,
            false
        ));
        assert!(needs_special_key_name(i32::from(b'<'), false, false, true));
        assert!(needs_special_key_name(27, false, false, false));
        assert!(needs_special_key_name(i32::from(b'a'), true, false, false));

        assert!(is_plain_special_ascii_slice(b"hello world", false, false));
        assert!(!is_plain_special_ascii_slice(b"hello world", true, false));
        assert!(!is_plain_special_ascii_slice(b"<CR>", false, true));
        assert!(!is_plain_special_ascii_slice(b"a\nb", false, false));
        assert!(!is_plain_special_ascii_slice(
            &[128, 107, 117],
            false,
            false
        ));
    }

    #[test]
    fn test_message_percent_literal_not_interpreted_as_format() {
        let mut buf = [0xAAu8; 32];
        let written = copy_fixed_message(&mut buf, b"100% %s %n");
        assert_eq!(written, 10);
        assert_eq!(&buf[..=written], b"100% %s %n\0");

        let mut truncated = [0xAAu8; 7];
        let written = copy_fixed_message(&mut truncated, b"100% %s %n");
        assert_eq!(written, 6);
        assert_eq!(&truncated[..=written], b"100% %\0");

        let mut embedded_nul = [0xAAu8; 16];
        let written = copy_fixed_message(&mut embedded_nul, b"100% %s\0ignored");
        assert_eq!(written, 7);
        assert_eq!(&embedded_nul[..=written], b"100% %s\0");
    }

    #[test]
    fn test_copy_and_append_bytes_to_buf() {
        let mut buf = [0xAAu8; 16];
        // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
        let n = unsafe { copy_bytes_to_buf(buf.as_mut_ptr(), buf.len(), b"hello") };
        assert_eq!(n, 5);
        assert_eq!(&buf[..6], b"hello\0");

        // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
        let added = unsafe { append_bytes_to_buf(buf.as_mut_ptr(), buf.len(), b" world!") };
        assert_eq!(added, 7);
        assert_eq!(&buf[..13], b"hello world!\0");

        // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
        let clipped = unsafe { append_bytes_to_buf(buf.as_mut_ptr(), buf.len(), b"12345") };
        assert_eq!(clipped, 3);
        assert_eq!(&buf[..16], b"hello world!123\0");
    }

    #[test]
    fn test_format_into_stack_buf() {
        let mut buf = [0xAAu8; 64];
        let n = format_into_stack_buf(
            &mut buf,
            format_args!("E342: Out of memory!  (allocating {} bytes)", 4096u64),
        );
        assert_eq!(&buf[..n], b"E342: Out of memory!  (allocating 4096 bytes)");
        assert_eq!(buf[n], 0);

        let mut small = [0xAAu8; 8];
        let n = format_into_stack_buf(&mut small, format_args!("0123456789"));
        assert_eq!(n, 7);
        assert_eq!(&small, b"0123456\0");
    }

    static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn test_message_history_add_cap_temp_and_silent() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
        unsafe {
            clear_history(0);
            let saved = (
                *host::maximum(),
                *host::clear_temporary(),
                reovim_base::editor_globals::msg_hist_off(),
                reovim_base::editor_globals::msg_silent(),
                *host::kind(),
                *host::append(),
                *host::history_added(),
            );
            *host::maximum() = 3;
            *host::clear_temporary() = true;
            reovim_base::editor_globals::set_msg_hist_off(false);
            reovim_base::editor_globals::set_msg_silent(0);
            *host::kind() = c"test".as_ptr().cast();
            *host::append() = false;
            *host::history_added() = false;

            // Empty and newline-only entries are ignored; leading/trailing '\n' stripped.
            for text in [
                c"",
                c"\n",
                c"\n\nalpha\n\n",
                c"한글🙂",
                c"line\nother",
                c"last",
            ] {
                add_history(text.as_ptr().cast(), -1, 1);
            }
            // Maximum is 3: "alpha" was evicted, leaving 3 entries.
            assert_eq!(*host::length(), 3);
            let mut collected = Vec::new();
            let mut cur = *host::first();
            while !cur.is_null() {
                if !(*cur).next.is_null() {
                    assert_eq!((*(*cur).next).previous, cur);
                }
                let item = &*(*cur).message.items;
                let s = core::slice::from_raw_parts(item.text.data, item.text.size);
                collected.push(core::str::from_utf8(s).unwrap().to_string());
                cur = (*cur).next;
            }
            assert_eq!(collected, vec!["한글🙂", "line\nother", "last"]);

            // Silent and history_off suppress recording.
            reovim_base::editor_globals::set_msg_silent(1);
            add_history(c"suppressed".as_ptr().cast(), -1, 0);
            assert_eq!(*host::length(), 3);
            reovim_base::editor_globals::set_msg_silent(0);
            reovim_base::editor_globals::set_msg_hist_off(true);
            add_history(c"off".as_ptr().cast(), -1, 0);
            assert_eq!(*host::length(), 3);
            reovim_base::editor_globals::set_msg_hist_off(false);

            // Temporary entries are cleared by clear_temporary while permanent remain.
            let data = crate::allocation::reovim_xmemdupz(c"temporary".as_ptr().cast(), 9).cast();
            let items = reovim_base::allocation::ops::realloc(
                ptr::null_mut(),
                core::mem::size_of::<Chunk>(),
            )
            .cast::<Chunk>();
            items.write(Chunk {
                text: ApiString { data, size: 9 },
                highlight: 2,
            });
            add_highlighted(
                Highlighted {
                    size: 1,
                    capacity: 1,
                    items,
                },
                true,
            );
            assert_eq!(*host::length(), 3);
            clear_temporary();
            assert_eq!(*host::length(), 3);
            clear_history(0);
            assert_eq!(*host::length(), 0);
            assert!((*host::first()).is_null());
            assert!((*host::last()).is_null());

            let (saved_hist_off, saved_silent);
            (
                *host::maximum(),
                *host::clear_temporary(),
                saved_hist_off,
                saved_silent,
                *host::kind(),
                *host::append(),
                *host::history_added(),
            ) = saved;
            reovim_base::editor_globals::set_msg_hist_off(saved_hist_off);
            reovim_base::editor_globals::set_msg_silent(saved_silent);
        }
    }

    #[test]
    fn test_message_scrollback_store_cmdline_and_clear() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
        unsafe {
            clear_scroll(true);
            let saved_clear = *host::scroll_clear();
            *host::scroll_clear() = 0;

            let text = b"first\n\xed\x95\x9c\xea\xb8\x80\xf0\x9f\x99\x82\nlast";
            let mut start = text.as_ptr();
            let mut col = 7;
            store_scroll(&raw mut start, text.as_ptr().add(6), 2, &raw mut col, 1);
            assert_eq!(col, 0);
            col = 3;
            store_scroll(
                &raw mut start,
                text.as_ptr().add(text.len()),
                4,
                &raw mut col,
                0,
            );
            assert!(!(*host::scroll_last()).is_null());
            assert_eq!((**host::scroll_last()).eol, 0);
            assert_eq!((**host::scroll_last()).highlight, 4);

            // start_scroll marks previous line complete and sets scroll_clear = 2.
            start_scroll();
            assert_eq!(*host::scroll_clear(), 2);
            assert_eq!((**host::scroll_last()).eol, 1);

            // Unfinished cmdline chunk gets discarded on restart_scroll.
            let draft = b"draft";
            let mut dstart = draft.as_ptr();
            col = 1;
            store_scroll(
                &raw mut dstart,
                draft.as_ptr().add(draft.len()),
                5,
                &raw mut col,
                0,
            );
            restart_scroll();
            assert_eq!((**host::scroll_last()).highlight, 4);

            // scroll_clear == 3 (sb_text_end_cmdline) strips leading '\n' on next store.
            *host::scroll_clear() = 3;
            let next = b"\nnew";
            let mut nstart = next.as_ptr();
            col = 8;
            store_scroll(
                &raw mut nstart,
                next.as_ptr().add(next.len()),
                3,
                &raw mut col,
                1,
            );
            assert_eq!(*host::scroll_clear(), 0);
            let stored =
                core::ffi::CStr::from_ptr(ptr::addr_of!((**host::scroll_last()).text).cast());
            assert_eq!(stored.to_bytes(), b"new");

            clear_scroll(true);
            assert!((*host::scroll_last()).is_null());
            *host::scroll_clear() = saved_clear;
        }
    }

    #[test]
    fn test_message_policy_messagesopt_changed() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
        unsafe {
            clear_history(0);
            let saved = (
                *host::maximum(),
                *host::message_flags(),
                *host::message_wait(),
                *host::progress_target(),
                *host::messages_option(),
            );

            // Invalid options from tests/message_contract.py must return 0 and preserve state.
            for invalid in [
                c"",
                c"hit-enter",
                c"history:0",
                c"history:500",
                c"wait:100",
                c"progress:c",
                c"unknown",
                c"history:-1",
                c"history:99999999999999999999999999999",
                c"wait:",
                c"progress:x",
                c"history:1,",
            ] {
                *host::maximum() = 41;
                *host::message_flags() = 19;
                *host::message_wait() = 67;
                *host::progress_target() = 5;
                ptr::write(
                    host::messages_option().cast_mut(),
                    invalid.as_ptr().cast_mut().cast(),
                );
                assert_eq!(policy(), 0, "expected invalid: {invalid:?}");
                assert_eq!(
                    (
                        *host::maximum(),
                        *host::message_flags(),
                        *host::message_wait(),
                        *host::progress_target()
                    ),
                    (41, 19, 67, 5)
                );
            }

            // Empty comma-separated segments are skipped by Neovim's parser.
            ptr::write(
                host::messages_option().cast_mut(),
                c"history:1,,hit-enter".as_ptr().cast_mut().cast(),
            );
            assert_eq!(policy(), 1);
            assert_eq!(*host::maximum(), 1);
            assert_eq!(
                *host::message_flags(),
                retired::POLICY_FLAGS[0] | retired::POLICY_FLAGS[2]
            );

            // Valid options update all policy fields.
            ptr::write(
                host::messages_option().cast_mut(),
                c"hit-enter,history:3,progress:c".as_ptr().cast_mut().cast(),
            );
            assert_eq!(policy(), 1);
            assert_eq!(*host::maximum(), 3);
            assert_eq!(*host::message_wait(), 0);
            assert_eq!(*host::progress_target(), 1);
            assert_eq!(
                *host::message_flags(),
                retired::POLICY_FLAGS[0] | retired::POLICY_FLAGS[2] | retired::POLICY_FLAGS[3]
            );

            ptr::write(
                host::messages_option().cast_mut(),
                c"wait:100,history:50".as_ptr().cast_mut().cast(),
            );
            assert_eq!(policy(), 1);
            assert_eq!(*host::maximum(), 50);
            assert_eq!(*host::message_wait(), 100);
            assert_eq!(*host::progress_target(), 0);
            assert_eq!(
                *host::message_flags(),
                retired::POLICY_FLAGS[1] | retired::POLICY_FLAGS[2]
            );

            *host::maximum() = saved.0;
            *host::message_flags() = saved.1;
            *host::message_wait() = saved.2;
            *host::progress_target() = saved.3;
            ptr::write(host::messages_option().cast_mut(), saved.4);
        }
    }

    #[test]
    fn test_message_dialog_alloc_hotkeys_and_text() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
        unsafe {
            let saved_text = *host::confirm_text();
            let saved_buttons = *host::confirm_buttons();
            let saved_ext = *host::ui_ext().add(4);
            *host::confirm_text() = ptr::null_mut();
            *host::confirm_buttons() = ptr::null_mut();
            *host::ui_ext().add(4) = false;

            let cases: [(&core::ffi::CStr, &[bool]); 6] = [
                (c"Yes\nNo", &[false, false]),
                (c"&Yes\n&No", &[true, true]),
                (c"예\n아니오", &[false, false]),
                (c"&예\n&아니오", &[true, true]),
                (c"A&&B\nCancel", &[true, false]),
                (c"A\nB\nC\nD", &[false, false, false, false]),
            ];
            for (buttons, expected_flags) in cases {
                let mut has_hotkey = [false; 30];
                let hotkeys_buf = dialog_alloc(
                    c"message".as_ptr().cast(),
                    buttons.as_ptr().cast(),
                    has_hotkey.as_mut_ptr(),
                );
                assert!(!hotkeys_buf.is_null());
                assert!(!(*host::confirm_buttons()).is_null());
                let text_out = core::ffi::CStr::from_ptr((*host::confirm_text()).cast())
                    .to_str()
                    .unwrap();
                assert_eq!(text_out, "\nmessage\n");
                assert_eq!(&has_hotkey[..expected_flags.len()], expected_flags);

                reovim_base::allocation::ops::free(hotkeys_buf.cast());
                reovim_base::allocation::ops::free((*host::confirm_text()).cast());
                reovim_base::allocation::ops::free((*host::confirm_buttons()).cast());
                *host::confirm_text() = ptr::null_mut();
                *host::confirm_buttons() = ptr::null_mut();
            }

            // With ext_messages enabled (ui.extensions[4] == true), no surrounding newlines.
            *host::ui_ext().add(4) = true;
            let mut has_hotkey = [false; 30];
            let hotkeys_buf = dialog_alloc(
                c"한글🙂\nother".as_ptr().cast(),
                c"&Yes\n&No".as_ptr().cast(),
                has_hotkey.as_mut_ptr(),
            );
            let text_out = core::ffi::CStr::from_ptr((*host::confirm_text()).cast())
                .to_str()
                .unwrap();
            assert_eq!(text_out, "한글🙂\nother");
            reovim_base::allocation::ops::free(hotkeys_buf.cast());
            reovim_base::allocation::ops::free((*host::confirm_text()).cast());
            reovim_base::allocation::ops::free((*host::confirm_buttons()).cast());

            *host::confirm_text() = saved_text;
            *host::confirm_buttons() = saved_buttons;
            *host::ui_ext().add(4) = saved_ext;
        }
    }

    #[test]
    fn test_message_trunc_string_ascii_multibyte_and_alias() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
        unsafe {
            let chartab_ptr = crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab().cast_mut();
            let mut saved_chartab = [0u8; 256];
            ptr::copy_nonoverlapping(chartab_ptr, saved_chartab.as_mut_ptr(), 256);
            for i in 0..256 {
                *chartab_ptr.add(i) = 1;
            }
            *chartab_ptr.add(b'\t' as usize) = 2;
            let saved_arabic = *host::arabic();
            let saved_bidi = *host::bidi();
            let saved_display_flags = *host::display_flags();
            *host::arabic().cast_mut() = 0;
            *host::bidi().cast_mut() = 0;
            *host::display_flags().cast_mut() = 0;

            // Empty string
            let mut out = [0x5Au8; 64];
            truncate(c"".as_ptr().cast(), out.as_mut_ptr(), 10, 64);
            assert_eq!(out[0], 0);

            // Short string fits without ellipsis
            truncate(c"abcdef".as_ptr().cast(), out.as_mut_ptr(), 20, 64);
            assert_eq!(
                core::ffi::CStr::from_ptr(out.as_ptr().cast()).to_bytes(),
                b"abcdef"
            );

            // Long ASCII truncated with middle "..."
            let long = c"012345678901234567890123456789";
            truncate(long.as_ptr().cast(), out.as_mut_ptr(), 11, 64);
            assert_eq!(
                core::ffi::CStr::from_ptr(out.as_ptr().cast()).to_bytes(),
                b"0123...6789"
            );

            // In-place aliasing (text == output) matches out-of-place result
            let mut aliased = [0u8; 64];
            aliased[..long.to_bytes_with_nul().len()].copy_from_slice(long.to_bytes_with_nul());
            let ptr_in = aliased.as_ptr();
            truncate(ptr_in, aliased.as_mut_ptr(), 11, 64);
            assert_eq!(
                core::ffi::CStr::from_ptr(aliased.as_ptr().cast()).to_bytes(),
                b"0123...6789"
            );

            // Small capacity never overflows and always NUL-terminates
            let mut tiny = [0x5Au8; 4];
            truncate(long.as_ptr().cast(), tiny.as_mut_ptr(), 11, 4);
            assert_eq!(tiny[3], 0);

            ptr::copy_nonoverlapping(saved_chartab.as_ptr(), chartab_ptr, 256);
            *host::arabic().cast_mut() = saved_arabic;
            *host::bidi().cast_mut() = saved_bidi;
            *host::display_flags().cast_mut() = saved_display_flags;
        }
    }

    #[test]
    fn truncate_prefix_offset_marks_leading_angle_bracket() {
        let mut buf = b"abcdefghij".to_vec();
        let off = super::truncate_prefix_offset(&mut buf, 5, 10, |_| 1, |_| 1);
        assert_eq!(off, 5);
        assert_eq!(&buf[off..], b"<ghij");

        let mut short = b"abc".to_vec();
        assert_eq!(
            super::truncate_prefix_offset(&mut short, 5, 3, |_| 1, |_| 1),
            0
        );
        assert_eq!(&short, b"abc");
    }

    #[test]
    fn format_i32_cstr_and_copy_special_parts_into_work() {
        let mut buf = [0xffu8; 20];
        let idx = super::format_i32_cstr(0, &mut buf);
        assert_eq!(&buf[idx..], b"0\0");
        let idx = super::format_i32_cstr(-42, &mut buf);
        assert_eq!(&buf[idx..], b"-42\0");
        let idx = super::format_i32_cstr(i32::MIN, &mut buf);
        assert_eq!(&buf[idx..], b"-2147483648\0");

        let parts: [&[u8]; 3] = [b"<CR>", b"abc", b"<Esc>"];
        let mut iter = parts.into_iter();
        let mut out = [0xffu8; 10];
        let n = super::copy_special_parts_into(&mut out, || iter.next());
        assert_eq!(&out[..n + 1], b"<CR>abc\0");

        assert_eq!(super::empty_array().size, 0);
        assert_eq!(super::integer(7).kind, 2);
    }

    #[test]
    fn dialog_button_measurement_and_hotkey_lookup_work() {
        let utf8_len = |s: &[u8]| {
            core::str::from_utf8(s)
                .ok()
                .and_then(|t| t.chars().next())
                .map_or(1, char::len_utf8)
        };
        let utf8_char = |s: &[u8]| {
            core::str::from_utf8(s)
                .ok()
                .and_then(|t| t.chars().next())
                .map_or_else(|| i32::from(s[0]), |c| c as i32)
        };
        let mut hotkeys = [false; 30];
        let (btn_len, hk_len) =
            super::measure_dialog_buttons(b"&Yes\n&No\nCancel", &mut hotkeys, 6, utf8_len);
        assert!(hotkeys[0]);
        assert!(hotkeys[1]);
        assert!(!hotkeys[2]);
        assert_eq!(hk_len, 19);
        assert_eq!(btn_len, b"&Yes\n&No\nCancel".len() + 3 + 6 + 2);

        assert_eq!(
            super::find_dialog_hotkey(b"ync", i32::from(b'n'), utf8_char, utf8_len),
            Some(2)
        );
        assert_eq!(
            super::find_dialog_hotkey(b"ync", i32::from(b'x'), utf8_char, utf8_len),
            None
        );
    }

    #[test]
    fn safe_message_formatters_replace_snprintf() {
        let mut buf = [0xffu8; 32];
        let n = super::format_error_in_name(b"init.lua", &mut buf);
        assert_eq!(&buf[..n + 1], b"Error in init.lua:\0");

        let n = super::format_error_line_num(7, &mut buf);
        assert_eq!(&buf[..n + 1], b"line    7:\0");
        let n = super::format_error_line_num(12345, &mut buf);
        assert_eq!(&buf[..n + 1], b"line 12345:\0");

        let mut pct = [0xffu8; 10];
        let n = super::format_progress_percent(5, &mut pct);
        assert_eq!(&pct[..n + 1], b"  5% \0");
        let n = super::format_progress_percent(100, &mut pct);
        assert_eq!(&pct[..n + 1], b"100% \0");

        let n = super::format_confirm_text(b"Save?", false, &mut buf);
        assert_eq!(&buf[..n + 1], b"\nSave?\n\0");
        let n = super::format_confirm_text(b"Save?", true, &mut buf);
        assert_eq!(&buf[..n + 1], b"Save?\0");
    }

    #[test]
    fn out_special_and_coffee_helpers_work() {
        assert!(super::should_use_space_label(true, b' ', b'a'));
        assert!(super::should_use_space_label(false, b' ', 0));
        assert!(!super::should_use_space_label(false, b' ', b'a'));
        assert!(!super::should_use_space_label(true, b'x', 0));
        assert_eq!(super::special_part_highlight(2, 1, 99), 99);
        assert_eq!(super::special_part_highlight(1, 1, 99), 0);
        assert_eq!(super::special_part_highlight(2, 2, 99), 0);
        assert!(super::is_coffee_make_arg(b"coffee"));
        assert!(super::is_coffee_make_arg(b"coffee!"));
        assert!(!super::is_coffee_make_arg(b"tea"));
    }
}
