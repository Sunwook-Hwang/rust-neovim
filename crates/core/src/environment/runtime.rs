//! Discovery of the runtime installation and executable search paths.
use super::access::{
    getenv_bytes, reovim_os_getenv, reovim_os_getenv_noalloc, reovim_os_setenv, striequal,
};
use crate::allocation::{xmemdupz, xstrdup};
use crate::filesystem::reovim_os_isdir as os_isdir;
use crate::message::reovim_internal_error;
use crate::paths::{after_pathsep, path_tail, path_tail_with_sep};
use crate::text::reovim_text_strlcpy;
use core::{ffi::CStr, ptr};

const VV_PROGPATH: i32 = 60;
const MAXPATHL: usize = 4096;
const RUNTIME_DIRNAME: &[u8] = b"runtime";
#[cfg(windows)]
const ENV_SEPCHAR: u8 = b';';
#[cfg(not(windows))]
#[allow(dead_code)]
const ENV_SEPCHAR: u8 = b':';

/// Pure Safe Rust replacement for `reovim_remove_tail`: strips trailing `<dir>/` component if matched.
fn remove_path_tail(
    path: &[u8],
    end: usize,
    dir: &[u8],
    is_sep: impl Fn(u8) -> bool,
    eq_fn: impl Fn(&[u8], &[u8]) -> bool,
) -> usize {
    let len = dir.len();
    if end > len {
        let start = end - (len + 1);
        if eq_fn(&path[start..start + len], dir) && (start == 0 || is_sep(path[start - 1])) {
            return start;
        }
    }
    end
}

/// Pure Safe Rust `PATH` builder for `os_setenv_append_path`. Returns a NUL-terminated `Vec<u8>`.
#[allow(dead_code)]
fn append_env_path(
    existing: Option<&[u8]>,
    dir: &[u8],
    sep: u8,
    maximum: usize,
) -> Option<Vec<u8>> {
    let n = existing.map_or(0, <[u8]>::len);
    let total = n.checked_add(dir.len())?.checked_add(2)?;
    if total >= maximum {
        return None;
    }
    let mut joined = Vec::with_capacity(total);
    if let Some(old) = existing
        && !old.is_empty()
    {
        joined.extend_from_slice(old);
        if old[old.len() - 1] != sep {
            joined.push(sep);
        }
    }
    joined.extend_from_slice(dir);
    joined.push(0);
    Some(joined)
}

fn path_from_bytes(bytes: &[u8]) -> Option<std::path::PathBuf> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Some(std::path::PathBuf::from(std::ffi::OsStr::from_bytes(bytes)))
    }
    #[cfg(not(unix))]
    {
        core::str::from_utf8(bytes)
            .ok()
            .map(std::path::PathBuf::from)
    }
}

fn path_to_bytes(path: &std::path::Path) -> Option<Vec<u8>> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Some(path.as_os_str().as_bytes().to_vec())
    }
    #[cfg(not(unix))]
    {
        path.to_str().map(|s| s.as_bytes().to_vec())
    }
}

fn vim_runtime_dir_bytes(dir: &[u8]) -> Option<Vec<u8>> {
    if dir.is_empty() {
        return None;
    }
    let joined = path_from_bytes(dir)?.join("runtime");
    joined.is_dir().then(|| path_to_bytes(&joined)).flatten()
}

pub unsafe extern "C" fn reovim_vim_get_prefix_from_exepath(out: *mut u8) {
    // SAFETY: Caller provides a writable `MAXPATHL`-byte buffer `out` on the main thread.
    unsafe {
        reovim_text_strlcpy(
            out,
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_str(VV_PROGPATH),
            MAXPATHL,
        );
        *path_tail_with_sep(out) = 0;
        *path_tail(out) = 0;
    }
}

fn is_complete_runtime_dir(dir: &[u8]) -> bool {
    let Some(path) = path_from_bytes(dir) else {
        return false;
    };
    path.is_dir() && path.join("syntax/syntax.vim").exists() && path.join("lua").is_dir()
}

