//! Reads the tags files and collects the lines that match.
use super::{
    matching::Candidate,
    stream::{MatchArgs, SearchInfo, State, cstr_bytes},
};
use core::{ffi::CStr, ptr};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TagFileError {
    FormatError,
    NotSorted,
}

fn format_tag_file_error(dst: &mut [u8], kind: TagFileError, filename: Option<&[u8]>) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let max_len = dst.len() - 1;
    let mut pos = 0usize;
    let mut push = |bytes: &[u8]| {
        let take = bytes.len().min(max_len - pos);
        dst[pos..pos + take].copy_from_slice(&bytes[..take]);
        pos += take;
    };
    let arg = filename.unwrap_or(b"[NULL]");
    match kind {
        TagFileError::FormatError => {
            push(b"E431: Format error in tags file \"");
            push(arg);
            push(b"\"");
        }
        TagFileError::NotSorted => {
            push(b"E432: Tags file not sorted: ");
            push(arg);
        }
    }
    dst[pos] = 0;
    pos
}

fn format_position_error(dst: &mut [u8], offset: i64) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let max_len = dst.len() - 1;
    let mut pos = 0usize;
    let mut push = |bytes: &[u8]| {
        let take = bytes.len().min(max_len - pos);
        dst[pos..pos + take].copy_from_slice(&bytes[..take]);
        pos += take;
    };
    push(b"Before byte ");
    let mut tmp = [0u8; 24];
    let mut start = tmp.len();
    let mut mag = offset.unsigned_abs();
    loop {
        start -= 1;
        tmp[start] = b'0' + (mag % 10) as u8;
        mag /= 10;
        if mag == 0 {
            break;
        }
    }
    if offset < 0 {
        start -= 1;
        tmp[start] = b'-';
    }
    push(&tmp[start..]);
    dst[pos] = 0;
    pos
}

fn format_error(kind: i32, filename: Option<&[u8]>) {
    if crate::message::reovim_emsg_not_now() != 0 {
        return;
    }
    let cap = crate::message::host::io_capacity();
    if cap == 0 {
        return;
    }
    let mut dst = vec![0u8; cap];
    let err_kind = if kind == 0 {
        TagFileError::FormatError
    } else {
        TagFileError::NotSorted
    };
    let n = format_tag_file_error(&mut dst, err_kind, filename);
    crate::message::semsg_bytes(&dst[..n]);
}
fn position_error(offset: i64) {
    if crate::message::reovim_emsg_not_now() != 0 {
        return;
    }
    let cap = crate::message::host::io_capacity();
    if cap == 0 {
        return;
    }
    let mut dst = vec![0u8; cap];
    let n = format_position_error(&mut dst, offset);
    crate::message::semsg_bytes(&dst[..n]);
}
/// Pure Safe Rust formatter for `"Searching tags file <filename>\0"`.
fn format_searching_tags(dst: &mut [u8], filename: Option<&[u8]>) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let max_len = dst.len() - 1;
    let mut pos = 0usize;
    for part in [
        b"Searching tags file ".as_slice(),
        filename.unwrap_or(b"[NULL]"),
    ] {
        let take = part.len().min(max_len - pos);
        dst[pos..pos + take].copy_from_slice(&part[..take]);
        pos += take;
    }
    dst[pos] = 0;
    pos
}

/// Pure Safe Rust bucket selector for tag match priority (`0..16`).
#[inline]
fn tag_match_bucket(static_tag: bool, current: bool, ic_mismatch: bool, regexp: bool) -> usize {
    let mut bucket = if static_tag {
        if current { 0 } else { 3 }
    } else if current {
        1
    } else {
        2
    };
    if ic_mismatch {
        bucket += 4;
    }
    if regexp {
        bucket += 8;
    }
    bucket
}

