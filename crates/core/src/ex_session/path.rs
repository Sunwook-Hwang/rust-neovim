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
/// # Safety
/// Native buffer names, flag identity and session globals are live.
pub unsafe extern "C-unwind" fn reovim_ses_get_fname(
    buffer: *const c_void,
    flags: *const u32,
) -> *mut u8 {
    unsafe {
        let short = buffer_name(buffer, 0);
        let ssop_ptr = super::retired::ssop_flags_ptr();
        let autochdir = *(&raw const crate::startup::globals_retired::p_acd).cast::<i32>();
        if !short.is_null()
            && flags == ssop_ptr
            && *ssop_ptr & (4096 | 2048) != 0
            && autochdir == 0
            && super::retired::did_lcd == 0
        {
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
    unsafe {
        let home = super::retired::reovim_session_home(name);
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
        let escaped = crate::completion::reovim_vim_strsave_fnameescape(
            home,
            0,
            &raw const super::retired::REOVIM_OPTION_HOST.0,
        );
        (super::retired::reovim_allocation_host.free)(home.cast());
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
        (super::retired::reovim_allocation_host.free)(escaped.cast());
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
    unsafe {
        let allocation = &raw const super::retired::reovim_allocation_host;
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
            let mut name = super::retired::reovim_session_entry(entry);
            if !name.is_null() {
                if full {
                    buffer = reovim_xmalloc(MAXPATHL, allocation).cast();
                    super::retired::reovim_session_full_name(name, buffer, MAXPATHL, false);
                    name = buffer;
                }
                let escaped = reovim_ses_escape_fname(name, flags);
                if fprintf(file, c"$argadd %s\n".as_ptr().cast(), escaped) < 0 {
                    ((*allocation).free)(escaped.cast());
                    ((*allocation).free)(buffer.cast());
                    return 0;
                }
                ((*allocation).free)(escaped.cast());
                ((*allocation).free)(buffer.cast());
            }
            index += 1;
        }
        1
    }
}
// Platform metadata is immutable, so Unix separator checks can be selected
// outside both loops. The slice contains initialized filename bytes only.
unsafe fn encode_view_name<const UNIX: bool>(
    name: &[u8],
    mut output: *mut u8,
    flags: u32,
) -> *mut u8 {
    unsafe {
        for &byte in name {
            if byte == b'=' {
                *output = b'=';
                *output.add(1) = b'=';
                output = output.add(2);
            } else if if UNIX {
                byte == b'/'
            } else {
                crate::paths::reovim_path_separator(i32::from(byte), flags, false)
            } {
                *output = b'=';
                *output.add(1) = if !UNIX && flags & 2 != 0 && byte == b':' {
                    b'-'
                } else {
                    b'+'
                };
                output = output.add(2);
            } else {
                *output = byte;
                output = output.add(1);
            }
        }
        output
    }
}
/// # Safety
/// Current buffer name/viewdir are valid Native storage and callbacks preserve
/// the source/target lifetimes used by get_view_file.
pub unsafe extern "C-unwind" fn reovim_get_view_file(character: u8) -> *mut u8 {
    unsafe {
        let allocation = &raw const super::retired::reovim_allocation_host;
        let current_buffer =
            *(&raw const crate::startup::globals_retired::curbuf).cast::<*const c_void>();
        let full = buffer_name(current_buffer, 1);
        if full.is_null() {
            super::retired::reovim_session_path_error(0, ptr::null());
            return ptr::null_mut();
        }
        let home = super::retired::reovim_session_home(full);
        let name = bytes(home);
        let flags = PATH_FLAGS;
        let unix = flags & 1 != 0;
        let extra = if unix {
            name.iter()
                .filter(|&&byte| matches!(byte, b'=' | b'/'))
                .count()
        } else {
            name.iter()
                .filter(|&&byte| {
                    byte == b'='
                        || crate::paths::reovim_path_separator(i32::from(byte), flags, false)
                })
                .count()
        };
        let name_length = name.len();
        let view_dir = *(&raw const crate::startup::globals_retired::p_vdir).cast::<*const u8>();
        let dir_length = bytes(view_dir).len();
        let result = reovim_xmalloc(name_length + extra + dir_length + 9, allocation).cast::<u8>();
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
        let mut output = result.add(dir_length + usize::from(added));
        output = if unix {
            encode_view_name::<true>(name, output, flags)
        } else {
            encode_view_name::<false>(name, output, flags)
        };
        *output = b'=';
        *output.add(1) = character;
        ptr::copy_nonoverlapping(c".vim".as_ptr().cast::<u8>(), output.add(2), 5);
        ((*allocation).free)(home.cast());
        result
    }
}
/// # Safety
/// View character and Native source/error services follow ex_loadview's contract.
pub unsafe extern "C-unwind" fn reovim_ex_loadview(character: u8) {
    unsafe {
        let name = reovim_get_view_file(character);
        if name.is_null() {
            return;
        }
        if super::retired::reovim_session_source(name) == 0 {
            super::retired::reovim_session_path_error(1, name);
        }
        (super::retired::reovim_allocation_host.free)(name.cast());
    }
}
