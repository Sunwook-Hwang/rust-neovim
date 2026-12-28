//! Run editor diffs against in-memory inputs, a diff expression or temporary files.
use super::engine;
use crate::{
    environment::{access::env_exists, os_unsetenv},
    filesystem::operations::os_remove,
    os_shell::reovim_call_shell as call_shell,
    upcalls_l4_eval::reovim_upcall_l4e_append_redir as append_redir,
    value::window::{WriteName, control::frames_locked, reovim_buf_write},
};
use core::ffi::CStr;
use reovim_base::buffer_store::BufferNumber;
use reovim_base::diff_external::{
    build_diff_command_buf, is_external_diff_header, normalize_write_end,
};
use reovim_base::globals_retired::{CMDMOD_FLAGS, cmdmod};
use reovim_base::option_text::OptionText;
use reovim_base::text_file::{LineReader, path_of};
use reovim_base::typed_refs::{LiveBuffer, buf};
use std::ffi::CString;
use std::io::Write;

pub(super) struct Input {
    pub filename: Option<CString>,
    pub memory: Vec<u8>,
}

pub(super) struct Output {
    pub filename: Option<CString>,
    pub hunks: Vec<super::hunk::Hunk>,
}

pub(super) struct Io {
    pub original: Input,
    pub new: Input,
    pub output: Output,
    pub internal: bool,
}

impl Io {
    pub(super) fn new(internal: bool) -> Self {
        Self {
            original: Input {
                filename: None,
                memory: Vec::new(),
            },
            new: Input {
                filename: None,
                memory: Vec::new(),
            },
            output: Output {
                filename: None,
                hunks: Vec::new(),
            },
            internal,
        }
    }
}

pub(super) struct Files {
    pub error: fn(i32),
}

pub(super) fn reovim_diff_write(
    buf: LiveBuffer<'_>,
    input: &mut Input,
    start: i32,
    mut end: i32,
) -> bool {
    let Some(filename) = input.filename.as_deref() else {
        let Some(text) = engine::write_buffer(
            buf,
            start,
            end,
            reovim_base::diff_state::diff_flags() & 4 != 0,
        ) else {
            return false;
        };
        input.memory = text.unwrap_or_default();
        return true;
    };
    if frames_locked() {
        return false;
    }
    if end < 0 {
        end = buf.line_count();
    }
    let number = BufferNumber::of(buf);
    let mut buf = buf.to_mut();
    let saved_no_lines = buf.as_ref().has_no_lines();
    let saved_format = buf.replace_text(buf::FILEFORMAT, Some(OptionText::copy_of(b"unix")));
    // The pinned editor stores this snapshot in a C bool.
    let had_modifiers = cmdmod.int(CMDMOD_FLAGS) != 0;
    cmdmod.set_int(CMDMOD_FLAGS, cmdmod.int(CMDMOD_FLAGS) | 0x0800);
    let (write_end, set_empty) = normalize_write_end(start, end);
    if set_empty {
        crate::storage::memline::set_has_no_lines(&mut buf, true);
    }
    let result = reovim_buf_write(
        buf,
        WriteName::File(filename),
        None,
        start,
        write_end,
        None,
        false,
        false,
        false,
        true,
    );
    cmdmod.set_int(CMDMOD_FLAGS, i32::from(had_modifiers));
    let Some(mut buf) = number.get_mut() else {
        // The FilterWrite autocommands have wiped it out; `saved_format` drops here.
        return false;
    };
    buf.set_text(buf::FILEFORMAT, saved_format);
    crate::storage::memline::set_has_no_lines(&mut buf, saved_no_lines);
    result != 0
}

pub(super) fn reovim_diff_file(io: &mut Io, h: &Files) -> bool {
    if reovim_base::option_values::DIFFEXPR.first_byte() != 0 {
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_diff(
            io.original.filename.as_deref(),
            io.new.filename.as_deref(),
            io.output.filename.as_deref(),
        );
        return true;
    }
    let flags = reovim_base::diff_state::diff_flags();
    if io.internal {
        let ok = engine::diff_texts(
            &io.original.memory,
            &io.new.memory,
            reovim_base::diff_state::diff_algorithm(),
            flags,
            |hunk| io.output.hunks.push(hunk),
        );
        if !ok {
            (h.error)(0);
        }
        return ok;
    }
    let (Some(a), Some(b), Some(out)) = (
        io.original.filename.as_deref(),
        io.new.filename.as_deref(),
        io.output.filename.as_deref(),
    ) else {
        return false;
    };
    if env_exists(c"DIFF_OPTIONS", true) {
        os_unsetenv(c"DIFF_OPTIONS");
    }
    let redirect = reovim_base::option_values::SHELLREDIR.read();
    let redir = redirect.to_bytes();
    let mut cmd = build_diff_command_buf(
        a.to_bytes(),
        b.to_bytes(),
        out.to_bytes().len(),
        redir.len(),
        flags,
        reovim_base::diff_state::diff_a_works() != 0,
    );
    append_redir(&mut cmd, redir, out.to_bytes());
    drop(redirect);
    crate::autocmd::block_autocmds();
    call_shell(CStr::from_bytes_until_nul(&cmd).ok(), 13, None);
    crate::autocmd::unblock_autocmds();
    true
}

fn write_sample(path: &CStr, line: &[u8; 6]) -> Option<bool> {
    let mut file = std::fs::File::create(path_of(path)).ok()?;
    Some(file.write_all(line).is_ok())
}

pub(super) fn reovim_check_external_diff(io: &mut Io, h: &Files) -> bool {
    let mut io_error = false;
    loop {
        let mut ok = false;
        let first = io
            .original
            .filename
            .as_deref()
            .and_then(|a| write_sample(a, b"line1\n"));
        if let Some(first_ok) = first {
            io_error |= !first_ok;
            let second = io
                .new
                .filename
                .as_deref()
                .and_then(|b| write_sample(b, b"line2\n"));
            if let Some(second_ok) = second {
                io_error |= !second_ok;
                let output = if reovim_diff_file(io, h) {
                    io.output.filename.as_deref().and_then(LineReader::open)
                } else {
                    None
                };
                if let Some(mut reader) = output {
                    let mut line = [0u8; 50];
                    while !reader.read_line(&mut line) {
                        ok |= is_external_diff_header(&line);
                    }
                } else {
                    io_error = true;
                }
                if let Some(out) = io.output.filename.as_deref() {
                    os_remove(out);
                }
                if let Some(b) = io.new.filename.as_deref() {
                    os_remove(b);
                }
            } else {
                io_error = true;
            }
            if let Some(a) = io.original.filename.as_deref() {
                os_remove(a);
            }
        } else {
            io_error = true;
        }
        if reovim_base::option_values::DIFFEXPR.first_byte() == 0
            && reovim_base::diff_state::diff_a_works() == -1
        {
            reovim_base::diff_state::set_diff_a_works(i32::from(ok));
            if !ok {
                continue;
            }
        }
        if !ok {
            if io_error {
                (h.error)(1);
            }
            (h.error)(2);
            reovim_base::diff_state::set_diff_a_works(-1);
        }
        return ok;
    }
}
