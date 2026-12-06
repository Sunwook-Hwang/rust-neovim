//! Discovery of the runtime installation and executable search paths.
use super::access::{reovim_os_getenv, reovim_os_getenv_noalloc, reovim_os_setenv, striequal};
use crate::allocation::{xfree, xmalloc, xmemdupz, xstrdup};
use crate::filesystem::{reovim_os_isdir as os_isdir, reovim_os_path_exists as os_path_exists};
use crate::message::reovim_internal_error;
use crate::paths::{after_pathsep, path_tail, path_tail_with_sep};
use crate::text::{length, reovim_text_strlcpy};
use core::{ffi::CStr, ptr};

const VV_PROGPATH: i32 = 60;
const MAXPATHL: usize = 4096;
const RUNTIME_DIRNAME: &CStr = c"runtime";
#[cfg(windows)]
const ENV_SEPCHAR: u8 = b';';
#[cfg(not(windows))]
#[allow(dead_code)]
const ENV_SEPCHAR: u8 = b':';

unsafe fn reovim_vim_runtime_dir(dir: *const u8) -> *mut u8 {
    // SAFETY: Caller passes null or a valid NUL-terminated directory path.
    unsafe {
        if dir.is_null() || *dir == 0 {
            return ptr::null_mut();
        }
        let path = crate::paths::native::concat_fnames(dir, RUNTIME_DIRNAME.as_ptr().cast());
        if os_isdir(path) {
            return path;
        }
        xfree(path.cast());
        ptr::null_mut()
    }
}

unsafe fn reovim_remove_tail(path: *mut u8, end: *mut u8, dir: *const u8) -> *mut u8 {
    // SAFETY: `end` is within the same NUL-terminated buffer as `path`, and `dir` is NUL-terminated.
    unsafe {
        let len = length(dir);
        if end.offset_from_unsigned(path) > len {
            let start = end.sub(len + 1);
            if crate::paths::native::fnamencmp(start, dir, len) == 0
                && (start == path || after_pathsep(path, start))
            {
                return start;
            }
        }
        end
    }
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

unsafe fn is_complete_runtime_dir(dir: *const u8) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated directory path.
    unsafe {
        if !os_isdir(dir) {
            return false;
        }
        let syntax = crate::paths::native::concat_fnames(dir, c"syntax/syntax.vim".as_ptr().cast());
        let has_syntax = os_path_exists(syntax);
        xfree(syntax.cast());
        if !has_syntax {
            return false;
        }
        let lua_dir = crate::paths::native::concat_fnames(dir, c"lua".as_ptr().cast());
        let has_lua = os_isdir(lua_dir);
        xfree(lua_dir.cast());
        has_lua
    }
}

