//! Expand dollar-prefixed variables and home directories in filenames and option lists.
use crate::allocation::{xfree, xmemdupz};
use crate::paths::is_pathsep;
use crate::text::reovim_text_chartab;
use core::{cell::RefCell, ffi::CStr, ptr};

const CT_ID_CHAR: u32 = 0x20;
#[cfg(unix)]
const CT_FNAME_CHAR: u32 = 0x40;

/// Safe Rust cached home directory replacing raw `reovim_env_homedir: SyncCell<*mut u8>`.
/// Stored as a NUL-terminated boxed slice so its pointer address remains stable while cached.
#[derive(Debug, Default)]
struct HomeDirCache {
    path: Option<Box<[u8]>>,
}

impl HomeDirCache {
    fn set(&mut self, bytes: &[u8]) {
        let mut buf = Vec::with_capacity(bytes.len() + 1);
        buf.extend_from_slice(bytes);
        buf.push(0);
        self.path = Some(buf.into_boxed_slice());
    }

    fn clear(&mut self) {
        self.path = None;
    }

    fn as_ptr(&self) -> *mut u8 {
        self.path
            .as_deref()
            .map_or(ptr::null_mut(), |b| b.as_ptr().cast_mut())
    }

    fn bytes(&self) -> Option<Vec<u8>> {
        self.path
            .as_deref()
            .map(|b| b[..b.len().saturating_sub(1)].to_vec())
    }
}

thread_local! {
    static HOMEDIR_CACHE: RefCell<HomeDirCache> = RefCell::new(HomeDirCache::default());
}

pub(super) fn set_homedir(bytes: &[u8]) {
    HOMEDIR_CACHE.with(|cell| cell.borrow_mut().set(bytes));
}

pub(super) fn clear_homedir() {
    HOMEDIR_CACHE.with(|cell| cell.borrow_mut().clear());
}

pub(super) fn homedir_ptr() -> *mut u8 {
    HOMEDIR_CACHE.with(|cell| cell.borrow().as_ptr())
}

pub(super) fn homedir_bytes() -> Option<Vec<u8>> {
    HOMEDIR_CACHE.with(|cell| cell.borrow().bytes())
}

fn vim_is_id_c(c: i32) -> bool {
    // SAFETY: Queries static `g_chartab` table on the main thread.
    unsafe {
        reovim_text_chartab(
            c,
            crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab(),
            CT_ID_CHAR,
            false,
        )
    }
}

#[cfg(unix)]
fn vim_is_file_c(c: i32) -> bool {
    // SAFETY: Queries static `g_chartab` table on the main thread.
    unsafe {
        reovim_text_chartab(
            c,
            crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab(),
            CT_FNAME_CHAR,
            true,
        )
    }
}

/// Pure Safe Rust backslash-escaper for spaces and tabs in expanded env values.
fn escape_spaces_tabs(bytes: &[u8]) -> Vec<u8> {
    let extra = bytes.iter().filter(|&&b| b == b' ' || b == b'\t').count();
    let mut out = Vec::with_capacity(bytes.len() + extra);
    for &b in bytes {
        if b == b' ' || b == b'\t' {
            out.push(b'\\');
        }
        out.push(b);
    }
    out
}

fn lookup(src: &[u8], dst: &mut [u8]) -> Option<(Vec<u8>, usize)> {
    let max_name = dst.len().checked_sub(1)?;
    if src[0] == b'$' {
        let brace = cfg!(unix) && src[1] == b'{';
        let enclosed = brace && !vim_is_id_c(i32::from(b'{'));
        let start = if enclosed { 2 } else { 1 };
        let len = src[start..]
            .iter()
            .take(max_name)
            .take_while(|&&b| {
                b != 0
                    && if enclosed {
                        b != b'}'
                    } else {
                        vim_is_id_c(i32::from(b))
                    }
            })
            .count();
        dst[..len].copy_from_slice(&src[start..start + len]);
        if brace && src[start + len] != b'}' {
            return None;
        }
        dst[len] = 0;
        // SAFETY: `dst[..=len]` is NUL-terminated; returned pointer (if non-null) is owned and freed below.
        let bytes = unsafe {
            let raw = super::runtime::reovim_vim_getenv(dst.as_ptr());
            if raw.is_null() {
                return None;
            }
            let bytes = CStr::from_ptr(raw.cast()).to_bytes().to_vec();
            xfree(raw.cast());
            bytes
        };
        return Some((bytes, start + len + usize::from(brace)));
    }
    if matches!(src[1], 0 | b' ' | b',' | b'\t' | b'\n') || is_pathsep(i32::from(src[1])) {
        return homedir_bytes().map(|bytes| (bytes, 1));
    }
    #[cfg(unix)]
    {
        let len = src
            .iter()
            .take(max_name)
            .take_while(|&&b| b != 0 && vim_is_file_c(i32::from(b)) && !is_pathsep(i32::from(b)))
            .count();
        dst[..len].copy_from_slice(&src[..len]);
        dst[len] = 0;
        if len > 0 {
            // SAFETY: `dst[1..=len]` is NUL-terminated; returned pointer (if non-null) is owned and freed below.
            let bytes = unsafe {
                let raw = super::users::reovim_os_get_userdir(dst.as_ptr().add(1));
                if raw.is_null() {
                    return None;
                }
                let bytes = CStr::from_ptr(raw.cast()).to_bytes().to_vec();
                xfree(raw.cast());
                bytes
            };
            return Some((bytes, len));
        }
    }
    None
}

