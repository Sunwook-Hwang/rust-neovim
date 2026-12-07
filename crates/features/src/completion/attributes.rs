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

/// Splits a `-complete=` argument at the first comma into `(name, extra)`.
pub(crate) fn split_compl_arg(value: &[u8]) -> (&[u8], Option<&[u8]>) {
    match value.iter().position(|&b| b == b',') {
        Some(idx) => (&value[..idx], Some(&value[idx + 1..])),
        None => (value, None),
    }
}

/// Splits a user-command attribute at the first `=` into `(name, value)`.
pub(crate) fn split_attr_kv(attr: &[u8]) -> (&[u8], Option<&[u8]>) {
    match attr.iter().position(|&b| b == b'=') {
        Some(idx) => (&attr[..idx], Some(&attr[idx + 1..])),
        None => (attr, None),
    }
}

/// Case-insensitive ASCII prefix match matching C `strncasecmp(input, keyword, input.len()) == 0`.
pub(crate) fn ascii_prefix_eq_ignore_case(input: &[u8], keyword: &[u8]) -> bool {
    input.len() <= keyword.len() && keyword[..input.len()].eq_ignore_ascii_case(input)
}

/// Classifies a valueless user-command attribute (`bang`, `buffer`, `register`, `keepscript`, `bar`).
pub(crate) fn classify_simple_attr(attr: &[u8]) -> Option<usize> {
    const SIMPLE: [&[u8]; 5] = [b"bang", b"buffer", b"register", b"keepscript", b"bar"];
    SIMPLE
        .iter()
        .position(|&name| ascii_prefix_eq_ignore_case(attr, name))
}

/// Maps a `-nargs=` value (`0`, `1`, `*`, `?`, `+`) to its `EX_*` flag bitmask.
pub(crate) fn parse_nargs_flags(value: &[u8], masks: &[u32; 13]) -> Option<u32> {
    match value {
        b"0" => Some(0),
        b"1" => Some(masks[4] | masks[5] | masks[6]),
        b"*" => Some(masks[4]),
        b"?" => Some(masks[4] | masks[5]),
        b"+" => Some(masks[4] | masks[6]),
        _ => None,
    }
}

