//! Executable search, node kinds, and directory-change notifications.
#[cfg(unix)]
use super::{Query, metadata};
use super::{reovim_fs_modes, reovim_os_getperm};
use crate::allocation::xstrdup;
use crate::decoration::ApiString;
use crate::environment::access::getenv_bytes;
use crate::message::{reovim_verbose_enter, reovim_verbose_leave};
#[cfg(windows)]
use crate::options::{OptionHost, reovim_copy_option_part};
use crate::text::length;
#[cfg(windows)]
use crate::text::reovim_text_strlcpy;
#[cfg(windows)]
use crate::text_unicode::mb_strnicmp;
use core::ffi::CStr;
#[cfg(windows)]
use core::ptr;

const S_IFREG: u64 = 0o100000;
#[cfg(unix)]
const S_IFBLK: u64 = 0o060000;
#[cfg(unix)]
const X_OK: i32 = 1;
#[cfg(windows)]
const OPEN_FLAGS: i32 = 0; // O_RDONLY
#[cfg(windows)]
const UV_TTY: i32 = 14;
#[cfg(windows)]
const UV_FILE: i32 = 17;
#[cfg(windows)]
const LOGLVL_ERR: i32 = 4;
#[cfg(windows)]
const MAXPATHL: usize = 4096;
#[cfg(windows)]
const ENV_SEP: u8 = b';';
#[cfg(not(windows))]
const ENV_SEP: u8 = b':';
#[cfg(windows)]
use crate::ffi::libc_ext::_close;
#[cfg(windows)]
#[cfg(windows)]
use crate::runtime_rs::uv::legacy;
use crate::runtime_rs::uv::os;

fn tail_dir_offset(
    path: &[u8],
    is_sep: impl Fn(u8) -> bool,
    char_len: impl Fn(&[u8]) -> usize,
) -> usize {
    let mut end = 0usize;
    let mut sep_start = None;
    let mut idx = 0usize;
    while idx < path.len() {
        if is_sep(path[idx]) {
            sep_start.get_or_insert(idx);
        } else if let Some(start) = sep_start.take() {
            end = start;
        }
        idx += char_len(&path[idx..]).max(1);
    }
    end
}

fn format_chdir_verbose(path: Option<&[u8]>) -> Vec<u8> {
    let path_bytes = path.unwrap_or(b"[NULL]");
    let mut text = Vec::with_capacity(7 + path_bytes.len());
    text.extend_from_slice(b"chdir(");
    text.extend_from_slice(path_bytes);
    text.push(b')');
    text
}

#[cfg(unix)]
fn classify_unix_nodetype(mode: u64, type_mask: u64, dir_mode: u64) -> i32 {
    let kind = mode & type_mask;
    if kind == S_IFREG || kind == dir_mode {
        0
    } else if kind == S_IFBLK {
        2
    } else {
        1
    }
}

fn save_abs_path(name: &CStr) -> *mut u8 {
    let ptr = name.as_ptr().cast::<u8>();
    // SAFETY: `ptr` is a valid NUL-terminated path string.
    unsafe {
        if crate::paths::native::is_absolute(ptr) {
            xstrdup(ptr)
        } else {
            crate::paths::native::full_name(ptr, true)
        }
    }
}

fn has_dir_component(path: &CStr) -> bool {
    let bytes = path.to_bytes();
    tail_dir_offset(bytes, crate::paths::native::is_separator, |tail| {
        // SAFETY: `tail` is a non-empty subslice of NUL-terminated `path`.
        unsafe { crate::paths::native::character_len(tail.as_ptr()) }
    }) != 0
}

pub(crate) unsafe fn reovim_os_chdir(path: *const u8, verbosity: i64) -> i32 {
    // SAFETY: Called on the main thread with null or a valid NUL-terminated `path`.
    unsafe {
        if verbosity >= 5 {
            reovim_verbose_enter();
            let path_opt = if path.is_null() {
                None
            } else {
                Some(core::slice::from_raw_parts(path, length(path)))
            };
            let text = format_chdir_verbose(path_opt);
            crate::message::smsg_bytes(0, &text);
            reovim_verbose_leave();
        }
        let result = os::chdir_legacy(path);
        if result == 0 {
            crate::upcalls_l6_ui::reovim_upcall_l6u_c_chdir(ApiString {
                data: path.cast_mut(),
                size: length(path),
            });
        }
        result
    }
}

pub unsafe extern "C" fn os_chdir(path: *const u8) -> i32 {
    // SAFETY: Called on the main thread with null or a valid NUL-terminated `path`.
    unsafe {
        reovim_os_chdir(
            path,
            *crate::startup::globals_retired::p_verbose
                .get()
                .cast_const()
                .cast::<i64>(),
        )
    }
}

#[cfg(unix)]
pub use os_chdir as chdir;