fn substitute(src: &[u8], dst: &mut [u8], esc: bool) -> Option<(usize, usize)> {
    let room = dst.len();
    let (mut value, mut consumed) = lookup(src, dst)?;
    if value.is_empty() {
        return None;
    }
    #[cfg(windows)]
    // SAFETY: Reads main-thread `'shellslash'` global flag.
    if unsafe { *crate::autocmd::retired::p_ssl.get() != 0 } {
        for b in &mut value {
            if *b == b'\\' {
                *b = b'/';
            }
        }
    }
    if esc && value.iter().any(|&b| b == b' ' || b == b'\t') {
        value = escape_spaces_tabs(&value);
    }
    let len = value.len();
    // The pinned expansion reserves an extra byte beyond the terminating NUL.
    if len + (src.len() - consumed) >= room {
        return None;
    }
    dst[..len].copy_from_slice(&value);
    dst[len] = 0;
    let trailing_sep = len > 0 && is_pathsep(i32::from(dst[len - 1] as std::ffi::c_char));
    if trailing_sep
        && !(cfg!(windows) && dst[len - 1] == b':')
        && is_pathsep(i32::from(src[consumed]))
    {
        consumed += 1;
    }
    Some((consumed, len))
}

/// Safe Rust expansion kernel writing into `dst` (up to `dst.len() - 1` bytes + NUL).
fn expand_env_into(
    source_with_nul: &[u8],
    dst: &mut [u8],
    esc: bool,
    one: bool,
    prefix: Option<&[u8]>,
) -> usize {
    let limit = dst.len().saturating_sub(1);
    let mut pos = source_with_nul
        .iter()
        .position(|&b| b != b' ' && b != b'\t')
        .unwrap_or(source_with_nul.len().saturating_sub(1));
    let mut written = 0;
    let mut at_start = true;
    while pos < source_with_nul.len() && source_with_nul[pos] != 0 && written < limit {
        let src = &source_with_nul[pos..];
        let room = limit - written;
        if src.starts_with(b"`=") {
            // SAFETY: `src` is NUL-terminated and starts with `` `= ``; `e_skip_expr` advances within `src`.
            let consumed = unsafe {
                let mut end = src.as_ptr().add(2).cast_mut();
                crate::upcalls_l4_eval::reovim_upcall_l4e_e_skip_expr(&mut end, ptr::null_mut());
                end.offset_from_unsigned(src.as_ptr()) + usize::from(*end == b'`')
            };
            let copied = consumed.min(room);
            dst[written..written + copied].copy_from_slice(&src[..copied]);
            pos += consumed;
            written += copied;
            continue;
        }
        if (src[0] == b'$' || (src[0] == b'~' && at_start))
            && let Some((consumed, copied)) =
                substitute(src, &mut dst[written..written + room], esc)
        {
            pos += consumed;
            written += copied;
            continue;
        }
        at_start = !one && (src[0] == b' ' || src[0] == b',');
        if src[0] == b'\\' && src.get(1).copied().unwrap_or(0) != 0 {
            dst[written] = b'\\';
            pos += 1;
            written += 1;
        }
        if written < limit {
            dst[written] = source_with_nul[pos];
            pos += 1;
            written += 1;
            if prefix.is_some_and(|p| source_with_nul[..pos].ends_with(p)) {
                at_start = true;
            }
        }
    }
    if !dst.is_empty() {
        dst[written] = 0;
    }
    written
}

pub(super) fn expand_env_bytes(src: &CStr, one: bool, capacity: usize) -> Vec<u8> {
    let mut buf = vec![0u8; capacity.max(1)];
    let written = expand_env_into(src.to_bytes_with_nul(), &mut buf, false, one, None);
    buf.truncate(written);
    buf
}

