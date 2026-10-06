//! Ex command prefixes, separators and ++ arguments retain Native byte contracts.
use crate::{
    allocation::{AllocationHost, reovim_xstrdup},
    grapheme::reovim_utfc_ptr2len,
    text::reovim_text_skipwhite,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
#[repr(C)]
pub struct ArgumentHost {
    pub offsets: *const usize,
    pub ids: *const i32,
    pub allocation: *const AllocationHost,
    pub compose: unsafe extern "C" fn(*const u8, *const u8, *mut i32) -> bool,
    pub case_compare: unsafe extern "C" fn(*const u8, *const u8) -> i32,
    pub check_format: unsafe extern "C" fn(*mut u8) -> i32,
    pub valid_register: unsafe extern "C" fn(i32, bool) -> bool,
    pub set_expression: unsafe extern "C-unwind" fn(*mut u8),
    pub dollar: *mut u8,
    pub byte_lengths: *const u8,
}
pub(super) unsafe fn field<T>(e: *mut c_void, i: usize, h: &ArgumentHost) -> *mut T {
    unsafe { e.cast::<u8>().add(*h.offsets.add(i)).cast() }
}
unsafe fn arg(e: *mut c_void, h: &ArgumentHost) -> *mut u8 {
    unsafe { *field(e, 0, h) }
}
unsafe fn prefix(p: *const u8, s: &[u8]) -> bool {
    unsafe {
        for (i, b) in s.iter().enumerate() {
            if *p.add(i) != *b {
                return false;
            }
        }
        true
    }
}
fn space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}
/// # Safety
/// Input is readable through NUL; output points within the same allocation or is null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmd_find_nextcmd(mut p: *const u8) -> *mut u8 {
    unsafe {
        while !matches!(*p, b'|' | b'\n') {
            if *p == 0 {
                return ptr::null_mut();
            }
            p = p.add(1);
        }
        p.add(1).cast_mut()
    }
}
/// # Safety
/// Input is readable through NUL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmd_check_nextcmd(p: *mut u8) -> *mut u8 {
    unsafe {
        let s = reovim_text_skipwhite(p);
        if matches!(*s, b'|' | b'\n') {
            s.add(1)
        } else {
            ptr::null_mut()
        }
    }
}
/// # Safety
/// Pointer slot and both strings follow checkforcmd's Native contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmd_checkforcmd(
    pp: *mut *mut u8,
    cmd: *const u8,
    min: i32,
) -> bool {
    unsafe {
        let mut i = 0;
        while *cmd.add(i) != 0 {
            if *cmd.add(i) != *(*pp).add(i) {
                break;
            }
            i += 1;
        }
        if i as i32 >= min && !(*(*pp).add(i)).is_ascii_alphabetic() {
            *pp = reovim_text_skipwhite((*pp).add(i));
            true
        } else {
            false
        }
    }
}
/// # Safety
/// Command and output index are valid; host provides Native command IDs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmd_one_letter(
    p: *const u8,
    index: *mut i32,
    host: *const ArgumentHost,
) -> i32 {
    unsafe {
        let h = &*host;
        if *p == b'k' && (*p.add(1) != b'e' || (*p.add(1) == b'e' && *p.add(2) != b'e')) {
            *index = *h.ids;
            return 1;
        }
        if *p == b's'
            && ((*p.add(1) == b'c'
                && (*p.add(2) == 0
                    || (!matches!(*p.add(2), b's' | b'r')
                        && (*p.add(3) == 0 || (*p.add(3) != b'i' && *p.add(4) != b'p')))))
                || *p.add(1) == b'g'
                || (*p.add(1) == b'i' && !matches!(*p.add(2), b'm' | b'l' | b'g'))
                || *p.add(1) == b'I'
                || (*p.add(1) == b'r' && *p.add(2) != b'e'))
        {
            *index = *h.ids.add(1);
            return 1;
        }
        0
    }
}
/// # Safety
/// Host IDs are the five Native expression command IDs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmd_has_expr_args(id: i32, host: *const ArgumentHost) -> bool {
    unsafe {
        let ids = (*host).ids;
        id == *ids.add(6)
            || id == *ids.add(7)
            || id == *ids.add(8)
            || id == *ids.add(9)
            || id == *ids.add(10)
    }
}
/// # Safety
/// Input is writable through NUL; compose implements the existing Native Unicode policy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmd_skip_arg(
    mut p: *mut u8,
    remove: bool,
    host: *const ArgumentHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        if !remove {
            while *p != 0 && !space(*p) {
                if *p == b'\\' && *p.add(1) != 0 {
                    p = p.add(1);
                }
                p = p.add(reovim_utfc_ptr2len(p, h.compose) as usize);
            }
            return p;
        }
        while *p != 0 && !space(*p) && *p != b'\\' {
            p = p.add(reovim_utfc_ptr2len(p, h.compose) as usize);
        }
        if *p == 0 || space(*p) {
            return p;
        }
        let mut source = p;
        let mut destination = p;
        while *source != 0 && !space(*source) {
            if *source == b'\\' && *source.add(1) != 0 {
                source = source.add(1);
            }
            let length = reovim_utfc_ptr2len(source, h.compose) as usize;
            if destination != source {
                ptr::copy(source, destination, length);
            }
            source = source.add(length);
            destination = destination.add(length);
        }
        if destination != source {
            // Shift the untouched suffix once, including its terminating NUL.
            let suffix = CStr::from_ptr(source.cast()).count_bytes() + 1;
            ptr::copy(source, destination, suffix);
            // Repeated Native STRMOVE leaves each removed trailing byte zeroed.
            ptr::write_bytes(
                destination.add(suffix),
                0,
                source.offset_from(destination) as usize,
            );
        }
        destination
    }
}
/// # Safety
/// Writable argument and pointer slot follow getargcmd's Native contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmd_getargcmd(
    pp: *mut *mut u8,
    host: *const ArgumentHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let mut p = *pp;
        let mut command = ptr::null_mut();
        if *p == b'+' {
            p = p.add(1);
            if space(*p) || *p == 0 {
                command = h.dollar;
            } else {
                command = p;
                p = reovim_cmd_skip_arg(command, true, host);
                if *p != 0 {
                    *p = 0;
                    p = p.add(1);
                }
            }
            p = reovim_text_skipwhite(p);
            *pp = p;
        }
        command
    }
}
/// # Safety
/// Command fields and host offsets follow the Native Ex argument layout.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmd_get_flags(e: *mut c_void, host: *const ArgumentHost) {
    unsafe {
        let h = &*host;
        while matches!(*arg(e, h), b'l' | b'p' | b'#') {
            *field::<i32>(e, 4, h) |= match *arg(e, h) {
                b'l' => 1,
                b'p' => 4,
                _ => 2,
            };
            *field::<*mut u8>(e, 0, h) = reovim_text_skipwhite(arg(e, h).add(1));
        }
    }
}
/// # Safety
/// Native command IDs and writable argument slot are valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmd_parse_bang(
    e: *const c_void,
    pp: *mut *mut u8,
    host: *const ArgumentHost,
) -> bool {
    unsafe {
        let h = &*host;
        let id = *field::<i32>(e.cast_mut(), 1, h);
        if **pp == b'!' && !core::slice::from_raw_parts(h.ids.add(1), 3).contains(&id) {
            *pp = (*pp).add(1);
            true
        } else {
            false
        }
    }
}
/// # Safety
/// Register callbacks preserve ownership of the duplicated expression string.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cmd_parse_register(
    e: *mut c_void,
    host: *const ArgumentHost,
) {
    unsafe {
        let h = &*host;
        let id = *field::<i32>(e, 1, h);
        if *field::<u32>(e, 2, h) & 0x200 != 0
            && *arg(e, h) != 0
            && (id >= 0 || *arg(e, h) != b'=')
            && !(*field::<u32>(e, 2, h) & 0x400 != 0 && (*arg(e, h)).is_ascii_digit())
            && (h.valid_register)(
                i32::from(*arg(e, h) as i8),
                id >= 0 && id != *h.ids.add(4) && id != *h.ids.add(5),
            )
        {
            *field::<i32>(e, 5, h) = i32::from(*arg(e, h));
            *field::<*mut u8>(e, 0, h) = arg(e, h).add(1);
            if *arg(e, h).sub(1) == b'=' && *arg(e, h) != 0 {
                if *field::<i32>(e, 3, h) == 0 {
                    (h.set_expression)(reovim_xstrdup(arg(e, h), h.allocation));
                }
                *field::<*mut u8>(e, 0, h) =
                    arg(e, h).add(CStr::from_ptr(arg(e, h).cast()).count_bytes());
            }
            *field::<*mut u8>(e, 0, h) = reovim_text_skipwhite(arg(e, h));
        }
    }
}
/// # Safety
/// Input is terminated and command fields use Native offsets.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmd_get_bad_opt(
    p: *const u8,
    e: *mut c_void,
    host: *const ArgumentHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let value = if (h.case_compare)(p, c"keep".as_ptr().cast()) == 0 {
            -1
        } else if (h.case_compare)(p, c"drop".as_ptr().cast()) == 0 {
            -2
        } else if *h.byte_lengths.add(*p as usize) == 1 && *p.add(1) == 0 {
            i32::from(*p)
        } else {
            return 0;
        };
        *field::<i32>(e, 11, h) = value;
        1
    }
}
/// # Safety
/// Index is nonnegative; returned static strings are borrowed and must not be mutated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmd_get_bad_name(_context: *mut c_void, index: i32) -> *mut u8 {
    match index {
        0 => c"?".as_ptr(),
        1 => c"keep".as_ptr(),
        2 => c"drop".as_ptr(),
        _ => return ptr::null_mut(),
    }
    .cast_mut()
    .cast()
}
/// # Safety
/// Index is nonnegative; returned static strings are borrowed and must not be mutated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmd_get_argopt_name(_context: *mut c_void, index: i32) -> *mut u8 {
    match index {
        0 => c"fileformat=".as_ptr(),
        1 => c"encoding=".as_ptr(),
        2 => c"binary".as_ptr(),
        3 => c"nobinary".as_ptr(),
        4 => c"bad=".as_ptr(),
        5 => c"edit".as_ptr(),
        6 => c"p".as_ptr(),
        _ => return ptr::null_mut(),
    }
    .cast_mut()
    .cast()
}
/// # Safety
/// Command is mutable through NUL and option callbacks follow getargopt's Native contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmd_getargopt(e: *mut c_void, host: *const ArgumentHost) -> i32 {
    unsafe {
        let h = &*host;
        let mut p = arg(e, h).add(2);
        if prefix(p, b"bin") || prefix(p, b"nobin") {
            if *p == b'n' {
                p = p.add(2);
                *field::<i32>(e, 6, h) = 2;
            } else {
                *field::<i32>(e, 6, h) = 1;
            }
            if !reovim_cmd_checkforcmd(&mut p, c"binary".as_ptr().cast(), 3) {
                return 0;
            }
            *field::<*mut u8>(e, 0, h) = reovim_text_skipwhite(p);
            return 1;
        }
        if prefix(p, b"edit") && !(*p.add(4)).is_ascii_alphabetic() {
            *field::<i32>(e, 7, h) = 1;
            *field::<*mut u8>(e, 0, h) = reovim_text_skipwhite(p.add(4));
            return 1;
        }
        if *p == b'p' && !(*p.add(1)).is_ascii_alphabetic() {
            *field::<i32>(e, 8, h) = 1;
            *field::<*mut u8>(e, 0, h) = reovim_text_skipwhite(p.add(1));
            return 1;
        }
        let kind = if prefix(p, b"ff") {
            p = p.add(2);
            9
        } else if prefix(p, b"fileformat") {
            p = p.add(10);
            9
        } else if prefix(p, b"enc") {
            p = p.add(if prefix(p, b"encoding") { 8 } else { 3 });
            10
        } else if prefix(p, b"bad") {
            p = p.add(3);
            11
        } else {
            return 0;
        };
        if *p != b'=' {
            return 0;
        }
        p = p.add(1);
        let index = p.offset_from(*field::<*mut u8>(e, 12, h)) as i32;
        if kind != 11 {
            *field::<i32>(e, kind, h) = index;
        }
        p = reovim_cmd_skip_arg(p, false, host);
        *field::<*mut u8>(e, 0, h) = reovim_text_skipwhite(p);
        *p = 0;
        if kind == 9 {
            let start = (*field::<*mut u8>(e, 12, h)).add(*field::<i32>(e, 9, h) as usize);
            if (h.check_format)(start) == 0 {
                return 0;
            }
            *field::<i32>(e, 9, h) =
                i32::from(*(*field::<*mut u8>(e, 12, h)).add(*field::<i32>(e, 9, h) as usize));
        } else if kind == 10 {
            let mut q = (*field::<*mut u8>(e, 12, h)).add(*field::<i32>(e, 10, h) as usize);
            while *q != 0 {
                *q = q.read().to_ascii_lowercase();
                q = q.add(1);
            }
        } else if reovim_cmd_get_bad_opt((*field::<*mut u8>(e, 12, h)).add(index as usize), e, host)
            == 0
        {
            return 0;
        }
        1
    }
}
crate::foundations::layout!(
    reovim_ex_argument_host_layout,
    ArgumentHost {
        offsets,
        ids,
        allocation,
        compose,
        case_compare,
        check_format,
        valid_register,
        set_expression,
        dollar,
        byte_lengths
    }
);
