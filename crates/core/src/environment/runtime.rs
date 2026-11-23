//! Discovery of the runtime installation and executable search paths.
use super::access::{
    didset_vim, didset_vimruntime, reovim_os_getenv, reovim_os_getenv_noalloc, reovim_os_setenv,
    striequal,
};
use super::reovim_allocation_host;
use crate::allocation::{reovim_xfree, reovim_xmalloc, reovim_xmemdupz, reovim_xstrdup};
use crate::filesystem::reovim_os_isdir as os_isdir;
use crate::text::{length, reovim_text_strlcpy};
use core::{ffi::CStr, ptr};

#[repr(C)]
struct RuntimePaths {
    progpath_index: i32,
    path_size: usize,
    runtime_name: *const u8,
}
unsafe extern "C" {
    static reovim_env_runtime_paths: RuntimePaths;
    static default_vim_dir: *mut u8;
    static default_vimruntime_dir: *mut u8;
    static p_hf: *mut u8;
    fn get_vim_var_str(index: i32) -> *mut u8;
    fn concat_fnames(a: *const u8, b: *const u8, sep: bool) -> *mut u8;
    fn path_is_absolute(path: *const u8) -> bool;
    fn path_tail(path: *const u8) -> *mut u8;
    fn path_tail_with_sep(path: *mut u8) -> *mut u8;
    fn after_pathsep(start: *const u8, end: *const u8) -> i32;
    fn path_fnamencmp(left: *const u8, right: *const u8, len: usize) -> i32;
    fn append_path(path: *mut u8, suffix: *const u8, maxlen: usize) -> i32;
    fn internal_error(where_: *const u8);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_vim_runtime_dir(dir: *const u8) -> *mut u8 {
    unsafe {
        if dir.is_null() || *dir == 0 {
            return ptr::null_mut();
        }
        let path = concat_fnames(dir, reovim_env_runtime_paths.runtime_name, true);
        if os_isdir(path) {
            return path;
        }
        reovim_xfree(path.cast(), &raw const reovim_allocation_host);
        ptr::null_mut()
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_remove_tail(path: *mut u8, end: *mut u8, dir: *const u8) -> *mut u8 {
    unsafe {
        let len = length(dir);
        if end.offset_from_unsigned(path) > len {
            let start = end.sub(len + 1);
            if path_fnamencmp(start, dir, len) == 0
                && (start == path || after_pathsep(path, start) != 0)
            {
                return start;
            }
        }
        end
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_vim_get_prefix_from_exepath(out: *mut u8) {
    unsafe {
        let paths = &reovim_env_runtime_paths;
        reovim_text_strlcpy(out, get_vim_var_str(paths.progpath_index), paths.path_size);
        *path_tail_with_sep(out) = 0;
        *path_tail(out) = 0;
    }
}

unsafe fn installed_path(runtime: bool) -> *mut u8 {
    unsafe {
        let paths = &reovim_env_runtime_paths;
        let use_help = !p_hf.is_null() && super::strchr(p_hf, i32::from(b'$')).is_null();
        let mut exe;
        let path = if use_help {
            p_hf
        } else {
            exe = vec![0; paths.path_size];
            reovim_vim_get_prefix_from_exepath(exe.as_mut_ptr());
            if append_path(
                exe.as_mut_ptr(),
                c"share/nvim/runtime/".as_ptr().cast(),
                paths.path_size,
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
            end = reovim_remove_tail(path, end, paths.runtime_name);
        }
        if end > path && after_pathsep(path, end) != 0 {
            end = end.sub(1);
        }
        let candidate = reovim_xmemdupz(
            path.cast(),
            end.offset_from_unsigned(path),
            &raw const reovim_allocation_host,
        )
        .cast();
        if os_isdir(candidate) {
            return candidate;
        }
        reovim_xfree(candidate.cast(), &raw const reovim_allocation_host);
        ptr::null_mut()
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_vim_getenv(name: *const u8) -> *mut u8 {
    unsafe {
        debug_assert_ne!(*get_vim_var_str(reovim_env_runtime_paths.progpath_index), 0);
        let key = CStr::from_ptr(name.cast());
        #[cfg(windows)]
        if key == c"HOME" {
            return reovim_xstrdup(
                super::expand::reovim_env_homedir,
                &raw const reovim_allocation_host,
            );
        }
        let env = reovim_os_getenv(name);
        if !env.is_null() {
            return env;
        }
        let runtime = key == c"VIMRUNTIME";
        if !runtime && key != c"VIM" {
            return ptr::null_mut();
        }
        let mut path = ptr::null_mut();
        if runtime && *default_vimruntime_dir == 0 {
            let dir = reovim_os_getenv(c"VIM".as_ptr().cast());
            if !dir.is_null() {
                path = reovim_vim_runtime_dir(dir);
                if path.is_null() {
                    path = dir;
                } else {
                    reovim_xfree(dir.cast(), &raw const reovim_allocation_host);
                }
            }
        }
        if path.is_null() {
            path = installed_path(runtime);
        }
        if path.is_null() && runtime {
            if *default_vimruntime_dir != 0 {
                path = reovim_xstrdup(default_vimruntime_dir, &raw const reovim_allocation_host);
            } else if *default_vim_dir != 0 {
                path = reovim_vim_runtime_dir(default_vim_dir);
                if path.is_null() {
                    path = reovim_xstrdup(default_vim_dir, &raw const reovim_allocation_host);
                }
            }
        }
        if !path.is_null() {
            reovim_os_setenv(name, path, 1);
            if runtime {
                didset_vimruntime = true;
            } else {
                didset_vim = true;
            }
        }
        path
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_setenv_append_path(
    name: *const u8,
    scratch: *mut u8,
    size: usize,
    sep: u8,
) -> bool {
    unsafe {
        if !path_is_absolute(name) {
            internal_error(c"os_setenv_append_path()".as_ptr().cast());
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
            let joined: *mut u8 = reovim_xmalloc(total, &raw const reovim_allocation_host).cast();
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
            reovim_xfree(joined.cast(), &raw const reovim_allocation_host);
        }
        reovim_xfree(old.cast(), &raw const reovim_allocation_host);
        total < maximum
    }
}

#[unsafe(no_mangle)]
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
