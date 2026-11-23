//! Current/previous directory ownership and scoped change notifications.
use super::ranges::{Exarg, RangeHost};
use crate::{
    allocation::{AllocationHost, reovim_xfree, reovim_xstrdup},
    environment::expand::expand_env,
    message::{FormatArg, emsg, smsg_bytes, smsg_fmt},
    paths::native_paths,
};
use core::{ffi::CStr, ptr};
#[repr(C)]
pub struct DirectoryHost {
    pub range: *const RangeHost,
    pub offsets: *const usize,
    pub ids: *const i32,
    pub name: *mut u8,
    pub capacity: usize,
    pub previous: *mut *mut u8,
    pub global: *mut *mut u8,
    pub reason: *mut *mut u8,
    pub home: *const i32,
    pub verbose: *const i64,
    pub key_typed: *const bool,
    pub cpoptions: *const *mut u8,
    pub no_symlinks: u8,
    pub backslash: bool,
    pub locked: unsafe extern "C" fn() -> bool,
    pub dirname: unsafe extern "C" fn(*mut u8, usize) -> i32,
    pub compare: unsafe extern "C" fn(*const u8, *const u8, i32) -> i32,
    pub autocmd: unsafe extern "C-unwind" fn(*mut u8, i32, i32, bool),
    pub chdir: unsafe extern "C" fn(*mut u8) -> i32,
    pub shorten: unsafe extern "C-unwind" fn(i32),
}
unsafe fn allocation(h: &DirectoryHost) -> *const AllocationHost {
    unsafe { (*(*(*h.range).lookup).arguments).allocation }
}
unsafe fn slot(h: &DirectoryHost, tab: bool, index: usize) -> *mut *mut u8 {
    unsafe {
        let p = if tab {
            *(*h.range).tab
        } else {
            *(*h.range).window
        };
        p.cast::<u8>().add(*h.offsets.add(index)).cast()
    }
}
unsafe fn id(h: &DirectoryHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
/// # Safety
/// Returned directory is borrowed from current scope storage until the next callback.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmd_previous_directory(
    scope: i32,
    host: *const DirectoryHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        match scope {
            1 => *slot(h, true, 1),
            0 => *slot(h, false, 0),
            _ => *h.previous,
        }
    }
}
/// # Safety
/// Global directory allocations belong to the Native allocator.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmd_free_directories(host: *const DirectoryHost) {
    unsafe {
        let h = &*host;
        reovim_xfree((*h.previous).cast(), allocation(h));
        *h.previous = ptr::null_mut();
        reovim_xfree((*h.global).cast(), allocation(h));
        *h.global = ptr::null_mut();
    }
}
/// # Safety
/// Name buffer has Native MAXPATHL capacity; directory state is reread after OS calls.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_pwd(_e: *mut Exarg, host: *const DirectoryHost) {
    unsafe {
        let h = &*host;
        if (h.dirname)(h.name, h.capacity) == 1 {
            if h.backslash {
                native_paths().adjust_slashes(h.name);
            }
            if *h.verbose > 0 {
                let context = if !(*h.reason).is_null() {
                    *h.reason
                } else if !(*slot(h, false, 2)).is_null() {
                    c"window".as_ptr().cast_mut().cast()
                } else if !(*slot(h, true, 3)).is_null() {
                    c"tabpage".as_ptr().cast_mut().cast()
                } else {
                    c"global".as_ptr().cast_mut().cast()
                };
                smsg_fmt(
                    0,
                    c"[%s] %s".as_ptr().cast(),
                    &[FormatArg::Str(context), FormatArg::Str(h.name)],
                );
            } else {
                smsg_bytes(0, CStr::from_ptr(h.name.cast()).to_bytes());
            }
        } else {
            emsg(c"E187: Unknown".as_ptr().cast());
        }
    }
}
/// # Safety
/// Scope directory allocations and callback mutation follow Native post-chdir contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cmd_post_chdir(
    scope: i32,
    trigger: bool,
    host: *const DirectoryHost,
) {
    unsafe {
        let h = &*host;
        reovim_xfree((*slot(h, false, 2)).cast(), allocation(h));
        *slot(h, false, 2) = ptr::null_mut();
        if scope >= 1 {
            reovim_xfree((*slot(h, true, 3)).cast(), allocation(h));
            *slot(h, true, 3) = ptr::null_mut();
        }
        if scope < 2 {
            let previous = reovim_cmd_previous_directory(scope, host);
            if (*h.global).is_null() && !previous.is_null() {
                *h.global = reovim_xstrdup(previous, allocation(h));
            }
        }
        let mut cwd = [0u8; 4096];
        assert!(h.capacity <= cwd.len());
        if (h.dirname)(cwd.as_mut_ptr(), h.capacity) != 1 {
            return;
        }
        match scope {
            2 => {
                reovim_xfree((*h.global).cast(), allocation(h));
                *h.global = ptr::null_mut();
            }
            1 => {
                let value = reovim_xstrdup(cwd.as_ptr(), allocation(h));
                *slot(h, true, 3) = value;
            }
            0 => {
                let value = reovim_xstrdup(cwd.as_ptr(), allocation(h));
                *slot(h, false, 2) = value;
            }
            _ => {
                unsafe extern "C" {
                    fn abort() -> !;
                }
                abort();
            }
        }
        *h.reason = ptr::null_mut();
        let mut p = *h.cpoptions;
        let mut symlink = true;
        while *p != 0 {
            if *p == h.no_symlinks {
                symlink = false;
                break;
            }
            p = p.add(1);
        }
        (h.shorten)(i32::from(symlink));
        if trigger {
            (h.autocmd)(cwd.as_mut_ptr(), scope, id(h, 4), false);
        }
    }
}
/// # Safety
/// new_dir is terminated; previous/current directories are owned by Native allocation services.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cmd_change_directory(
    mut new_dir: *mut u8,
    scope: i32,
    host: *const DirectoryHost,
) -> bool {
    unsafe {
        let h = &*host;
        if new_dir.is_null() || (h.locked)() {
            return false;
        }
        if *new_dir == b'-' && *new_dir.add(1) == 0 {
            new_dir = reovim_cmd_previous_directory(scope, host);
            if new_dir.is_null() {
                emsg(c"E186: No previous directory".as_ptr().cast());
                return false;
            }
        }
        let previous = if (h.dirname)(h.name, h.capacity) == 1 {
            reovim_xstrdup(h.name, allocation(h))
        } else {
            ptr::null_mut()
        };
        if *new_dir == 0 && *h.home != 0 {
            expand_env(c"$HOME".as_ptr().cast(), h.name, h.capacity as i32);
            new_dir = h.name;
        }
        let differs = previous.is_null() || (h.compare)(previous, new_dir, -1) != 0;
        if differs {
            (h.autocmd)(new_dir, scope, id(h, 4), true);
            if (h.chdir)(new_dir) != 0 {
                emsg(c"E472: Command failed".as_ptr().cast());
                reovim_xfree(previous.cast(), allocation(h));
                return false;
            }
        }
        let target = match scope {
            1 => slot(h, true, 1),
            0 => slot(h, false, 0),
            _ => h.previous,
        };
        reovim_xfree((*target).cast(), allocation(h));
        *target = previous;
        reovim_cmd_post_chdir(scope, differs, host);
        true
    }
}
/// # Safety
/// Exarg and directory globals remain live across directory/autocommand callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_cd(e: *mut Exarg, host: *const DirectoryHost) {
    unsafe {
        let h = &*host;
        let new_dir = (*e).arg;
        if *new_dir == 0 && *h.home == 0 {
            reovim_ex_pwd(ptr::null_mut(), host);
            return;
        }
        let scope = if (*e).cmdidx == id(h, 0) || (*e).cmdidx == id(h, 1) {
            1
        } else if (*e).cmdidx == id(h, 2) || (*e).cmdidx == id(h, 3) {
            0
        } else {
            2
        };
        if reovim_cmd_change_directory(new_dir, scope, host) && (*h.key_typed || *h.verbose >= 5) {
            reovim_ex_pwd(e, host);
        }
    }
}

crate::foundations::layout!(
    reovim_ex_directories_host_layout,
    DirectoryHost {
        range,
        offsets,
        ids,
        name,
        capacity,
        previous,
        global,
        reason,
        home,
        verbose,
        key_typed,
        cpoptions,
        no_symlinks,
        backslash,
        locked,
        dirname,
        compare,
        autocmd,
        chdir,
        shorten
    }
);
