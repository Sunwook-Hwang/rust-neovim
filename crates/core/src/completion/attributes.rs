//! Native user-command attribute parsing, including original failure side effects.
use super::user_context::usercmd_retired as retired;
use super::*;
#[repr(C)]
pub struct AddressName {
    pub kind: i32,
    pub name: *const u8,
    pub short_name: *const u8,
}
/// Entries in the Native `addr_type_complete` table.
pub(in crate::completion) const ADDRESS_COUNT: usize = 8;
unsafe fn equal_name(name: &[u8], value: *const u8) -> bool {
    for (index, byte) in name.iter().enumerate() {
        if unsafe { *value.add(index) } != *byte {
            return false;
        }
    }
    true
}
unsafe fn fail(error: i32, text: *const u8) -> i32 {
    unsafe {
        retired::reovim_usercmd_native_attribute_error(error, text);
    }
    0
}
/// # Safety
/// Value is a writable Native NUL string, outputs and Native tables/services are valid.
pub unsafe extern "C" fn reovim_parse_addr_type_arg(
    value: *mut u8,
    length: i32,
    address: *mut i32,
) -> i32 {
    unsafe {
        for index in 0..ADDRESS_COUNT {
            let entry = &retired::addr_type_complete.0[index];
            let name = bytes(entry.name);
            if name.len() as i32 == length && equal_name(name, value) {
                *address = entry.kind;
                return 1;
            }
        }
        let mut end = value;
        while *end != 0 && !matches!(*end, b' ' | b'\t') {
            end = end.add(1);
        }
        *end = 0;
        fail(0, value)
    }
}
/// # Safety
/// Value has readable bounded bytes and Native NUL storage; output pointers are valid.
pub unsafe extern "C" fn reovim_parse_compl_arg(
    value: *const u8,
    length: i32,
    completion: *mut i32,
    flags: *mut u32,
    argument: *mut *mut u8,
) -> i32 {
    unsafe {
        let mut end = length;
        let mut extra = ptr::null();
        let mut extra_length = 0;
        for index in 0..length {
            if *value.add(index as usize) == b',' {
                extra = value.add(index as usize + 1);
                extra_length = (length - index - 1) as usize;
                end = index;
                break;
            }
        }
        let mut found = false;
        for index in 0..retired::COMPLETION_COUNT {
            let candidate = retired::command_complete.0[index];
            if candidate.is_null() {
                continue;
            }
            if end > 0 && *candidate != *value {
                continue;
            }
            let name = bytes(candidate);
            if name.len() as i32 == end && equal_name(name, value) {
                *completion = index as i32;
                if *completion == retired::ATTRIBUTE_CONTEXTS[3] {
                    *flags |= retired::ATTRIBUTE_MASKS[11];
                } else if retired::ATTRIBUTE_CONTEXTS[4..].contains(&*completion) {
                    *flags |= retired::ATTRIBUTE_MASKS[12];
                }
                found = true;
                break;
            }
        }
        if !found {
            return fail(1, value);
        }
        let custom =
            *completion == retired::EXPAND_USER_DEFINED || *completion == retired::EXPAND_USER_LIST;
        if !custom && !extra.is_null() {
            return fail(2, ptr::null());
        }
        if custom && extra.is_null() {
            return fail(3, ptr::null());
        }
        if !extra.is_null() {
            let output = crate::options::retired::xmalloc(extra_length + 1);
            crate::text::reovim_text_stpncpy(output, extra, extra_length);
            *output.add(extra_length) = 0;
            *argument = output;
        }
        1
    }
}
/// # Safety
/// Attribute is writable Native string storage including byte at length, outputs are valid.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_uc_scan_attr(
    attr: *mut u8,
    length: usize,
    flags: *mut u32,
    default: *mut i32,
    local: *mut i32,
    completion: *mut i32,
    argument: *mut *mut u8,
    address: *mut i32,
) -> i32 {
    unsafe {
        if length == 0 {
            return fail(4, ptr::null());
        }
        let simple = [c"bang", c"buffer", c"register", c"keepscript", c"bar"];
        for (index, name) in simple.iter().enumerate() {
            if retired::strncasecmp(attr, name.as_ptr().cast(), length) == 0 {
                match index {
                    0 => *flags |= retired::ATTRIBUTE_MASKS[0],
                    1 => *local |= retired::UC_BUFFER,
                    2 => *flags |= retired::ATTRIBUTE_MASKS[1],
                    3 => *flags |= retired::ATTRIBUTE_MASKS[2],
                    _ => *flags |= retired::ATTRIBUTE_MASKS[3],
                }
                return 1;
            }
        }
        let mut value = ptr::null_mut();
        let mut value_length = 0;
        let mut name_length = length;
        for index in 0..length as i32 {
            if *attr.add(index as usize) == b'=' {
                value = attr.add(index as usize + 1);
                value_length = length - index as usize - 1;
                name_length = index as usize;
                break;
            }
        }
        let matches = |name: &core::ffi::CStr| {
            retired::strncasecmp(attr, name.as_ptr().cast(), name_length) == 0
        };
        let text_host = &raw const crate::value::expression::text::retired::reovim_text_host;
        if matches(c"nargs") {
            if value_length != 1 {
                return fail(5, ptr::null());
            }
            *flags |= match *value {
                b'0' => 0,
                b'1' => {
                    retired::ATTRIBUTE_MASKS[4]
                        | retired::ATTRIBUTE_MASKS[5]
                        | retired::ATTRIBUTE_MASKS[6]
                }
                b'*' => retired::ATTRIBUTE_MASKS[4],
                b'?' => retired::ATTRIBUTE_MASKS[4] | retired::ATTRIBUTE_MASKS[5],
                b'+' => retired::ATTRIBUTE_MASKS[4] | retired::ATTRIBUTE_MASKS[6],
                _ => return fail(5, ptr::null()),
            };
        } else if matches(c"range") {
            *flags |= retired::ATTRIBUTE_MASKS[7];
            if value_length == 1 && *value == b'%' {
                *flags |= retired::ATTRIBUTE_MASKS[8];
            } else if !value.is_null() {
                if *default >= 0 {
                    return fail(6, ptr::null());
                }
                let mut end = value;
                *default = crate::value::expression::text::reovim_getdigits_int(
                    text_host, &mut end, true, 0,
                );
                *flags |= retired::ATTRIBUTE_MASKS[9];
                if end != value.add(value_length) || value_length == 0 {
                    return fail(7, ptr::null());
                }
            }
            if *address == retired::ATTRIBUTE_CONTEXTS[0] {
                *address = retired::ATTRIBUTE_CONTEXTS[1];
            }
        } else if matches(c"count") {
            *flags |= retired::ATTRIBUTE_MASKS[10]
                | retired::ATTRIBUTE_MASKS[9]
                | retired::ATTRIBUTE_MASKS[7];
            if *address == retired::ATTRIBUTE_CONTEXTS[0] {
                *address = retired::ATTRIBUTE_CONTEXTS[2];
            }
            if !value.is_null() {
                if *default >= 0 {
                    return fail(6, ptr::null());
                }
                let mut end = value;
                *default = crate::value::expression::text::reovim_getdigits_int(
                    text_host, &mut end, true, 0,
                );
                if end != value.add(value_length) {
                    return fail(7, ptr::null());
                }
            }
            *default = (*default).max(0);
        } else if matches(c"complete") {
            if value.is_null() {
                return fail(8, c"-complete".as_ptr().cast());
            }
            if reovim_parse_compl_arg(value, value_length as i32, completion, flags, argument) == 0
            {
                return 0;
            }
        } else if matches(c"addr") {
            *flags |= retired::ATTRIBUTE_MASKS[7];
            if value.is_null() {
                return fail(8, c"-addr".as_ptr().cast());
            }
            if reovim_parse_addr_type_arg(value, value_length as i32, address) == 0 {
                return 0;
            }
            if *address != retired::ATTRIBUTE_CONTEXTS[1] {
                *flags |= retired::ATTRIBUTE_MASKS[9];
            }
        } else {
            let saved = *attr.add(length);
            *attr.add(length) = 0;
            retired::reovim_usercmd_native_attribute_error(9, attr);
            *attr.add(length) = saved;
            return 0;
        }
        1
    }
}