unsafe fn fail(error: i32, text: *const u8) -> i32 {
    // SAFETY: Caller passes a valid error code and NUL-terminated or null text pointer.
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
    // SAFETY: Caller passes a valid writable NUL-terminated string with at least `length` bytes
    // (when `length > 0`) and a writable `address` output pointer.
    unsafe {
        let slice = if length > 0 {
            core::slice::from_raw_parts(value, length as usize)
        } else {
            &[]
        };
        for index in 0..ADDRESS_COUNT {
            let entry = &retired::addr_type_complete.0[index];
            if bytes(entry.name) == slice {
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
    // SAFETY: Caller passes readable `value` of at least `length` bytes (when `length > 0`) and
    // valid output pointers `completion`, `flags`, and `argument`.
    unsafe {
        let slice = if length > 0 {
            core::slice::from_raw_parts(value, length as usize)
        } else {
            &[]
        };
        let (head, extra) = split_compl_arg(slice);
        let mut found = false;
        for index in 0..retired::COMPLETION_COUNT {
            let candidate = retired::command_complete.0[index];
            if candidate.is_null() {
                continue;
            }
            if !head.is_empty() && *candidate != head[0] {
                continue;
            }
            if bytes(candidate) == head {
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
        if !custom && extra.is_some() {
            return fail(2, ptr::null());
        }
        if custom && extra.is_none() {
            return fail(3, ptr::null());
        }
        if let Some(extra_bytes) = extra {
            let output = crate::options::retired::xmalloc(extra_bytes.len() + 1);
            crate::text::reovim_text_stpncpy(output, extra_bytes.as_ptr(), extra_bytes.len());
            *output.add(extra_bytes.len()) = 0;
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
    // SAFETY: Caller passes writable `attr` covering `length + 1` bytes and valid output pointers.
    unsafe {
        if length == 0 {
            return fail(4, ptr::null());
        }
        let attr_slice = core::slice::from_raw_parts(attr, length);
        if let Some(index) = classify_simple_attr(attr_slice) {
            match index {
                0 => *flags |= retired::ATTRIBUTE_MASKS[0],
                1 => *local |= retired::UC_BUFFER,
                2 => *flags |= retired::ATTRIBUTE_MASKS[1],
                3 => *flags |= retired::ATTRIBUTE_MASKS[2],
                _ => *flags |= retired::ATTRIBUTE_MASKS[3],
            }
            return 1;
        }
        let (name_slice, val_opt) = split_attr_kv(attr_slice);
        let (value, value_length) = match val_opt {
            Some(v) => (attr.add(name_slice.len() + 1), v.len()),
            None => (ptr::null_mut(), 0),
        };
        if ascii_prefix_eq_ignore_case(name_slice, b"nargs") {
            let Some(val) = val_opt else {
                return fail(5, ptr::null());
            };
            let Some(mask) = parse_nargs_flags(val, &retired::ATTRIBUTE_MASKS) else {
                return fail(5, ptr::null());
            };
            *flags |= mask;
        } else if ascii_prefix_eq_ignore_case(name_slice, b"range") {
            *flags |= retired::ATTRIBUTE_MASKS[7];
            if val_opt == Some(b"%".as_slice()) {
                *flags |= retired::ATTRIBUTE_MASKS[8];
            } else if !value.is_null() {
                if *default >= 0 {
                    return fail(6, ptr::null());
                }
                let mut end = value;
                let (val, consumed) = reovim_base::text::getdigits_i32_bytes(
                    core::ffi::CStr::from_ptr(end.cast()).to_bytes(),
                    true,
                    0,
                );
                end = end.add(consumed);
                *default = val;
                *flags |= retired::ATTRIBUTE_MASKS[9];
                if end != value.add(value_length) || value_length == 0 {
                    return fail(7, ptr::null());
                }
            }
            if *address == retired::ATTRIBUTE_CONTEXTS[0] {
                *address = retired::ATTRIBUTE_CONTEXTS[1];
            }
        } else if ascii_prefix_eq_ignore_case(name_slice, b"count") {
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
                let (val, consumed) = reovim_base::text::getdigits_i32_bytes(
                    core::ffi::CStr::from_ptr(end.cast()).to_bytes(),
                    true,
                    0,
                );
                end = end.add(consumed);
                *default = val;
                if end != value.add(value_length) {
                    return fail(7, ptr::null());
                }
            }
            *default = (*default).max(0);
        } else if ascii_prefix_eq_ignore_case(name_slice, b"complete") {
            if value.is_null() {
                return fail(8, c"-complete".as_ptr().cast());
            }
            if reovim_parse_compl_arg(value, value_length as i32, completion, flags, argument) == 0
            {
                return 0;
            }
        } else if ascii_prefix_eq_ignore_case(name_slice, b"addr") {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_compl_arg_handles_comma_and_plain() {
        assert_eq!(split_compl_arg(b"file"), (b"file".as_slice(), None));
        assert_eq!(
            split_compl_arg(b"custom,MyFunc"),
            (b"custom".as_slice(), Some(b"MyFunc".as_slice()))
        );
        assert_eq!(
            split_compl_arg(b"customlist,v:lua.foo,bar"),
            (b"customlist".as_slice(), Some(b"v:lua.foo,bar".as_slice()))
        );
        assert_eq!(
            split_compl_arg(b"custom,"),
            (b"custom".as_slice(), Some(b"".as_slice()))
        );
        assert_eq!(split_compl_arg(b""), (b"".as_slice(), None));
    }

    #[test]
    fn split_attr_kv_handles_equals_and_bare() {
        assert_eq!(split_attr_kv(b"bang"), (b"bang".as_slice(), None));
        assert_eq!(
            split_attr_kv(b"nargs=+"),
            (b"nargs".as_slice(), Some(b"+".as_slice()))
        );
        assert_eq!(
            split_attr_kv(b"range="),
            (b"range".as_slice(), Some(b"".as_slice()))
        );
        assert_eq!(
            split_attr_kv(b"a=b=c"),
            (b"a".as_slice(), Some(b"b=c".as_slice()))
        );
    }

    #[test]
    fn classify_simple_attr_matches_case_insensitive_prefixes() {
        assert_eq!(classify_simple_attr(b"bang"), Some(0));
        assert_eq!(classify_simple_attr(b"BAN"), Some(0));
        assert_eq!(classify_simple_attr(b"buffer"), Some(1));
        assert_eq!(classify_simple_attr(b"buf"), Some(1));
        assert_eq!(classify_simple_attr(b"register"), Some(2));
        assert_eq!(classify_simple_attr(b"keepscript"), Some(3));
        assert_eq!(classify_simple_attr(b"bar"), Some(4));
        assert_eq!(classify_simple_attr(b"bangs"), None);
        assert_eq!(classify_simple_attr(b"nargs"), None);
    }

    #[test]
    fn parse_nargs_flags_maps_all_valid_and_rejects_invalid() {
        let m = retired::ATTRIBUTE_MASKS;
        assert_eq!(parse_nargs_flags(b"0", &m), Some(0));
        assert_eq!(parse_nargs_flags(b"1", &m), Some(m[4] | m[5] | m[6]));
        assert_eq!(parse_nargs_flags(b"*", &m), Some(m[4]));
        assert_eq!(parse_nargs_flags(b"?", &m), Some(m[4] | m[5]));
        assert_eq!(parse_nargs_flags(b"+", &m), Some(m[4] | m[6]));
        assert_eq!(parse_nargs_flags(b"", &m), None);
        assert_eq!(parse_nargs_flags(b"2", &m), None);
        assert_eq!(parse_nargs_flags(b"10", &m), None);
    }
}
