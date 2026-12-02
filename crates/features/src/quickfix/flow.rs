//! Line parsing, directory/file stacks and entry creation share one Quickfix owner.
use super::{
    Directory, Entry, List,
    input::{self, State},
    parser::{self, Fields, Format},
    retired,
};
use crate::{
    storage::buffer,
    value::{self, Value, window},
};
use core::ptr;
const BUFFER_ENTRY: usize = 10168;
const PATH_FLAGS: u32 = 1;
unsafe fn duplicate(p: *const u8) -> *mut u8 {
    unsafe {
        let n = crate::text::length(p) + 1;
        let out = crate::allocation::xmalloc(n).cast();
        ptr::copy_nonoverlapping(p, out, n);
        out
    }
}
unsafe fn free(p: *mut u8) {
    unsafe {
        crate::allocation::xfree(p.cast());
    }
}
unsafe fn push(name: *mut u8, slot: *mut *mut Directory, file: bool) -> *mut u8 {
    unsafe {
        let mut node =
            crate::allocation::xmalloc(core::mem::size_of::<Directory>()).cast::<Directory>();
        (*node).next = *slot;
        *slot = node;
        if crate::paths::reovim_path_abs_name(name, PATH_FLAGS) || (**slot).next.is_null() || file {
            (**slot).name = duplicate(name);
        } else {
            node = (**slot).next;
            (**slot).name = ptr::null_mut();
            while !node.is_null() {
                let path = crate::paths::native_paths().concat_fnames((*node).name, name);
                if crate::filesystem::reovim_os_isdir(path) {
                    free((**slot).name);
                    (**slot).name = path;
                    break;
                }
                free(path);
                node = (*node).next;
            }
            while (**slot).next != node {
                let old = (**slot).next;
                (**slot).next = (*old).next;
                free((*old).name);
                free(old.cast());
            }
            if node.is_null() {
                free((**slot).name);
                (**slot).name = duplicate(name);
            }
        }
        if !(**slot).name.is_null() {
            return (**slot).name;
        }
        let old = *slot;
        *slot = (*old).next;
        free(old.cast());
        ptr::null_mut()
    }
}
unsafe fn pop(slot: *mut *mut Directory) -> *mut u8 {
    unsafe {
        if !(*slot).is_null() {
            let old = *slot;
            *slot = (*old).next;
            free((*old).name);
            free(old.cast());
        }
        if (*slot).is_null() {
            ptr::null_mut()
        } else {
            (**slot).name
        }
    }
}
unsafe fn guess(list: *mut List, name: *mut u8) -> *mut u8 {
    unsafe {
        if (*list).directories.is_null() {
            return ptr::null_mut();
        }
        let mut node = (*(*list).directories).next;
        let mut full = ptr::null_mut();
        while !node.is_null() {
            free(full);
            full = crate::paths::native_paths().concat_fnames((*node).name, name);
            if crate::filesystem::reovim_os_path_exists(full) {
                break;
            }
            node = (*node).next;
        }
        free(full);
        while (*(*list).directories).next != node {
            let old = (*(*list).directories).next;
            (*(*list).directories).next = (*old).next;
            free((*old).name);
            free(old.cast());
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
unsafe fn fnum(list: *mut List, mut directory: *mut u8, name: *mut u8) -> i32 {
    unsafe {
        if name.is_null() || *name == 0 {
            return 0;
        }
        let mut allocated = ptr::null_mut();
        let text = if !directory.is_null() && !crate::paths::reovim_path_abs_name(name, PATH_FLAGS)
        {
            allocated = crate::paths::native_paths().concat_fnames(directory, name);
            if !crate::filesystem::reovim_os_path_exists(allocated) {
                free(allocated);
                directory = guess(list, name);
                allocated = if !directory.is_null() {
                    crate::paths::native_paths().concat_fnames(directory, name)
                } else {
                    duplicate(name)
                };
            }
            allocated
        } else {
            name
        };
        let windows = retired::window_host() as *const _;
        let cache_ref = (&raw mut retired::qf_last_bufref).cast::<buffer::Reference>();
        let b;
        if !retired::qf_last_bufname.is_null()
            && equal(text, retired::qf_last_bufname)
            && window::reovim_bufref_valid(cache_ref.cast(), windows)
        {
            b = (*cache_ref).buffer;
            free(allocated);
        } else {
            free(retired::qf_last_bufname);
            b = window::reovim_buflist_new(text, ptr::null_mut(), 0, 16, windows);
            retired::qf_last_bufname = if text == allocated {
                text
            } else {
                duplicate(text)
            };
            buffer::reovim_buffer_reference(cache_ref.cast(), b, retired::storage_buffer_host());
        }
        if b.is_null() {
            return 0;
        }
        *b.add(BUFFER_ENTRY).cast::<i32>() = if (*list).kind == 0 { 1 } else { 2 };
        *b.add(crate::value::window::BUF_NUMBER).cast::<i32>()
    }
}
unsafe fn directory_prefix(code: i32, f: *mut Fields, list: *mut List) -> i32 {
    unsafe {
        if code == b'D' as i32 {
            if *(*f).filename == 0 {
                crate::message::emsg(c"E379: Missing or empty directory name".as_ptr().cast());
                return 0;
            }
            (*list).directory = push((*f).filename, &raw mut (*list).directories, false);
            if (*list).directory.is_null() {
                return 0;
            }
        } else if code == b'X' as i32 {
            (*list).directory = pop(&raw mut (*list).directories);
        }
        1
    }
}
unsafe fn file_prefix(code: i32, f: *mut Fields, list: *mut List, tail: *const u8) -> i32 {
    unsafe {
        (*f).valid = false;
        if *(*f).filename == 0 || crate::filesystem::reovim_os_path_exists((*f).filename) {
            if *(*f).filename != 0 && code == b'P' as i32 {
                (*list).filename = push((*f).filename, &raw mut (*list).files, true);
            } else if code == b'Q' as i32 {
                (*list).filename = pop(&raw mut (*list).files);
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
unsafe fn multiline(code: i32, list: *mut List, f: *mut Fields) -> i32 {
    unsafe {
        if !(*list).ignore {
            let e = (*list).last;
            if e.is_null() {
                return 0;
            }
            if *(*f).message != 0 {
                let n = crate::text::length((*e).text);
                let m = crate::text::length((*f).message);
                (*e).text = crate::allocation::xrealloc((*e).text.cast(), n + m + 2).cast();
                *(*e).text.add(n) = b'\n';
                ptr::copy_nonoverlapping((*f).message, (*e).text.add(n + 1), m + 1);
            }
            if (*e).number == -1 {
                (*e).number = (*f).number;
            }
            if crate::unicode::reovim_isprint(
                (*f).kind as i32,
                crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab(),
            ) && (*e).kind == 0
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
                (*e).buffer = fnum(list, (*list).directory, filename(list, f));
            }
        }
        if code == b'Z' as i32 {
            (*list).multiline = false;
            (*list).ignore = false;
        }
        crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
        4
    }
}
unsafe fn line(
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
            let start = &raw mut retired::fmt_start;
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
                    let result = directory_prefix(code, f, list);
                    if result != 1 {
                        return result;
                    }
                }
                let result = parser::reovim_qf_nomatch(text, len, f);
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
                    let result = multiline(code, list, f);
                    if result != 1 {
                        return result;
                    }
                } else if b"OPQ".contains(&(code as u8)) && file_prefix(code, f, list, tail) == 5 {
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
        let windows = retired::window_host() as *const _;
        let e = crate::allocation::xmalloc(core::mem::size_of::<Entry>()).cast::<Entry>();
        let b;
        if number != 0 {
            b = window::reovim_buflist_findnr(number, windows);
            (*e).buffer = number;
            if !b.is_null() {
                *b.add(BUFFER_ENTRY).cast::<i32>() |= if (*list).kind == 0 { 1 } else { 2 };
            }
        } else {
            (*e).buffer = fnum(list, dir, name);
            b = window::reovim_buflist_findnr((*e).buffer, windows);
        }
        let full = if !name.is_null() {
            crate::paths::native_paths().fix_name(name)
        } else {
            ptr::null_mut()
        };
        (*e).filename = ptr::null_mut();
        if !b.is_null() {
            let bname = *b
                .add(crate::value::window::BUFFER_FULL_NAME)
                .cast::<*mut u8>();
            if !bname.is_null()
                && !full.is_null()
                && crate::paths::native_paths().fnamecmp(full, bname) != 0
            {
                let p = super::try_shorten_fname(full);
                if !p.is_null() {
                    (*e).filename = duplicate(p);
                }
            }
        }
        free(full);
        (*e).text = duplicate(message);
        (*e).line = lnum;
        (*e).end_line = end;
        (*e).column = col;
        (*e).end_column = end_col;
        (*e).visual = visual;
        if user.is_null() || (*user).kind == 0 {
            (*e).user.kind = 0;
        } else {
            value::reovim_tv_copy(
                &raw const retired::reovim_value_host,
                user,
                &raw mut (*e).user,
            );
            (*list).has_user = true;
        }
        (*e).pattern = if pattern.is_null() || *pattern == 0 {
            ptr::null_mut()
        } else {
            duplicate(pattern)
        };
        (*e).module = if module.is_null() || *module == 0 {
            ptr::null_mut()
        } else {
            duplicate(module)
        };
        (*e).number = nr;
        if kind != 1
            && !crate::unicode::reovim_isprint(
                kind as i32,
                crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab(),
            )
        {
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
unsafe fn process(list: *mut List, first: *mut Format, s: *mut State, f: *mut Fields) -> i32 {
    unsafe {
        let result = input::reovim_qf_input_next(s);
        if result != 1 {
            return result;
        }
        let result = line(list, (*s).line, (*s).length, first, f);
        if result != 1 {
            return result;
        }
        add(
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
 /// Arguments retain the corresponding Native Quickfix contracts.
 #[allow(clippy::too_many_arguments)]
 pub unsafe extern "C" fn $symbol($($arg:$ty),*)->$ret{unsafe{$kernel($($arg),*)}}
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
