//! Iterate the editor's path option across successive file or directory lookups.
use super::{
    Context, StateHost,
    state::{
        reovim_file_search_cleanup, reovim_file_search_free_visited,
        reovim_file_search_split_stopdir,
    },
};
use crate::allocation::{reovim_xfree, reovim_xmemdupz};
use crate::options::{OptionHost, reovim_copy_option_part};
use crate::paths::{
    Alpha, WINDOWS, reovim_path_abs_name, reovim_path_tail, reovim_path_with_url, separator,
};
use crate::text::{length, reovim_text_strlcpy};
use core::{
    ptr, slice,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
};
use std::sync::Mutex;

type Init = unsafe extern "C-unwind" fn(
    *mut u8,
    *mut u8,
    usize,
    *mut u8,
    i32,
    i32,
    i32,
    *mut Context,
    i32,
    *mut u8,
) -> *mut Context;
#[repr(C)]
pub(super) struct FindCfg {
    pub(super) state: *const StateHost,
    pub(super) options: *const OptionHost,
    pub(super) namebuf: *mut u8,
    pub(super) alpha: Alpha,
    pub(super) path: *const *mut u8,
    pub(super) cdpath: *const *mut u8,
    pub(super) local: unsafe extern "C" fn() -> *mut u8,
    pub(super) suffixes: unsafe extern "C" fn() -> *mut u8,
    pub(super) expand:
        unsafe extern "C-unwind" fn(*mut u8, *mut u8, i32, bool, bool, *mut u8) -> usize,
    pub(super) exists: unsafe extern "C" fn(*const u8) -> bool,
    pub(super) isdir: unsafe extern "C" fn(*const u8) -> bool,
    pub(super) init: Init,
    pub(super) next: unsafe extern "C-unwind" fn(*mut Context) -> *mut u8,
    pub(super) errors: [*const u8; 4],
    pub(super) error: unsafe extern "C-unwind" fn(*const u8, *const u8),
}

// The original search is shared across callers. Own the pending option bytes
// so that changing an option between two lookups cannot leave a stale pointer.
struct Pending {
    option: Vec<u8>,
    offset: usize,
}
static PENDING: Mutex<Pending> = Mutex::new(Pending {
    option: Vec::new(),
    offset: 0,
});
static INITIALIZED: AtomicBool = AtomicBool::new(false);
static FILE_LEN: AtomicUsize = AtomicUsize::new(0);

