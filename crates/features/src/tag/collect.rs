//! Packed tag records and file scanning share the same Rust state owner.
use super::{
    Pointers,
    stream::{MatchArgs, SearchInfo, State},
};
use core::{ffi::c_void, mem, ptr};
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

fn format_error(kind: i32, filename: *const u8) {
    // SAFETY: `filename` is a valid NUL-terminated tag filename on the editor main thread.
    unsafe {
        if crate::message::reovim_emsg_not_now() != 0 {
            return;
        }
        let cap = crate::message::host::io_capacity();
        if cap == 0 {
            return;
        }
        let dst = core::slice::from_raw_parts_mut(crate::message::host::error_buffer(), cap);
        let err_kind = if kind == 0 {
            TagFileError::FormatError
        } else {
            TagFileError::NotSorted
        };
        let fname =
            (!filename.is_null()).then(|| core::ffi::CStr::from_ptr(filename.cast()).to_bytes());
        format_tag_file_error(dst, err_kind, fname);
        crate::message::semsg_bytes(
            core::ffi::CStr::from_bytes_until_nul(dst)
                .unwrap_or(c"")
                .to_bytes(),
        );
    }
}
fn position_error(offset: i64) {
    // SAFETY: Main-thread error message buffer and formatting are initialized.
    unsafe {
        if crate::message::reovim_emsg_not_now() != 0 {
            return;
        }
        let cap = crate::message::host::io_capacity();
        if cap == 0 {
            return;
        }
        let dst = core::slice::from_raw_parts_mut(crate::message::host::error_buffer(), cap);
        format_position_error(dst, offset);
        crate::message::semsg_bytes(
            core::ffi::CStr::from_bytes_until_nul(dst)
                .unwrap_or(c"")
                .to_bytes(),
        );
    }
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

/// Pure Safe Rust formatter matching C `snprintf(dst, dst.len(), "%06d", rank)`.
fn format_help_rank(dst: &mut [u8], rank: i32) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let max_len = dst.len() - 1;
    let mut tmp = [0u8; 16];
    let mut start = tmp.len();
    let mut mag = i64::from(rank).unsigned_abs();
    loop {
        start -= 1;
        tmp[start] = b'0' + (mag % 10) as u8;
        mag /= 10;
        if mag == 0 {
            break;
        }
    }
    let digits = &tmp[start..];
    let neg = rank < 0;
    let total_width = (digits.len() + usize::from(neg)).max(6);
    let zeros = total_width - digits.len() - usize::from(neg);
    let mut pos = 0usize;
    if neg && pos < max_len {
        dst[pos] = b'-';
        pos += 1;
    }
    let z_take = zeros.min(max_len - pos);
    dst[pos..pos + z_take].fill(b'0');
    pos += z_take;
    let d_take = digits.len().min(max_len - pos);
    dst[pos..pos + d_take].copy_from_slice(&digits[..d_take]);
    pos += d_take;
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
    // SAFETY: Message IO buffer and verbose hooks are live on the editor main thread.
    unsafe {
        crate::message::reovim_verbose_enter();
        let cap = crate::message::host::io_capacity();
        if cap > 0 {
            let dst = core::slice::from_raw_parts_mut(crate::message::host::io_buffer(), cap);
            format_searching_tags(dst, filename);
        }
        crate::message::smsg_bytes(
            0,
            core::ffi::CStr::from_ptr(crate::message::host::io_buffer().cast()).to_bytes(),
        );
        crate::message::reovim_verbose_leave();
    }
}
fn add(s: &mut State, t: &mut Pointers, a: &mut MatchArgs, buffer_file: *mut u8, hash: &mut usize) {
    // SAFETY: Caller passes valid `Pointers`, optional `buffer_file`, and `frame` on the main thread.
    unsafe {
        let current = super::files::reovim_tag_current_file(
            t.filename,
            t.filename_end,
            s.filename.as_mut_ptr(),
            buffer_file,
        ) != 0;
        let static_tag = super::static_tag(t);
        let bucket = tag_match_bucket(
            static_tag,
            current,
            s.pattern.matched.ic && !a.exact_case,
            a.regexp,
        );
        let record;
        if s.help_only {
            let name = core::slice::from_raw_parts(t.name, t.name_end.offset_from(t.name) as usize);
            let len = name.len();
            let size = len + 15;
            record = crate::regex::alloc(size).cast::<u8>();
            ptr::copy_nonoverlapping(t.name, record, len);
            *record.add(len) = b'@';
            let lang = s.language.as_ptr();
            ptr::copy_nonoverlapping(lang, record.add(len + 1), crate::text::length(lang) + 1);
            let offset = if a.regexp { a.offset } else { 0 };
            let rank =
                reovim_base::help_subject::match_rank(name, offset, !a.exact_case) + s.priority;
            let rank_dst = core::slice::from_raw_parts_mut(record.add(len + 4), size - (len + 4));
            format_help_rank(rank_dst, rank);
        } else if s.flags & 2 != 0 {
            if s.search_pattern {
                let command = t.command;
                let mut end = command;
                if *end == b'/' {
                    while *end != 0 && *end != b'\r' && *end != b'\n' && *end != b'$' {
                        end = end.add(1);
                    }
                }
                let size = end.offset_from(command);
                if size > 2 {
                    let len = (size - 2) as usize;
                    record = crate::regex::alloc(len + 2).cast();
                    ptr::copy_nonoverlapping(command.add(2), record, len);
                    *record.add(len) = 0;
                } else {
                    record = ptr::null_mut();
                }
                s.search_pattern = false;
            } else {
                let len = t.name_end.offset_from(t.name) as usize;
                record = crate::regex::alloc(len + 2).cast();
                ptr::copy_nonoverlapping(t.name, record, len);
                *record.add(len) = 0;
                if *super::retired::state_ptr() & 16 != 0 {
                    s.search_pattern = reovim_base::option_values::SHOWFULLTAG.get();
                }
            }
        } else {
            let prefix = crate::text::length(s.filename.as_ptr());
            let line_len = crate::text::length(s.line.as_ptr());
            let len = prefix + line_len + 3;
            record = crate::regex::alloc(len + 2).cast::<u8>();
            *record = (bucket + 1) as u8;
            ptr::copy_nonoverlapping(s.filename.as_ptr(), record.add(1), prefix + 1);
            if crate::paths::native::backslash_filenames() {
                super::files::adjust_slashes(record.add(1));
            }
            *record.add(prefix + 1) = 2;
            ptr::copy_nonoverlapping(s.line.as_ptr(), record.add(prefix + 2), line_len + 1);
        }
        if !record.is_null() {
            let key_len = crate::text::length(record);
            *hash = crate::reovim_hash_hash_len(record, key_len);
            let table = &raw mut s.tables[bucket];
            let item = crate::hashtab::reovim_hash_lookup_host(
                (*table).array,
                (*table).mask,
                record,
                key_len,
                *hash,
            );
            if (*item).key.is_null() || (*item).key == crate::hashtab::removed() {
                crate::hashtab::reovim_hash_add_item_full(table, item, record, *hash);
                let array = &raw mut s.arrays[bucket];
                crate::garray::reovim_ga_grow(array, 1);
                *(*array).data.cast::<*mut u8>().add((*array).len as usize) = record;
                (*array).len += 1;
                s.count += 1;
            } else {
                crate::regex::free(record.cast());
            }
        }
    }
}
fn all(s: &mut State, a: &mut MatchArgs, buffer_file: *mut u8) {
    {
        let mut tag = Pointers::default();
        let mut info = SearchInfo::default();
        let mut hash = 0;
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
            if s.minimum == 300 && s.count >= 300 {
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
                format_error(0, s.filename.as_ptr());
                let offset = s.file.as_ref().map_or(0, super::stream::TagReader::tell);
                position_error(offset);
                s.stop = true;
                return;
            }
            if super::matching::reovim_tag_match_candidate(s, &raw mut tag, a) {
                add(s, &mut tag, a, buffer_file, &mut hash);
            }
        }
    }
}
pub(crate) fn reovim_tag_in_file(s: &mut State, flags: i32, buffer_file: *mut u8) {
    // SAFETY: Caller passes valid `State`, optional `buffer_file`, and `frame` on the editor main thread.
    unsafe {
        let mut args = MatchArgs::for_flags(s.flags);
        s.conversion.kind = 0;
        s.sorted = 0;
        s.file = None;
        if *(*super::retired::curbuf_ptr())
            .cast::<u8>()
            .add(super::files::BUFFER_HELP)
            .cast::<bool>()
            && !super::stream::reovim_tag_help_init(s)
        {
            return;
        }
        s.file = super::stream::open_tag_reader(s.filename.as_ptr());
        if s.file.is_none() {
            return;
        }
        if reovim_base::option_values::VERBOSE.get() >= 5 {
            let fname = core::ffi::CStr::from_ptr(s.filename.as_ptr().cast()).to_bytes();
            searching(Some(fname));
        }
        s.opened = true;
        s.state = 0;
        all(s, &mut args, buffer_file);
        s.file = None;
        if s.conversion.kind != 0 {
            crate::value::mbyte::reovim_convert_setup_ext(
                ptr::addr_of_mut!(s.conversion).cast(),
                ptr::null_mut(),
                true,
                ptr::null_mut(),
                true,
            );
        }
        if args.sort_error {
            format_error(1, s.filename.as_ptr());
        }
        if s.count >= s.minimum {
            s.stop = true;
        }
        let _ = flags;
    }
}

