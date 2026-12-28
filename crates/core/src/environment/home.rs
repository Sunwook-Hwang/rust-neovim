//! Cached home directory discovery and abbreviation.
use super::{
    access::getenv_bytes,
    expand::{clear_homedir, homedir_ptr, set_homedir},
};
use crate::allocation::{xfree, xmalloc};
use crate::paths::{is_pathsep, path_tail};
use crate::text::{length, reovim_text_strlcpy};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

const MAXPATHL: usize = 4096;
const IOSIZE: usize = 1025;
const LOGLVL_ERR: i32 = 4;

use crate::runtime_rs::uv::os;

use crate::upcalls_l4_eval::reovim_upcall_l4e_x_modify_fname as modify_fname;

fn os_uv_homedir() -> Option<Vec<u8>> {
    match os::homedir() {
        Ok(dir) if dir.len() < MAXPATHL => Some(dir),
        Ok(_) => None,
        Err(err) => {
            crate::logging::log_line(
                LOGLVL_ERR,
                c"os_uv_homedir",
                line!(),
                true,
                format_args!("uv_os_homedir() failed {}: {}", err.0, err.message(),),
            );
            None
        }
    }
}

#[cfg(windows)]
fn windows_home(home: Option<Vec<u8>>) -> Vec<u8> {
    let mut resolved = home.or_else(|| {
        let drive = getenv_bytes(c"HOMEDRIVE")?;
        let path = getenv_bytes(c"HOMEPATH").unwrap_or_else(|| b"\\".to_vec());
        if drive.len() + path.len() < MAXPATHL {
            let mut combined = Vec::with_capacity(drive.len() + path.len());
            combined.extend_from_slice(&drive);
            combined.extend_from_slice(&path);
            if !combined.is_empty() {
                return Some(combined);
            }
        }
        None
    });
    if resolved.is_none() {
        resolved = os_uv_homedir();
    }
    if let Some(bytes) = resolved.as_ref()
        && bytes.first() == Some(&b'%')
        && let Some(rel_end) = bytes[1..].iter().position(|&b| b == b'%')
    {
        let var_name = &bytes[1..1 + rel_end];
        let rest = &bytes[2 + rel_end..];
        resolved = std::ffi::CString::new(var_name)
            .ok()
            .and_then(|c| getenv_bytes(&c))
            .filter(|exp| !exp.is_empty() && exp.len() + rest.len() + 1 < MAXPATHL)
            .map(|mut exp| {
                exp.extend_from_slice(rest);
                exp
            });
    }
    match resolved {
        Some(bytes) if !bytes.is_empty() => bytes,
        _ => b"C:/".to_vec(),
    }
}

/// Pure Safe Rust home-directory prefix abbreviation into a NUL-terminated destination buffer.
fn home_replace_bytes(
    src: &[u8],
    homes: &[&[u8]],
    one: bool,
    dst: &mut [u8],
    is_sep: impl Fn(u8) -> bool,
    eq_prefix: impl Fn(&[u8], &[u8]) -> bool,
) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let mut pos = if one {
        0
    } else {
        src.iter()
            .position(|&b| !matches!(b, b' ' | b'\t'))
            .unwrap_or(src.len())
    };
    let mut written = 0usize;
    let limit = dst.len() - 1;
    while pos < src.len() && written < limit {
        for &home in homes {
            if home.is_empty() || src.len() - pos < home.len() {
                continue;
            }
            if !eq_prefix(&src[pos..pos + home.len()], home) {
                continue;
            }
            let end = src.get(pos + home.len()).copied().unwrap_or(0);
            if end == 0 || is_sep(end) || (!one && matches!(end, b' ' | b',')) {
                pos += home.len();
                dst[written] = b'~';
                written += 1;
                break;
            }
        }
        while pos < src.len() && (one || !matches!(src[pos], b' ' | b',')) && written < limit {
            dst[written] = src[pos];
            pos += 1;
            written += 1;
        }
        while pos < src.len() && matches!(src[pos], b' ' | b',') && written < limit {
            dst[written] = src[pos];
            pos += 1;
            written += 1;
        }
    }
    dst[written] = 0;
    written
}