unsafe fn installed_path(runtime: bool) -> *mut u8 {
    // SAFETY: Called on the main thread; `p_hf` and path helpers use valid NUL-terminated buffers.
    unsafe {
        let p_hf = *crate::startup::globals_retired::p_hf
            .get()
            .cast_const()
            .cast::<*mut u8>();
        let use_help = !p_hf.is_null() && !CStr::from_ptr(p_hf.cast()).to_bytes().contains(&b'$');
        let mut exe;
        let path_bytes: &[u8] = if use_help {
            CStr::from_ptr(p_hf.cast()).to_bytes()
        } else {
            exe = vec![0u8; MAXPATHL];
            reovim_vim_get_prefix_from_exepath(exe.as_mut_ptr());
            if crate::paths::native::append(
                exe.as_mut_ptr(),
                c"share/nvim/runtime/".as_ptr().cast(),
                MAXPATHL,
            ) != 1
            {
                return ptr::null_mut();
            }
            CStr::from_bytes_until_nul(&exe).map_or(&[], CStr::to_bytes)
        };
        let tail_len = crate::paths::native::path_tail_slice(path_bytes).len();
        let mut end = path_bytes.len().saturating_sub(tail_len);
        let cmp_slice = |a: &[u8], b: &[u8]| {
            let mut a_z = Vec::with_capacity(a.len() + 1);
            a_z.extend_from_slice(a);
            a_z.push(0);
            let mut b_z = Vec::with_capacity(b.len() + 1);
            b_z.extend_from_slice(b);
            b_z.push(0);
            crate::paths::native::fnamencmp(a_z.as_ptr(), b_z.as_ptr(), b.len()) == 0
        };
        if use_help {
            end = remove_path_tail(
                path_bytes,
                end,
                b"doc",
                crate::paths::native::is_separator,
                cmp_slice,
            );
        }
        if !runtime {
            end = remove_path_tail(
                path_bytes,
                end,
                RUNTIME_DIRNAME,
                crate::paths::native::is_separator,
                cmp_slice,
            );
        }
        if end > 0 && crate::paths::native::is_after_pathsep_slice(path_bytes, end) {
            end -= 1;
        }
        let mut candidate_z = Vec::with_capacity(end + 1);
        candidate_z.extend_from_slice(&path_bytes[..end]);
        candidate_z.push(0);
        if os_isdir(candidate_z.as_ptr()) {
            return xmemdupz(candidate_z.as_ptr().cast(), end).cast();
        }
        if !use_help {
            // Fallback for staged snapshots (`<prefix>/bin/nvim` + `<prefix>/runtime`) so the
            // native binary can run directly without a `/bin/sh` wrapper exporting `VIMRUNTIME`.
            let mut prefix = vec![0u8; MAXPATHL];
            reovim_vim_get_prefix_from_exepath(prefix.as_mut_ptr());
            let prefix_bytes = CStr::from_bytes_until_nul(&prefix).map_or(&[][..], CStr::to_bytes);
            if let Some(fallback) = vim_runtime_dir_bytes(prefix_bytes) {
                if !is_complete_runtime_dir(&fallback) {
                    return ptr::null_mut();
                }
                if runtime {
                    return xmemdupz(fallback.as_ptr().cast(), fallback.len()).cast();
                }
                let mut pend = path_tail(prefix.as_mut_ptr());
                if pend > prefix.as_mut_ptr() && after_pathsep(prefix.as_mut_ptr(), pend) {
                    pend = pend.sub(1);
                }
                return xmemdupz(
                    prefix.as_ptr().cast(),
                    pend.offset_from_unsigned(prefix.as_ptr()),
                )
                .cast();
            }
        }
        ptr::null_mut()
    }
}

