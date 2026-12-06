//! Session names, argument lists and view paths retain Native allocation ownership.
use crate::allocation::reovim_xmalloc;
use crate::ffi::libc_ext::{fprintf, fputs};
use crate::garray::GArray;
use crate::options::bytes;
use core::{ffi::c_void, ptr};
/// `sizeof(aentry_T)`
const AENTRY_SIZE: usize = 16;
/// `MAXPATHL`
pub(super) const MAXPATHL: usize = 4096;
#[cfg(unix)]
const PATH_FLAGS: u32 = 1;
#[cfg(windows)]
const PATH_FLAGS: u32 = 2 | 4;
#[cfg(not(any(unix, windows)))]
const PATH_FLAGS: u32 = 0;

unsafe fn buffer_name(buffer: *const c_void, index: usize) -> *mut u8 {
    unsafe {
        buffer
            .cast::<u8>()
            .add(super::retired::reovim_session_path_offsets[index])
            .cast::<*mut u8>()
            .read()
    }
}
fn should_use_short_name(
    has_short: bool,
    same_flags: bool,
    ssop_flags: u32,
    autochdir: i32,
    did_lcd: i32,
) -> bool {
    has_short && same_flags && ssop_flags & (4096 | 2048) != 0 && autochdir == 0 && did_lcd == 0
}

/// # Safety
/// Native buffer names, flag identity and session globals are live.
pub unsafe extern "C-unwind" fn reovim_ses_get_fname(
    buffer: *const c_void,
    flags: *const u32,
) -> *mut u8 {
    // SAFETY: Caller guarantees `buffer`, `flags`, and session globals are live.
    unsafe {
        let short = buffer_name(buffer, 0);
        let ssop_ptr = super::retired::ssop_flags_ptr();
        let autochdir = *crate::startup::globals_retired::p_acd
            .get()
            .cast_const()
            .cast::<i32>();
        if should_use_short_name(
            !short.is_null(),
            flags == ssop_ptr,
            *ssop_ptr,
            autochdir,
            *super::retired::did_lcd.get(),
        ) {
            short
        } else {
            buffer_name(buffer, 1)
        }
    }
}
/// # Safety
/// Name and host services follow Native home replacement/fname escaping contracts.
pub unsafe extern "C-unwind" fn reovim_ses_escape_fname(
    name: *const u8,
    _flags: *const u32,
) -> *mut u8 {
    // SAFETY: Caller guarantees `name` is NUL-terminated and host services are live.
    unsafe {
        let home = super::retired::home_replace_save_c(ptr::null(), name);
        let mut p = home;
        while *p != 0 {
            if *p == b'\\' {
                *p = b'/';
            }
            // ASCII followed by ASCII is exactly one Native grapheme.
            let length = if *p < 0x80 && *p.add(1) < 0x80 {
                1
            } else {
                super::retired::utfc_ptr2len(p) as usize
            };
            p = p.add(length);
        }
        let escaped = crate::completion::reovim_vim_strsave_fnameescape(home, 0);
        reovim_base::allocation::ops::free(home.cast());
        escaped
    }
}
/// # Safety
/// File and Native filename services are valid for session writing.
pub unsafe extern "C-unwind" fn reovim_ses_put_fname(
    file: *mut c_void,
    name: *const u8,
    flags: *const u32,
) -> i32 {
    unsafe {
        let escaped = reovim_ses_escape_fname(name, flags);
        let result = i32::from(fputs(escaped, file) >= 0);
        reovim_base::allocation::ops::free(escaped.cast());
        result
    }
}
/// # Safety
/// Native file/buffer/flags follow ses_fname's original contract.
pub unsafe extern "C-unwind" fn reovim_ses_fname(
    file: *mut c_void,
    buffer: *const c_void,
    flags: *const u32,
    eol: bool,
) -> i32 {
    unsafe {
        let name = reovim_ses_get_fname(buffer, flags);
        if reovim_ses_put_fname(file, name, flags) == 0
            || (eol && fprintf(file, c"\n".as_ptr().cast()) < 0)
        {
            0
        } else {
            1
        }
    }
}
/// # Safety
/// Mutable Native argument array and FILE/filename services follow ses_arglist.
pub unsafe extern "C-unwind" fn reovim_ses_arglist(
    file: *mut c_void,
    command: *const u8,
    array: *const GArray,
    full: bool,
    flags: *const u32,
) -> i32 {
    // SAFETY: Caller guarantees `array` and `file` obey `ses_arglist`'s contract.
    unsafe {
        let mut buffer = ptr::null_mut::<u8>();
        if fprintf(
            file,
            c"%s\n%s\n".as_ptr().cast(),
            command,
            c"%argdel".as_ptr(),
        ) < 0
        {
            return 0;
        }
        let mut index = 0;
        while index < (*array).len {
            let entry = (*array).data.add(index as usize * AENTRY_SIZE).cast();
            let mut name = super::retired::alist_name(entry);
            if !name.is_null() {
                if full {
                    buffer = reovim_xmalloc(MAXPATHL).cast();
                    super::retired::vim_FullName(name, buffer, MAXPATHL, false);
                    name = buffer;
                }
                let escaped = reovim_ses_escape_fname(name, flags);
                if fprintf(file, c"$argadd %s\n".as_ptr().cast(), escaped) < 0 {
                    reovim_base::allocation::ops::free(escaped.cast());
                    reovim_base::allocation::ops::free(buffer.cast());
                    return 0;
                }
                reovim_base::allocation::ops::free(escaped.cast());
                reovim_base::allocation::ops::free(buffer.cast());
            }
            index += 1;
        }
        1
    }
}
fn count_view_name_extra<const UNIX: bool>(name: &[u8], flags: u32) -> usize {
    name.iter()
        .filter(|&&byte| {
            byte == b'='
                || if UNIX {
                    byte == b'/'
                } else {
                    crate::paths::reovim_path_separator(i32::from(byte), flags, false)
                }
        })
        .count()
}

