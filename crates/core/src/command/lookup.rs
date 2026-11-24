//! Built-in and user-command lookup retains Native table ordering and abbreviations.
use super::arguments::{ArgumentHost, field, reovim_cmd_one_letter};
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
pub struct Definition {
    pub name: *mut u8,
    pub function: *const c_void,
    pub preview: *const c_void,
    pub flags: u32,
    pub address: i32,
}
#[repr(C)]
pub struct Modifier {
    pub name: *const u8,
    pub minimum: i32,
    pub count: i32,
}
#[repr(C)]
pub struct LookupHost(pub u8);
impl LookupHost {
    #[inline(always)]
    pub(crate) fn arguments(&self) -> *const ArgumentHost {
        &raw const super::ex_docmd_retired::reovim_ex_argument_host
    }
    #[inline(always)]
    pub(crate) fn commands(&self) -> *const Definition {
        super::ex_docmd_retired::CMDNAMES.0.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn count(&self) -> i32 {
        super::ex_docmd_retired::CMD_SIZE
    }
    #[inline(always)]
    pub(crate) fn generated_count(&self) -> i32 {
        super::ex_docmd_retired::COMMAND_COUNT
    }
    #[inline(always)]
    pub(crate) fn index1(&self) -> *const u16 {
        super::ex_docmd_retired::CMDIDXS1.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn index2(&self) -> *const u8 {
        super::ex_docmd_retired::CMDIDXS2.as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn modifiers(&self) -> *const Modifier {
        super::ex_docmd_retired::cmdmods.0.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn modifier_count(&self) -> usize {
        24
    }
    #[inline(always)]
    pub(crate) fn ids(&self) -> *const i32 {
        super::ex_docmd_retired::reovim_ex_lookup_ids.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn functions(&self) -> *const *const c_void {
        super::ex_docmd_retired::reovim_ex_lookup_functions
            .0
            .as_ptr()
    }
    #[inline(always)]
    pub(crate) unsafe fn get_string(&self, tv: *const Value) -> *const u8 {
        unsafe { crate::value::typval_retired::entry_tv_get_string(tv.cast()).cast() }
    }
    #[inline(always)]
    pub(crate) fn user_index(&self) -> usize {
        156
    }
    #[inline(always)]
    pub(crate) fn expand_nothing(&self) -> i32 {
        super::ex_docmd_retired::EXPAND_NOTHING
    }
}
unsafe fn command(e: *mut c_void, h: &LookupHost) -> *mut u8 {
    unsafe { *field(e, 12, &*h.arguments()) }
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
    host: *const LookupHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let a = &*h.arguments();
        let mut p = command(e, h);
        if reovim_cmd_one_letter(p, field(e, 1, a), h.arguments()) != 0 {
            p = p.add(1);
            if !full.is_null() {
                *full = 1;
            }
        } else {
            while (*p).is_ascii_alphabetic() {
                p = p.add(1);
            }
            if *command(e, h) == b'p' && *command(e, h).add(1) == b'y' {
                while (*p).is_ascii_alphanumeric() {
                    p = p.add(1);
                }
            }
            if p == command(e, h)
                && matches!(*p, b'@' | b'!' | b'=' | b'>' | b'<' | b'&' | b'~' | b'#')
            {
                p = p.add(1);
            }
            let mut length = p.offset_from(command(e, h)) as i32;
            if *command(e, h) == b'd' && matches!(*p.sub(1), b'l' | b'p') {
                let mut i = 0;
                while i < length {
                    if *command(e, h).add(i as usize)
                        != *c"delete".as_ptr().cast::<u8>().add(i as usize)
                    {
                        break;
                    }
                    i += 1;
                }
                if i == length - 1 {
                    length -= 1;
                    *field::<i32>(e, 4, a) |= if *p.sub(1) == b'l' { 1 } else { 4 };
                }
            }
            let first = *command(e, h);
            let index = if first.is_ascii_lowercase() {
                let second = if length == 1 {
                    0
                } else {
                    *command(e, h).add(1)
                };
                if h.generated_count() != h.count() {
                    super::ex_docmd_retired::reovim_ex_lookup_fatal();
                }
                let mut index = i32::from(*h.index1().add((first - b'a') as usize));
                if second.is_ascii_lowercase() {
                    index += i32::from(
                        *h.index2()
                            .add((first - b'a') as usize * 26 + (second - b'a') as usize),
                    );
                }
                index
            } else if first.is_ascii_uppercase() {
                *h.ids()
            } else {
                *h.ids().add(1)
            };
            *field::<i32>(e, 1, a) = index;
            assert!(index >= 0);
            if length == 3 && prefix(c"def".as_ptr().cast(), command(e, h), 3) {
                *field::<i32>(e, 1, a) = h.count();
            }
            while *field::<i32>(e, 1, a) < h.count() {
                let entry = h.commands().add(*field::<i32>(e, 1, a) as usize);
                if prefix((*entry).name, command(e, h), length as usize) {
                    if !full.is_null() && *(*entry).name.add(length as usize) == 0 {
                        *full = 1;
                    }
                    break;
                }
                *field::<i32>(e, 1, a) += 1;
            }
            if *field::<i32>(e, 1, a) == h.count() && (*command(e, h)).is_ascii_uppercase() {
                while (*p).is_ascii_alphanumeric() {
                    p = p.add(1);
                }
                p = reovim_find_ucmd(e, p, full, ptr::null_mut(), ptr::null_mut());
            }
            if p == command(e, h) {
                *field::<i32>(e, 1, a) = h.count();
            }
        }
        p
    }
}
/// # Safety
/// Native command tables, IDs and parser fields must follow the original function contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_exists(
    name: *const u8,
    e: *mut c_void,
    host: *const LookupHost,
) -> i32 {
    unsafe {
        let h = &*host;
        for i in 0..h.modifier_count() {
            let m = &*h.modifiers().add(i);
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
        let a = &*h.arguments();
        *field::<*const u8>(e, 12, a) = if matches!(*name, b'2' | b'3') {
            name.add(1)
        } else {
            name
        };
        *field::<i32>(e, 1, a) = 0;
        *field::<i32>(e, 4, a) = 0;
        let mut full = 0;
        let p = reovim_cmd_find_ex_command(e, &mut full, h);
        if p.is_null() {
            return 3;
        }
        if (*name).is_ascii_digit() && *field::<i32>(e, 1, a) != *h.ids().add(2) {
            return 0;
        }
        if *reovim_text_skipwhite(p) != 0 {
            return 0;
        }
        if *field::<i32>(e, 1, a) == h.count() {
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
pub unsafe extern "C-unwind" fn reovim_cmd_get_cmdidx(
    cmd: *const u8,
    length: usize,
    host: *const LookupHost,
) -> i32 {
    unsafe {
        let h = &*host;
        if length == 3 && prefix(c"def".as_ptr().cast(), cmd, 3) {
            return h.count();
        }
        let mut index = 0;
        if reovim_cmd_one_letter(cmd, &mut index, h.arguments()) == 0 {
            while index < h.count() {
                if prefix((*h.commands().add(index as usize)).name, cmd, length) {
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
pub unsafe extern "C-unwind" fn reovim_cmd_get_argt(index: i32, host: *const LookupHost) -> u32 {
    unsafe {
        let h = &*host;
        (*h.commands().add(index as usize)).flags
    }
}
/// # Safety
/// Native command tables, IDs and parser fields must follow the original function contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_is_loclist(index: i32, host: *const LookupHost) -> bool {
    unsafe {
        let h = &*host;
        if index < 0 || index >= h.count() {
            false
        } else {
            *(*h.commands().add(index as usize)).name == b'l'
        }
    }
}
/// # Safety
/// Native command tables, IDs and parser fields must follow the original function contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_is_map(index: i32, host: *const LookupHost) -> bool {
    unsafe {
        let h = &*host;
        if index < 0 {
            return false;
        }
        let function = (*h.commands().add(index as usize)).function;
        core::slice::from_raw_parts(h.functions(), 5).contains(&function)
    }
}
/// # Safety
/// Native command tables, IDs and parser fields must follow the original function contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_is_ni(index: i32, host: *const LookupHost) -> bool {
    unsafe {
        let h = &*host;
        index >= 0
            && core::slice::from_raw_parts(h.functions().add(5), 2)
                .contains(&(*h.commands().add(index as usize)).function)
    }
}
/// # Safety
/// Native command tables, IDs and parser fields must follow the original function contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_after_range(
    e: *mut c_void,
    host: *const LookupHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let a = &*h.arguments();
        let saved = command(e, h);
        *field::<*mut u8>(e, 12, a) =
            super::reovim_ex_range(saved, ptr::null_mut(), h.expand_nothing());
        let p = reovim_cmd_find_ex_command(e, ptr::null_mut(), h);
        *field::<*mut u8>(e, 12, a) = saved;
        p
    }
}
/// # Safety
/// Native command tables, IDs and parser fields must follow the original function contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_fullcommand(
    arguments: *mut Value,
    result: *mut Value,
    e: *mut c_void,
    host: *const LookupHost,
) {
    unsafe {
        let h = &*host;
        let mut name = h.get_string(arguments).cast_mut();
        (*result).kind = 2;
        (*result).data.string = ptr::null_mut();
        while *name == b':' {
            name = name.add(1);
        }
        name = super::reovim_ex_range(name, ptr::null_mut(), h.expand_nothing());
        let a = &*h.arguments();
        *field::<*mut u8>(e, 12, a) = if matches!(*name, b'2' | b'3') {
            name.add(1)
        } else {
            name
        };
        *field::<i32>(e, 1, a) = 0;
        *field::<i32>(e, 4, a) = 0;
        let p = reovim_cmd_find_ex_command(e, ptr::null_mut(), h);
        let index = *field::<i32>(e, 1, a);
        if p.is_null() || index == h.count() {
            return;
        }
        let name = if index < 0 {
            reovim_get_user_command_name(*e.cast::<u8>().add(h.user_index()).cast::<i32>(), index)
        } else {
            (*h.commands().add(index as usize)).name
        };
        (*result).data.string = reovim_xstrdup(name, (*h.arguments()).allocation());
    }
}
/// # Safety
/// Native command tables, IDs and parser fields must follow the original function contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_get_name(
    _context: *mut c_void,
    index: i32,
    host: *const LookupHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        if index >= h.count() {
            reovim_expand_user_command_name(index)
        } else {
            (*h.commands().add(index as usize)).name
        }
    }
}
