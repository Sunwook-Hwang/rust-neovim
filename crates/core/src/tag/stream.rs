//! Tag search state and stream controllers retain Native FILE/conversion ownership.
use super::{Pattern, TagHost};
use crate::{garray::GArray, hashtab::HashTable, regex::boundaries::BoundaryHost};
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
pub struct Conversion {
    pub kind: i32,
    pub factor: i32,
    pub descriptor: *mut c_void,
    pub fail: bool,
}
#[repr(C)]
pub struct SearchInfo {
    pub low: i64,
    pub high: i64,
    pub current: i64,
    pub used: i64,
    pub matched: i64,
    pub low_char: i32,
    pub high_char: i32,
}
#[repr(C)]
pub struct MatchArgs {
    pub offset: i32,
    pub regexp: bool,
    pub exact_case: bool,
    pub has_regexp: bool,
    pub sorted_case: bool,
    pub sort_error: bool,
}
#[repr(C)]
pub struct State {
    pub state: i32,
    pub stop: bool,
    pub pattern: *mut Pattern,
    pub line: *mut u8,
    pub line_size: i32,
    pub filename: *mut u8,
    pub file: *mut c_void,
    pub flags: i32,
    pub sorted: i32,
    pub search_pattern: bool,
    pub help_only: bool,
    pub opened: bool,
    pub minimum: i32,
    pub linear: bool,
    pub conversion: Conversion,
    pub language: [u8; 3],
    pub priority: i32,
    pub language_find: *mut u8,
    pub text: bool,
    pub count: i32,
    pub arrays: [GArray; 16],
    pub tables: [HashTable; 16],
}
#[repr(C)]
pub struct StreamHost {
    pub tag: *const TagHost,
    pub regex_boundary: *const BoundaryHost,
    pub mbyte: *const crate::value::mbyte::MbyteHost,
    pub buffer: *const *mut c_void,
    pub buffer_name: usize,
    pub help_language: *const *mut u8,
    pub encoding: *const *mut u8,
    pub ignore_case: *const i32,
    pub ignored: *mut i32,
    pub max_path: usize,
    pub line_size: i32,
    pub flags: [i32; 4],
}
unsafe extern "C" {
    fn strncmp(a: *const core::ffi::c_char, b: *const core::ffi::c_char, n: usize) -> i32;
    #[cfg(unix)]
    fn fseeko(stream: *mut c_void, offset: i64, origin: i32) -> i32;
    #[cfg(unix)]
    fn ftello(stream: *mut c_void) -> i64;
    #[cfg(windows)]
    fn _fseeki64(stream: *mut c_void, offset: i64, origin: i32) -> i32;
    #[cfg(windows)]
    fn _ftelli64(stream: *mut c_void) -> i64;
    fn fseek(stream: *mut c_void, offset: core::ffi::c_long, origin: i32) -> i32;
}
#[inline]
pub(super) unsafe fn seek_file(fp: *mut c_void, offset: i64, origin: i32) -> i32 {
    #[cfg(unix)]
    unsafe {
        fseeko(fp, offset, origin)
    }
    #[cfg(windows)]
    unsafe {
        _fseeki64(fp, offset, origin)
    }
}
#[inline]
pub(super) unsafe fn tell_file(fp: *mut c_void) -> i64 {
    #[cfg(unix)]
    unsafe {
        ftello(fp)
    }
    #[cfg(windows)]
    unsafe {
        _ftelli64(fp)
    }
}
#[inline]
unsafe fn reset_file(fp: *mut c_void) -> i32 {
    unsafe { fseek(fp, 0, 0) }
}
#[inline]
unsafe fn read_line(buf: *mut u8, size: i32, stream: *mut c_void) -> bool {
    unsafe { crate::fileio::vim_fgets(buf, size, stream) }
}
#[inline]
unsafe fn compare(a: *const u8, b: *const u8, n: usize) -> i32 {
    unsafe { strncmp(a.cast(), b.cast(), n) }
}
unsafe fn init(h: &StreamHost, s: *mut State, pattern: *mut u8, flags: i32, minimum: i32) {
    unsafe {
        let r = &*(*h.tag).regex;
        (*s).filename = (r.alloc)(h.max_path + 1).cast();
        (*s).file = ptr::null_mut();
        (*s).pattern = (r.alloc)(mem::size_of::<Pattern>()).cast();
        (*(*s).pattern).pattern = pattern;
        (*(*s).pattern).len = crate::text::length(pattern) as i32;
        (*(*s).pattern).matched.prog = ptr::null_mut();
        (*s).flags = flags;
        (*s).sorted = 0;
        (*s).language_find = ptr::null_mut();
        (*s).text = false;
        (*s).opened = false;
        (*s).help_only = flags & h.flags[0] != 0;
        (*s).search_pattern = false;
        (*s).language[0] = 0;
        (*s).priority = 0;
        (*s).minimum = minimum;
        (*s).line_size = h.line_size;
        (*s).line = (r.alloc)(h.line_size as usize).cast();
        (*s).count = 0;
        (*s).stop = false;
        for i in 0..16 {
            crate::garray::reovim_ga_init(
                (*r.values).array,
                ptr::addr_of_mut!((*s).arrays[i]),
                mem::size_of::<*mut u8>() as i32,
                100,
            );
            crate::hashtab::reovim_hash_init(ptr::addr_of_mut!((*s).tables[i]));
        }
    }
}
unsafe fn free(h: &StreamHost, s: *mut State) {
    unsafe {
        let r = &*(*h.tag).regex;
        (r.free)((*s).filename.cast());
        (r.free)((*s).line.cast());
        crate::regex::boundaries::reovim_regex_free_program(
            (*(*s).pattern).matched.prog,
            h.regex_boundary,
        );
        (r.free)((*s).pattern.cast());
    }
}
unsafe fn help(h: &StreamHost, s: *mut State) -> bool {
    unsafe {
        let name = (*s).filename;
        let len = if (*s).text {
            0
        } else {
            crate::text::length(name)
        };
        if !(*s).text && len > 3 && *name.add(len - 3) == b'-' {
            ptr::copy_nonoverlapping(
                name.add(len - 2),
                ptr::addr_of_mut!((*s).language).cast(),
                2,
            );
            (*s).language[2] = 0;
        } else {
            (*s).language = *b"en\0";
        }
        let lang = ptr::addr_of!((*s).language).cast();
        let wanted = (*s).language_find;
        if !wanted.is_null() && crate::text::reovim_vim_strnicmp(lang, wanted, usize::MAX) != 0 {
            return false;
        }
        if (*s).flags & h.flags[1] != 0 && wanted.is_null() {
            let buffer_name = *(*h.buffer)
                .cast::<u8>()
                .add(h.buffer_name)
                .cast::<*mut u8>();
            if !buffer_name.is_null() {
                let n = crate::text::length(buffer_name);
                if n > 4
                    && *buffer_name.add(n - 1) == b'x'
                    && *buffer_name.add(n - 4) == b'.'
                    && crate::text::reovim_vim_strnicmp(buffer_name.add(n - 3), lang, 2) == 0
                {
                    (*s).priority = 0;
                    return true;
                }
            }
        }
        (*s).priority = 1;
        let mut p = *h.help_language;
        while *p != 0 {
            if crate::text::reovim_vim_strnicmp(p, lang, 2) == 0 {
                break;
            }
            (*s).priority += 1;
            p = crate::text_unicode::entry_vim_strchr(p, b',' as i32);
            if p.is_null() {
                break;
            }
            p = p.add(1);
        }
        if p.is_null() || *p == 0 {
            (*s).priority += 1;
            if crate::text::reovim_vim_strnicmp(lang, c"en".as_ptr().cast(), usize::MAX) != 0 {
                (*s).priority += 1;
            }
        }
        true
    }
}
unsafe fn header(h: &StreamHost, s: *mut State) -> bool {
    unsafe {
        let line = (*s).line;
        if compare(line, c"!_TAG_".as_ptr().cast(), 6) != 0 {
            return true;
        }
        if compare(line, c"!_TAG_FILE_SORTED\t".as_ptr().cast(), 18) == 0 {
            (*s).sorted = *line.add(18) as i32;
        }
        if compare(line, c"!_TAG_FILE_ENCODING\t".as_ptr().cast(), 20) == 0 {
            let mut p = line.add(20);
            while *p > b' ' && *p < 127 {
                p = p.add(1);
            }
            *p = 0;
            crate::value::mbyte::reovim_convert_setup_ext(
                ptr::addr_of_mut!((*s).conversion).cast(),
                line.add(20),
                true,
                *h.encoding,
                true,
                h.mbyte,
            );
        }
        false
    }
}
unsafe fn start(
    h: &StreamHost,
    s: *mut State,
    sort_case: *mut bool,
    info: *mut SearchInfo,
) -> bool {
    unsafe {
        let line = (*s).line;
        if compare(line, c"!_TAG_".as_ptr().cast(), 6) <= 0
            || (*line == b'!' && *line.add(1) >= b'a' && *line.add(1) <= b'z')
        {
            return header(h, s);
        }
        (*s).state = if (*s).linear {
            1
        } else {
            match (*s).sorted {
                0 | 49 => 2,
                50 => {
                    *sort_case = true;
                    (*(*s).pattern).matched.ic =
                        *h.ignore_case != 0 || (*s).flags & h.flags[3] == 0;
                    2
                }
                _ => 1,
            }
        };
        if (*s).state == 2 && (*(*s).pattern).matched.ic && !*sort_case {
            (*s).linear = true;
            (*s).state = 1;
        }
        if (*s).state == 2 {
            if seek_file((*s).file, 0, 2) != 0 {
                (*s).state = 1;
            } else {
                let size = tell_file((*s).file);
                *h.ignored = seek_file((*s).file, 0, 0);
                (*info).low = 0;
                (*info).low_char = 0;
                (*info).high = size;
                (*info).current = 0;
                (*info).high_char = 255;
            }
            return false;
        }
        true
    }
}
unsafe fn args(h: &StreamHost, a: *mut MatchArgs, flags: i32) {
    unsafe {
        (*a).offset = 0;
        (*a).regexp = false;
        (*a).exact_case = false;
        (*a).has_regexp = flags & h.flags[2] != 0;
        (*a).sorted_case = false;
        (*a).sort_error = false;
    }
}
unsafe fn next(h: &StreamHost, s: *mut State, i: *mut SearchInfo) -> i32 {
    unsafe {
        if (*s).state == 2 {
            let offset = (*i).low + ((*i).high - (*i).low) / 2;
            if offset == (*i).current {
                return 2;
            }
            (*i).current = offset;
        } else if (*s).state == 3 {
            (*i).current -= ((*s).line_size * 2) as i64;
            if (*i).current < 0 {
                (*i).current = 0;
                reset_file((*s).file);
                (*s).state = 4;
            }
        }
        let mut eof;
        if (*s).state == 2 || (*s).state == 3 {
            (*i).used = (*i).current;
            *h.ignored = seek_file((*s).file, (*i).current, 0);
            eof = read_line((*s).line, (*s).line_size, (*s).file);
            if !eof && (*i).current != 0 {
                (*i).current = tell_file((*s).file);
                if (*i).current == (*i).high {
                    *h.ignored = seek_file((*s).file, (*i).low, 0);
                    (*i).current = (*i).low;
                }
                eof = read_line((*s).line, (*s).line_size, (*s).file);
            }
            while !eof && crate::text::reovim_text_blank((*s).line) {
                (*i).current = tell_file((*s).file);
                eof = read_line((*s).line, (*s).line_size, (*s).file);
            }
            if eof {
                (*s).state = 3;
                (*i).matched = tell_file((*s).file);
                (*i).current = (*i).used;
                return 3;
            }
        } else {
            loop {
                eof = read_line((*s).line, (*s).line_size, (*s).file);
                if eof || !crate::text::reovim_text_blank((*s).line) {
                    break;
                }
            }
            if eof {
                return 2;
            }
        }
        1
    }
}
unsafe fn convert(h: &StreamHost, s: *mut State) {
    unsafe {
        let result = crate::value::mbyte::reovim_string_convert_ext(
            ptr::addr_of_mut!((*s).conversion).cast(),
            (*s).line,
            ptr::null_mut(),
            ptr::null_mut(),
            h.mbyte,
        );
        if result.is_null() {
            return;
        }
        let len = (crate::text::length(result) as i32) + 1;
        let r = &*(*h.tag).regex;
        if len > (*s).line_size {
            (r.free)((*s).line.cast());
            (*s).line = result;
            (*s).line_size = len;
        } else {
            ptr::copy_nonoverlapping(result, (*s).line, len as usize);
            (r.free)(result.cast());
        }
    }
}
macro_rules! export{($name:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
/// # Safety
/// Native state, borrowed pattern,FILE and conversion services retain original lifetimes.
#[allow(dead_code)] pub(crate) unsafe extern "C" fn $name($($arg:$ty,)*host:*const StreamHost)->$ret{unsafe{$inner(&*host,$($arg),*)}}
};}
export!(reovim_tag_state_init,init,(state:*mut State,pattern:*mut u8,flags:i32,minimum:i32)->());
export!(reovim_tag_state_free,free,(state:*mut State)->());
export!(reovim_tag_help_init,help,(state:*mut State)->bool);
export!(reovim_tag_header,header,(state:*mut State)->bool);
export!(reovim_tag_stream_start,start,(state:*mut State,sort_case:*mut bool,info:*mut SearchInfo)->bool);
export!(reovim_tag_matchargs,args,(arguments:*mut MatchArgs,flags:i32)->());
export!(reovim_tag_next_line,next,(state:*mut State,info:*mut SearchInfo)->i32);
export!(reovim_tag_convert_line,convert,(state:*mut State)->());
crate::foundations::layout!(
    reovim_tag_stream_layout,
    Conversion {
        kind,
        factor,
        descriptor,
        fail
    },
    SearchInfo {
        low,
        high,
        current,
        used,
        matched,
        low_char,
        high_char
    },
    MatchArgs {
        offset,
        regexp,
        exact_case,
        has_regexp,
        sorted_case,
        sort_error
    },
    State {
        state,
        stop,
        pattern,
        line,
        line_size,
        filename,
        file,
        flags,
        sorted,
        search_pattern,
        help_only,
        opened,
        minimum,
        linear,
        conversion,
        language,
        priority,
        language_find,
        text,
        count,
        arrays,
        tables
    },
    GArray {
        len,
        maxlen,
        itemsize,
        growsize,
        data
    },
    HashTable {
        mask,
        used,
        filled,
        changed,
        locked,
        array,
        smallarray
    },
    StreamHost {
        tag,
        regex_boundary,
        mbyte,
        buffer,
        buffer_name,
        help_language,
        encoding,
        ignore_case,
        ignored,
        max_path,
        line_size,
        flags
    }
);