#[cfg(test)]
mod tag_collect_format_tests {
    use super::{
        TagFileError, format_help_rank, format_position_error, format_searching_tags,
        format_tag_file_error, tag_match_bucket,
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
    fn format_searching_tags_help_rank_and_bucket_match_c_behavior() {
        let mut buf = [0xffu8; 40];
        let n = format_searching_tags(&mut buf, Some(b"tags"));
        assert_eq!(&buf[..n + 1], b"Searching tags file tags\0");
        let n = format_searching_tags(&mut buf, None);
        assert_eq!(&buf[..n + 1], b"Searching tags file [NULL]\0");

        let mut rbuf = [0xffu8; 11];
        let n = format_help_rank(&mut rbuf, 42);
        assert_eq!(&rbuf[..n + 1], b"000042\0");
        let n = format_help_rank(&mut rbuf, -7);
        assert_eq!(&rbuf[..n + 1], b"-00007\0");
        let n = format_help_rank(&mut rbuf, 1234567);
        assert_eq!(&rbuf[..n + 1], b"1234567\0");

        assert_eq!(tag_match_bucket(true, true, false, false), 0);
        assert_eq!(tag_match_bucket(false, true, false, false), 1);
        assert_eq!(tag_match_bucket(false, false, false, false), 2);
        assert_eq!(tag_match_bucket(true, false, false, false), 3);
        assert_eq!(tag_match_bucket(false, true, true, true), 1 + 4 + 8);
    }
}
