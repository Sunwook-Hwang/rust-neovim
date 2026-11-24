//! Session names, argument lists and view paths retain Native allocation ownership.
use crate::allocation::{AllocationHost, reovim_xmalloc};
use crate::garray::GArray;
use crate::options::{OptionHost, bytes};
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

#[repr(transparent)]
pub struct PathHost(pub(crate) u8);
impl PathHost {
    #[inline(always)]
    pub(crate) fn allocation(&self) -> *const AllocationHost {
        &raw const super::retired::reovim_allocation_host
    }
    #[inline(always)]
    pub(crate) fn options(&self) -> *const OptionHost {
        &raw const super::retired::reovim_option_host
    }
    #[inline(always)]
    pub(crate) fn flags(&self) -> *const u32 {
        (&raw const crate::startup::globals_retired::ssop_flags).cast::<u32>()
    }
    #[inline(always)]
    pub(crate) fn autochdir(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_acd).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn did_lcd(&self) -> *const i32 {
        &raw const super::retired::did_lcd
    }
    #[inline(always)]
    pub(crate) fn current_buffer(&self) -> *const *const c_void {
        ((&raw const crate::startup::globals_retired::curbuf).cast::<*mut c_void>()).cast()
    }
    #[inline(always)]
    pub(crate) fn view_directory(&self) -> *const *const u8 {
        ((&raw const crate::startup::globals_retired::p_vdir).cast::<*const u8>()).cast()
    }
    #[inline(always)]
    pub(crate) fn offsets(&self) -> *const usize {
        (&raw const super::retired::reovim_session_path_offsets).cast()
    }
    #[inline(always)]
    pub(crate) fn home(&self) -> unsafe extern "C-unwind" fn(*const u8) -> *mut u8 {
        super::retired::reovim_session_home
    }
    #[inline(always)]
    pub(crate) fn cluster(&self) -> unsafe extern "C" fn(*const u8) -> i32 {
        super::retired::utfc_ptr2len
    }
    #[inline(always)]
    pub(crate) fn entry_name(&self) -> unsafe extern "C" fn(*mut c_void) -> *mut u8 {
        super::retired::reovim_session_entry
    }
    #[inline(always)]
    pub(crate) fn full_name(
        &self,
    ) -> unsafe extern "C-unwind" fn(*const u8, *mut u8, usize, bool) -> i32 {
        super::retired::reovim_session_full_name
    }
    #[inline(always)]
    pub(crate) fn add_separator(&self) -> unsafe extern "C" fn(*mut u8) -> bool {
        super::retired::add_pathsep
    }
    #[inline(always)]
    pub(crate) fn source(&self) -> unsafe extern "C-unwind" fn(*const u8) -> i32 {
        super::retired::reovim_session_source
    }
    #[inline(always)]
    pub(crate) fn error(&self) -> unsafe extern "C-unwind" fn(i32, *const u8) {
        super::retired::reovim_session_path_error
    }
}
unsafe extern "C" {
    fn fprintf(file: *mut c_void, format: *const u8, ...) -> i32;
    fn fputs(text: *const u8, file: *mut c_void) -> i32;
}
unsafe fn buffer_name(buffer: *const c_void, index: usize, h: &PathHost) -> *mut u8 {
    unsafe {
        buffer
            .cast::<u8>()
            .add(*h.offsets().add(index))
            .cast::<*mut u8>()
            .read()
    }
}
/// # Safety
/// Native buffer names, flag identity and session globals are live.
pub unsafe extern "C-unwind" fn reovim_ses_get_fname(
    buffer: *const c_void,
    flags: *const u32,
    host: *const PathHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let short = buffer_name(buffer, 0, h);
        if !short.is_null()
            && flags == h.flags()
            && *h.flags() & (4096 | 2048) != 0
            && *h.autochdir() == 0
            && *h.did_lcd() == 0
        {
            short
        } else {
            buffer_name(buffer, 1, h)
        }
    }
}
/// # Safety
/// Name and host services follow Native home replacement/fname escaping contracts.
pub unsafe extern "C-unwind" fn reovim_ses_escape_fname(
    name: *const u8,
    _flags: *const u32,
    host: *const PathHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let home = (h.home())(name);
        let mut p = home;
        while *p != 0 {
            if *p == b'\\' {
                *p = b'/';
            }
            // ASCII followed by ASCII is exactly one Native grapheme.
            let length = if *p < 0x80 && *p.add(1) < 0x80 {
                1
            } else {
                (h.cluster())(p) as usize
            };
            p = p.add(length);
        }
        let escaped = crate::completion::reovim_vim_strsave_fnameescape(home, 0, h.options());
        ((*h.allocation()).free)(home.cast());
        escaped
    }
}
/// # Safety
/// File and Native filename services are valid for session writing.
pub unsafe extern "C-unwind" fn reovim_ses_put_fname(
    file: *mut c_void,
    name: *const u8,
    flags: *const u32,
    host: *const PathHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let escaped = reovim_ses_escape_fname(name, flags, host);
        let result = i32::from(fputs(escaped, file) >= 0);
        ((*h.allocation()).free)(escaped.cast());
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
    host: *const PathHost,
) -> i32 {
    unsafe {
        let name = reovim_ses_get_fname(buffer, flags, host);
        if reovim_ses_put_fname(file, name, flags, host) == 0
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
    host: *const PathHost,
) -> i32 {
    unsafe {
        let h = &*host;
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
            let mut name = (h.entry_name())(entry);
            if !name.is_null() {
                if full {
                    buffer = reovim_xmalloc(MAXPATHL, h.allocation()).cast();
                    (h.full_name())(name, buffer, MAXPATHL, false);
                    name = buffer;
                }
                let escaped = reovim_ses_escape_fname(name, flags, host);
                if fprintf(file, c"$argadd %s\n".as_ptr().cast(), escaped) < 0 {
                    ((*h.allocation()).free)(escaped.cast());
                    ((*h.allocation()).free)(buffer.cast());
                    return 0;
                }
                ((*h.allocation()).free)(escaped.cast());
                ((*h.allocation()).free)(buffer.cast());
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
pub unsafe extern "C-unwind" fn reovim_get_view_file(
    character: u8,
    host: *const PathHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let full = buffer_name(*h.current_buffer(), 1, h);
        if full.is_null() {
            (h.error())(0, ptr::null());
            return ptr::null_mut();
        }
        let home = (h.home())(full);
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
        let dir_length = bytes(*h.view_directory()).len();
        let result =
            reovim_xmalloc(name_length + extra + dir_length + 9, h.allocation()).cast::<u8>();
        ptr::copy_nonoverlapping(*h.view_directory(), result, dir_length + 1);
        // add_pathsep reports success both when adding and when already present.
        // Its only possible mutation is one separator plus NUL; retain MAXPATHL
        // failure behavior and reuse the directory copy length after the call.
        let needs_separator = dir_length != 0
            && crate::paths::reovim_path_after_separator(
                result,
                result.add(dir_length),
                PATH_FLAGS,
            ) == 0;
        let added = (h.add_separator())(result) && needs_separator;
        let mut output = result.add(dir_length + usize::from(added));
        output = if unix {
            encode_view_name::<true>(name, output, flags)
        } else {
            encode_view_name::<false>(name, output, flags)
        };
        *output = b'=';
        *output.add(1) = character;
        ptr::copy_nonoverlapping(c".vim".as_ptr().cast::<u8>(), output.add(2), 5);
        ((*h.allocation()).free)(home.cast());
        result
    }
}
/// # Safety
/// View character and Native source/error services follow ex_loadview's contract.
pub unsafe extern "C-unwind" fn reovim_ex_loadview(character: u8, host: *const PathHost) {
    unsafe {
        let h = &*host;
        let name = reovim_get_view_file(character, host);
        if name.is_null() {
            return;
        }
        if (h.source())(name) == 0 {
            (h.error())(1, name);
        }
        ((*h.allocation()).free)(name.cast());
    }
}
