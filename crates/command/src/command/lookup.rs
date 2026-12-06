//! Built-in and user-command lookup retains Native table ordering and abbreviations.
use super::arguments::{field, reovim_cmd_one_letter};
pub use crate::ex_cmds_table::Definition;
use crate::{
    allocation::reovim_xstrdup,
    completion::{
        registry::{reovim_expand_user_command_name, reovim_get_user_command_name},
        user_context::reovim_find_ucmd,
    },
    text::reovim_text_skipwhite,
    value::Value,
};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct Modifier {
    pub name: *const u8,
    pub minimum: i32,
    pub count: i32,
}

#[inline(always)]
pub fn commands() -> *const Definition {
    super::ex_docmd_retired::CMDNAMES.0.as_ptr()
}
#[inline(always)]
pub(crate) fn count() -> i32 {
    super::ex_docmd_retired::CMD_SIZE
}
#[inline(always)]
pub(crate) fn generated_count() -> i32 {
    super::ex_docmd_retired::COMMAND_COUNT
}
#[inline(always)]
pub(crate) fn index1() -> *const u16 {
    super::ex_docmd_retired::CMDIDXS1.as_ptr()
}
#[inline(always)]
pub(crate) fn index2() -> *const u8 {
    super::ex_docmd_retired::CMDIDXS2.as_ptr().cast()
}
#[inline(always)]
pub(crate) fn modifiers() -> *const Modifier {
    super::ex_docmd_retired::cmdmods.0.as_ptr()
}
#[inline(always)]
pub(crate) fn modifier_count() -> usize {
    24
}
#[inline(always)]
pub(crate) fn ids() -> *const i32 {
    super::ex_docmd_retired::reovim_ex_lookup_ids.as_ptr()
}
#[inline(always)]
pub(crate) fn functions() -> *const *const c_void {
    super::ex_docmd_retired::reovim_ex_lookup_functions
        .0
        .as_ptr()
}
#[inline(always)]
pub(crate) unsafe fn get_string(tv: *const Value) -> *const u8 {
    unsafe { crate::value::typval_retired::entry_tv_get_string(tv.cast()).cast() }
}
#[inline(always)]
pub(crate) fn user_index() -> usize {
    156
}
#[inline(always)]
pub(crate) fn expand_nothing() -> i32 {
    super::ex_docmd_retired::EXPAND_NOTHING
}
unsafe fn command(e: *mut c_void) -> *mut u8 {
    unsafe { *field(e, 12) }
}
unsafe fn prefix(a: *const u8, b: *const u8, n: usize) -> bool {
    unsafe {
        for i in 0..n {
            if *a.add(i) != *b.add(i) {
                return false;
            }
            if *a.add(i) == 0 {
                return true;
            }
        }
        true
    }
}
/// # Safety
/// Native command tables, IDs and parser fields must follow the original function contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_find_ex_command(
    e: *mut c_void,
    full: *mut i32,
) -> *mut u8 {
    unsafe {
        let mut p = command(e);
        if reovim_cmd_one_letter(p, field(e, 1)) != 0 {
            p = p.add(1);
            if !full.is_null() {
                *full = 1;
            }
        } else {
            while (*p).is_ascii_alphabetic() {
                p = p.add(1);
            }
            if *command(e) == b'p' && *command(e).add(1) == b'y' {
                while (*p).is_ascii_alphanumeric() {
                    p = p.add(1);
                }
            }
            if p == command(e)
                && matches!(*p, b'@' | b'!' | b'=' | b'>' | b'<' | b'&' | b'~' | b'#')
            {
                p = p.add(1);
            }
            let mut length = p.offset_from(command(e)) as i32;
            if *command(e) == b'd' && matches!(*p.sub(1), b'l' | b'p') {
                let mut i = 0;
                while i < length {
                    if *command(e).add(i as usize)
                        != *c"delete".as_ptr().cast::<u8>().add(i as usize)
                    {
                        break;
                    }
                    i += 1;
                }
                if i == length - 1 {
                    length -= 1;
                    *field::<i32>(e, 4) |= if *p.sub(1) == b'l' { 1 } else { 4 };
                }
            }
            let first = *command(e);
            let index = if first.is_ascii_lowercase() {
                let second = if length == 1 { 0 } else { *command(e).add(1) };
                if self::generated_count() != self::count() {
                    super::ex_docmd_retired::reovim_ex_lookup_fatal();
                }
                let mut index = i32::from(*self::index1().add((first - b'a') as usize));
                if second.is_ascii_lowercase() {
                    index += i32::from(
                        *self::index2()
                            .add((first - b'a') as usize * 26 + (second - b'a') as usize),
                    );
                }
                index
            } else if first.is_ascii_uppercase() {
                *self::ids()
            } else {
                *self::ids().add(1)
            };
            *field::<i32>(e, 1) = index;
            assert!(index >= 0);
            if length == 3 && prefix(c"def".as_ptr().cast(), command(e), 3) {
                *field::<i32>(e, 1) = self::count();
            }
            while *field::<i32>(e, 1) < self::count() {
                let entry = self::commands().add(*field::<i32>(e, 1) as usize);
                if prefix((*entry).name, command(e), length as usize) {
                    if !full.is_null() && *(*entry).name.add(length as usize) == 0 {
                        *full = 1;
                    }
                    break;
                }
                *field::<i32>(e, 1) += 1;
            }
            if *field::<i32>(e, 1) == self::count() && (*command(e)).is_ascii_uppercase() {
                while (*p).is_ascii_alphanumeric() {
                    p = p.add(1);
                }
                p = reovim_find_ucmd(e, p, full, ptr::null_mut(), ptr::null_mut());
            }
            if p == command(e) {
                *field::<i32>(e, 1) = self::count();
            }
        }
        p
    }
}
/// # Safety
/// Native command tables, IDs and parser fields must follow the original function contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_exists(name: *const u8, e: *mut c_void) -> i32 {
    unsafe {
        for i in 0..self::modifier_count() {
            let m = &*self::modifiers().add(i);
            let mut j = 0;
            while *name.add(j) != 0 {
                if *name.add(j) != *m.name.add(j) {
                    break;
                }
                j += 1;
            }
            if *name.add(j) == 0 && j as i32 >= m.minimum {
                return if *m.name.add(j) == 0 { 2 } else { 1 };
            }
        }
        *field::<*const u8>(e, 12) = if matches!(*name, b'2' | b'3') {
            name.add(1)
        } else {
            name
        };
        *field::<i32>(e, 1) = 0;
        *field::<i32>(e, 4) = 0;
        let mut full = 0;
        let p = reovim_cmd_find_ex_command(e, &mut full);
        if p.is_null() {
            return 3;
        }
        if (*name).is_ascii_digit() && *field::<i32>(e, 1) != *self::ids().add(2) {
            return 0;
        }
        if *reovim_text_skipwhite(p) != 0 {
            return 0;
        }
        if *field::<i32>(e, 1) == self::count() {
            0
        } else if full != 0 {
            2
        } else {
            1
        }
    }
}
/// # Safety
/// Native command tables, IDs and parser fields must follow the original function contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_get_cmdidx(cmd: *const u8, length: usize) -> i32 {
    unsafe {
        if length == 3 && prefix(c"def".as_ptr().cast(), cmd, 3) {
            return self::count();
        }
        let mut index = 0;
        if reovim_cmd_one_letter(cmd, &mut index) == 0 {
            while index < self::count() {
                if prefix((*self::commands().add(index as usize)).name, cmd, length) {
                    break;
                }
                index += 1;
            }
        }
        index
    }
}
/// # Safety
/// Native command tables, IDs and parser fields must follow the original function contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_get_argt(index: i32) -> u32 {
    unsafe { (*self::commands().add(index as usize)).flags }
}
/// # Safety
/// Native command tables, IDs and parser fields must follow the original function contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_is_loclist(index: i32) -> bool {
    unsafe {
        if index < 0 || index >= self::count() {
            false
        } else {
            *(*self::commands().add(index as usize)).name == b'l'
        }
    }
}
/// # Safety
/// Native command tables, IDs and parser fields must follow the original function contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_is_map(index: i32) -> bool {
    unsafe {
        if index < 0 {
            return false;
        }
        let function = (*self::commands().add(index as usize)).function;
        core::slice::from_raw_parts(self::functions(), 5).contains(&function)
    }
}
/// # Safety
/// Native command tables, IDs and parser fields must follow the original function contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_is_ni(index: i32) -> bool {
    unsafe {
        index >= 0
            && core::slice::from_raw_parts(self::functions().add(5), 2)
                .contains(&(*self::commands().add(index as usize)).function)
    }
}
/// # Safety
/// Native command tables, IDs and parser fields must follow the original function contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_after_range(e: *mut c_void) -> *mut u8 {
    unsafe {
        let saved = command(e);
        *field::<*mut u8>(e, 12) =
            super::reovim_ex_range(saved, ptr::null_mut(), self::expand_nothing());
        let p = reovim_cmd_find_ex_command(e, ptr::null_mut());
        *field::<*mut u8>(e, 12) = saved;
        p
    }
}
/// # Safety
/// Native command tables, IDs and parser fields must follow the original function contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_fullcommand(
    arguments: *mut Value,
    result: *mut Value,
    e: *mut c_void,
) {
    unsafe {
        let mut name = self::get_string(arguments).cast_mut();
        (*result).kind = 2;
        (*result).data.string = ptr::null_mut();
        while *name == b':' {
            name = name.add(1);
        }
        name = super::reovim_ex_range(name, ptr::null_mut(), self::expand_nothing());
        *field::<*mut u8>(e, 12) = if matches!(*name, b'2' | b'3') {
            name.add(1)
        } else {
            name
        };
        *field::<i32>(e, 1) = 0;
        *field::<i32>(e, 4) = 0;
        let p = reovim_cmd_find_ex_command(e, ptr::null_mut());
        let index = *field::<i32>(e, 1);
        if p.is_null() || index == self::count() {
            return;
        }
        let name = if index < 0 {
            reovim_get_user_command_name(
                *e.cast::<u8>().add(self::user_index()).cast::<i32>(),
                index,
            )
        } else {
            (*self::commands().add(index as usize)).name
        };
        (*result).data.string = reovim_xstrdup(name);
    }
}
/// # Safety
/// Native command tables, IDs and parser fields must follow the original function contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_get_name(_context: *mut c_void, index: i32) -> *mut u8 {
    unsafe {
        if index >= self::count() {
            reovim_expand_user_command_name(index)
        } else {
            (*self::commands().add(index as usize)).name
        }
    }
}
