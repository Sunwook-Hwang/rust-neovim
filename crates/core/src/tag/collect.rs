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
    pub mode: *const i32,
    pub show_full: *const i32,
    pub interrupted: *const bool,
    pub verbose: *const i64,
    pub flags: [i32; 3],
    pub slash: unsafe extern "C" fn(*mut u8),
    pub line_break: unsafe extern "C" fn(),
    pub fast_break: unsafe extern "C" fn(),
    pub check_keys: unsafe extern "C" fn(i32, bool),
    pub completion_interrupted: unsafe extern "C" fn() -> bool,
    pub format_error: unsafe extern "C" fn(i32, *mut u8),
    pub position_error: unsafe extern "C" fn(i64),
    pub open: unsafe extern "C" fn(*const u8, *const u8) -> *mut c_void,
    pub close: unsafe extern "C" fn(*mut c_void) -> i32,
    pub searching: unsafe extern "C" fn(*mut u8),
}
unsafe extern "C" {
    fn snprintf(buffer: *mut u8, size: usize, format: *const u8, ...) -> i32;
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
            let len = prefix + crate::text::length((*s).line) + 3;
            record = (r.alloc)(len + 2).cast::<u8>();
            *record = (bucket + 1) as u8;
            ptr::copy_nonoverlapping((*s).filename, record.add(1), prefix + 1);
            if (*h.files).path_flags & 2 != 0 {
                (h.slash)(record.add(1));
            }
            *record.add(prefix + 1) = 2;
            let line = (*s).line;
            ptr::copy_nonoverlapping(line, record.add(prefix + 2), crate::text::length(line) + 1);
        }
        if !record.is_null() {
            let mut end = record;
            let mut value = *end as usize;
            if value != 0 {
                end = end.add(1);
                while *end != 0 {
                    value = value.wrapping_mul(101).wrapping_add(*end as usize);
                    end = end.add(1);
                }
            }
            *hash = value;
            let key_len = end.offset_from(record) as usize;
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
                (h.line_break)();
            } else {
                (h.fast_break)();
            }
            if (*s).flags & h.flags[1] != 0 {
                (h.check_keys)(30, false);
            }
            if ptr::read_volatile(h.interrupted) || (h.completion_interrupted)() {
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
                    *stream.ignored = (stream.seek)((*s).file, info.current, 0);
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
                (h.format_error)(0, (*s).filename);
                let offset = (stream.tell)((*s).file);
                (h.position_error)(offset);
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
        (*s).file = (h.open)((*s).filename, c"r".as_ptr().cast());
        if (*s).file.is_null() {
            return;
        }
        if *h.verbose >= 5 {
            (h.searching)((*s).filename);
        }
        (*s).opened = true;
        (*s).state = 0;
        all(h, s, args.as_mut_ptr(), buffer_file, frame);
        if !(*s).file.is_null() {
            (h.close)((*s).file);
            (*s).file = ptr::null_mut();
        }
        if (*s).conversion.kind != 0 {
            (stream.setup)(
                ptr::addr_of_mut!((*s).conversion),
                ptr::null_mut(),
                ptr::null_mut(),
            );
        }
        if (*args.as_ptr()).sort_error {
            (h.format_error)(1, (*s).filename);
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
#[unsafe(no_mangle)]pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const CollectHost)->$ret{unsafe{$inner(&*host,$($arg),*)}}
};}
export!(reovim_tag_add_match,add,(state:*mut State,tag:*mut Pointers,arguments:*mut MatchArgs,buffer_file:*mut u8,hash:*mut usize,frame:*mut c_void)->());
export!(reovim_tag_collect_file,all,(state:*mut State,arguments:*mut MatchArgs,buffer_file:*mut u8,frame:*mut c_void)->());
export!(reovim_tag_in_file,file,(state:*mut State,flags:i32,buffer_file:*mut u8,frame:*mut c_void)->());
crate::foundations::layout!(
    reovim_tag_collect_layout,
    CollectHost {
        matching,
        files,
        mode,
        show_full,
        interrupted,
        verbose,
        flags,
        slash,
        line_break,
        fast_break,
        check_keys,
        completion_interrupted,
        format_error,
        position_error,
        open,
        close,
        searching
    }
);
