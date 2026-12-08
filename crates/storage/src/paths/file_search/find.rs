//! Iterate the editor's path option across successive file or directory lookups.
use super::{
    Context, StateCfg,
    state::{reovim_file_search_cleanup, split_stopdir_in_place},
};
use crate::paths::{
    Alpha, WINDOWS, reovim_path_abs_name, reovim_path_tail, reovim_path_with_url, separator,
};
use core::{
    ffi::CStr,
    ptr, slice,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
};
use reovim_base::allocation::{reovim_xfree, reovim_xmemdupz};
use reovim_base::text::{length, reovim_text_strlcpy};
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
pub struct FindCfg {
    pub state: *const StateCfg,
    pub options: *const core::ffi::c_void,
    pub namebuf: *mut u8,
    pub alpha: Alpha,
    pub path: *const *mut u8,
    pub cdpath: *const *mut u8,
    pub local: unsafe extern "C" fn() -> *mut u8,
    pub suffixes: unsafe extern "C" fn() -> *mut u8,
    pub expand: unsafe extern "C-unwind" fn(*mut u8, *mut u8, i32, bool, bool, *mut u8) -> usize,
    pub exists: unsafe extern "C" fn(*const u8) -> bool,
    pub isdir: unsafe extern "C" fn(*const u8) -> bool,
    pub init: Init,
    pub next: unsafe extern "C-unwind" fn(*mut Context) -> *mut u8,
    pub errors: [*const u8; 4],
    pub error: unsafe extern "C-unwind" fn(*const u8, *const u8),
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
    fn reset(&mut self, option: Option<&CStr>) {
        self.option.clear();
        self.offset = 0;
        if let Some(option) = option {
            self.option.extend_from_slice(option.to_bytes_with_nul());
        }
    }
    fn take(&mut self, cap: usize) -> Option<Vec<u8>> {
        if self.option.get(self.offset).copied().unwrap_or(0) == 0 {
            return None;
        }
        let mut entry = vec![0u8; cap];
        // SAFETY: `self.option` is NUL-terminated (`reset` copies `to_bytes_with_nul()`) and `self.offset < self.option.len()`.
        unsafe {
            let base = self.option.as_mut_ptr();
            let mut cursor = base.add(self.offset);
            reovim_base::text::copy_option_part_cstr(
                &mut cursor,
                entry.as_mut_ptr(),
                cap,
                c" ,".as_ptr().cast_mut().cast(),
            );
            self.offset = cursor.offset_from(base) as usize;
        }
        Some(entry)
    }
}

/// Removes backslashes immediately preceding spaces in a NUL-terminated buffer `bytes[..len + 1]`,
/// returning the new NUL-free byte length.
fn unescape_escaped_spaces(bytes: &mut [u8], mut len: usize) -> usize {
    let mut i = 0;
    while i < len {
        if bytes[i] == b'\\' && bytes[i + 1] == b' ' {
            bytes.copy_within(i + 1..=len, i);
            len -= 1;
        }
        i += 1;
    }
    len
}

/// Returns `true` when `name` is `.`, `..`, `./...`, or `../...` under `platform`.
fn is_dotted_path(name: &[u8], platform: u32) -> bool {
    let sep = |c: u8| separator(c.into(), platform, false);
    match name {
        [b'.'] => true,
        [b'.', c, ..] if sep(*c) => true,
        [b'.', b'.'] => true,
        [b'.', b'.', c, ..] if sep(*c) => true,
        _ => false,
    }
}

/// Returns `true` when `name` bypasses `'path'` search (absolute, dotted, or Windows rooted/drive).
fn is_direct_path(name: &[u8], is_abs: bool, platform: u32) -> bool {
    let sep = |c: u8| separator(c.into(), platform, false);
    is_abs
        || is_dotted_path(name, platform)
        || (platform & WINDOWS != 0
            && (name.first().is_some_and(|&c| sep(c))
                || (name.len() >= 2 && name[0] != 0 && name[1] == b':')))
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn reovim_file_search_option(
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
            reovim_xfree((*file).cast());
            *file = reovim_xmemdupz(buf.cast(), n).cast();
            if flags & 32 != 0 {
                n = unescape_escaped_spaces(slice::from_raw_parts_mut(*file, n + 1), n);
            }
            FILE_LEN.store(n, Relaxed);
        }
        let name = *file;
        let name_bytes = slice::from_raw_parts(name, length(name));
        let dotted = is_dotted_path(name_bytes, platform);
        let direct = is_direct_path(name_bytes, reovim_path_abs_name(name, platform), platform);
        let mut result = ptr::null_mut();
        if direct {
            if first == 1 {
                let size = FILE_LEN.load(Relaxed).min(length(name));
                if reovim_path_with_url(name) != 0 {
                    return reovim_xmemdupz(name.cast(), size).cast();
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
                            return reovim_xmemdupz(buf.cast(), written).cast();
                        }
                        if *suffix == 0 {
                            break;
                        }
                        written = base
                            + reovim_base::text::copy_option_part_cstr(
                                &mut suffix,
                                buf.add(base),
                                cap - base,
                                c",".as_ptr().cast_mut().cast(),
                            );
                    }
                }
            }
        } else {
            if first == 1 {
                if !(*ctx).is_null() {
                    (**ctx).clear_visited();
                }
                let option_cstr = (!option.is_null()).then(|| CStr::from_ptr(option.cast()));
                PENDING.lock().unwrap().reset(option_cstr);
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
                    let entry = PENDING.lock().unwrap().take(cap);
                    let Some(mut entry) = entry else {
                        reovim_file_search_cleanup(*ctx, state);
                        *ctx = ptr::null_mut();
                        break;
                    };
                    let next = split_stopdir_in_place(&mut entry);
                    let path = entry.as_mut_ptr();
                    let stop = next.map_or(ptr::null_mut(), |next| path.add(next));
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
pub unsafe fn reovim_file_search_find_file(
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
pub unsafe fn reovim_file_search_find_dir(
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

// SAFETY: `FindCfg` holds immutable static callbacks and global pointers.
unsafe impl Sync for FindCfg {}

#[cfg(test)]
mod tests {
    use super::{is_direct_path, is_dotted_path, unescape_escaped_spaces};
    use crate::paths::{BACKSLASH, UNIX, WINDOWS};

    #[test]
    fn unescape_escaped_spaces_removes_only_space_escapes() {
        let mut buf = b"foo\\ bar\\tbaz\\ \0".to_vec();
        let len = buf.len() - 1;
        let new_len = unescape_escaped_spaces(&mut buf, len);
        assert_eq!(&buf[..new_len], b"foo bar\\tbaz ");
        assert_eq!(buf[new_len], 0);
    }

    #[test]
    fn dotted_and_direct_path_classification() {
        assert!(is_dotted_path(b".", UNIX));
        assert!(is_dotted_path(b"..", UNIX));
        assert!(is_dotted_path(b"./a", UNIX));
        assert!(is_dotted_path(b"../a", UNIX));
        assert!(!is_dotted_path(b".hidden", UNIX));
        assert!(!is_dotted_path(b"..hidden", UNIX));
        assert!(is_dotted_path(b"..\\a", BACKSLASH));

        assert!(is_direct_path(b"/abs", true, UNIX));
        assert!(is_direct_path(b"./rel", false, UNIX));
        assert!(!is_direct_path(b"rel/file", false, UNIX));
        assert!(is_direct_path(b"C:foo", false, WINDOWS | BACKSLASH));
        assert!(is_direct_path(b"\\root", false, WINDOWS | BACKSLASH));
    }
}
