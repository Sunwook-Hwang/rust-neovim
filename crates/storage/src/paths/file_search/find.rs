//! Iterate the editor's path option across successive file or directory lookups.
use super::{
    Context, StateCfg,
    state::{reovim_file_search_cleanup, split_stopdir_in_place},
};
use crate::paths::{Alpha, WINDOWS, is_abs_name_bytes, separator, tail_bytes, with_url_bytes};
use crate::upcalls::{
    reovim_upcall_l3_os_isdir as os_isdir, reovim_upcall_l3_os_path_exists as os_path_exists,
};
use core::{
    ffi::CStr,
    ptr, slice,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
};
use reovim_base::allocation::{reovim_xfree, reovim_xmemdupz};
use reovim_base::option_text::StringOption;
use reovim_base::text::{
    copy_option_part_bytes, length, skip_to_option_part_offset, strlcpy_bytes,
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
pub struct FindCfg {
    pub state: *const StateCfg,
    pub options: *const core::ffi::c_void,
    pub namebuf: *mut u8,
    pub alpha: Alpha,
    pub path: &'static StringOption,
    pub cdpath: &'static StringOption,
    pub local: unsafe extern "C" fn() -> *mut u8,
    pub suffixes: unsafe extern "C" fn() -> *mut u8,
    pub expand: unsafe extern "C-unwind" fn(*mut u8, *mut u8, i32, bool, bool, *mut u8) -> usize,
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
        let input = CStr::from_bytes_until_nul(&self.option[self.offset..])
            .expect("Pending option is always NUL-terminated")
            .to_bytes();
        let (_, consumed) = copy_option_part_bytes(input, b" ,", &mut entry);
        let skip = skip_to_option_part_offset(&input[consumed..]);
        self.offset += consumed + skip;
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
    // SAFETY: Caller passes valid pointers (`input[..size]`, `option`, `related`, `suffixes`, `file`, `ctx`) and live `FindCfg`.
    unsafe {
        let state = &*h.state;
        let cap = state.maxpath;
        let buf = h.namebuf;
        if !related.is_null() && with_url_bytes(CStr::from_ptr(related.cast()).to_bytes()) != 0 {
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
        let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
        let dotted = is_dotted_path(name_bytes, platform);
        let direct = is_direct_path(
            name_bytes,
            is_abs_name_bytes(name_bytes, platform),
            platform,
        );
        let mut result = ptr::null_mut();
        if direct {
            if first == 1 {
                let size = FILE_LEN.load(Relaxed).min(name_bytes.len());
                if with_url_bytes(name_bytes) != 0 {
                    return reovim_xmemdupz(name.cast(), size).cast();
                }
                let related_bytes = if related.is_null() {
                    &[][..]
                } else {
                    CStr::from_ptr(related.cast()).to_bytes()
                };
                let use_related = dotted
                    && flags & 16 != 0
                    && !related.is_null()
                    && related_bytes.len() + size < cap;
                let buf_slice = slice::from_raw_parts_mut(buf, cap);
                let suffix_bytes = CStr::from_ptr(suffixes.cast()).to_bytes();
                for relative in [true, false] {
                    if relative && !use_related {
                        continue;
                    }
                    let prefix = if relative {
                        related_bytes.len()
                            - tail_bytes(related_bytes, platform, |b| b.is_ascii_alphabetic()).len()
                    } else {
                        0
                    };
                    if prefix > 0 {
                        buf_slice[..prefix].copy_from_slice(&related_bytes[..prefix]);
                    }
                    strlcpy_bytes(&mut buf_slice[prefix..], name_bytes);
                    let base = prefix + size;
                    let mut written = base;
                    let mut suf_off = 0usize;
                    loop {
                        if CStr::from_bytes_until_nul(buf_slice).is_ok_and(|path| {
                            os_path_exists(path) && (what == 2 || (what == 1) == os_isdir(path))
                        }) {
                            return reovim_xmemdupz(buf.cast(), written).cast();
                        }
                        if suf_off >= suffix_bytes.len() {
                            break;
                        }
                        let (part_len, consumed) = copy_option_part_bytes(
                            &suffix_bytes[suf_off..],
                            b",",
                            &mut buf_slice[base..],
                        );
                        let skip = skip_to_option_part_offset(&suffix_bytes[suf_off + consumed..]);
                        suf_off += consumed + skip;
                        written = base + part_len;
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
    // SAFETY: Caller passes valid pointers (`p[..size]`, `related`, `file`, `ctx`) and live `FindCfg`.
    unsafe {
        let local = (h.local)();
        let path = h.path.read();
        let option = if *local == 0 {
            path.as_ptr().cast_mut().cast()
        } else {
            local
        };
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
    // SAFETY: Caller passes valid pointers (`p[..size]`, `related`, `file`, `ctx`) and live `FindCfg`.
    unsafe {
        reovim_file_search_option(
            p,
            size,
            flags,
            1,
            h.cdpath.read().as_ptr().cast_mut().cast(),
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
