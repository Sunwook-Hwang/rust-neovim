//! Assemble and display the file summary after a successful or partial read.
use super::{
    messages as file_messages,
    read_lines::DOS,
    read_stream::{Input, Output},
    retired::{FileInputKind, FileInputMsg},
};
use crate::{
    message::{reovim_msg_putchar, reovim_msg_trunc, reovim_set_keep_msg},
    options::reovim_shortmess,
};
use core::{ffi::CStr, ptr};

fn format_read_error_tag(conv_error: i32, illegal: i32) -> Option<String> {
    if conv_error != 0 {
        Some(format!(
            "[CONVERSION ERROR in line {}]",
            i64::from(conv_error)
        ))
    } else if illegal > 0 {
        Some(format!("[ILLEGAL BYTE in line {}]", i64::from(illegal)))
    } else {
        None
    }
}

pub(super) fn report(
    out: &Output,
    source: &Input,
    short: Option<&CStr>,
    line_count: i32,
    no_eol: i32,
    kind: FileInputKind,
) {
    // SAFETY: Runs on the editor main thread with initialized message I/O buffer and live `curbuf`.
    unsafe {
        let current = crate::value::window::host::curbuf_live();
        let buffer = crate::message::host::io_buffer();
        let capacity = crate::message::host::io_capacity();
        let mut tagged = false;
        {
            let io_buf = core::slice::from_raw_parts_mut(buffer, capacity);
            file_messages::quoted(io_buf, current, short);
            let mut append = |msg: FileInputMsg| {
                file_messages::append_cstr_bytes(io_buf, msg.as_cstr().to_bytes());
                tagged = true;
            };
            if let Some(tag) = kind.special_tag() {
                append(tag);
            }
            if current.is_some_and(|b| b.read(reovim_base::typed_refs::buf::READONLY) != 0) {
                append(if reovim_shortmess(i32::from(b'r')) {
                    FileInputMsg::Ro
                } else {
                    FileInputMsg::ReadOnly
                });
            }
            if no_eol != 0 {
                append(FileInputMsg::NoEol);
            }
            if out.format_error == DOS {
                append(FileInputMsg::CrMissing);
            }
            if out.splits != 0 {
                append(FileInputMsg::LongLinesSplit);
            }
            if out.not_converted {
                append(FileInputMsg::NotConverted);
            } else if out.converted {
                append(FileInputMsg::Converted);
            }
            if let Some(tag) = format_read_error_tag(out.conv_error, out.illegal) {
                file_messages::append_cstr_bytes(io_buf, tag.as_bytes());
                tagged = true;
            } else if out.error {
                append(FileInputMsg::ReadErrors);
            }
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
            || (reovim_base::editor_globals::msg_scrolled() != 0
                && !reovim_base::editor_globals::need_wait_return())
        {
            reovim_set_keep_msg(shown, 0);
        }
        reovim_base::editor_globals::set_msg_scrolled_ign(false);
    }
}

#[cfg(test)]
mod tests {
    use super::format_read_error_tag;

    #[test]
    fn format_read_error_tag_prioritizes_conv_error_over_illegal_byte() {
        assert_eq!(
            format_read_error_tag(7, 3).as_deref(),
            Some("[CONVERSION ERROR in line 7]")
        );
        assert_eq!(
            format_read_error_tag(0, 12).as_deref(),
            Some("[ILLEGAL BYTE in line 12]")
        );
        assert_eq!(format_read_error_tag(0, 0), None);
    }
}
