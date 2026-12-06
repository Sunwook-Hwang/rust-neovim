//! Ex command prefixes, separators and ++ arguments retain Native byte contracts.
use crate::{
    allocation::reovim_xstrdup,
    os_shell::utfc_ptr2len,
    text::{case_compare::strcasecmp, reovim_text_skipwhite},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

#[inline(always)]
pub(crate) fn offsets() -> *const usize {
    super::ex_docmd_retired::reovim_ex_argument_offsets.as_ptr()
}
#[inline(always)]
pub(crate) fn ids() -> *const i32 {
    super::ex_docmd_retired::reovim_ex_argument_ids.as_ptr()
}
#[inline(always)]
pub(crate) fn dollar() -> *mut u8 {
    (&raw mut super::ex_docmd_retired::dollar_command).cast()
}
#[inline(always)]
pub(crate) fn byte_lengths() -> *const u8 {
    ((&raw const crate::value::mbyte::retired::utf8len_tab).cast::<[u8; 256]>()).cast()
}
pub(super) unsafe fn field<T>(e: *mut c_void, i: usize) -> *mut T {
    unsafe { e.cast::<u8>().add(*self::offsets().add(i)).cast() }
}
unsafe fn arg(e: *mut c_void) -> *mut u8 {
    unsafe { *field(e, 0) }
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
pub unsafe extern "C" fn reovim_cmd_one_letter(p: *const u8, index: *mut i32) -> i32 {
    unsafe {
        if *p == b'k' && (*p.add(1) != b'e' || (*p.add(1) == b'e' && *p.add(2) != b'e')) {
            *index = *self::ids();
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
            *index = *self::ids().add(1);
            return 1;
        }
        0
    }
}
/// # Safety
/// Host IDs are the five Native expression command IDs.
pub unsafe extern "C" fn reovim_cmd_has_expr_args(id: i32) -> bool {
    unsafe {
        let ids = self::ids();
        id == *ids.add(6)
            || id == *ids.add(7)
            || id == *ids.add(8)
            || id == *ids.add(9)
            || id == *ids.add(10)
    }
}
/// # Safety
/// Input is writable through NUL; compose implements the existing Native Unicode policy.
pub unsafe extern "C" fn reovim_cmd_skip_arg(mut p: *mut u8, remove: bool) -> *mut u8 {
    unsafe {
        if !remove {
            while *p != 0 && !space(*p) {
                if *p == b'\\' && *p.add(1) != 0 {
                    p = p.add(1);
                }
                p = p.add(utfc_ptr2len(p) as usize);
            }
            return p;
        }
        while *p != 0 && !space(*p) && *p != b'\\' {
            p = p.add(utfc_ptr2len(p) as usize);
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
            let length = utfc_ptr2len(source) as usize;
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
pub unsafe extern "C" fn reovim_cmd_getargcmd(pp: *mut *mut u8) -> *mut u8 {
    unsafe {
        let mut p = *pp;
        let mut command = ptr::null_mut();
        if *p == b'+' {
            p = p.add(1);
            if space(*p) || *p == 0 {
                command = self::dollar();
            } else {
                command = p;
                p = reovim_cmd_skip_arg(command, true);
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
pub unsafe extern "C" fn reovim_cmd_get_flags(e: *mut c_void) {
    unsafe {
        while matches!(*arg(e), b'l' | b'p' | b'#') {
            *field::<i32>(e, 4) |= match *arg(e) {
                b'l' => 1,
                b'p' => 4,
                _ => 2,
            };
            *field::<*mut u8>(e, 0) = reovim_text_skipwhite(arg(e).add(1));
        }
    }
}
/// # Safety
/// Native command IDs and writable argument slot are valid.
pub unsafe extern "C" fn reovim_cmd_parse_bang(e: *const c_void, pp: *mut *mut u8) -> bool {
    unsafe {
        let id = *field::<i32>(e.cast_mut(), 1);
        if **pp == b'!' && !core::slice::from_raw_parts(self::ids().add(1), 3).contains(&id) {
            *pp = (*pp).add(1);
            true
        } else {
            false
        }
    }
}
/// # Safety
/// Register callbacks preserve ownership of the duplicated expression string.
pub unsafe extern "C-unwind" fn reovim_cmd_parse_register(e: *mut c_void) {
    unsafe {
        let id = *field::<i32>(e, 1);
        if *field::<u32>(e, 2) & 0x200 != 0
            && *arg(e) != 0
            && (id >= 0 || *arg(e) != b'=')
            && !(*field::<u32>(e, 2) & 0x400 != 0 && (*arg(e)).is_ascii_digit())
            && super::ex_docmd_retired::valid_yank_reg(
                i32::from(*arg(e) as i8),
                id >= 0 && id != *self::ids().add(4) && id != *self::ids().add(5),
            )
        {
            *field::<i32>(e, 5) = i32::from(*arg(e));
            *field::<*mut u8>(e, 0) = arg(e).add(1);
            if *arg(e).sub(1) == b'=' && *arg(e) != 0 {
                if *field::<i32>(e, 3) == 0 {
                    super::ex_docmd_retired::set_expr_line(reovim_xstrdup(arg(e)));
                }
                *field::<*mut u8>(e, 0) = arg(e).add(CStr::from_ptr(arg(e).cast()).count_bytes());
            }
            *field::<*mut u8>(e, 0) = reovim_text_skipwhite(arg(e));
        }
    }
}
/// # Safety
/// Input is terminated and command fields use Native offsets.
pub unsafe extern "C" fn reovim_cmd_get_bad_opt(p: *const u8, e: *mut c_void) -> i32 {
    unsafe {
        let value = if strcasecmp(p, c"keep".as_ptr().cast()) == 0 {
            -1
        } else if strcasecmp(p, c"drop".as_ptr().cast()) == 0 {
            -2
        } else if *self::byte_lengths().add(*p as usize) == 1 && *p.add(1) == 0 {
            i32::from(*p)
        } else {
            return 0;
        };
        *field::<i32>(e, 11) = value;
        1
    }
}
/// # Safety
/// Index is nonnegative; returned static strings are borrowed and must not be mutated.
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
pub unsafe extern "C" fn reovim_cmd_getargopt(e: *mut c_void) -> i32 {
    unsafe {
        let mut p = arg(e).add(2);
        if prefix(p, b"bin") || prefix(p, b"nobin") {
            if *p == b'n' {
                p = p.add(2);
                *field::<i32>(e, 6) = 2;
            } else {
                *field::<i32>(e, 6) = 1;
            }
            if !reovim_cmd_checkforcmd(&mut p, c"binary".as_ptr().cast(), 3) {
                return 0;
            }
            *field::<*mut u8>(e, 0) = reovim_text_skipwhite(p);
            return 1;
        }
        if prefix(p, b"edit") && !(*p.add(4)).is_ascii_alphabetic() {
            *field::<i32>(e, 7) = 1;
            *field::<*mut u8>(e, 0) = reovim_text_skipwhite(p.add(4));
            return 1;
        }
        if *p == b'p' && !(*p.add(1)).is_ascii_alphabetic() {
            *field::<i32>(e, 8) = 1;
            *field::<*mut u8>(e, 0) = reovim_text_skipwhite(p.add(1));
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
        let index = p.offset_from(*field::<*mut u8>(e, 12)) as i32;
        if kind != 11 {
            *field::<i32>(e, kind) = index;
        }
        p = reovim_cmd_skip_arg(p, false);
        *field::<*mut u8>(e, 0) = reovim_text_skipwhite(p);
        *p = 0;
        if kind == 9 {
            let start = (*field::<*mut u8>(e, 12)).add(*field::<i32>(e, 9) as usize);
            if !matches!(
                CStr::from_ptr(start.cast()).to_bytes(),
                b"dos" | b"unix" | b"mac"
            ) {
                return 0;
            }
            *field::<i32>(e, 9) =
                i32::from(*(*field::<*mut u8>(e, 12)).add(*field::<i32>(e, 9) as usize));
        } else if kind == 10 {
            let mut q = (*field::<*mut u8>(e, 12)).add(*field::<i32>(e, 10) as usize);
            while *q != 0 {
                *q = q.read().to_ascii_lowercase();
                q = q.add(1);
            }
        } else if reovim_cmd_get_bad_opt((*field::<*mut u8>(e, 12)).add(index as usize), e) == 0 {
            return 0;
        }
        1
    }
}
