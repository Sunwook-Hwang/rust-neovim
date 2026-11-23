//! Packed tag records and file scanning share the same Rust state owner.
use super::{
    Pointers,
    files::FileHost,
    matching::MatchHost,
    stream::{MatchArgs, SearchInfo, State},
};
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
pub struct CollectHost {
    pub matching: *const MatchHost,
    pub files: *const FileHost,
    pub message: *const crate::message::Host,
    pub completion: *const crate::input::complete::CompleteHost,
    pub mode: *const i32,
    pub show_full: *const i32,
    pub interrupted: *const bool,
    pub verbose: *const i64,
    pub flags: [i32; 3],
}
unsafe extern "C" {
    fn snprintf(buffer: *mut u8, size: usize, format: *const u8, ...) -> i32;
    fn fclose(stream: *mut c_void) -> i32;
}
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
        let fmt = ((*(*m).prompt_input).translate)(raw);
        let arg = if filename.is_null() {
            c"[NULL]".as_ptr().cast()
        } else {
            filename.cast_const()
        };
        snprintf((*m).error_buffer, (*m).io_capacity, fmt, arg);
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
            let fmt = ((*(*m).prompt_input).translate)(c"Before byte %ld".as_ptr().cast());
            snprintf(
                (*m).error_buffer,
                (*m).io_capacity,
                fmt,
                offset as core::ffi::c_long,
            );
        }
        #[cfg(not(all(unix, target_pointer_width = "64", not(target_os = "macos"))))]
        {
            let fmt = ((*(*m).prompt_input).translate)(c"Before byte %lld".as_ptr().cast());
            snprintf(
                (*m).error_buffer,
                (*m).io_capacity,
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
        let fmt = ((*(*m).prompt_input).translate)(c"Searching tags file %s".as_ptr().cast());
        let arg = if filename.is_null() {
            c"[NULL]".as_ptr().cast()
        } else {
            filename.cast_const()
        };
        snprintf((*m).io_buffer, (*m).io_capacity, fmt, arg);
        crate::message::reovim_smsg(0, m);
        crate::message::reovim_verbose_leave(m);
    }
}
unsafe fn add(
    h: &CollectHost,
    s: *mut State,
    t: *mut Pointers,
    a: *mut MatchArgs,
    buffer_file: *mut u8,
    hash: *mut usize,
    frame: *mut c_void,
) {
    unsafe {
        let mh = &*h.matching;
        let stream = &*mh.stream;
        let r = &*(*stream.tag).regex;
        let current = super::files::reovim_tag_current_file(
            (*t).filename,
            (*t).filename_end,
            (*s).filename,
            buffer_file,
            frame,
            h.files,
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
            record = (r.alloc)(size).cast::<u8>();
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
                    record = (r.alloc)(len + 2).cast();
                    ptr::copy_nonoverlapping(command.add(2), record, len);
                    *record.add(len) = 0;
                } else {
                    record = ptr::null_mut();
                }
                (*s).search_pattern = false;
            } else {
                let len = (*t).name_end.offset_from((*t).name) as usize;
                record = (r.alloc)(len + 2).cast();
                ptr::copy_nonoverlapping((*t).name, record, len);
                *record.add(len) = 0;
                if *h.mode & h.flags[0] != 0 {
                    (*s).search_pattern = *h.show_full != 0;
                }
            }
        } else {
            let prefix = crate::text::length((*s).filename);
            let line_len = crate::text::length((*s).line);
            let len = prefix + line_len + 3;
            record = (r.alloc)(len + 2).cast::<u8>();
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
                mh.hash,
            );
            if (*item).key.is_null() || (*item).key == (*mh.hash).removed {
                crate::hashtab::reovim_hash_add_item_full(table, item, record, *hash, mh.hash);
                let array = ptr::addr_of_mut!((*s).arrays[bucket]);
                crate::garray::reovim_ga_grow((*r.values).array, array, 1);
                *(*array).data.cast::<*mut u8>().add((*array).len as usize) = record;
                (*array).len += 1;
                (*s).count += 1;
            } else {
                (r.free)(record.cast());
            }
        }
    }
}
unsafe fn all(
    h: &CollectHost,
    s: *mut State,
    a: *mut MatchArgs,
    buffer_file: *mut u8,
    frame: *mut c_void,
) {
    unsafe {
        let mh = &*h.matching;
        let stream = &*mh.stream;
        let r = &*(*stream.tag).regex;
        let mut tag = mem::MaybeUninit::<Pointers>::uninit();
        let mut info: SearchInfo = mem::zeroed();
        let mut hash = 0;
        loop {
            if (*s).state == 2 || (*s).state == 3 {
                crate::input::os::reovim_line_breakcheck((*(*h.message).prompt_input).os);
            } else {
                crate::input::os::reovim_fast_breakcheck((*(*h.message).prompt_input).os);
            }
            if (*s).flags & h.flags[1] != 0 {
                crate::input::complete::reovim_ins_compl_check_keys(30, false, h.completion);
            }
            if ptr::read_volatile(h.interrupted)
                || crate::input::complete::tail::reovim_ins_compl_interrupted(h.completion)
            {
                (*s).stop = true;
                break;
            }
            if (*s).minimum == h.flags[2] && (*s).count >= h.flags[2] {
                (*s).stop = true;
                break;
            }
            if !(*s).search_pattern {
                let status = super::stream::reovim_tag_next_line(s, &mut info, mh.stream);
                if status == 3 {
                    continue;
                }
                if status == 2 {
                    break;
                }
            }
            if (*s).conversion.kind != 0 {
                super::stream::reovim_tag_convert_line(s, mh.stream);
            }
            if (*s).state == 0
                && !super::stream::reovim_tag_stream_start(
                    s,
                    ptr::addr_of_mut!((*a).sorted_case),
                    &mut info,
                    mh.stream,
                )
            {
                continue;
            }
            if *(*s).line.offset(((*s).line_size - 2) as isize) != 0 {
                (*s).line_size *= 2;
                (r.free)((*s).line.cast());
                (*s).line = (r.alloc)((*s).line_size as usize).cast();
                if (*s).state == 4 || (*s).state == 1 {
                    *stream.ignored = super::stream::seek_file((*s).file, info.current, 0);
                }
                info.current = 0;
                continue;
            }
            let result = super::matching::reovim_tag_parse_candidate(
                s,
                tag.as_mut_ptr(),
                a,
                &mut info,
                h.matching,
            );
            if result == 4 {
                continue;
            }
            if result == 3 {
                break;
            }
            if result == 2 {
                format_error(h.message, 0, (*s).filename);
                let offset = super::stream::tell_file((*s).file);
                position_error(h.message, offset);
                (*s).stop = true;
                return;
            }
            if super::matching::reovim_tag_match_candidate(s, tag.as_mut_ptr(), a, h.matching) {
                add(h, s, tag.as_mut_ptr(), a, buffer_file, &mut hash, frame);
            }
        }
    }
}
unsafe fn file(
    h: &CollectHost,
    s: *mut State,
    flags: i32,
    buffer_file: *mut u8,
    frame: *mut c_void,
) {
    unsafe {
        let mh = &*h.matching;
        let stream = &*mh.stream;
        let mut args = mem::MaybeUninit::<MatchArgs>::uninit();
        (*s).conversion.kind = 0;
        (*s).sorted = 0;
        (*s).file = ptr::null_mut();
        super::stream::reovim_tag_matchargs(args.as_mut_ptr(), (*s).flags, mh.stream);
        if *(*(*h.files).buffer)
            .cast::<u8>()
            .add((*h.files).buffer_help)
            .cast::<bool>()
            && !super::stream::reovim_tag_help_init(s, mh.stream)
        {
            return;
        }
        (*s).file = crate::filesystem::reovim_os_fopen((*s).filename, c"r".as_ptr().cast());
        if (*s).file.is_null() {
            return;
        }
        if *h.verbose >= 5 {
            searching(h.message, (*s).filename);
        }
        (*s).opened = true;
        (*s).state = 0;
        all(h, s, args.as_mut_ptr(), buffer_file, frame);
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
                stream.mbyte,
            );
        }
        if (*args.as_ptr()).sort_error {
            format_error(h.message, 1, (*s).filename);
        }
        if (*s).count >= (*s).minimum {
            (*s).stop = true;
        }
        let _ = flags;
    }
}
macro_rules! export{($name:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
/// # Safety
/// Native search state, owned records,FILE and expansion frame retain their original callback lifetimes.
#[allow(dead_code)] pub(crate) unsafe extern "C" fn $name($($arg:$ty,)*host:*const CollectHost)->$ret{unsafe{$inner(&*host,$($arg),*)}}
};}
export!(reovim_tag_add_match,add,(state:*mut State,tag:*mut Pointers,arguments:*mut MatchArgs,buffer_file:*mut u8,hash:*mut usize,frame:*mut c_void)->());
export!(reovim_tag_collect_file,all,(state:*mut State,arguments:*mut MatchArgs,buffer_file:*mut u8,frame:*mut c_void)->());
export!(reovim_tag_in_file,file,(state:*mut State,flags:i32,buffer_file:*mut u8,frame:*mut c_void)->());
crate::foundations::layout!(
    reovim_tag_collect_layout,
    CollectHost {
        matching,
        files,
        message,
        completion,
        mode,
        show_full,
        interrupted,
        verbose,
        flags
    }
);