impl Pending {
    unsafe fn reset(&mut self, option: *const u8) {
        self.option.clear();
        self.offset = 0;
        if !option.is_null() {
            unsafe {
                self.option
                    .extend_from_slice(slice::from_raw_parts(option, length(option) + 1));
            }
        }
    }
    unsafe fn take(&mut self, cap: usize, h: &FindCfg) -> Option<Vec<u8>> {
        if self.option.get(self.offset).copied().unwrap_or(0) == 0 {
            return None;
        }
        unsafe {
            let mut entry = vec![0u8; cap];
            let base = self.option.as_mut_ptr();
            let mut cursor = base.add(self.offset);
            reovim_copy_option_part(
                &mut cursor,
                entry.as_mut_ptr(),
                cap,
                c" ,".as_ptr().cast_mut().cast(),
                h.options,
            );
            self.offset = cursor.offset_from(base) as usize;
            Some(entry)
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn reovim_file_search_option(
    input: *mut u8,
    size: usize,
    flags: i32,
    first: i32,
    option: *mut u8,
    what: i32,
    mut related: *mut u8,
    suffixes: *mut u8,
    file: *mut *mut u8,
    ctx: *mut *mut Context,
    platform: u32,
    h: &FindCfg,
) -> *mut u8 {
    unsafe {
        let state = &*h.state;
        let cap = state.maxpath;
        let buf = h.namebuf;
        if !related.is_null() && reovim_path_with_url(related) != 0 {
            related = ptr::null_mut();
        }
        if first == 1 {
            if size == 0 {
                return ptr::null_mut();
            }
            let end = input.add(size);
            let saved = *end;
            *end = 0;
            let mut n = (h.expand)(input, buf, cap as i32, false, true, ptr::null_mut());
            *end = saved;
            reovim_xfree((*file).cast(), state.alloc);
            *file = reovim_xmemdupz(buf.cast(), n, state.alloc).cast();
            if flags & 32 != 0 {
                let mut i = 0;
                while i < n {
                    let p = (*file).add(i);
                    if *p == b'\\' && *p.add(1) == b' ' {
                        ptr::copy(p.add(1), p, n - i);
                        n -= 1;
                    }
                    i += 1;
                }
            }
            FILE_LEN.store(n, Relaxed);
        }
        let name = *file;
        let sep = |c: u8| separator(c.into(), platform, false);
        let dotted = *name == b'.'
            && (*name.add(1) == 0
                || sep(*name.add(1))
                || (*name.add(1) == b'.' && (*name.add(2) == 0 || sep(*name.add(2)))));
        let direct = reovim_path_abs_name(name, platform)
            || dotted
            || (platform & WINDOWS != 0 && (sep(*name) || (*name != 0 && *name.add(1) == b':')));
        let mut result = ptr::null_mut();
        if direct {
            if first == 1 {
                let size = FILE_LEN.load(Relaxed).min(length(name));
                if reovim_path_with_url(name) != 0 {
                    return reovim_xmemdupz(name.cast(), size, state.alloc).cast();
                }
                let use_related =
                    dotted && flags & 16 != 0 && !related.is_null() && length(related) + size < cap;
                for relative in [true, false] {
                    if relative && !use_related {
                        continue;
                    }
                    let prefix = if relative {
                        reovim_path_tail(related, platform, h.alpha).offset_from(related) as usize
                    } else {
                        0
                    };
                    if prefix > 0 {
                        ptr::copy(related, buf, prefix);
                    }
                    reovim_text_strlcpy(buf.add(prefix), name, cap - prefix);
                    let base = prefix + size;
                    let mut written = base;
                    let mut suffix = suffixes;
                    loop {
                        if (h.exists)(buf) && (what == 2 || ((what == 1) == (h.isdir)(buf))) {
                            return reovim_xmemdupz(buf.cast(), written, state.alloc).cast();
                        }
                        if *suffix == 0 {
                            break;
                        }
                        written = base
                            + reovim_copy_option_part(
                                &mut suffix,
                                buf.add(base),
                                cap - base,
                                c",".as_ptr().cast_mut().cast(),
                                h.options,
                            );
                    }
                }
            }
        } else {
            if first == 1 {
                reovim_file_search_free_visited(*ctx, state);
                PENDING.lock().unwrap().reset(option);
                INITIALIZED.store(false, Relaxed);
            }
            loop {
                if INITIALIZED.load(Relaxed) {
                    result = (h.next)(*ctx);
                    if !result.is_null() {
                        break;
                    }
                    INITIALIZED.store(false, Relaxed);
                } else {
                    // Release the option cursor before init or cleanup can call back into the editor.
                    let entry = PENDING.lock().unwrap().take(cap, h);
                    let Some(mut entry) = entry else {
                        reovim_file_search_cleanup(*ctx, state);
                        *ctx = ptr::null_mut();
                        break;
                    };
                    let path = entry.as_mut_ptr();
                    let stop = reovim_file_search_split_stopdir(path);
                    let n = FILE_LEN.load(Relaxed).min(length(*file));
                    *ctx = (h.init)(path, *file, n, stop, 100, 0, what, *ctx, 0, related);
                    if !(*ctx).is_null() {
                        INITIALIZED.store(true, Relaxed);
                    }
                }
            }
        }
        if result.is_null() && flags & 1 != 0 {
            let message = h.errors[usize::from(first != 1) * 2 + usize::from(what == 1)];
            (h.error)(message, *file);
        }
        result
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn reovim_file_search_find_file(
    p: *mut u8,
    size: usize,
    flags: i32,
    first: i32,
    related: *mut u8,
    file: *mut *mut u8,
    ctx: *mut *mut Context,
    platform: u32,
    h: &FindCfg,
) -> *mut u8 {
    unsafe {
        let local = (h.local)();
        let option = if *local == 0 { *h.path } else { local };
        reovim_file_search_option(
            p,
            size,
            flags,
            first,
            option,
            2,
            related,
            (h.suffixes)(),
            file,
            ctx,
            platform,
            h,
        )
    }
}
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn reovim_file_search_find_dir(
    p: *mut u8,
    size: usize,
    flags: i32,
    related: *mut u8,
    file: *mut *mut u8,
    ctx: *mut *mut Context,
    platform: u32,
    h: &FindCfg,
) -> *mut u8 {
    unsafe {
        reovim_file_search_option(
            p,
            size,
            flags,
            1,
            *h.cdpath,
            1,
            related,
            c"".as_ptr().cast_mut().cast(),
            file,
            ctx,
            platform,
            h,
        )
    }
}