// Platform metadata is immutable, so Unix separator checks can be selected
// outside both loops. Writes the encoded view name into `output` and returns bytes written.
fn encode_view_name<const UNIX: bool>(name: &[u8], output: &mut [u8], flags: u32) -> usize {
    let mut written = 0;
    for &byte in name {
        if byte == b'=' {
            output[written] = b'=';
            output[written + 1] = b'=';
            written += 2;
        } else if if UNIX {
            byte == b'/'
        } else {
            crate::paths::reovim_path_separator(i32::from(byte), flags, false)
        } {
            output[written] = b'=';
            output[written + 1] = if !UNIX && flags & 2 != 0 && byte == b':' {
                b'-'
            } else {
                b'+'
            };
            written += 2;
        } else {
            output[written] = byte;
            written += 1;
        }
    }
    written
}
/// # Safety
/// Current buffer name/viewdir are valid Native storage and callbacks preserve
/// the source/target lifetimes used by get_view_file.
pub unsafe extern "C-unwind" fn reovim_get_view_file(character: u8) -> *mut u8 {
    // SAFETY: Caller guarantees current buffer and `p_vdir` are live Native state.
    unsafe {
        let current_buffer = *crate::startup::globals_retired::curbuf
            .get()
            .cast_const()
            .cast::<*const c_void>();
        let full = buffer_name(current_buffer, 1);
        if full.is_null() {
            let _ = super::retired::emsg(c"E32: No file name".as_ptr().cast());
            return ptr::null_mut();
        }
        let home = super::retired::home_replace_save_c(ptr::null(), full);
        let name = bytes(home);
        let flags = PATH_FLAGS;
        let unix = flags & 1 != 0;
        let extra = if unix {
            count_view_name_extra::<true>(name, flags)
        } else {
            count_view_name_extra::<false>(name, flags)
        };
        let name_length = name.len();
        let view_dir = *crate::startup::globals_retired::p_vdir
            .get()
            .cast_const()
            .cast::<*const u8>();
        let dir_length = bytes(view_dir).len();
        let result = reovim_xmalloc(name_length + extra + dir_length + 9).cast::<u8>();
        ptr::copy_nonoverlapping(view_dir, result, dir_length + 1);
        // add_pathsep reports success both when adding and when already present.
        // Its only possible mutation is one separator plus NUL; retain MAXPATHL
        // failure behavior and reuse the directory copy length after the call.
        let needs_separator = dir_length != 0
            && crate::paths::reovim_path_after_separator(
                result,
                result.add(dir_length),
                PATH_FLAGS,
            ) == 0;
        let added = super::retired::add_pathsep(result) && needs_separator;
        let output_start = result.add(dir_length + usize::from(added));
        let encoded_buf = core::slice::from_raw_parts_mut(output_start, name_length + extra);
        let written = if unix {
            encode_view_name::<true>(name, encoded_buf, flags)
        } else {
            encode_view_name::<false>(name, encoded_buf, flags)
        };
        let output = output_start.add(written);
        *output = b'=';
        *output.add(1) = character;
        ptr::copy_nonoverlapping(c".vim".as_ptr().cast::<u8>(), output.add(2), 5);
        reovim_base::allocation::ops::free(home.cast());
        result
    }
}
/// # Safety
/// View character and Native source/error services follow ex_loadview's contract.
pub unsafe extern "C-unwind" fn reovim_ex_loadview(character: u8) {
    // SAFETY: Caller guarantees editor source/error services are initialized.
    unsafe {
        let name = reovim_get_view_file(character);
        if name.is_null() {
            return;
        }
        if super::retired::do_source(name, false, super::retired::DOSO_NONE, ptr::null_mut()) == 0 {
            let _ = crate::message::semsg_fmt(
                c"E484: Can't open file %s".as_ptr().cast(),
                &[crate::message::FormatArg::Str(name)],
            );
        }
        reovim_base::allocation::ops::free(name.cast());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_view_name_unix_escapes_slashes_and_equals() {
        let input = b"~/src/a=b/file.rs";
        let extra = count_view_name_extra::<true>(input, 1);
        assert_eq!(extra, 4);
        let mut out = vec![0u8; input.len() + extra];
        let written = encode_view_name::<true>(input, &mut out, 1);
        assert_eq!(written, input.len() + extra);
        assert_eq!(&out[..written], b"~=+src=+a==b=+file.rs");
    }

    #[test]
    fn encode_view_name_windows_escapes_colon_and_backslashes() {
        let input = br"C:\work\a=b\foo.txt";
        let flags = 2 | 4;
        let extra = count_view_name_extra::<false>(input, flags);
        let mut out = vec![0u8; input.len() + extra];
        let written = encode_view_name::<false>(input, &mut out, flags);
        assert_eq!(written, input.len() + extra);
        assert_eq!(&out[..written], b"C=-=+work=+a==b=+foo.txt");
    }

    #[test]
    fn should_use_short_name_checks_all_session_preconditions() {
        assert!(should_use_short_name(true, true, 2048, 0, 0));
        assert!(should_use_short_name(true, true, 4096, 0, 0));
        assert!(!should_use_short_name(false, true, 2048, 0, 0));
        assert!(!should_use_short_name(true, false, 2048, 0, 0));
        assert!(!should_use_short_name(true, true, 0, 0, 0));
        assert!(!should_use_short_name(true, true, 2048, 1, 0));
        assert!(!should_use_short_name(true, true, 2048, 0, 1));
    }
}
