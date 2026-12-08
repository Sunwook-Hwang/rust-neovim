//! Assemble and display the file summary after a successful or partial read.
use super::{
    messages as file_messages,
    read_lines::DOS,
    read_stream::{Input, Output},
};
use crate::{
    message::{reovim_msg_putchar, reovim_msg_trunc, reovim_set_keep_msg},
    options::reovim_shortmess,
    text::{length, reovim_text_strlcat},
};
use core::ptr;

use crate::ffi::libc_ext::snprintf;

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn report(
    out: &Output,
    source: &Input,
    short: *mut u8,
    line_count: i32,
    no_eol: i32,
    kind: i32,
    translate: unsafe extern "C" fn(i32) -> *const u8,
) {
    unsafe {
        let current = *crate::value::window::host::current_buf();
        let buffer = crate::message::host::io_buffer();
        let capacity = crate::message::host::io_capacity();
        file_messages::quoted(buffer, capacity, current, short);
        let mut tagged = false;
        let mut append = |tag| {
            reovim_text_strlcat(buffer, translate(tag), capacity);
            tagged = true;
        };
        if (1..=3).contains(&kind) {
            append(kind + 9);
        }
        if reovim_base::typed_refs::LiveBuffer::from_raw(current)
            .is_some_and(|b| b.read(reovim_base::typed_refs::buf::READONLY) != 0)
        {
            append(if reovim_shortmess(i32::from(b'r')) {
                13
            } else {
                14
            });
        }
        if no_eol != 0 {
            append(15);
        }
        if out.format_error == DOS {
            append(16);
        }
        if out.splits != 0 {
            append(17);
        }
        if out.not_converted {
            append(18);
        } else if out.converted {
            append(19);
        }
        let error_line = if out.conv_error != 0 {
            Some((20, out.conv_error))
        } else if out.illegal > 0 {
            Some((21, out.illegal))
        } else {
            if out.error {
                append(22);
            }
            None
        };
        if let Some((tag, line)) = error_line {
            let len = length(buffer);
            snprintf(
                buffer.add(len),
                capacity - len,
                translate(tag),
                i64::from(line),
            );
            tagged = true;
        }
        tagged |= file_messages::format(out.format);
        file_messages::count(i32::from(tagged), line_count, out.bytes);

        reovim_base::allocation::ops::free(
            crate::message::host::kept().replace(ptr::null_mut()).cast(),
        );
        reovim_base::editor_globals::set_msg_scrolled_ign(true);
        let internal = source.stdin() || source.buffer();
        let mut shown = ptr::null_mut();
        if !internal {
            if reovim_base::editor_globals::msg_col() > 0 {
                reovim_msg_putchar(i32::from(b'\r'));
            }
            shown = reovim_msg_trunc(buffer, false, 0);
        }
        if internal
            || reovim_base::editor_globals::restart_edit() != 0
            || (*crate::message::host::scrolled() != 0 && !*crate::message::host::wait_return())
        {
            reovim_set_keep_msg(shown, 0);
        }
        reovim_base::editor_globals::set_msg_scrolled_ign(false);
    }
}