pub(crate) fn reovim_init_homedir() {
    clear_homedir();
    let env = getenv_bytes(c"HOME");
    #[cfg(windows)]
    let home = Some(windows_home(env));
    #[cfg(unix)]
    let home = {
        use std::os::unix::ffi::OsStrExt;
        let mut candidate = env.or_else(os_uv_homedir);
        if let Some(raw) = candidate.as_deref()
            && let Ok(canon) = std::fs::canonicalize(std::ffi::OsStr::from_bytes(raw))
        {
            let bytes = canon.as_os_str().as_bytes();
            if bytes.len() < IOSIZE {
                candidate = Some(bytes.to_vec());
            }
        }
        if candidate.as_ref().is_none_or(Vec::is_empty)
            && let Ok(cwd) = std::env::current_dir()
        {
            let bytes = cwd.as_os_str().as_bytes();
            if bytes.len() < MAXPATHL {
                candidate = Some(bytes.to_vec());
            }
        }
        candidate
    };
    if let Some(bytes) = home {
        set_homedir(&bytes);
    }
}

/// The name of `buffer` as it is shown: the tail alone for a help buffer, else with the home
/// directory as `~`; empty for no name. Fits in a buffer of `capacity` bytes with its NUL.
pub fn shown_buffer_name(
    buffer: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    name: Option<&CStr>,
    capacity: usize,
) -> Vec<u8> {
    let mut shown = name.map_or(Vec::new(), |name| {
        let name = name.to_bytes();
        if buf_is_help(buffer) {
            return crate::paths::native::path_tail_slice(name).to_vec();
        }
        // The `~` never makes a name longer: the home directory has a byte or more.
        let mut shown = vec![0; (name.len() + 2).min(capacity)];
        let length = home_replace_into(name, &mut shown, true);
        shown.truncate(length);
        shown
    });
    shown.truncate(capacity - 1);
    shown
}

pub unsafe extern "C" fn reovim_home_replace(
    help: bool,
    src: *const u8,
    dst: *mut u8,
    capacity: usize,
    one: bool,
) -> usize {
    // SAFETY: Caller passes valid NUL-terminated `src` (or null) and writable `dst[..capacity]`.
    unsafe {
        if src.is_null() {
            *dst = 0;
            return 0;
        }
        if help {
            return reovim_text_strlcpy(dst, path_tail(src), capacity)
                .min(capacity.wrapping_sub(1));
        }
        home_replace_into(
            CStr::from_ptr(src.cast()).to_bytes(),
            core::slice::from_raw_parts_mut(dst, capacity),
            one,
        )
    }
}

/// Copies `src` to `dst` with the home directory as `~`, for one name (`one`) or each name of a
/// list; returns the length without the NUL.
pub fn home_replace_into(src: &[u8], dst: &mut [u8], one: bool) -> usize {
    // SAFETY: the home directories are C strings that nothing changes during the call.
    unsafe {
        #[cfg(windows)]
        let env_buf = getenv_bytes(c"HOME").or_else(|| getenv_bytes(c"USERPROFILE"));
        #[cfg(not(windows))]
        let env_buf = getenv_bytes(c"HOME");
        let mut modified_alloc: *mut u8 = ptr::null_mut();
        let env_slice_storage: Vec<u8>;
        let env_home: &[u8] = if let Some(mut env) = env_buf {
            if env.first() == Some(&b'~') {
                let mut len = env.len();
                env.push(0);
                let orig_ptr = env.as_mut_ptr();
                let mut modified = orig_ptr;
                let mut buf = ptr::null_mut();
                let mut used = 0;
                modify_fname(
                    c":p".as_ptr().cast_mut().cast(),
                    false,
                    &mut used,
                    &mut modified,
                    &mut buf,
                    &mut len,
                );
                if modified != orig_ptr {
                    modified_alloc = modified;
                }
                if !modified.is_null() {
                    let mut bytes = CStr::from_ptr(modified.cast()).to_bytes().to_vec();
                    if let Some(&last) = bytes.last()
                        && is_pathsep(i32::from(last))
                    {
                        bytes.pop();
                    }
                    env_slice_storage = bytes;
                    &env_slice_storage
                } else {
                    &[]
                }
            } else {
                env_slice_storage = env;
                &env_slice_storage
            }
        } else {
            &[]
        };
        let cached_ptr = homedir_ptr();
        let cached_home: &[u8] = if cached_ptr.is_null() {
            &[]
        } else {
            CStr::from_ptr(cached_ptr.cast()).to_bytes()
        };
        let homes = [cached_home, env_home];
        let written = home_replace_bytes(
            src,
            &homes,
            one,
            dst,
            |b| is_pathsep(i32::from(b)),
            |a, b| {
                // Both `a` and `b` are slices of valid buffers; `fnamencmp` compares `b.len()` bytes.
                let mut a_z = Vec::with_capacity(a.len() + 1);
                a_z.extend_from_slice(a);
                a_z.push(0);
                let mut b_z = Vec::with_capacity(b.len() + 1);
                b_z.extend_from_slice(b);
                b_z.push(0);
                let [a_z, b_z] =
                    [&a_z, &b_z].map(|name| CStr::from_bytes_until_nul(name).unwrap_or_default());
                crate::paths::native::fnamencmp(a_z, b_z, b.len()) == 0
            },
        );
        if !modified_alloc.is_null() {
            xfree(modified_alloc.cast());
        }
        written
    }
}

