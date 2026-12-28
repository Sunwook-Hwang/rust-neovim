//! Cached home directory discovery and abbreviation.
use super::{
    access::getenv_bytes,
    expand::{clear_homedir, expand_env_owned, set_homedir, with_homedir},
};
use crate::paths::is_pathsep;
use core::ffi::CStr;
use std::ffi::CString;

const MAXPATHL: usize = 4096;
const IOSIZE: usize = 1025;
const LOGLVL_ERR: i32 = 4;

use crate::runtime_rs::uv::os;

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
    // The `~` never makes a name longer: the home directory has a byte or more.
    let room = name.map_or(1, |name| name.to_bytes().len() + 2);
    let mut shown = vec![0; room.min(capacity)];
    let length = write_shown_name(buffer, name, &mut shown);
    shown.truncate(length);
    shown
}

/// Writes the name `name` of `buffer` as it is shown to `out`, as much as fits with a NUL: the tail
/// alone for a help buffer, else with the home directory as `~`. Returns its length.
pub fn write_shown_name(
    buffer: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    name: Option<&CStr>,
    out: &mut [u8],
) -> usize {
    let name = name.unwrap_or_default().to_bytes();
    if buf_is_help(buffer) {
        reovim_base::text::strlcpy_bytes(out, crate::paths::native::path_tail_slice(name));
        out.iter().position(|&b| b == 0).unwrap_or(0)
    } else {
        home_replace_into(name, out, true)
    }
}

/// The value of $HOME, or of $USERPROFILE on Windows, when it has one.
fn home_variable() -> Option<Vec<u8>> {
    let home = getenv_bytes(c"HOME");
    #[cfg(windows)]
    let home = home.or_else(|| getenv_bytes(c"USERPROFILE"));
    home
}

/// The full name of a $HOME that starts with `~`, without a separator at its end.
fn full_home(home: Vec<u8>) -> Vec<u8> {
    let name = expand_env_owned(&CString::new(home).unwrap_or_default());
    let dotted = name
        .split(|&b| is_pathsep(i32::from(b)))
        .skip(1)
        .any(|part| part == b"." || part == b"..");
    let name = CString::new(name).unwrap_or_default();
    let mut full = crate::paths::native::full_name_text(&name, dotted).into_bytes();
    if full.last().is_some_and(|&b| is_pathsep(i32::from(b))) {
        full.pop();
    }
    full
}

/// Copies `src` to `dst` with the home directory as `~`, for one name (`one`) or each name of a
/// list; returns the length without the NUL.
pub fn home_replace_into(src: &[u8], dst: &mut [u8], one: bool) -> usize {
    let mut home = home_variable();
    if home.as_ref().is_some_and(|home| home[0] == b'~') {
        home = home.map(full_home);
    }
    with_homedir(|cached| {
        home_replace_bytes(
            src,
            &[cached, home.as_deref().unwrap_or_default()],
            one,
            dst,
            |b| is_pathsep(i32::from(b)),
            crate::paths::native::same_name_part,
        )
    })
}

/// `name` with the home directory as `~`.
pub fn home_replaced(name: &[u8]) -> Vec<u8> {
    let mut short = vec![0; name.len() + 3];
    let length = home_replace_into(name, &mut short, true);
    short.truncate(length);
    short
}

fn buf_is_help(buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>) -> bool {
    buf.is_some_and(|b| b.read(reovim_base::typed_refs::buf::HELP))
}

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