pub unsafe extern "C" fn reovim_os_nodetype(name: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated path string.
    unsafe {
        #[cfg(unix)]
        {
            let Ok(stat) = metadata(Query::Path(name)) else {
                return 0;
            };
            classify_unix_nodetype(
                stat.mode,
                reovim_fs_modes.type_mask,
                reovim_fs_modes.directory,
            )
        }
        #[cfg(windows)]
        {
            if CStr::from_ptr(name.cast()).to_bytes().starts_with(br"\\.\") {
                return 1;
            }
            let fd = super::descriptors::reovim_os_open(name, OPEN_FLAGS, 0);
            if fd < 0 {
                return 0;
            }
            let kind = legacy::guess_handle(fd);
            if _close(fd) == -1 {
                crate::logging::log_fmt(
                    LOGLVL_ERR,
                    ptr::null(),
                    c"os_nodetype",
                    line!(),
                    true,
                    format_args!(
                        "close({fd}) failed. name='{}'",
                        crate::logging::cstr_lossy(name),
                    ),
                );
            }
            if kind == UV_TTY {
                1
            } else if kind == UV_FILE {
                0
            } else {
                2
            }
        }
    }
}

fn is_executable(name: &CStr, absolute: Option<&mut *mut u8>) -> bool {
    let ptr = name.as_ptr().cast::<u8>();
    // SAFETY: `ptr` is a valid NUL-terminated path string.
    let ok = unsafe {
        let mode = reovim_os_getperm(ptr);
        if mode < 0 || (mode as u64 & reovim_fs_modes.type_mask) != S_IFREG {
            false
        } else {
            #[cfg(unix)]
            {
                super::accessible(ptr, X_OK)
            }
            #[cfg(not(unix))]
            {
                true
            }
        }
    };
    if !ok {
        return false;
    }
    if let Some(out) = absolute {
        *out = save_abs_path(name);
    }
    true
}

#[cfg(windows)]
fn shell_contains(token: &[u8]) -> bool {
    // SAFETY: Reads the global `'shell'` option pointer on the main thread.
    unsafe {
        CStr::from_ptr(
            crate::paths::path_tail(
                *crate::startup::globals_retired::p_sh
                    .get()
                    .cast_const()
                    .cast::<*mut u8>(),
            )
            .cast(),
        )
        .to_bytes()
        .windows(token.len())
        .any(|s| s == token)
    }
}

#[cfg(windows)]
fn is_executable_ext(name: &CStr, mut absolute: Option<&mut *mut u8>) -> bool {
    let name_ptr = name.as_ptr().cast::<u8>();
    // SAFETY: Called on the main thread with a valid NUL-terminated `name` and `MAXPATHL` `os_buf`.
    unsafe {
        let scratch = crate::startup::globals_retired::os_buf.get().cast::<u8>();
        let scratch_size = MAXPATHL;
        let separators = c";".as_ptr().cast::<u8>();
        let unix_shell =
            !shell_contains(b"powershell") && !shell_contains(b"pwsh") && shell_contains(b"sh");
        let bytes = name.to_bytes();
        let suffix = bytes.iter().rposition(|&b| b == b'.').map(|i| &bytes[i..]);
        reovim_text_strlcpy(scratch, name_ptr, scratch_size);
        let used = length(scratch);
        let mut extension =
            crate::environment::reovim_os_getenv_noalloc(c"PATHEXT".as_ptr().cast());
        if extension.is_null() {
            extension = c".com;.exe;.bat;.cmd".as_ptr().cast_mut().cast();
        }
        while *extension != 0 {
            if *extension == b'.' && (*extension.add(1) == 0 || *extension.add(1) == ENV_SEP) {
                if is_executable(name, absolute.as_deref_mut()) {
                    return true;
                }
                extension = extension.add(1);
                if *extension != 0 {
                    extension = extension.add(1);
                }
                continue;
            }
            let previous = extension;
            let n = reovim_copy_option_part(
                &mut extension,
                scratch.add(used),
                scratch_size - used,
                separators.cast_mut(),
            );
            if n != 0 {
                let matches = suffix
                    .is_some_and(|s| s.len() == n && mb_strnicmp(s.as_ptr(), previous, n) == 0);
                let scratch_cstr = CStr::from_ptr(scratch.cast());
                if ((matches || unix_shell) && is_executable(name, absolute.as_deref_mut()))
                    || is_executable(scratch_cstr, absolute.as_deref_mut())
                {
                    return true;
                }
            }
        }
        false
    }
}
#[cfg(not(windows))]
fn is_executable_ext(name: &CStr, absolute: Option<&mut *mut u8>) -> bool {
    is_executable(name, absolute)
}

