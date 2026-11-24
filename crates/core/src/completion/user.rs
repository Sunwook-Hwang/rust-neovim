//! User-command names, bounded argument iteration and completion metadata.
use super::*;
#[repr(C)]
pub struct UserHost {
    pub windows: *const crate::value::window::WindowHost,
    pub completions: *const *const u8,
    pub completion_count: usize,
    pub lua: i32,
    pub custom_list: i32,
    pub custom: i32,
    pub nothing: i32,
}
/// # Safety
/// `arg` has the original Native readable string storage, including its trailing NUL.
/// The output buffer can hold `length` bytes; end/output-length pointers are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_uc_split_args_iter(
    arg: *const u8,
    length: usize,
    end: *mut usize,
    output: *mut u8,
    output_length: *mut usize,
) -> bool {
    unsafe {
        if length == 0 {
            return true;
        }
        let mut pos = *end;
        while pos < length && matches!(*arg.add(pos), b' ' | b'\t') {
            pos += 1;
        }
        let mut written = 0;
        while pos < length - 1 {
            if *arg.add(pos) == b'\\' && matches!(*arg.add(pos + 1), b'\\' | b' ' | b'\t') {
                pos += 1;
            }
            *output.add(written) = *arg.add(pos);
            written += 1;
            // The original reads the trailing NUL after an escaped final byte.
            if matches!(*arg.add(pos + 1), b' ' | b'\t') {
                *end = pos + 1;
                *output_length = written;
                return false;
            }
            pos += 1;
        }
        if pos < length && !matches!(*arg.add(pos), b' ' | b'\t') {
            *output.add(written) = *arg.add(pos);
            written += 1;
        }
        *output_length = written;
        true
    }
}
/// # Safety
/// `arg` points to `length` readable bytes; a terminator is not needed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_uc_nargs_upper_bound(arg: *const u8, length: usize) -> usize {
    if length == 0 {
        return 0;
    }
    let text = unsafe { core::slice::from_raw_parts(arg, length) };
    if length == 1 {
        return usize::from(!matches!(text[0], b' ' | b'\t'));
    }
    let prefix = if length >= 64 && !text[..8].iter().any(|&b| matches!(b, b' ' | b'\t')) {
        // A tab after the first space cannot end the first word.
        unsafe {
            let space = crate::text::reovim_text_memscan(arg, b' ' as _, length);
            let end =
                crate::text::reovim_text_memscan(arg, b'\t' as _, space.offset_from(arg) as usize);
            end.offset_from(arg) as usize
        }
    } else {
        0
    };
    let mut previous = true;
    let mut count = usize::from(prefix != 0);
    for &byte in &text[prefix..] {
        let white = matches!(byte, b' ' | b'\t');
        count += usize::from(previous && !white);
        previous = white;
    }
    count
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_ends_excmd(byte: i32) -> i32 {
    i32::from(matches!(byte, 0 | 10 | 34 | 124))
}
/// # Safety
/// `name` points to readable Native NUL-terminated name storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_uc_validate_name(mut name: *mut u8) -> *mut u8 {
    unsafe {
        if (*name).is_ascii_alphabetic() {
            while (*name).is_ascii_alphanumeric() {
                name = name.add(1);
            }
        }
        if reovim_ends_excmd(*name as i32) == 0 && !matches!(*name, b' ' | b'\t') {
            ptr::null_mut()
        } else {
            name
        }
    }
}
fn choice(names: &[&core::ffi::CStr], index: i32) -> *mut u8 {
    names
        .get(index as usize)
        .map_or(ptr::null_mut(), |name| name.as_ptr().cast_mut().cast())
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_get_user_cmd_flags(index: i32) -> *mut u8 {
    choice(
        &[
            c"addr",
            c"bang",
            c"bar",
            c"buffer",
            c"complete",
            c"count",
            c"nargs",
            c"range",
            c"register",
            c"keepscript",
        ],
        index,
    )
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_get_user_cmd_nargs(index: i32) -> *mut u8 {
    choice(&[c"0", c"1", c"*", c"?", c"+"], index)
}
/// # Safety
/// Completion table storage is readable and keeps its Native lifetime.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_get_command_complete(index: i32, host: *const UserHost) -> *mut u8 {
    unsafe {
        let h = &*host;
        if index < 0 || index as usize >= h.completion_count {
            ptr::null_mut()
        } else {
            (*h.completions.add(index as usize)).cast_mut()
        }
    }
}
/// # Safety
/// Completion table storage is readable and keeps its Native lifetime.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_get_user_cmd_complete(
    index: i32,
    host: *const UserHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        if index >= h.completion_count as i32 {
            return ptr::null_mut();
        }
        let name = reovim_get_command_complete(index, host);
        if name.is_null() || index == h.lua {
            c"".as_ptr().cast_mut().cast()
        } else {
            name
        }
    }
}
/// # Safety
/// Native allocator and table are valid; custom completions have a valid function name.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmdcomplete_type_to_str(
    index: i32,
    argument: *const u8,
    host: *const UserHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let name = reovim_get_command_complete(index, host);
        if name.is_null() || index == h.lua {
            return ptr::null_mut();
        }
        let name = bytes(name);
        let custom = index == h.custom || index == h.custom_list;
        let extra = if custom { bytes(argument) } else { &[] };
        let length = name.len() + if custom { extra.len() + 1 } else { 0 };
        let output = ((*(*h.windows).values).malloc)(length + 1).cast::<u8>();
        ptr::copy_nonoverlapping(name.as_ptr(), output, name.len());
        if custom {
            *output.add(name.len()) = b',';
            ptr::copy_nonoverlapping(extra.as_ptr(), output.add(name.len() + 1), extra.len());
        }
        *output.add(length) = 0;
        output
    }
}
/// # Safety
/// Input and borrowed completion table contain readable Native NUL strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmdcomplete_str_to_type(
    text: *const u8,
    host: *const UserHost,
) -> i32 {
    unsafe {
        let h = &*host;
        if has_prefix(text, b"custom,") {
            return h.custom;
        }
        if has_prefix(text, b"customlist,") {
            return h.custom_list;
        }
        let text = bytes(text);
        let first = text.first().copied().unwrap_or(0);
        for index in 0..h.completion_count {
            let candidate = *h.completions.add(index);
            if !candidate.is_null() && *candidate == first && text == bytes(candidate) {
                return index as i32;
            }
        }
        h.nothing
    }
}
crate::foundations::layout!(
    reovim_user_command_layout,
    UserHost {
        windows,
        completions,
        completion_count,
        lua,
        custom_list,
        custom,
        nothing
    }
);
