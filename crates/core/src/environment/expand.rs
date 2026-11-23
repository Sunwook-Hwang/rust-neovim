//! Expand dollar-prefixed variables and home directories in filenames and option lists.
use super::reovim_allocation_host;
use crate::allocation::{reovim_xfree, reovim_xmalloc};
use crate::text::{length, reovim_text_skipwhite};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

#[unsafe(no_mangle)]
pub(super) static mut reovim_env_homedir: *mut u8 = ptr::null_mut();

unsafe extern "C" {
    fn skip_expr(src: *mut *mut u8, evalarg: *mut c_void) -> i32;
    fn vim_isIDc(c: i32) -> bool;
    fn vim_ispathsep(c: i32) -> bool;
    fn after_pathsep(start: *const u8, end: *const u8) -> i32;
    fn vim_strsave_escaped(text: *const u8, escape: *const u8) -> *mut u8;
    #[cfg(unix)]
    fn vim_isfilec(c: i32) -> bool;
}

// A lone tilde borrows the cached home. Lookups and adjusted/escaped copies use the editor allocator.
struct Value {
    text: *mut u8,
    owned: bool,
}
impl Drop for Value {
    fn drop(&mut self) {
        if self.owned {
            unsafe { reovim_xfree(self.text.cast(), &raw const reovim_allocation_host) };
        }
    }
}
impl Value {
    fn allocated(text: *mut u8) -> Self {
        Self { text, owned: true }
    }
}

unsafe fn lookup(src: &[u8], dst: *mut u8, max_name: usize) -> Option<(Value, usize)> {
    unsafe {
        if src[0] == b'$' {
            let brace = cfg!(unix) && src[1] == b'{';
            let enclosed = brace && !vim_isIDc(i32::from(b'{'));
            let start = if enclosed { 2 } else { 1 };
            let len = src[start..]
                .iter()
                .take(max_name)
                .take_while(|&&b| {
                    b != 0
                        && if enclosed {
                            b != b'}'
                        } else {
                            vim_isIDc(i32::from(b))
                        }
                })
                .count();
            ptr::copy_nonoverlapping(src.as_ptr().add(start), dst, len);
            if brace && src[start + len] != b'}' {
                return None;
            }
            *dst.add(len) = 0;
            return Some((
                Value::allocated(super::runtime::reovim_vim_getenv(dst)),
                start + len + usize::from(brace),
            ));
        }
        if matches!(src[1], 0 | b' ' | b',' | b'\t' | b'\n') || vim_ispathsep(i32::from(src[1])) {
            return Some((
                Value {
                    text: reovim_env_homedir,
                    owned: false,
                },
                1,
            ));
        }
        #[cfg(unix)]
        {
            let len = src
                .iter()
                .take(max_name)
                .take_while(|&&b| {
                    b != 0 && vim_isfilec(i32::from(b)) && !vim_ispathsep(i32::from(b))
                })
                .count();
            ptr::copy_nonoverlapping(src.as_ptr(), dst, len);
            *dst.add(len) = 0;
            if len > 0 {
                return Some((
                    Value::allocated(super::users::reovim_os_get_userdir(dst.add(1))),
                    len,
                ));
            }
        }
        None
    }
}

unsafe fn substitute(src: &[u8], dst: *mut u8, room: usize, esc: bool) -> Option<(usize, usize)> {
    unsafe {
        let (mut value, mut consumed) = lookup(src, dst, room - 1)?;
        if value.text.is_null() || *value.text == 0 {
            return None;
        }
        #[cfg(windows)]
        {
            unsafe extern "C" {
                static p_ssl: i32;
                fn forward_slash(path: *mut u8);
            }
            if p_ssl != 0 && !super::strchr(value.text, i32::from(b'\\')).is_null() {
                value = Value::allocated(crate::allocation::reovim_xstrdup(
                    value.text,
                    &raw const reovim_allocation_host,
                ));
                forward_slash(value.text);
            }
        }
        if esc
            && CStr::from_ptr(value.text.cast())
                .to_bytes()
                .iter()
                .any(|&b| b == b' ' || b == b'\t')
        {
            value = Value::allocated(vim_strsave_escaped(value.text, c" \t".as_ptr().cast()));
        }
        let len = length(value.text);
        // The pinned expansion reserves an extra byte beyond the terminating NUL.
        if len + (src.len() - consumed) >= room {
            return None;
        }
        ptr::copy_nonoverlapping(value.text, dst, len + 1);
        if after_pathsep(dst, dst.add(len)) != 0
            && !(cfg!(windows) && *dst.add(len - 1) == b':')
            && vim_ispathsep(i32::from(src[consumed]))
        {
            consumed += 1;
        }
        Some((consumed, len))
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_expand_env_esc(
    source: *const u8,
    dst: *mut u8,
    capacity: i32,
    esc: bool,
    one: bool,
    prefix: *const u8,
) -> usize {
    unsafe {
        let source = CStr::from_ptr(source.cast()).to_bytes_with_nul();
        let prefix = (!prefix.is_null()).then(|| CStr::from_ptr(prefix.cast()).to_bytes());
        let mut pos = reovim_text_skipwhite(source.as_ptr()).offset_from_unsigned(source.as_ptr());
        let mut written = 0;
        let limit = capacity.saturating_sub(1).max(0) as usize;
        let mut at_start = true;
        while source[pos] != 0 && written < limit {
            let src = &source[pos..];
            let out = dst.add(written);
            let room = limit - written;
            if src.starts_with(b"`=") {
                let mut end = src.as_ptr().add(2).cast_mut();
                skip_expr(&mut end, ptr::null_mut());
                let consumed = end.offset_from_unsigned(src.as_ptr()) + usize::from(*end == b'`');
                let copied = consumed.min(room);
                ptr::copy_nonoverlapping(src.as_ptr(), out, copied);
                pos += consumed;
                written += copied;
                continue;
            }
            if (src[0] == b'$' || (src[0] == b'~' && at_start))
                && let Some((consumed, copied)) = substitute(src, out, room, esc)
            {
                pos += consumed;
                written += copied;
                continue;
            }
            at_start = !one && (src[0] == b' ' || src[0] == b',');
            if src[0] == b'\\' && src[1] != 0 {
                *out = b'\\';
                pos += 1;
                written += 1;
            }
            if written < limit {
                *dst.add(written) = source[pos];
                pos += 1;
                written += 1;
                if prefix.is_some_and(|p| source[..pos].ends_with(p)) {
                    at_start = true;
                }
            }
        }
        *dst.add(written) = 0;
        written
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_expand_env(
    src: *const u8,
    dst: *mut u8,
    capacity: i32,
) -> usize {
    unsafe { reovim_expand_env_esc(src, dst, capacity, false, false, ptr::null()) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_expand_env_save_opt(
    src: *const u8,
    one: bool,
    capacity: i32,
) -> *mut u8 {
    unsafe {
        let dst = reovim_xmalloc(capacity as usize, &raw const reovim_allocation_host).cast();
        reovim_expand_env_esc(src, dst, capacity, false, one, ptr::null());
        dst
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_expand_env_save(src: *const u8, capacity: i32) -> *mut u8 {
    unsafe { reovim_expand_env_save_opt(src, false, capacity) }
}
