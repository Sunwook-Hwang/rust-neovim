//! Packed tag records and file scanning share the same Rust state owner.
use super::{
    Pointers,
    stream::{MatchArgs, SearchInfo, State},
};
use crate::ffi::libc_ext::fclose;
use crate::ffi::libc_ext::snprintf;
use core::{ffi::c_void, mem, ptr};
unsafe fn format_error(m: *const crate::message::Host, kind: i32, filename: *mut u8) {
    unsafe {
        if crate::message::reovim_emsg_not_now(m) != 0 {
            return;
        }
        let raw = if kind == 0 {
            c"E431: Format error in tags file \"%s\"".as_ptr().cast()
        } else {
            c"E432: Tags file not sorted: %s".as_ptr().cast()
        };
        let fmt = (crate::input::prompt::prompt_hf::translate)(raw);
        let arg = if filename.is_null() {
            c"[NULL]".as_ptr().cast()
        } else {
            filename.cast_const()
        };
        snprintf((*m).error_buffer(), (*m).io_capacity(), fmt, arg);
        crate::message::reovim_semsg(m);
    }
}
unsafe fn position_error(m: *const crate::message::Host, offset: i64) {
    unsafe {
        if crate::message::reovim_emsg_not_now(m) != 0 {
            return;
        }
        #[cfg(all(unix, target_pointer_width = "64", not(target_os = "macos")))]
        {
            let fmt =
                (crate::input::prompt::prompt_hf::translate)(c"Before byte %ld".as_ptr().cast());
            snprintf(
                (*m).error_buffer(),
                (*m).io_capacity(),
                fmt,
                offset as core::ffi::c_long,
            );
        }
        #[cfg(not(all(unix, target_pointer_width = "64", not(target_os = "macos"))))]
        {
            let fmt =
                (crate::input::prompt::prompt_hf::translate)(c"Before byte %lld".as_ptr().cast());
            snprintf(
                (*m).error_buffer(),
                (*m).io_capacity(),
                fmt,
                offset as core::ffi::c_longlong,
            );
        }
        crate::message::reovim_semsg(m);
    }
}
unsafe fn searching(m: *const crate::message::Host, filename: *mut u8) {
    unsafe {
        crate::message::reovim_verbose_enter(m);
        let fmt =
            (crate::input::prompt::prompt_hf::translate)(c"Searching tags file %s".as_ptr().cast());
        let arg = if filename.is_null() {
            c"[NULL]".as_ptr().cast()
        } else {
            filename.cast_const()
        };
        snprintf((*m).io_buffer(), (*m).io_capacity(), fmt, arg);
        crate::message::reovim_smsg(0, m);
        crate::message::reovim_verbose_leave(m);
    }
}
unsafe fn add(
    s: *mut State,
    t: *mut Pointers,
    a: *mut MatchArgs,
    buffer_file: *mut u8,
    hash: *mut usize,
    frame: *mut c_void,
) {
    unsafe {
        let r = &super::retired::reovim_regex_host;
        let hash_host = super::retired::hash_host() as *const _;
        let current = super::files::reovim_tag_current_file(
            (*t).filename,
            (*t).filename_end,
            (*s).filename,
            buffer_file,
            frame,
        ) != 0;
        let static_tag = super::static_tag(t);
        let mut bucket = if static_tag {
            if current { 0 } else { 3 }
        } else if current {
            1
        } else {
            2
        };
        if (*(*s).pattern).matched.ic && !(*a).exact_case {
            bucket += 4;
        }
        if (*a).regexp {
            bucket += 8;
        }
        let record;
        if (*s).help_only {
            *(*t).name_end = 0;
            let len = (*t).name_end.offset_from((*t).name) as usize;
            let size = len + 15;
            record = r.alloc(size).cast::<u8>();
            ptr::copy_nonoverlapping((*t).name, record, len + 1);
            *record.add(len) = b'@';
            let lang = ptr::addr_of!((*s).language).cast::<u8>();
            ptr::copy_nonoverlapping(lang, record.add(len + 1), crate::text::length(lang) + 1);
            let rank = crate::command::help::reovim_help_heuristic(
                (*t).name,
                if (*a).regexp { (*a).offset } else { 0 },
                !(*a).exact_case,
            ) + (*s).priority;
            snprintf(
                record.add(len + 4),
                size - (len + 4),
                c"%06d".as_ptr().cast(),
                rank,
            );
            *(*t).name_end = b'\t';
        } else if (*s).flags & 2 != 0 {
            if (*s).search_pattern {
                let command = (*t).command;
                let mut end = command;
                if *end == b'/' {
                    while *end != 0 && *end != b'\r' && *end != b'\n' && *end != b'$' {
                        end = end.add(1);
                    }
                }
                let size = end.offset_from(command);
                if size > 2 {
                    let len = (size - 2) as usize;
                    record = r.alloc(len + 2).cast();
                    ptr::copy_nonoverlapping(command.add(2), record, len);
                    *record.add(len) = 0;
                } else {
                    record = ptr::null_mut();
                }
                (*s).search_pattern = false;
            } else {
                let len = (*t).name_end.offset_from((*t).name) as usize;
                record = r.alloc(len + 2).cast();
                ptr::copy_nonoverlapping((*t).name, record, len);
                *record.add(len) = 0;
                if *super::retired::state_ptr() & 16 != 0 {
                    (*s).search_pattern = *super::retired::p_sft_ptr() != 0;
                }
            }
        } else {
            let prefix = crate::text::length((*s).filename);
            let line_len = crate::text::length((*s).line);
            let len = prefix + line_len + 3;
            record = r.alloc(len + 2).cast::<u8>();
            *record = (bucket + 1) as u8;
            ptr::copy_nonoverlapping((*s).filename, record.add(1), prefix + 1);
            if crate::paths::native_paths().backslash_filenames() {
                super::files::adjust_slashes(record.add(1));
            }
            *record.add(prefix + 1) = 2;
            let line = (*s).line;
            ptr::copy_nonoverlapping(line, record.add(prefix + 2), line_len + 1);
        }
        if !record.is_null() {
            let key_len = crate::text::length(record);
            *hash = crate::reovim_hash_hash_len(record, key_len);
            let table = ptr::addr_of_mut!((*s).tables[bucket]);
            let item = crate::hashtab::reovim_hash_lookup_host(
                (*table).array,
                (*table).mask,
                record,
                key_len,
                *hash,
                hash_host,
            );
            if (*item).key.is_null() || (*item).key == (*hash_host).removed() {
                crate::hashtab::reovim_hash_add_item_full(table, item, record, *hash, hash_host);
                let array = ptr::addr_of_mut!((*s).arrays[bucket]);
                crate::garray::reovim_ga_grow((*r.values()).array(), array, 1);
                *(*array).data.cast::<*mut u8>().add((*array).len as usize) = record;
                (*array).len += 1;
                (*s).count += 1;
            } else {
                r.free(record.cast());
            }
        }
    }
}
unsafe fn all(s: *mut State, a: *mut MatchArgs, buffer_file: *mut u8, frame: *mut c_void) {
    unsafe {
        let r = &super::retired::reovim_regex_host;
        let message = &raw const super::retired::reovim_message_core_host;
        let completion = &raw const super::retired::reovim_complete_host;
        let mut tag = mem::MaybeUninit::<Pointers>::uninit();
        let mut info: SearchInfo = mem::zeroed();
        let mut hash = 0;
        loop {
            if (*s).state == 2 || (*s).state == 3 {
                crate::input::os::reovim_line_breakcheck(crate::input::prompt::prompt_hf::os());
            } else {
                crate::input::os::reovim_fast_breakcheck(crate::input::prompt::prompt_hf::os());
            }
            if (*s).flags & 64 != 0 {
                crate::input::complete::reovim_ins_compl_check_keys(30, false, completion);
            }
            if ptr::read_volatile(super::retired::got_int_ptr())
                || crate::input::complete::tail::reovim_ins_compl_interrupted(completion)
            {
                (*s).stop = true;
                break;
            }
            if (*s).minimum == 300 && (*s).count >= 300 {
                (*s).stop = true;
                break;
            }
            if !(*s).search_pattern {
                let status = super::stream::reovim_tag_next_line(s, &mut info);
                if status == 3 {
                    continue;
                }
                if status == 2 {
                    break;
                }
            }
            if (*s).conversion.kind != 0 {
                super::stream::reovim_tag_convert_line(s);
            }
            if (*s).state == 0
                && !super::stream::reovim_tag_stream_start(
                    s,
                    ptr::addr_of_mut!((*a).sorted_case),
                    &mut info,
                )
            {
                continue;
            }
            if *(*s).line.offset(((*s).line_size - 2) as isize) != 0 {
                (*s).line_size *= 2;
                r.free((*s).line.cast());
                (*s).line = r.alloc((*s).line_size as usize).cast();
                if (*s).state == 4 || (*s).state == 1 {
                    *super::retired::vim_ignored_ptr() =
                        super::stream::seek_file((*s).file, info.current, 0);
                }
                info.current = 0;
                continue;
            }
            let result =
                super::matching::reovim_tag_parse_candidate(s, tag.as_mut_ptr(), a, &mut info);
            if result == 4 {
                continue;
            }
            if result == 3 {
                break;
            }
            if result == 2 {
                format_error(message, 0, (*s).filename);
                let offset = super::stream::tell_file((*s).file);
                position_error(message, offset);
                (*s).stop = true;
                return;
            }
            if super::matching::reovim_tag_match_candidate(s, tag.as_mut_ptr(), a) {
                add(s, tag.as_mut_ptr(), a, buffer_file, &mut hash, frame);
            }
        }
    }
}
pub(crate) unsafe fn reovim_tag_in_file(
    s: *mut State,
    flags: i32,
    buffer_file: *mut u8,
    frame: *mut c_void,
) {
    unsafe {
        let message = &raw const super::retired::reovim_message_core_host;
        let mut args = mem::MaybeUninit::<MatchArgs>::uninit();
        (*s).conversion.kind = 0;
        (*s).sorted = 0;
        (*s).file = ptr::null_mut();
        super::stream::reovim_tag_matchargs(args.as_mut_ptr(), (*s).flags);
        if *(*super::retired::curbuf_ptr())
            .cast::<u8>()
            .add(super::files::BUFFER_HELP)
            .cast::<bool>()
            && !super::stream::reovim_tag_help_init(s)
        {
            return;
        }
        (*s).file = crate::filesystem::reovim_os_fopen((*s).filename, c"r".as_ptr().cast());
        if (*s).file.is_null() {
            return;
        }
        if *super::retired::p_verbose_ptr() >= 5 {
            searching(message, (*s).filename);
        }
        (*s).opened = true;
        (*s).state = 0;
        all(s, args.as_mut_ptr(), buffer_file, frame);
        if !(*s).file.is_null() {
            fclose((*s).file);
            (*s).file = ptr::null_mut();
        }
        if (*s).conversion.kind != 0 {
            crate::value::mbyte::reovim_convert_setup_ext(
                ptr::addr_of_mut!((*s).conversion).cast(),
                ptr::null_mut(),
                true,
                ptr::null_mut(),
                true,
                &raw const super::retired::reovim_mbyte_host,
            );
        }
        if (*args.as_ptr()).sort_error {
            format_error(message, 1, (*s).filename);
        }
        if (*s).count >= (*s).minimum {
            (*s).stop = true;
        }
        let _ = flags;
    }
}
