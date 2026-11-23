//! Executable search, node kinds, and directory-change notifications.
#[cfg(unix)]
use super::{Query, metadata};
use super::{reovim_fs_modes, reovim_os_getperm};
use crate::allocation::{xfree, xstrdup};
use crate::decoration::ApiString;
use crate::environment::reovim_os_getenv;
use crate::message::{Host as MessageHost, reovim_verbose_enter, reovim_verbose_leave};
#[cfg(windows)]
use crate::options::{OptionHost, reovim_copy_option_part};
use crate::paths::native_paths;
use crate::text::length;
#[cfg(windows)]
use crate::text::reovim_text_strlcpy;
#[cfg(windows)]
use crate::text_unicode::mb_strnicmp;
use core::ffi::CStr;
#[cfg(windows)]
use core::ptr;

#[repr(C)]
struct Executable {
    regular: u64,
    block: u64,
    execute: i32,
    open_flags: i32,
    tty: i32,
    file: i32,
    error_level: i32,
    scratch: *mut u8,
    scratch_size: usize,
    separators: *const u8,
}
unsafe extern "C" {
    static reovim_fs_executable_settings: Executable;
    static reovim_message_core_host: MessageHost;
    #[cfg(windows)]
    static reovim_option_host: OptionHost;
    fn uv_chdir(path: *const u8) -> i32;
    fn ui_call_chdir(path: ApiString);
    #[cfg(unix)]
    static mut p_verbose: i64;
    #[cfg(windows)]
    static p_sh: *mut u8;
}

unsafe fn save_abs_path(name: *const u8) -> *mut u8 {
    unsafe {
        let paths = native_paths();
        if paths.is_absolute(name) {
            xstrdup(name)
        } else {
            paths.full_name(name, true)
        }
    }
}

