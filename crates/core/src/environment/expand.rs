//! Expand dollar-prefixed variables and home directories in filenames and option lists.
use crate::allocation::{xfree, xmalloc};
use crate::message::Host as MessageHost;
use crate::paths::{after_pathsep, is_pathsep};
use crate::text::{length, reovim_text_chartab, reovim_text_skipwhite};
use crate::text_unicode::escape_text;
use crate::value::expression::evaluator::reovim_skip_expr;
use core::{ffi::CStr, ptr};

const CT_ID_CHAR: u32 = 0x20;
#[cfg(unix)]
const CT_FNAME_CHAR: u32 = 0x40;

#[allow(non_upper_case_globals)]
pub(super) static mut reovim_env_homedir: *mut u8 = ptr::null_mut();

unsafe extern "C" {
    static reovim_message_core_host: MessageHost;
}

unsafe fn vim_is_id_c(c: i32) -> bool {
    unsafe {
        reovim_text_chartab(
            c,
            (*reovim_message_core_host.text).chartab,
            CT_ID_CHAR,
            false,
        )
    }
}

#[cfg(unix)]
unsafe fn vim_is_file_c(c: i32) -> bool {
    unsafe {
        reovim_text_chartab(
            c,
            (*reovim_message_core_host.text).chartab,
            CT_FNAME_CHAR,
            true,
        )
    }
}

// A lone tilde borrows the cached home. Lookups and adjusted/escaped copies use the editor allocator.
struct Value {
    text: *mut u8,
    owned: bool,
}
impl Drop for Value {
    fn drop(&mut self) {
        if self.owned {
            unsafe { xfree(self.text.cast()) };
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
        if matches!(src[1], 0 | b' ' | b',' | b'\t' | b'\n') || is_pathsep(i32::from(src[1])) {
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
                    b != 0 && vim_is_file_c(i32::from(b)) && !is_pathsep(i32::from(b))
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
                static mut p_ssl: i32;
            }
            if p_ssl != 0 && !super::strchr(value.text, i32::from(b'\\')).is_null() {
                value = Value::allocated(crate::allocation::xstrdup(value.text));
                crate::fileio::reovim_fileio_forward_slash(value.text);
            }
        }
        if esc
            && CStr::from_ptr(value.text.cast())
                .to_bytes()
                .iter()
                .any(|&b| b == b' ' || b == b'\t')
        {
            value = Value::allocated(escape_text(
                value.text,
                c" \t".as_ptr().cast(),
                b'\\' as _,
                false,
            ));
        }
        let len = length(value.text);
        // The pinned expansion reserves an extra byte beyond the terminating NUL.
        if len + (src.len() - consumed) >= room {
            return None;
        }
        ptr::copy_nonoverlapping(value.text, dst, len + 1);
        if after_pathsep(dst, dst.add(len))
            && !(cfg!(windows) && *dst.add(len - 1) == b':')
            && is_pathsep(i32::from(src[consumed]))
        {
            consumed += 1;
        }
        Some((consumed, len))
    }
}

#[unsafe(export_name = "expand_env_esc")]
pub(crate) unsafe extern "C" fn reovim_expand_env_esc(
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
                reovim_skip_expr(
                    reovim_message_core_host.evaluator,
                    &mut end,
                    ptr::null_mut(),
                );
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

#[unsafe(export_name = "expand_env")]
pub(crate) unsafe extern "C" fn reovim_expand_env(
    src: *const u8,
    dst: *mut u8,
    capacity: i32,
) -> usize {
    unsafe { reovim_expand_env_esc(src, dst, capacity, false, false, ptr::null()) }
}

unsafe fn reovim_expand_env_save_opt(src: *const u8, one: bool, capacity: i32) -> *mut u8 {
    unsafe {
        let dst = xmalloc(capacity as usize).cast();
        reovim_expand_env_esc(src, dst, capacity, false, one, ptr::null());
        dst
    }
}

pub(super) unsafe fn reovim_expand_env_save(src: *const u8, capacity: i32) -> *mut u8 {
    unsafe { reovim_expand_env_save_opt(src, false, capacity) }
}

const MAXPATHL: i32 = 4096;

#[unsafe(export_name = "expand_env_save_opt")]
pub unsafe extern "C" fn expand_env_save_opt_c(src: *const u8, one: bool) -> *mut u8 {
    unsafe { reovim_expand_env_save_opt(src, one, MAXPATHL) }
}

#[unsafe(export_name = "expand_env_save")]
pub unsafe extern "C" fn expand_env_save_c(src: *const u8) -> *mut u8 {
    unsafe { reovim_expand_env_save(src, MAXPATHL) }
}

pub(crate) unsafe fn expand_env(src: *const u8, dst: *mut u8, capacity: i32) -> usize {
    unsafe { reovim_expand_env(src, dst, capacity) }
}

pub(crate) unsafe fn expand_env_save(src: *const u8) -> *mut u8 {
    unsafe { reovim_expand_env_save(src, MAXPATHL) }
}
