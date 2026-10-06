//! Native user-command attribute parsing, including original failure side effects.
use super::user::UserHost;
use super::*;
#[repr(C)]
pub struct AddressName {
    pub kind: i32,
    pub name: *const u8,
    pub short_name: *const u8,
}
#[repr(C)]
pub struct AttributeHost {
    pub user: *const UserHost,
    pub text: *const crate::value::expression::text::TextHost,
    pub addresses: *const AddressName,
    pub address_count: usize,
    pub masks: [u32; 13],
    pub buffer_flag: i32,
    pub contexts: [i32; 7],
    pub compare: unsafe extern "C" fn(*const u8, *const u8, usize) -> i32,
    pub error: unsafe extern "C" fn(i32, *const u8),
}
unsafe fn equal_name(name: &[u8], value: *const u8) -> bool {
    for (index, byte) in name.iter().enumerate() {
        if unsafe { *value.add(index) } != *byte {
            return false;
        }
    }
    true
}
unsafe fn fail(host: &AttributeHost, error: i32, text: *const u8) -> i32 {
    unsafe {
        (host.error)(error, text);
    }
    0
}
/// # Safety
/// Value is a writable Native NUL string, outputs and Native tables/services are valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_parse_addr_type_arg(
    value: *mut u8,
    length: i32,
    address: *mut i32,
    host: *const AttributeHost,
) -> i32 {
    unsafe {
        let h = &*host;
        for index in 0..h.address_count {
            let entry = &*h.addresses.add(index);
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
        fail(h, 0, value)
    }
}
/// # Safety
/// Value has readable bounded bytes and Native NUL storage; output pointers and host are valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_parse_compl_arg(
    value: *const u8,
    length: i32,
    completion: *mut i32,
    flags: *mut u32,
    argument: *mut *mut u8,
    host: *const AttributeHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let u = &*h.user;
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
        for index in 0..u.completion_count {
            let candidate = *u.completions.add(index);
            if candidate.is_null() {
                continue;
            }
            if end > 0 && *candidate != *value {
                continue;
            }
            let name = bytes(candidate);
            if name.len() as i32 == end && equal_name(name, value) {
                *completion = index as i32;
                if *completion == h.contexts[3] {
                    *flags |= h.masks[11];
                } else if h.contexts[4..].contains(&*completion) {
                    *flags |= h.masks[12];
                }
                found = true;
                break;
            }
        }
        if !found {
            return fail(h, 1, value);
        }
        let custom = *completion == u.custom || *completion == u.custom_list;
        if !custom && !extra.is_null() {
            return fail(h, 2, ptr::null());
        }
        if custom && extra.is_null() {
            return fail(h, 3, ptr::null());
        }
        if !extra.is_null() {
            let output = ((*(*u.windows).values).malloc)(extra_length + 1).cast::<u8>();
            let mut copied = 0;
            while copied < extra_length && *extra.add(copied) != 0 {
                copied += 1;
            }
            ptr::copy_nonoverlapping(extra, output, copied);
            ptr::write_bytes(output.add(copied), 0, extra_length + 1 - copied);
            *argument = output;
        }
        1
    }
}
/// # Safety
/// Attribute is writable Native string storage including byte at length, outputs and host are valid.
#[unsafe(no_mangle)]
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
    host: *const AttributeHost,
) -> i32 {
    unsafe {
        let h = &*host;
        if length == 0 {
            return fail(h, 4, ptr::null());
        }
        let simple = [c"bang", c"buffer", c"register", c"keepscript", c"bar"];
        for (index, name) in simple.iter().enumerate() {
            if (h.compare)(attr, name.as_ptr().cast(), length) == 0 {
                match index {
                    0 => *flags |= h.masks[0],
                    1 => *local |= h.buffer_flag,
                    2 => *flags |= h.masks[1],
                    3 => *flags |= h.masks[2],
                    _ => *flags |= h.masks[3],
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
        let matches =
            |name: &core::ffi::CStr| (h.compare)(attr, name.as_ptr().cast(), name_length) == 0;
        if matches(c"nargs") {
            if value_length != 1 {
                return fail(h, 5, ptr::null());
            }
            *flags |= match *value {
                b'0' => 0,
                b'1' => h.masks[4] | h.masks[5] | h.masks[6],
                b'*' => h.masks[4],
                b'?' => h.masks[4] | h.masks[5],
                b'+' => h.masks[4] | h.masks[6],
                _ => return fail(h, 5, ptr::null()),
            };
        } else if matches(c"range") {
            *flags |= h.masks[7];
            if value_length == 1 && *value == b'%' {
                *flags |= h.masks[8];
            } else if !value.is_null() {
                if *default >= 0 {
                    return fail(h, 6, ptr::null());
                }
                let mut end = value;
                *default =
                    crate::value::expression::text::reovim_getdigits_int(h.text, &mut end, true, 0);
                *flags |= h.masks[9];
                if end != value.add(value_length) || value_length == 0 {
                    return fail(h, 7, ptr::null());
                }
            }
            if *address == h.contexts[0] {
                *address = h.contexts[1];
            }
        } else if matches(c"count") {
            *flags |= h.masks[10] | h.masks[9] | h.masks[7];
            if *address == h.contexts[0] {
                *address = h.contexts[2];
            }
            if !value.is_null() {
                if *default >= 0 {
                    return fail(h, 6, ptr::null());
                }
                let mut end = value;
                *default =
                    crate::value::expression::text::reovim_getdigits_int(h.text, &mut end, true, 0);
                if end != value.add(value_length) {
                    return fail(h, 7, ptr::null());
                }
            }
            *default = (*default).max(0);
        } else if matches(c"complete") {
            if value.is_null() {
                return fail(h, 8, c"-complete".as_ptr().cast());
            }
            if reovim_parse_compl_arg(
                value,
                value_length as i32,
                completion,
                flags,
                argument,
                host,
            ) == 0
            {
                return 0;
            }
        } else if matches(c"addr") {
            *flags |= h.masks[7];
            if value.is_null() {
                return fail(h, 8, c"-addr".as_ptr().cast());
            }
            if reovim_parse_addr_type_arg(value, value_length as i32, address, host) == 0 {
                return 0;
            }
            if *address != h.contexts[1] {
                *flags |= h.masks[9];
            }
        } else {
            let saved = *attr.add(length);
            *attr.add(length) = 0;
            (h.error)(9, attr);
            *attr.add(length) = saved;
            return 0;
        }
        1
    }
}
crate::foundations::layout!(
    reovim_address_name_layout,
    AddressName {
        kind,
        name,
        short_name
    }
);
crate::foundations::layout!(
    reovim_attribute_host_layout,
    AttributeHost {
        user,
        text,
        addresses,
        address_count,
        masks,
        buffer_flag,
        contexts,
        compare,
        error
    }
);
