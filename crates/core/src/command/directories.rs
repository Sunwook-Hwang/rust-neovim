//! Current/previous directory ownership and scoped change notifications.
use super::{ex_docmd_retired::directory_native as native, ranges::Exarg};
use crate::{
    allocation::{AllocationHost, reovim_xfree, reovim_xstrdup},
    environment::expand::expand_env,
    message::{FormatArg, emsg, smsg_bytes, smsg_fmt},
    paths::native_paths,
};
use core::{ffi::CStr, ptr};
unsafe fn allocation() -> *const AllocationHost {
    unsafe { (*(*(*native::range()).lookup()).arguments()).allocation() }
}
unsafe fn slot(tab: bool, index: usize) -> *mut *mut u8 {
    unsafe {
        let p = if tab {
            *(*native::range()).tab()
        } else {
            *(*native::range()).window()
        };
        p.cast::<u8>().add(*native::offsets().add(index)).cast()
    }
}
unsafe fn id(i: usize) -> i32 {
    unsafe { *native::ids().add(i) }
}
/// # Safety
/// Returned directory is borrowed from current scope storage until the next callback.
pub unsafe extern "C" fn reovim_cmd_previous_directory(scope: i32) -> *mut u8 {
    unsafe {
        match scope {
            1 => *slot(true, 1),
            0 => *slot(false, 0),
            _ => *native::previous(),
        }
    }
}
/// # Safety
/// Global directory allocations belong to the Native allocator.
pub unsafe extern "C" fn reovim_cmd_free_directories() {
    unsafe {
        reovim_xfree((*native::previous()).cast(), allocation());
        *native::previous() = ptr::null_mut();
        reovim_xfree((*native::global()).cast(), allocation());
        *native::global() = ptr::null_mut();
    }
}
/// # Safety
/// Name buffer has Native MAXPATHL capacity; directory state is reread after OS calls.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_pwd(_e: *mut Exarg) {
    unsafe {
        if super::ex_docmd_retired::os_dirname(native::name(), native::CAPACITY) == 1 {
            if cfg!(windows) {
                native_paths().adjust_slashes(native::name());
            }
            if *native::verbose() > 0 {
                let context = if !(*native::reason()).is_null() {
                    *native::reason()
                } else if !(*slot(false, 2)).is_null() {
                    c"window".as_ptr().cast_mut().cast()
                } else if !(*slot(true, 3)).is_null() {
                    c"tabpage".as_ptr().cast_mut().cast()
                } else {
                    c"global".as_ptr().cast_mut().cast()
                };
                smsg_fmt(
                    0,
                    c"[%s] %s".as_ptr().cast(),
                    &[FormatArg::Str(context), FormatArg::Str(native::name())],
                );
            } else {
                smsg_bytes(0, CStr::from_ptr(native::name().cast()).to_bytes());
            }
        } else {
            emsg(c"E187: Unknown".as_ptr().cast());
        }
    }
}
/// # Safety
/// Scope directory allocations and callback mutation follow Native post-chdir contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_post_chdir(scope: i32, trigger: bool) {
    unsafe {
        reovim_xfree((*slot(false, 2)).cast(), allocation());
        *slot(false, 2) = ptr::null_mut();
        if scope >= 1 {
            reovim_xfree((*slot(true, 3)).cast(), allocation());
            *slot(true, 3) = ptr::null_mut();
        }
        if scope < 2 {
            let previous = reovim_cmd_previous_directory(scope);
            if (*native::global()).is_null() && !previous.is_null() {
                *native::global() = reovim_xstrdup(previous, allocation());
            }
        }
        let mut cwd = [0u8; 4096];
        assert!(native::CAPACITY <= cwd.len());
        if super::ex_docmd_retired::os_dirname(cwd.as_mut_ptr(), native::CAPACITY) != 1 {
            return;
        }
        match scope {
            2 => {
                reovim_xfree((*native::global()).cast(), allocation());
                *native::global() = ptr::null_mut();
            }
            1 => {
                let value = reovim_xstrdup(cwd.as_ptr(), allocation());
                *slot(true, 3) = value;
            }
            0 => {
                let value = reovim_xstrdup(cwd.as_ptr(), allocation());
                *slot(false, 2) = value;
            }
            _ => {
                use crate::ffi::libc_ext::abort;
                abort();
            }
        }
        *native::reason() = ptr::null_mut();
        let mut p = *native::cpoptions();
        let mut symlink = true;
        while *p != 0 {
            if *p == native::NO_SYMLINKS {
                symlink = false;
                break;
            }
            p = p.add(1);
        }
        native::shorten(i32::from(symlink));
        if trigger {
            super::ex_docmd_retired::do_autocmd_dirchanged(cwd.as_mut_ptr(), scope, id(4), false);
        }
    }
}
/// # Safety
/// new_dir is terminated; previous/current directories are owned by Native allocation services.
pub unsafe extern "C-unwind" fn reovim_cmd_change_directory(
    mut new_dir: *mut u8,
    scope: i32,
) -> bool {
    unsafe {
        if new_dir.is_null() || super::ex_docmd_retired::allbuf_locked() {
            return false;
        }
        if *new_dir == b'-' && *new_dir.add(1) == 0 {
            new_dir = reovim_cmd_previous_directory(scope);
            if new_dir.is_null() {
                emsg(c"E186: No previous directory".as_ptr().cast());
                return false;
            }
        }
        let previous = if super::ex_docmd_retired::os_dirname(native::name(), native::CAPACITY) == 1
        {
            reovim_xstrdup(native::name(), allocation())
        } else {
            ptr::null_mut()
        };
        if *new_dir == 0 && *native::home() != 0 {
            expand_env(
                c"$HOME".as_ptr().cast(),
                native::name(),
                native::CAPACITY as i32,
            );
            new_dir = native::name();
        }
        let differs =
            previous.is_null() || super::ex_docmd_retired::pathcmp(previous, new_dir, -1) != 0;
        if differs {
            super::ex_docmd_retired::do_autocmd_dirchanged(new_dir, scope, id(4), true);
            if native::chdir(new_dir) != 0 {
                emsg(c"E472: Command failed".as_ptr().cast());
                reovim_xfree(previous.cast(), allocation());
                return false;
            }
        }
        let target = match scope {
            1 => slot(true, 1),
            0 => slot(false, 0),
            _ => native::previous(),
        };
        reovim_xfree((*target).cast(), allocation());
        *target = previous;
        reovim_cmd_post_chdir(scope, differs);
        true
    }
}
/// # Safety
/// Exarg and directory globals remain live across directory/autocommand callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_cd(e: *mut Exarg) {
    unsafe {
        let new_dir = (*e).arg;
        if *new_dir == 0 && *native::home() == 0 {
            reovim_ex_pwd(ptr::null_mut());
            return;
        }
        let scope = if (*e).cmdidx == id(0) || (*e).cmdidx == id(1) {
            1
        } else if (*e).cmdidx == id(2) || (*e).cmdidx == id(3) {
            0
        } else {
            2
        };
        if reovim_cmd_change_directory(new_dir, scope)
            && (*native::key_typed() || *native::verbose() >= 5)
        {
            reovim_ex_pwd(e);
        }
    }
}