/// Pure Safe Rust `PATH` search loop building NUL-terminated `<dir>/<name>` candidates.
fn find_executable_in_path_bytes(
    name: &[u8],
    path_env: &[u8],
    env_sep: u8,
    path_sep: u8,
    is_sep: impl Fn(u8) -> bool,
    prepend_dot: bool,
    mut try_candidate: impl FnMut(&[u8]) -> bool,
) -> bool {
    let mut buf = Vec::with_capacity(name.len() + path_env.len() + 4);
    prepend_dot
        .then_some(&b"."[..])
        .into_iter()
        .chain(path_env.split(|&b| b == env_sep))
        .any(|dir| {
            buf.clear();
            buf.extend_from_slice(dir);
            if !dir.is_empty() && !dir.last().copied().is_some_and(&is_sep) {
                buf.push(path_sep);
            }
            buf.extend_from_slice(name);
            buf.push(0);
            try_candidate(&buf)
        })
}

fn is_executable_in_path(name: &CStr, mut absolute: Option<&mut *mut u8>) -> bool {
    let Some(dirs) = getenv_bytes(c"PATH") else {
        return false;
    };
    let name_bytes = name.to_bytes();
    #[cfg(windows)]
    // SAFETY: Static NUL-terminated env var name.
    let prepend = !unsafe {
        crate::environment::reovim_os_env_exists(
            c"NoDefaultCurrentDirectoryInExePath".as_ptr().cast(),
            false,
        )
    } && shell_contains(b"cmd.exe");
    #[cfg(not(windows))]
    let prepend = false;
    find_executable_in_path_bytes(
        name_bytes,
        &dirs,
        ENV_SEP,
        crate::paths::native::separator_byte(),
        crate::paths::native::is_separator,
        prepend,
        |candidate_z| {
            CStr::from_bytes_until_nul(candidate_z)
                .ok()
                .is_some_and(|cstr| is_executable_ext(cstr, absolute.as_deref_mut()))
        },
    )
}

pub unsafe extern "C" fn reovim_os_can_exe(
    name: *const u8,
    absolute: *mut *mut u8,
    use_path: bool,
) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated `name` and optional writable `absolute`.
    let (name_cstr, absolute_ref) = unsafe {
        (
            CStr::from_ptr(name.cast()),
            (!absolute.is_null()).then(|| &mut *absolute),
        )
    };
    let has_dir = has_dir_component(name_cstr);
    if !use_path || has_dir {
        return (cfg!(windows) || use_path || has_dir)
            && is_executable_ext(name_cstr, absolute_ref);
    }
    is_executable_in_path(name_cstr, absolute_ref)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tail_dir_offset_tracks_last_separator_before_tail() {
        let sep = |b: u8| b == b'/';
        let one = |_: &[u8]| 1usize;
        assert_eq!(tail_dir_offset(b"nvim", sep, one), 0);
        assert_eq!(tail_dir_offset(b"/usr/bin/nvim", sep, one), 8);
        assert_eq!(tail_dir_offset(b"/usr/bin///nvim", sep, one), 8);
        assert_eq!(tail_dir_offset(b"/usr/bin/", sep, one), 4);
        assert_eq!(tail_dir_offset(b"", sep, one), 0);
    }

    #[test]
    fn chdir_verbose_formats_path_and_null() {
        assert_eq!(
            format_chdir_verbose(Some(b"/tmp/work")),
            b"chdir(/tmp/work)"
        );
        assert_eq!(format_chdir_verbose(None), b"chdir([NULL])");
    }

    #[cfg(unix)]
    #[test]
    fn classify_unix_nodetype_distinguishes_normal_block_and_special() {
        const MASK: u64 = 0o170000;
        const DIR: u64 = 0o040000;
        const CHR: u64 = 0o020000;
        assert_eq!(classify_unix_nodetype(S_IFREG | 0o644, MASK, DIR), 0);
        assert_eq!(classify_unix_nodetype(DIR | 0o755, MASK, DIR), 0);
        assert_eq!(classify_unix_nodetype(S_IFBLK | 0o600, MASK, DIR), 2);
        assert_eq!(classify_unix_nodetype(CHR | 0o600, MASK, DIR), 1);
    }

    #[test]
    fn find_executable_in_path_bytes_walks_dirs_and_stops_on_match() {
        let mut tried = Vec::new();
        let found = find_executable_in_path_bytes(
            b"rvim",
            b"/usr/local/bin:/usr/bin/:/bin",
            b':',
            b'/',
            |b| b == b'/',
            false,
            |cand| {
                tried.push(cand.to_vec());
                cand == b"/usr/bin/rvim\0"
            },
        );
        assert!(found);
        assert_eq!(
            tried,
            vec![
                b"/usr/local/bin/rvim\0".to_vec(),
                b"/usr/bin/rvim\0".to_vec()
            ]
        );

        let mut tried_dot = Vec::new();
        let found_dot = find_executable_in_path_bytes(
            b"tool",
            b"/bin",
            b':',
            b'/',
            |b| b == b'/',
            true,
            |cand| {
                tried_dot.push(cand.to_vec());
                false
            },
        );
        assert!(!found_dot);
        assert_eq!(
            tried_dot,
            vec![b"./tool\0".to_vec(), b"/bin/tool\0".to_vec()]
        );
    }
}