unsafe fn installed_path(runtime: bool) -> *mut u8 {
    // SAFETY: Called on the main thread; `p_hf` and path helpers use valid NUL-terminated buffers.
    unsafe {
        let p_hf = *crate::startup::globals_retired::p_hf
            .get()
            .cast_const()
            .cast::<*mut u8>();
        let use_help = !p_hf.is_null()
            && !core::ffi::CStr::from_ptr(p_hf.cast())
                .to_bytes()
                .contains(&b'$');
        let mut exe;
        let path = if use_help {
            p_hf
        } else {
            exe = vec![0; MAXPATHL];
            reovim_vim_get_prefix_from_exepath(exe.as_mut_ptr());
            if crate::paths::native::append(
                exe.as_mut_ptr(),
                c"share/nvim/runtime/".as_ptr().cast(),
                MAXPATHL,
            ) != 1
            {
                return ptr::null_mut();
            }
            exe.as_mut_ptr()
        };
        let mut end = path_tail(path);
        if use_help {
            end = reovim_remove_tail(path, end, c"doc".as_ptr().cast());
        }
        if !runtime {
            end = reovim_remove_tail(path, end, RUNTIME_DIRNAME.as_ptr().cast());
        }
        if end > path && after_pathsep(path, end) {
            end = end.sub(1);
        }
        let candidate = xmemdupz(path.cast(), end.offset_from_unsigned(path)).cast();
        if os_isdir(candidate) {
            return candidate;
        }
        xfree(candidate.cast());
        if !use_help {
            // Fallback for staged snapshots (`<prefix>/bin/nvim` + `<prefix>/runtime`) so the
            // native binary can run directly without a `/bin/sh` wrapper exporting `VIMRUNTIME`.
            let mut prefix = vec![0; MAXPATHL];
            reovim_vim_get_prefix_from_exepath(prefix.as_mut_ptr());
            let fallback = reovim_vim_runtime_dir(prefix.as_mut_ptr());
            if !fallback.is_null() {
                if !is_complete_runtime_dir(fallback) {
                    xfree(fallback.cast());
                    return ptr::null_mut();
                }
                if runtime {
                    return fallback;
                }
                xfree(fallback.cast());
                let mut end = path_tail(prefix.as_mut_ptr());
                if end > prefix.as_mut_ptr() && after_pathsep(prefix.as_mut_ptr(), end) {
                    end = end.sub(1);
                }
                return xmemdupz(
                    prefix.as_ptr().cast(),
                    end.offset_from_unsigned(prefix.as_ptr()),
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
            return xstrdup(*super::expand::reovim_env_homedir.get());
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
        let mut path = ptr::null_mut();
        if runtime && *default_vimruntime_dir == 0 {
            let dir = reovim_os_getenv(c"VIM".as_ptr().cast());
            if !dir.is_null() {
                path = reovim_vim_runtime_dir(dir);
                if path.is_null() {
                    path = dir;
                } else {
                    xfree(dir.cast());
                }
            }
        }
        if path.is_null() {
            path = installed_path(runtime);
        }
        if path.is_null() && runtime {
            if *default_vimruntime_dir != 0 {
                path = xstrdup(default_vimruntime_dir);
            } else if *default_vim_dir != 0 {
                path = reovim_vim_runtime_dir(default_vim_dir);
                if path.is_null() {
                    path = xstrdup(default_vim_dir);
                }
            }
        }
        if !path.is_null() {
            reovim_os_setenv(name, path, 1);
            if runtime {
                *crate::startup::globals_retired::didset_vimruntime
                    .get()
                    .cast::<bool>() = true;
            } else {
                *crate::startup::globals_retired::didset_vim
                    .get()
                    .cast::<bool>() = true;
            }
        }
        path
    }
}

#[allow(dead_code)]
pub unsafe extern "C" fn os_setenv_append_path(name: *const u8) -> bool {
    // SAFETY: Called on the main thread with a valid NUL-terminated path `name`; `os_buf` is `MAXPATHL` bytes.
    unsafe {
        let scratch = crate::startup::globals_retired::os_buf.get().cast::<u8>();
        let size = MAXPATHL;
        let sep = ENV_SEPCHAR;
        if !crate::paths::native::is_absolute(name) {
            reovim_internal_error(c"os_setenv_append_path()".as_ptr().cast());
            return false;
        }
        let dirlen = path_tail_with_sep(name.cast_mut()).offset_from_unsigned(name);
        if dirlen >= size {
            return false;
        }
        ptr::copy_nonoverlapping(name, scratch, dirlen);
        *scratch.add(dirlen) = 0;
        let old = reovim_os_getenv(c"PATH".as_ptr().cast());
        let n = if old.is_null() { 0 } else { length(old) };
        let total = n + dirlen + 2;
        let maximum = if cfg!(windows) {
            8192
        } else {
            i32::MAX as usize
        };
        if total < maximum {
            let joined: *mut u8 = xmalloc(total).cast();
            let mut offset = n;
            if n > 0 {
                ptr::copy_nonoverlapping(old, joined, n);
                if *old.add(n - 1) != sep {
                    *joined.add(n) = sep;
                    offset += 1;
                }
            }
            ptr::copy_nonoverlapping(scratch, joined.add(offset), dirlen + 1);
            reovim_os_setenv(c"PATH".as_ptr().cast(), joined, 1);
            xfree(joined.cast());
        }
        xfree(old.cast());
        total < maximum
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