pub unsafe extern "C" fn reovim_expand_env_esc(
    source: *const u8,
    dst: *mut u8,
    capacity: i32,
    esc: bool,
    one: bool,
    prefix: *const u8,
) -> usize {
    if source.is_null() || dst.is_null() || capacity <= 0 {
        return 0;
    }
    let cap = capacity as usize;
    // SAFETY: Caller passes valid NUL-terminated `source`, optional `prefix`, and `cap` writable bytes at `dst`.
    let (source_bytes, prefix_bytes, out_slice) = unsafe {
        (
            CStr::from_ptr(source.cast()).to_bytes_with_nul(),
            (!prefix.is_null()).then(|| CStr::from_ptr(prefix.cast()).to_bytes()),
            core::slice::from_raw_parts_mut(dst, cap),
        )
    };
    expand_env_into(source_bytes, out_slice, esc, one, prefix_bytes)
}

pub unsafe fn reovim_expand_env(src: *const u8, dst: *mut u8, capacity: i32) -> usize {
    // SAFETY: Delegates to `reovim_expand_env_esc` with caller's pointer contract.
    unsafe { reovim_expand_env_esc(src, dst, capacity, false, false, ptr::null()) }
}

fn reovim_expand_env_save_opt(src: &CStr, one: bool, capacity: i32) -> *mut u8 {
    let bytes = expand_env_bytes(src, one, capacity.max(1) as usize);
    // SAFETY: `bytes` is a valid Rust slice; `xmemdupz` allocates a NUL-terminated copy.
    unsafe { xmemdupz(bytes.as_ptr().cast(), bytes.len()).cast() }
}

pub(super) fn reovim_expand_env_save(src: &CStr, capacity: i32) -> *mut u8 {
    reovim_expand_env_save_opt(src, false, capacity)
}

const MAXPATHL: i32 = 4096;

pub unsafe extern "C" fn expand_env_save_opt_c(src: *const u8, one: bool) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated `src` C string.
    let src_cstr = unsafe { CStr::from_ptr(src.cast()) };
    reovim_expand_env_save_opt(src_cstr, one, MAXPATHL)
}

pub unsafe extern "C" fn expand_env_save_c(src: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated `src` C string.
    let src_cstr = unsafe { CStr::from_ptr(src.cast()) };
    reovim_expand_env_save(src_cstr, MAXPATHL)
}

/// Writes `src` with `~` and environment variables expanded to `dst`, cut to its size and
/// NUL-terminated. A variable whose value does not fit stays as it is written.
pub fn expand_env_to(src: &CStr, dst: &mut [u8]) -> usize {
    expand_env_into(src.to_bytes_with_nul(), dst, false, false, None)
}

/// `src` with `~` and environment variables expanded, up to the longest path name.
pub fn expand_env_owned(src: &CStr) -> Vec<u8> {
    expand_env_bytes(src, false, MAXPATHL as usize)
}

/// Like [`expand_env_owned`] for text that is one file name: a `~` after a space is kept.
pub fn expand_env_file_name(src: &CStr) -> Vec<u8> {
    expand_env_bytes(src, true, MAXPATHL as usize)
}

pub use self::reovim_expand_env as expand_env;

pub unsafe fn expand_env_save(src: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated `src` C string.
    let src_cstr = unsafe { CStr::from_ptr(src.cast()) };
    reovim_expand_env_save(src_cstr, MAXPATHL)
}

#[cfg(test)]
mod tests {
    use super::{HomeDirCache, escape_spaces_tabs};

    #[test]
    fn escape_spaces_tabs_escapes_only_whitespace() {
        assert_eq!(
            escape_spaces_tabs(b"/Users/my dir/a\tb"),
            b"/Users/my\\ dir/a\\\tb"
        );
        assert_eq!(escape_spaces_tabs(b"/plain/path"), b"/plain/path");
    }

    #[test]
    fn home_dir_cache_stores_nul_terminated_path_and_clears() {
        let mut cache = HomeDirCache::default();
        assert!(cache.as_ptr().is_null());

        cache.set(b"/Users/example");
        assert!(!cache.as_ptr().is_null());
        assert_eq!(cache.path.as_deref(), Some(b"/Users/example\0".as_slice()));

        cache.set(b"/home/other");
        assert_eq!(cache.path.as_deref(), Some(b"/home/other\0".as_slice()));

        cache.clear();
        assert!(cache.as_ptr().is_null());
    }
}