pub unsafe extern "C" fn reovim_home_replace_save(help: bool, src: *const u8) -> *mut u8 {
    // SAFETY: Caller passes null or a valid NUL-terminated `src`.
    unsafe {
        let size = 3 + if src.is_null() { 0 } else { length(src) };
        let dst = xmalloc(size).cast();
        reovim_home_replace(help, src, dst, size, true);
        dst
    }
}

fn buf_is_help(buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>) -> bool {
    buf.is_some_and(|b| b.read(reovim_base::typed_refs::buf::HELP))
}

pub unsafe extern "C" fn home_replace_c(
    buf: *const c_void,
    src: *const u8,
    dst: *mut u8,
    capacity: usize,
    one: bool,
) -> usize {
    // SAFETY: Caller passes valid C pointers per `home_replace` contract.
    unsafe {
        let help = buf_is_help(reovim_base::typed_refs::LiveBuffer::find(buf.cast_mut()));
        reovim_home_replace(help, src, dst, capacity, one)
    }
}

pub unsafe extern "C" fn home_replace_save_c(buf: *const c_void, src: *const u8) -> *mut u8 {
    // SAFETY: Caller passes valid C pointers per `home_replace_save` contract.
    unsafe {
        let help = buf_is_help(reovim_base::typed_refs::LiveBuffer::find(buf.cast_mut()));
        reovim_home_replace_save(help, src)
    }
}

pub use reovim_home_replace as home_replace;
pub use reovim_home_replace_save as home_replace_save;
pub(crate) use reovim_init_homedir as init_homedir;

#[cfg(test)]
mod tests {
    use super::home_replace_bytes;

    fn run(src: &[u8], homes: &[&[u8]], one: bool, cap: usize) -> Vec<u8> {
        let mut dst = vec![0xAAu8; cap];
        let n = home_replace_bytes(src, homes, one, &mut dst, |b| b == b'/', |a, b| a == b);
        assert_eq!(dst[n], 0);
        dst[..n].to_vec()
    }

    #[test]
    fn home_replace_bytes_abbreviates_single_and_list_paths() {
        let homes = [&b"/Users/alice"[..]];
        assert_eq!(
            run(b"/Users/alice/work/a.rs", &homes, true, 64),
            b"~/work/a.rs"
        );
        assert_eq!(run(b"/Users/alice", &homes, true, 64), b"~");
        // Must not match partial directory names like `/Users/alice2`.
        assert_eq!(
            run(b"/Users/alice2/a.rs", &homes, true, 64),
            b"/Users/alice2/a.rs"
        );
        // List mode (`one = false`) skips leading whitespace and abbreviates comma/space entries.
        assert_eq!(
            run(
                b"  /Users/alice/a,/Users/alice/b /Users/alice",
                &homes,
                false,
                64
            ),
            b"~/a,~/b ~"
        );
        // Respects capacity limit (writes at most `cap - 1` bytes + NUL).
        assert_eq!(run(b"/Users/alice/longpath", &homes, true, 6), b"~/lon");
    }
}
