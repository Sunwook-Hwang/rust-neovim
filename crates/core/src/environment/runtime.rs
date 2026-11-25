//! Discovery of the runtime installation and executable search paths.
use super::access::{reovim_os_getenv, reovim_os_getenv_noalloc, reovim_os_setenv, striequal};
use crate::allocation::{xfree, xmalloc, xmemdupz, xstrdup};
use crate::decoration_provider::reovim_message_core_host;
use crate::filesystem::{reovim_os_isdir as os_isdir, reovim_os_path_exists as os_path_exists};
use crate::message::reovim_internal_error;
use crate::paths::{after_pathsep, native_paths, path_tail, path_tail_with_sep};
use crate::text::{length, reovim_text_strlcpy};
use crate::value::expression::evaluator::vars::reovim_vars_get_string;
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
    unsafe {
        if dir.is_null() || *dir == 0 {
            return ptr::null_mut();
        }
        let path = native_paths().concat_fnames(dir, RUNTIME_DIRNAME.as_ptr().cast());
        if os_isdir(path) {
            return path;
        }
        xfree(path.cast());
        ptr::null_mut()
    }
}

unsafe fn reovim_remove_tail(path: *mut u8, end: *mut u8, dir: *const u8) -> *mut u8 {
    unsafe {
        let len = length(dir);
        if end.offset_from_unsigned(path) > len {
            let start = end.sub(len + 1);
            if native_paths().fnamencmp(start, dir, len) == 0
                && (start == path || after_pathsep(path, start))
            {
                return start;
            }
        }
        end
    }
}

pub(crate) unsafe extern "C" fn reovim_vim_get_prefix_from_exepath(out: *mut u8) {
    unsafe {
        reovim_text_strlcpy(
            out,
            reovim_vars_get_string(VV_PROGPATH, reovim_message_core_host.vars()),
            MAXPATHL,
        );
        *path_tail_with_sep(out) = 0;
        *path_tail(out) = 0;
    }
}

unsafe fn is_complete_runtime_dir(dir: *const u8) -> bool {
    unsafe {
        if !os_isdir(dir) {
            return false;
        }
        let syntax = native_paths().concat_fnames(dir, c"syntax/syntax.vim".as_ptr().cast());
        let has_syntax = os_path_exists(syntax);
        xfree(syntax.cast());
        if !has_syntax {
            return false;
        }
        let lua_dir = native_paths().concat_fnames(dir, c"lua".as_ptr().cast());
        let has_lua = os_isdir(lua_dir);
        xfree(lua_dir.cast());
        has_lua
    }
}

unsafe fn installed_path(runtime: bool) -> *mut u8 {
    unsafe {
        let p_hf = *(&raw const crate::startup::globals_retired::p_hf).cast::<*mut u8>();
        let use_help = !p_hf.is_null() && super::strchr(p_hf, i32::from(b'$')).is_null();
        let mut exe;
        let path = if use_help {
            p_hf
        } else {
            exe = vec![0; MAXPATHL];
            reovim_vim_get_prefix_from_exepath(exe.as_mut_ptr());
            if native_paths().append(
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

pub(crate) unsafe extern "C" fn reovim_vim_getenv(name: *const u8) -> *mut u8 {
    unsafe {
        debug_assert_ne!(
            *reovim_vars_get_string(VV_PROGPATH, reovim_message_core_host.vars()),
            0
        );
        let key = CStr::from_ptr(name.cast());
        #[cfg(windows)]
        if key == c"HOME" {
            return xstrdup(super::expand::reovim_env_homedir);
        }
        let env = reovim_os_getenv(name);
        if !env.is_null() {
            return env;
        }
        let runtime = key == c"VIMRUNTIME";
        if !runtime && key != c"VIM" {
            return ptr::null_mut();
        }
        let default_vim_dir =
            *(&raw const crate::startup::globals_retired::default_vim_dir).cast::<*mut u8>();
        let default_vimruntime_dir =
            *(&raw const crate::startup::globals_retired::default_vimruntime_dir).cast::<*mut u8>();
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
                *(&raw mut crate::startup::globals_retired::didset_vimruntime).cast::<bool>() =
                    true;
            } else {
                *(&raw mut crate::startup::globals_retired::didset_vim).cast::<bool>() = true;
            }
        }
        path
    }
}

#[allow(dead_code)]
pub unsafe extern "C" fn os_setenv_append_path(name: *const u8) -> bool {
    unsafe {
        let scratch = (&raw mut crate::startup::globals_retired::os_buf).cast::<u8>();
        let size = MAXPATHL;
        let sep = ENV_SEPCHAR;
        if !native_paths().is_absolute(name) {
            reovim_internal_error(
                c"os_setenv_append_path()".as_ptr().cast(),
                &raw const reovim_message_core_host,
            );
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

#[unsafe(export_name = "os_shell_is_cmdexe")]
unsafe extern "C" fn reovim_os_shell_is_cmdexe(shell: *const u8) -> bool {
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