pub unsafe extern "C" fn reovim_vim_getenv(name: *const u8) -> *mut u8 {
    // SAFETY: Called on the main thread with a valid NUL-terminated `name` pointer.
    unsafe {
        debug_assert_ne!(
            *crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_str(VV_PROGPATH),
            0
        );
        let key = CStr::from_ptr(name.cast());
        #[cfg(windows)]
        if key == c"HOME" {
            return xstrdup(super::expand::homedir_ptr());
        }
        let env = reovim_os_getenv(name);
        if !env.is_null() {
            return env;
        }
        let runtime = key == c"VIMRUNTIME";
        if !runtime && key != c"VIM" {
            return ptr::null_mut();
        }
        let default_vim_dir = *crate::startup::globals_retired::default_vim_dir
            .get()
            .cast_const()
            .cast::<*mut u8>();
        let default_vimruntime_dir = *crate::startup::globals_retired::default_vimruntime_dir
            .get()
            .cast_const()
            .cast::<*mut u8>();
        let mut path: *mut u8 = ptr::null_mut();
        if runtime
            && *default_vimruntime_dir == 0
            && let Some(dir) = getenv_bytes(c"VIM")
        {
            let chosen = vim_runtime_dir_bytes(&dir).unwrap_or(dir);
            path = xmemdupz(chosen.as_ptr().cast(), chosen.len()).cast();
        }
        if path.is_null() {
            path = installed_path(runtime);
        }
        if path.is_null() && runtime {
            if *default_vimruntime_dir != 0 {
                path = xstrdup(default_vimruntime_dir);
            } else if *default_vim_dir != 0 {
                let default_bytes = CStr::from_ptr(default_vim_dir.cast()).to_bytes();
                path = match vim_runtime_dir_bytes(default_bytes) {
                    Some(rt) => xmemdupz(rt.as_ptr().cast(), rt.len()).cast(),
                    None => xstrdup(default_vim_dir),
                };
            }
        }
        if !path.is_null() {
            reovim_os_setenv(name, path, 1);
            if runtime {
                reovim_base::editor_globals::set_didset_vimruntime(true);
            } else {
                reovim_base::editor_globals::set_didset_vim(true);
            }
        }
        path
    }
}

#[allow(dead_code)]
pub unsafe extern "C" fn os_setenv_append_path(name: *const u8) -> bool {
    // SAFETY: Called on the main thread with a valid NUL-terminated path `name`.
    unsafe {
        if !crate::paths::native::is_absolute(name) {
            reovim_internal_error(c"os_setenv_append_path()".as_ptr().cast());
            return false;
        }
        let dirlen = path_tail_with_sep(name.cast_mut()).offset_from_unsigned(name);
        if dirlen >= MAXPATHL {
            return false;
        }
        let dir = core::slice::from_raw_parts(name, dirlen);
        let old = getenv_bytes(c"PATH");
        let maximum = if cfg!(windows) {
            8192
        } else {
            i32::MAX as usize
        };
        let Some(joined) = append_env_path(old.as_deref(), dir, ENV_SEPCHAR, maximum) else {
            return false;
        };
        reovim_os_setenv(c"PATH".as_ptr().cast(), joined.as_ptr(), 1);
        true
    }
}

#[allow(dead_code)]
unsafe extern "C" fn reovim_os_shell_is_cmdexe(shell: *const u8) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated `shell` string pointer.
    unsafe {
        if *shell == 0 {
            return false;
        }
        let command = c"cmd.exe".as_ptr().cast();
        if striequal(shell, c"$COMSPEC".as_ptr().cast()) {
            let comspec = reovim_os_getenv_noalloc(c"COMSPEC".as_ptr().cast());
            return striequal(command, path_tail(comspec));
        }
        striequal(shell, command)
            || striequal(shell, c"cmd".as_ptr().cast())
            || striequal(command, path_tail(shell))
    }
}

#[cfg(test)]
mod tests {
    use super::{append_env_path, remove_path_tail};

    #[test]
    fn remove_path_tail_strips_matching_directory_component() {
        let p = b"/usr/share/nvim/runtime/doc/help.txt";
        let end = b"/usr/share/nvim/runtime/doc/".len();
        let after_doc = remove_path_tail(p, end, b"doc", |b| b == b'/', |a, b| a == b);
        assert_eq!(&p[..after_doc], b"/usr/share/nvim/runtime/");
        let after_rt = remove_path_tail(p, after_doc, b"runtime", |b| b == b'/', |a, b| a == b);
        assert_eq!(&p[..after_rt], b"/usr/share/nvim/");
        // Non-matching component leaves end unchanged.
        assert_eq!(
            remove_path_tail(p, after_rt, b"other", |b| b == b'/', |a, b| a == b),
            after_rt
        );
    }

    #[test]
    fn append_env_path_handles_empty_existing_separator_and_limit() {
        assert_eq!(
            append_env_path(None, b"/bin", b':', 64),
            Some(b"/bin\0".to_vec())
        );
        assert_eq!(
            append_env_path(Some(b"/usr/bin"), b"/opt/bin", b':', 64),
            Some(b"/usr/bin:/opt/bin\0".to_vec())
        );
        assert_eq!(
            append_env_path(Some(b"/usr/bin:"), b"/opt/bin", b':', 64),
            Some(b"/usr/bin:/opt/bin\0".to_vec())
        );
        assert_eq!(
            append_env_path(Some(b"/usr/bin"), b"/opt/bin", b':', 10),
            None
        );
    }
}
