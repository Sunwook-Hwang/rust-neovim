//! Line parsing, directory/file stacks and entry creation share one Quickfix owner.
use super::{
    Directory, Entry, List,
    input::{self, InputHost, State},
    parser::{self, Fields, Format, ParserHost},
};
use crate::{
    storage::buffer,
    value::{
        self, Value,
        window::{self, WindowHost},
    },
};
use core::ptr;
#[repr(C)]
pub struct FlowHost {
    pub parser: *const ParserHost,
    pub input: *const InputHost,
    pub windows: *const WindowHost,
    pub buffer: *const buffer::Host,
    pub cache_name: *mut *mut u8,
    pub cache_reference: *mut buffer::Reference,
    pub buffer_entry: usize,
    pub path_flags: u32,
    pub text: *const value::expression::text::TextHost,
    pub concat: unsafe extern "C" fn(*const u8, *const u8, bool) -> *mut u8,
    pub is_directory: unsafe extern "C" fn(*const u8) -> bool,
    pub slash: unsafe extern "C" fn(*mut u8),
    pub fix_name: unsafe extern "C" fn(*const u8) -> *mut u8,
    pub compare: unsafe extern "C" fn(*const u8, *const u8) -> i32,
    pub shorten: unsafe extern "C" fn(*const u8) -> *mut u8,
    pub breakcheck: unsafe extern "C" fn(),
    pub directory_error: unsafe extern "C" fn(),
}
unsafe fn duplicate(h: &FlowHost, p: *const u8) -> *mut u8 {
    unsafe {
        let n = crate::text::length(p) + 1;
        let out = ((*(*(*h.parser).ownership).values).malloc)(n).cast();
        ptr::copy_nonoverlapping(p, out, n);
        out
    }
}
unsafe fn free(h: &FlowHost, p: *mut u8) {
    unsafe {
        ((*(*(*h.parser).ownership).values).free)(p.cast());
    }
}
unsafe fn push(h: &FlowHost, name: *mut u8, slot: *mut *mut Directory, file: bool) -> *mut u8 {
    unsafe {
        let mut node =
            ((*(*(*h.parser).ownership).values).malloc)(core::mem::size_of::<Directory>())
                .cast::<Directory>();
        (*node).next = *slot;
        *slot = node;
        if crate::paths::reovim_path_abs_name(name, h.path_flags) || (**slot).next.is_null() || file
        {
            (**slot).name = duplicate(h, name);
        } else {
            node = (**slot).next;
            (**slot).name = ptr::null_mut();
            while !node.is_null() {
                let path = (h.concat)((*node).name, name, true);
                if (h.is_directory)(path) {
                    free(h, (**slot).name);
                    (**slot).name = path;
                    break;
                }
                free(h, path);
                node = (*node).next;
            }
            while (**slot).next != node {
                let old = (**slot).next;
                (**slot).next = (*old).next;
                free(h, (*old).name);
                free(h, old.cast());
            }
            if node.is_null() {
                free(h, (**slot).name);
                (**slot).name = duplicate(h, name);
            }
        }
        if !(**slot).name.is_null() {
            return (**slot).name;
        }
        let old = *slot;
        *slot = (*old).next;
        free(h, old.cast());
        ptr::null_mut()
    }
}
unsafe fn pop(h: &FlowHost, slot: *mut *mut Directory) -> *mut u8 {
    unsafe {
        if !(*slot).is_null() {
            let old = *slot;
            *slot = (*old).next;
            free(h, (*old).name);
            free(h, old.cast());
        }
        if (*slot).is_null() {
            ptr::null_mut()
        } else {
            (**slot).name
        }
    }
}
unsafe fn guess(h: &FlowHost, list: *mut List, name: *mut u8) -> *mut u8 {
    unsafe {
        if (*list).directories.is_null() {
            return ptr::null_mut();
        }
        let mut node = (*(*list).directories).next;
        let mut full = ptr::null_mut();
        while !node.is_null() {
            free(h, full);
            full = (h.concat)((*node).name, name, true);
            if ((*h.parser).exists)(full) {
                break;
            }
            node = (*node).next;
        }
        free(h, full);
        while (*(*list).directories).next != node {
            let old = (*(*list).directories).next;
            (*(*list).directories).next = (*old).next;
            free(h, (*old).name);
            free(h, old.cast());
        }
        if node.is_null() {
            ptr::null_mut()
        } else {
            (*node).name
        }
    }
}
unsafe fn equal(mut a: *const u8, mut b: *const u8) -> bool {
    unsafe {
        loop {
            if *a != *b {
                return false;
            }
            if *a == 0 {
                return true;
            }
            a = a.add(1);
            b = b.add(1);
        }
    }
}
unsafe fn fnum(h: &FlowHost, list: *mut List, mut directory: *mut u8, name: *mut u8) -> i32 {
    unsafe {
        if name.is_null() || *name == 0 {
            return 0;
        }
        if h.path_flags & 2 != 0 {
            if !directory.is_null() {
                (h.slash)(directory);
            }
            (h.slash)(name);
        }
        let mut allocated = ptr::null_mut();
        let text =
            if !directory.is_null() && !crate::paths::reovim_path_abs_name(name, h.path_flags) {
                allocated = (h.concat)(directory, name, true);
                if !((*h.parser).exists)(allocated) {
                    free(h, allocated);
                    directory = guess(h, list, name);
                    allocated = if !directory.is_null() {
                        (h.concat)(directory, name, true)
                    } else {
                        duplicate(h, name)
                    };
                }
                allocated
            } else {
                name
            };
        let b;
        if !(*h.cache_name).is_null()
            && equal(text, *h.cache_name)
            && window::reovim_bufref_valid(h.cache_reference.cast(), h.windows)
        {
            b = (*h.cache_reference).buffer;
            free(h, allocated);
        } else {
            free(h, *h.cache_name);
            b = window::reovim_buflist_new(text, ptr::null_mut(), 0, 16, h.windows);
            *h.cache_name = if text == allocated {
                text
            } else {
                duplicate(h, text)
            };
            buffer::reovim_buffer_reference(h.cache_reference.cast(), b, h.buffer);
        }
        if b.is_null() {
            return 0;
        }
        *b.add(h.buffer_entry).cast::<i32>() = if (*list).kind == 0 { 1 } else { 2 };
        *b.add((*h.windows).buf_number).cast::<i32>()
    }
}
unsafe fn directory_prefix(h: &FlowHost, code: i32, f: *mut Fields, list: *mut List) -> i32 {
    unsafe {
        if code == b'D' as i32 {
            if *(*f).filename == 0 {
                (h.directory_error)();
                return 0;
            }
            (*list).directory = push(h, (*f).filename, &raw mut (*list).directories, false);
            if (*list).directory.is_null() {
                return 0;
            }
        } else if code == b'X' as i32 {
            (*list).directory = pop(h, &raw mut (*list).directories);
        }
        1
    }
}
unsafe fn file_prefix(
    h: &FlowHost,
    code: i32,
    f: *mut Fields,
    list: *mut List,
    tail: *const u8,
) -> i32 {
    unsafe {
        (*f).valid = false;
        if *(*f).filename == 0 || ((*h.parser).exists)((*f).filename) {
            if *(*f).filename != 0 && code == b'P' as i32 {
                (*list).filename = push(h, (*f).filename, &raw mut (*list).files, true);
            } else if code == b'Q' as i32 {
                (*list).filename = pop(h, &raw mut (*list).files);
            }
            *(*f).filename = 0;
            if !tail.is_null() && *tail != 0 {
                (*list).scan = true;
                return 5;
            }
        }
        1
    }
}
unsafe fn filename(list: *mut List, f: *const Fields) -> *mut u8 {
    unsafe {
        if *(*f).filename != 0 || !(*list).directory.is_null() {
            (*f).filename
        } else if !(*list).filename.is_null() && (*f).valid {
            (*list).filename
        } else {
            ptr::null_mut()
        }
    }
}
unsafe fn multiline(h: &FlowHost, code: i32, list: *mut List, f: *mut Fields) -> i32 {
    unsafe {
        if !(*list).ignore {
            let e = (*list).last;
            if e.is_null() {
                return 0;
            }
            if *(*f).message != 0 {
                let n = crate::text::length((*e).text);
                let m = crate::text::length((*f).message);
                (*e).text =
                    ((*(*h.parser).ownership).reallocate)((*e).text.cast(), n + m + 2).cast();
                *(*e).text.add(n) = b'\n';
                ptr::copy_nonoverlapping((*f).message, (*e).text.add(n + 1), m + 1);
            }
            if (*e).number == -1 {
                (*e).number = (*f).number;
            }
            if crate::unicode::reovim_isprint((*f).kind as i32, (*h.text).chartab) && (*e).kind == 0
            {
                (*e).kind = (*f).kind;
            }
            if (*e).line == 0 {
                (*e).line = (*f).line;
            }
            if (*e).end_line == 0 {
                (*e).end_line = (*f).end_line;
            }
            if (*e).column == 0 {
                (*e).column = (*f).column;
                (*e).visual = (*f).visual as i8;
            }
            if (*e).end_column == 0 {
                (*e).end_column = (*f).end_column;
            }
            if (*e).buffer == 0 {
                (*e).buffer = fnum(h, list, (*list).directory, filename(list, f));
            }
        }
        if code == b'Z' as i32 {
            (*list).multiline = false;
            (*list).ignore = false;
        }
        (h.breakcheck)();
        4
    }
}
unsafe fn line(
    h: &FlowHost,
    list: *mut List,
    mut text: *mut u8,
    mut len: usize,
    first: *mut Format,
    f: *mut Fields,
) -> i32 {
    unsafe {
        let mut tail = ptr::null_mut();
        let mut code = 0;
        loop {
            let start = (*h.parser).start;
            let mut format = if (*start).is_null() {
                first
            } else {
                let p = *start;
                *start = ptr::null_mut();
                p
            };
            (*f).valid = true;
            while !format.is_null() {
                code = (*format).prefix as u8 as i32;
                let result = parser::reovim_qf_parse_fields(
                    text,
                    len,
                    format,
                    f,
                    (*list).multiline as i32,
                    (*list).scan as i32,
                    &mut tail,
                    h.parser,
                );
                if result == 3 {
                    return result;
                }
                if result == 1 {
                    break;
                }
                format = (*format).next;
            }
            (*list).scan = false;
            if format.is_null() || code == b'D' as i32 || code == b'X' as i32 {
                if !format.is_null() {
                    let result = directory_prefix(h, code, f, list);
                    if result != 1 {
                        return result;
                    }
                }
                let result = parser::reovim_qf_nomatch(text, len, f, h.parser);
                if result != 1 {
                    return result;
                }
                if format.is_null() {
                    (*list).multiline = false;
                    (*list).ignore = false;
                }
            } else {
                if (*format).continue_here != 0 {
                    *start = format;
                }
                if b"AEWIN".contains(&(code as u8)) {
                    (*list).multiline = true;
                    (*list).ignore = false;
                } else if b"CZ".contains(&(code as u8)) {
                    let result = multiline(h, code, list, f);
                    if result != 1 {
                        return result;
                    }
                } else if b"OPQ".contains(&(code as u8)) && file_prefix(h, code, f, list, tail) == 5
                {
                    let p = crate::text::reovim_text_skipwhite(tail);
                    let n = crate::text::length(p);
                    if n >= len {
                        return 4;
                    }
                    text = p;
                    len = n;
                    continue;
                }
                if (*format).flags == b'-' as i8 {
                    if (*list).multiline {
                        (*list).ignore = true;
                    }
                    return 4;
                }
            }
            return 1;
        }
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn add(
    h: &FlowHost,
    list: *mut List,
    dir: *mut u8,
    name: *mut u8,
    module: *mut u8,
    number: i32,
    message: *mut u8,
    lnum: i32,
    end: i32,
    col: i32,
    end_col: i32,
    visual: i8,
    pattern: *mut u8,
    nr: i32,
    mut kind: i8,
    user: *mut Value,
    valid: i8,
) -> i32 {
    unsafe {
        let e = ((*(*(*h.parser).ownership).values).malloc)(core::mem::size_of::<Entry>())
            .cast::<Entry>();
        let b;
        if number != 0 {
            b = window::reovim_buflist_findnr(number, h.windows);
            (*e).buffer = number;
            if !b.is_null() {
                *b.add(h.buffer_entry).cast::<i32>() |= if (*list).kind == 0 { 1 } else { 2 };
            }
        } else {
            (*e).buffer = fnum(h, list, dir, name);
            b = window::reovim_buflist_findnr((*e).buffer, h.windows);
        }
        let full = if !name.is_null() {
            (h.fix_name)(name)
        } else {
            ptr::null_mut()
        };
        (*e).filename = ptr::null_mut();
        if !b.is_null() {
            let bname = *b.add((*h.windows).buffer_full_name).cast::<*mut u8>();
            if !bname.is_null() && !full.is_null() && (h.compare)(full, bname) != 0 {
                let p = (h.shorten)(full);
                if !p.is_null() {
                    (*e).filename = duplicate(h, p);
                }
            }
        }
        free(h, full);
        (*e).text = duplicate(h, message);
        (*e).line = lnum;
        (*e).end_line = end;
        (*e).column = col;
        (*e).end_column = end_col;
        (*e).visual = visual;
        if user.is_null() || (*user).kind == 0 {
            (*e).user.kind = 0;
        } else {
            value::reovim_tv_copy((*(*h.parser).ownership).values, user, &raw mut (*e).user);
            (*list).has_user = true;
        }
        (*e).pattern = if pattern.is_null() || *pattern == 0 {
            ptr::null_mut()
        } else {
            duplicate(h, pattern)
        };
        (*e).module = if module.is_null() || *module == 0 {
            ptr::null_mut()
        } else {
            duplicate(h, module)
        };
        (*e).number = nr;
        if kind != 1 && !crate::unicode::reovim_isprint(kind as i32, (*h.text).chartab) {
            kind = 0;
        }
        (*e).kind = kind;
        (*e).valid = valid;
        let last = &raw mut (*list).last;
        if (*list).count <= 0 {
            (*list).first = e;
            (*list).current = e;
            (*list).index = 0;
            (*e).previous = ptr::null_mut();
        } else {
            assert!(!(*last).is_null());
            (*e).previous = *last;
            (**last).next = e;
        }
        (*e).next = ptr::null_mut();
        (*e).cleared = 0;
        *last = e;
        (*list).count = (*list).count.wrapping_add(1);
        if (*list).index == 0 && (*e).valid != 0 {
            (*list).index = (*list).count;
            (*list).current = e;
        }
        1
    }
}
unsafe fn process(
    h: &FlowHost,
    list: *mut List,
    first: *mut Format,
    s: *mut State,
    f: *mut Fields,
) -> i32 {
    unsafe {
        let result = input::reovim_qf_input_next(s, h.input);
        if result != 1 {
            return result;
        }
        let result = line(h, list, (*s).line, (*s).length, first, f);
        if result != 1 {
            return result;
        }
        add(
            h,
            list,
            (*list).directory,
            filename(list, f),
            (*f).module,
            (*f).buffer,
            (*f).message,
            (*f).line,
            (*f).end_line,
            (*f).column,
            (*f).end_column,
            (*f).visual as i8,
            (*f).pattern,
            (*f).number,
            (*f).kind,
            (*f).user,
            (*f).valid as i8,
        )
    }
}
macro_rules! export{($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Arguments and borrowed host retain the corresponding Native Quickfix contracts.
 #[unsafe(no_mangle)]#[allow(clippy::too_many_arguments)]
 pub unsafe extern "C" fn $symbol($($arg:$ty,)*host:*const FlowHost)->$ret{unsafe{$kernel(&*host,$($arg,)*)}}
};}
export!(reovim_qf_push_directory,push,(name:*mut u8,slot:*mut *mut Directory,file:bool)->*mut u8);
export!(reovim_qf_pop_directory,pop,(slot:*mut *mut Directory)->*mut u8);
export!(reovim_qf_guess_filepath,guess,(list:*mut List,name:*mut u8)->*mut u8);
export!(reovim_qf_file_number,fnum,(list:*mut List,directory:*mut u8,name:*mut u8)->i32);
export!(reovim_qf_directory_prefix,directory_prefix,(code:i32,f:*mut Fields,list:*mut List)->i32);
export!(reovim_qf_file_prefix,file_prefix,(code:i32,f:*mut Fields,list:*mut List,tail:*const u8)->i32);
export!(reovim_qf_multiline,multiline,(code:i32,list:*mut List,f:*mut Fields)->i32);
export!(reovim_qf_parse_line,line,(list:*mut List,text:*mut u8,len:usize,first:*mut Format,f:*mut Fields)->i32);
export!(reovim_qf_add_entry,add,(list:*mut List,dir:*mut u8,name:*mut u8,module:*mut u8,number:i32,message:*mut u8,lnum:i32,end:i32,col:i32,end_col:i32,visual:i8,pattern:*mut u8,nr:i32,kind:i8,user:*mut Value,valid:i8)->i32);
export!(reovim_qf_process_line,process,(list:*mut List,first:*mut Format,s:*mut State,f:*mut Fields)->i32);

/// # Safety
/// Output is writable for capacity usize elements.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_flow_layout(out: *mut usize, capacity: usize) -> usize {
    let v = [
        core::mem::size_of::<FlowHost>(),
        core::mem::align_of::<FlowHost>(),
        core::mem::offset_of!(FlowHost, parser),
        core::mem::offset_of!(FlowHost, input),
        core::mem::offset_of!(FlowHost, windows),
        core::mem::offset_of!(FlowHost, buffer),
        core::mem::offset_of!(FlowHost, cache_name),
        core::mem::offset_of!(FlowHost, cache_reference),
        core::mem::offset_of!(FlowHost, buffer_entry),
        core::mem::offset_of!(FlowHost, path_flags),
        core::mem::offset_of!(FlowHost, text),
        core::mem::offset_of!(FlowHost, concat),
        core::mem::offset_of!(FlowHost, is_directory),
        core::mem::offset_of!(FlowHost, slash),
        core::mem::offset_of!(FlowHost, fix_name),
        core::mem::offset_of!(FlowHost, compare),
        core::mem::offset_of!(FlowHost, shorten),
        core::mem::offset_of!(FlowHost, breakcheck),
        core::mem::offset_of!(FlowHost, directory_error),
    ];
    if capacity >= v.len() {
        unsafe {
            ptr::copy_nonoverlapping(v.as_ptr(), out, v.len());
        }
    }
    v.len()
}