fn searching(filename: Option<&[u8]>) {
    crate::message::reovim_verbose_enter();
    let cap = crate::message::host::io_capacity();
    let mut dst = vec![0u8; cap];
    let n = format_searching_tags(&mut dst, filename);
    crate::message::smsg_bytes(0, &dst[..n]);
    crate::message::reovim_verbose_leave();
}
/// Adds the tag of the line just read to the matches, unless they have it.
fn add(s: &mut State, t: &Candidate, a: &MatchArgs, buffer_file: Option<&CStr>) {
    let line = cstr_bytes(&s.line);
    let filename = cstr_bytes(&s.filename);
    let command = &line[t.command..];
    let current =
        super::files::is_current_file(&line[t.name_end + 1..t.filename_end], filename, buffer_file);
    let other_case = s.pattern.matched.ic && !a.exact_case;
    let static_tag = super::is_static_tag_command(command);
    let bucket = tag_match_bucket(static_tag, current, other_case, a.regexp) as u8;
    let name = &line[..t.name_end];
    if s.help_only {
        let offset = if a.regexp { a.offset } else { 0 };
        let rank = reovim_base::help_subject::match_rank(name, offset, !a.exact_case) + s.priority;
        s.found.add_name(bucket, rank, &[name, b"@", &s.language]);
    } else if s.flags & 2 == 0 {
        if crate::paths::native::backslash_filenames() {
            let mut filename = filename.to_vec();
            super::files::adjust_slashes(&mut filename);
            s.found.add_line(bucket, &filename, line);
        } else {
            s.found.add_line(bucket, filename, line);
        }
    } else if s.search_pattern {
        // The search pattern of the tag, without its `/^`.
        let end = |byte: &u8| matches!(byte, b'\r' | b'\n' | b'$');
        if command.starts_with(b"/")
            && let len = command.iter().position(end).unwrap_or(command.len())
            && len > 2
        {
            s.found.add_name(bucket, 0, &[&command[2..len]]);
        }
        s.search_pattern = false;
    } else {
        s.found.add_name(bucket, 0, &[name]);
        if reovim_base::live_state::mode_state() & 16 != 0 {
            s.search_pattern = reovim_base::option_values::SHOWFULLTAG.get();
        }
    }
}
fn all(s: &mut State, a: &mut MatchArgs, buffer_file: Option<&CStr>) {
    {
        let mut tag = Candidate::default();
        let mut info = SearchInfo::default();
        loop {
            if s.state == 2 || s.state == 3 {
                crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
            } else {
                crate::upcalls_l5_input::reovim_upcall_l5i_os_fast_breakcheck();
            }
            if s.flags & 64 != 0 {
                crate::upcalls_l5_input::reovim_upcall_l5i_compl_check_keys(30, false);
            }
            if reovim_base::editor_globals::got_int()
                || crate::upcalls_l5_input::reovim_upcall_l5i_compl_interrupted()
            {
                s.stop = true;
                break;
            }
            if s.minimum == 300 && s.found.len() >= 300 {
                s.stop = true;
                break;
            }
            if !s.search_pattern {
                let status = super::stream::reovim_tag_next_line(s, &mut info);
                if status == 3 {
                    continue;
                }
                if status == 2 {
                    break;
                }
            }
            if s.conversion.kind != 0 {
                super::stream::reovim_tag_convert_line(s);
            }
            if s.state == 0
                && !super::stream::reovim_tag_stream_start(s, &mut a.sorted_case, &mut info)
            {
                continue;
            }
            if s.line.len() >= 2 && s.line[s.line.len() - 2] != 0 {
                let new_len = s.line.len() * 2;
                s.line.resize(new_len, 0);
                if (s.state == 4 || s.state == 1)
                    && let Some(file) = s.file.as_mut()
                {
                    file.seek(info.current);
                }
                info.current = 0;
                continue;
            }
            let result = super::matching::reovim_tag_parse_candidate(s, &mut tag, a, &mut info);
            if result == 4 {
                continue;
            }
            if result == 3 {
                break;
            }
            if result == 2 {
                format_error(0, Some(cstr_bytes(&s.filename)));
                let offset = s.file.as_ref().map_or(0, super::stream::TagReader::tell);
                position_error(offset);
                s.stop = true;
                return;
            }
            if super::matching::reovim_tag_match_candidate(s, &tag, a) {
                add(s, &tag, a, buffer_file);
            }
        }
    }
}
pub(super) fn reovim_tag_in_file(s: &mut State, buffer_file: Option<&CStr>) {
    let mut args = MatchArgs::for_flags(s.flags);
    s.conversion.kind = 0;
    s.sorted = 0;
    s.file = None;
    if crate::value::window::host::curbuf_live()
        .is_some_and(|b| b.read(reovim_state::typed_refs::buf::HELP))
        && !super::stream::reovim_tag_help_init(s)
    {
        return;
    }
    s.file = super::stream::open_tag_reader(cstr_bytes(&s.filename));
    if s.file.is_none() {
        return;
    }
    if reovim_base::option_values::VERBOSE.get() >= 5 {
        searching(Some(cstr_bytes(&s.filename)));
    }
    s.opened = true;
    s.state = 0;
    all(s, &mut args, buffer_file);
    s.file = None;
    if s.conversion.kind != 0 {
        // SAFETY: `s.conversion` was initialized on the editor main thread and is torn down once.
        unsafe {
            crate::value::mbyte::reovim_convert_setup_ext(
                ptr::addr_of_mut!(s.conversion).cast(),
                ptr::null_mut(),
                true,
                ptr::null_mut(),
                true,
            );
        }
    }
    if args.sort_error {
        format_error(1, Some(cstr_bytes(&s.filename)));
    }
    if s.found.len() >= s.minimum as usize {
        s.stop = true;
    }
}

#[cfg(test)]
mod tag_collect_format_tests {
    use super::{
        TagFileError, format_position_error, format_searching_tags, format_tag_file_error,
        tag_match_bucket,
    };

    #[test]
    fn format_tag_file_and_position_errors_handle_raw_bytes_and_i64() {
        let mut buf = [0xffu8; 64];
        let n = format_tag_file_error(&mut buf, TagFileError::FormatError, Some(b"t\xff"));
        assert_eq!(
            &buf[..n + 1],
            b"E431: Format error in tags file \"t\xff\"\0"
        );

        let n = format_tag_file_error(&mut buf, TagFileError::NotSorted, None);
        assert_eq!(&buf[..n + 1], b"E432: Tags file not sorted: [NULL]\0");

        let n = format_position_error(&mut buf, 123456789012);
        assert_eq!(&buf[..n + 1], b"Before byte 123456789012\0");
    }

    #[test]
    fn format_searching_tags_and_bucket_match_c_behavior() {
        let mut buf = [0xffu8; 40];
        let n = format_searching_tags(&mut buf, Some(b"tags"));
        assert_eq!(&buf[..n + 1], b"Searching tags file tags\0");
        let n = format_searching_tags(&mut buf, None);
        assert_eq!(&buf[..n + 1], b"Searching tags file [NULL]\0");

        assert_eq!(tag_match_bucket(true, true, false, false), 0);
        assert_eq!(tag_match_bucket(false, true, false, false), 1);
        assert_eq!(tag_match_bucket(false, false, false, false), 2);
        assert_eq!(tag_match_bucket(true, false, false, false), 3);
        assert_eq!(tag_match_bucket(false, true, true, true), 1 + 4 + 8);
    }
}