unsafe fn gettail_dir(path: *const u8) -> *const u8 {
    unsafe {
        let paths = native_paths();
        let mut end = path;
        let mut sep_start = None;
        let mut p = path;
        while *p != 0 {
            if paths.is_separator(*p) {
                sep_start.get_or_insert(p);
            } else if let Some(start) = sep_start.take() {
                end = start;
            }
            p = p.add(paths.character_len(p));
        }
        end
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_os_chdir(path: *const u8, verbosity: i64) -> i32 {
    unsafe {
        if verbosity >= 5 {
            let msg = &raw const reovim_message_core_host;
            reovim_verbose_enter(msg);
            let path_bytes = if path.is_null() {
                b"[NULL]".as_slice()
            } else {
                core::slice::from_raw_parts(path, length(path))
            };
            let mut text = Vec::with_capacity(7 + path_bytes.len());
            text.extend_from_slice(b"chdir(");
            text.extend_from_slice(path_bytes);
            text.push(b')');
            crate::message::smsg_bytes(0, &text);
            reovim_verbose_leave(msg);
        }
        let result = uv_chdir(path);
        if result == 0 {
            ui_call_chdir(ApiString {
                data: path.cast_mut(),
                size: length(path),
            });
        }
        result
    }
}

#[cfg(unix)]
pub(crate) unsafe fn chdir(path: *const u8) -> i32 {
    unsafe { reovim_os_chdir(path, p_verbose) }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_os_nodetype(name: *const u8) -> i32 {
    unsafe {
        let h = &reovim_fs_executable_settings;
        #[cfg(unix)]
        {
            let Ok(stat) = metadata(Query::Path(name)) else {
                return 0;
            };
            let kind = stat.mode & reovim_fs_modes.type_mask;
            if kind == h.regular || kind == reovim_fs_modes.directory {
                0
            } else if h.block != 0 && kind == h.block {
                2
            } else {
                1
            }
        }
        #[cfg(windows)]
        {
            unsafe extern "C" {
                fn uv_guess_handle(fd: i32) -> i32;
                fn _close(fd: i32) -> i32;
            }
            if CStr::from_ptr(name.cast()).to_bytes().starts_with(br"\\.\") {
                return 1;
            }
            let fd = super::descriptors::reovim_os_open(name, h.open_flags, 0);
            if fd < 0 {
                return 0;
            }
            let kind = uv_guess_handle(fd);
            if _close(fd) == -1 {
                crate::logging::log_fmt(
                    h.error_level,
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
            if kind == h.tty {
                1
            } else if kind == h.file {
                0
            } else {
                2
            }
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_is_executable(name: *const u8, absolute: *mut *mut u8) -> bool {
    unsafe {
        let mode = reovim_os_getperm(name);
        if mode < 0
            || (mode as u64 & reovim_fs_modes.type_mask) != reovim_fs_executable_settings.regular
        {
            return false;
        }
        #[cfg(unix)]
        if !super::accessible(name, reovim_fs_executable_settings.execute) {
            return false;
        }
        if !absolute.is_null() {
            absolute.write(save_abs_path(name));
        }
        true
    }
}

#[cfg(windows)]
unsafe fn shell_contains(token: &[u8]) -> bool {
    unsafe {
        CStr::from_ptr(crate::paths::path_tail(p_sh).cast())
            .to_bytes()
            .windows(token.len())
            .any(|s| s == token)
    }
}

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_is_executable_ext(name: *const u8, absolute: *mut *mut u8) -> bool {
    unsafe {
        let h = &reovim_fs_executable_settings;
        let unix_shell =
            !shell_contains(b"powershell") && !shell_contains(b"pwsh") && shell_contains(b"sh");
        let bytes = CStr::from_ptr(name.cast()).to_bytes();
        let suffix = bytes.iter().rposition(|&b| b == b'.').map(|i| &bytes[i..]);
        reovim_text_strlcpy(h.scratch, name, h.scratch_size);
        let used = length(h.scratch);
        let mut extension =
            crate::environment::reovim_os_getenv_noalloc(c"PATHEXT".as_ptr().cast());
        if extension.is_null() {
            extension = c".com;.exe;.bat;.cmd".as_ptr().cast_mut().cast();
        }
        while *extension != 0 {
            if *extension == b'.' && (*extension.add(1) == 0 || *extension.add(1) == *h.separators)
            {
                if reovim_is_executable(name, absolute) {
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
                h.scratch.add(used),
                h.scratch_size - used,
                h.separators.cast_mut(),
                &raw const reovim_option_host,
            );
            if n != 0 {
                let matches = suffix
                    .is_some_and(|s| s.len() == n && mb_strnicmp(s.as_ptr(), previous, n) == 0);
                if ((matches || unix_shell) && reovim_is_executable(name, absolute))
                    || reovim_is_executable(h.scratch, absolute)
                {
                    return true;
                }
            }
        }
        false
    }
}
#[cfg(not(windows))]
use reovim_is_executable as reovim_is_executable_ext;

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_is_executable_in_path(name: *const u8, absolute: *mut *mut u8) -> bool {
    unsafe {
        let env = reovim_os_getenv(c"PATH".as_ptr().cast());
        if env.is_null() {
            return false;
        }
        let dirs = CStr::from_ptr(env.cast()).to_bytes();
        let sep = *reovim_fs_executable_settings.separators;
        let size = length(name) + dirs.len() + 2;
        #[cfg(windows)]
        let prepend = !crate::environment::reovim_os_env_exists(
            c"NoDefaultCurrentDirectoryInExePath".as_ptr().cast(),
            false,
        ) && shell_contains(b"cmd.exe");
        #[cfg(not(windows))]
        let prepend = false;
        let mut buf = vec![0u8; size + if prepend { 2 } else { 0 }];
        let found = prepend
            .then_some(&b"."[..])
            .into_iter()
            .chain(dirs.split(|&b| b == sep))
            .any(|dir| {
                buf[..dir.len()].copy_from_slice(dir);
                buf[dir.len()] = 0;
                native_paths().append(buf.as_mut_ptr(), name, buf.len());
                reovim_is_executable_ext(buf.as_ptr(), absolute)
            });
        xfree(env.cast());
        found
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_os_can_exe(
    name: *const u8,
    absolute: *mut *mut u8,
    use_path: bool,
) -> bool {
    unsafe {
        let has_dir = gettail_dir(name) != name;
        if !use_path || has_dir {
            return (cfg!(windows) || use_path || has_dir)
                && reovim_is_executable_ext(name, absolute);
        }
        reovim_is_executable_in_path(name, absolute)
    }
}
