//! Executable search, node kinds, and directory-change notifications.
use super::{fileinfo, reovim_fs_modes};
use crate::environment::access::getenv_bytes;
#[cfg(windows)]
use crate::text_unicode::utf_casecmp;
use core::ffi::CStr;
use std::ffi::CString;

const S_IFREG: u64 = 0o100000;
#[cfg(unix)]
const S_IFBLK: u64 = 0o060000;
#[cfg(unix)]
const X_OK: i32 = 1;
#[cfg(windows)]
const OPEN_FLAGS: i32 = 0; // O_RDONLY
#[cfg(windows)]
const UV_TTY: i32 = 14;
#[cfg(windows)]
const UV_FILE: i32 = 17;
#[cfg(windows)]
const LOGLVL_ERR: i32 = 4;
#[cfg(windows)]
const MAXPATHL: usize = 4096;
#[cfg(windows)]
const ENV_SEP: u8 = b';';
#[cfg(not(windows))]
const ENV_SEP: u8 = b':';
#[cfg(windows)]
use crate::runtime_rs::uv::legacy;
use crate::runtime_rs::uv::{error::UvResult, os};

fn tail_dir_offset(
    path: &[u8],
    is_sep: impl Fn(u8) -> bool,
    char_len: impl Fn(&[u8]) -> usize,
) -> usize {
    let mut end = 0usize;
    let mut sep_start = None;
    let mut idx = 0usize;
    while idx < path.len() {
        if is_sep(path[idx]) {
            sep_start.get_or_insert(idx);
        } else if let Some(start) = sep_start.take() {
            end = start;
        }
        idx += char_len(&path[idx..]).max(1);
    }
    end
}

fn format_chdir_verbose(path: &[u8]) -> Vec<u8> {
    [b"chdir(", path, b")"].concat()
}

/// What a path names, as far as writing to it goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeType {
    /// A file, a directory or nothing.
    Normal,
    /// A device, a socket or a pipe that takes text.
    Writable,
    /// Something that takes no text, such as a block device.
    Other,
}

#[cfg(unix)]
fn classify_unix_nodetype(mode: u64, type_mask: u64, dir_mode: u64) -> NodeType {
    let kind = mode & type_mask;
    if kind == S_IFREG || kind == dir_mode {
        NodeType::Normal
    } else if kind == S_IFBLK {
        NodeType::Other
    } else {
        NodeType::Writable
    }
}

/// The absolute name of the file `name`.
fn absolute_name(name: &CStr) -> CString {
    use crate::paths::{HOST_PATH_FLAGS, is_absolute_bytes, resolve::save_full_name_bytes};
    if is_absolute_bytes(name.to_bytes(), HOST_PATH_FLAGS) {
        return name.to_owned();
    }
    CString::from_vec_with_nul(save_full_name_bytes(name, true, HOST_PATH_FLAGS))
        .expect("a full name ends at its only NUL")
}

fn has_dir_component(path: &CStr) -> bool {
    let bytes = path.to_bytes();
    let arabic = crate::value::mbyte::arabic_shaping();
    tail_dir_offset(bytes, crate::paths::native::is_separator, |tail| {
        crate::grapheme::cluster_len_slice::<false>(tail, arabic, |c1, c2, st| {
            reovim_base::utf8proc::grapheme_break_stateful(c1, c2, Some(st))
        })
    }) != 0
}

/// Makes `path` the current directory and tells the user interfaces; the user hears of it from
/// `verbosity` 5 on.
pub(crate) fn reovim_os_chdir(path: &CStr, verbosity: i64) -> UvResult<()> {
    if verbosity >= 5 {
        crate::message::verbose_message(&format_chdir_verbose(path.to_bytes()));
    }
    os::chdir(path)?;
    crate::upcalls_l6_ui::reovim_upcall_l6u_c_chdir(path);
    Ok(())
}

/// Makes `path` the current directory, with the verbosity the user asked for.
pub fn os_chdir(path: &CStr) -> UvResult<()> {
    reovim_os_chdir(path, reovim_base::option_values::VERBOSE.get())
}

/// What `name` is for a command that writes to it; a file that does not exist is a normal one.
pub fn os_nodetype(name: &CStr) -> NodeType {
    #[cfg(unix)]
    {
        fileinfo(name).map_or(NodeType::Normal, |stat| {
            classify_unix_nodetype(
                stat.mode,
                reovim_fs_modes.type_mask,
                reovim_fs_modes.directory,
            )
        })
    }
    #[cfg(windows)]
    {
        if name.to_bytes().starts_with(br"\\.\") {
            return NodeType::Writable;
        }
        let fd = super::descriptors::open_path(name, OPEN_FLAGS, 0);
        if fd < 0 {
            return NodeType::Normal;
        }
        let kind = legacy::guess_handle(fd);
        let closed = super::descriptors::reovim_os_close(fd);
        if closed < 0 {
            crate::logging::log_line(
                LOGLVL_ERR,
                c"os_nodetype",
                line!(),
                true,
                format_args!("close({fd}) failed. name='{}'", name.to_string_lossy()),
            );
        }
        match kind {
            UV_TTY => NodeType::Writable,
            UV_FILE => NodeType::Normal,
            _ => NodeType::Other,
        }
    }
}

fn is_executable(name: &CStr) -> bool {
    let regular =
        fileinfo(name).is_some_and(|stat| stat.mode & reovim_fs_modes.type_mask == S_IFREG);
    #[cfg(unix)]
    let ok = regular && crate::runtime_rs::uv::fs::access(name, X_OK).is_ok();
    #[cfg(not(unix))]
    let ok = regular;
    ok
}

#[cfg(windows)]
fn shell_contains(token: &[u8]) -> bool {
    let shell = reovim_base::option_values::SHELL.read();
    let bytes = shell.to_bytes();
    let tail = &bytes[reovim_base::paths::tail_start_offset(
        bytes,
        reovim_base::paths::HOST_PATH_FLAGS,
        |b| b.is_ascii_alphabetic(),
    )..];
    tail.windows(token.len()).any(|s| s == token)
}

/// `found` for the program `name`, or for the one $PATHEXT makes of it.
#[cfg(windows)]
fn with_executable<T>(name: &CStr, found: impl Fn(&CStr) -> T) -> Option<T> {
    let unix_shell =
        !shell_contains(b"powershell") && !shell_contains(b"pwsh") && shell_contains(b"sh");
    let bytes = name.to_bytes();
    let suffix = bytes.iter().rposition(|&b| b == b'.').map(|i| &bytes[i..]);
    let mut scratch = vec![0u8; MAXPATHL];
    let used = bytes.len().min(MAXPATHL - 1);
    scratch[..used].copy_from_slice(&bytes[..used]);
    scratch[used] = 0;

    let pathext_owned = getenv_bytes(c"PATHEXT");
    let mut extension: &[u8] = pathext_owned.as_deref().unwrap_or(b".com;.exe;.bat;.cmd");
    while !extension.is_empty() {
        if extension[0] == b'.' && extension.get(1).is_none_or(|&b| b == ENV_SEP) {
            if is_executable(name) {
                return Some(found(name));
            }
            extension = &extension[1..];
            if !extension.is_empty() {
                extension = &extension[1..];
            }
            continue;
        }
        let previous = extension;
        let (n, consumed) =
            reovim_base::text::copy_option_part_bytes(extension, &[ENV_SEP], &mut scratch[used..]);
        extension = &extension[consumed..];
        if n != 0 {
            let matches = suffix.is_some_and(|s| {
                s.len() == n && previous.len() >= n && utf_casecmp(s, &previous[..n]) == 0
            });
            if (matches || unix_shell) && is_executable(name) {
                return Some(found(name));
            }
            if let Ok(scratch_cstr) = CStr::from_bytes_until_nul(&scratch)
                && is_executable(scratch_cstr)
            {
                return Some(found(scratch_cstr));
            }
        }
    }
    None
}
/// `found` for the program `name`.
#[cfg(not(windows))]
fn with_executable<T>(name: &CStr, found: impl Fn(&CStr) -> T) -> Option<T> {
    is_executable(name).then(|| found(name))
}

/// The first answer of `try_candidate`, which gets a NUL-terminated `<dir>/<name>` for each directory of
/// `path_env`.
fn find_executable_in_path_bytes<T>(
    name: &[u8],
    path_env: &[u8],
    env_sep: u8,
    path_sep: u8,
    is_sep: impl Fn(u8) -> bool,
    prepend_dot: bool,
    mut try_candidate: impl FnMut(&[u8]) -> Option<T>,
) -> Option<T> {
    let mut buf = Vec::with_capacity(name.len() + path_env.len() + 4);
    prepend_dot
        .then_some(&b"."[..])
        .into_iter()
        .chain(path_env.split(|&b| b == env_sep))
        .find_map(|dir| {
            buf.clear();
            buf.extend_from_slice(dir);
            if !dir.is_empty() && !dir.last().copied().is_some_and(&is_sep) {
                buf.push(path_sep);
            }
            buf.extend_from_slice(name);
            buf.push(0);
            try_candidate(&buf)
        })
}

fn in_path<T>(name: &CStr, found: impl Fn(&CStr) -> T) -> Option<T> {
    let dirs = getenv_bytes(c"PATH")?;
    let name_bytes = name.to_bytes();
    #[cfg(windows)]
    let prepend =
        !crate::environment::access::env_exists(c"NoDefaultCurrentDirectoryInExePath", false)
            && shell_contains(b"cmd.exe");
    #[cfg(not(windows))]
    let prepend = false;
    find_executable_in_path_bytes(
        name_bytes,
        &dirs,
        ENV_SEP,
        crate::paths::native::separator_byte(),
        crate::paths::native::is_separator,
        prepend,
        |candidate_z| {
            let candidate = CStr::from_bytes_until_nul(candidate_z).ok()?;
            with_executable(candidate, &found)
        },
    )
}

/// `found` for the program that `name` stands for: the file of that name, or the one in $PATH when
/// `use_path` is on and `name` has no directory.
fn find_executable<T>(name: &CStr, use_path: bool, found: impl Fn(&CStr) -> T) -> Option<T> {
    let has_dir = has_dir_component(name);
    if use_path && !has_dir {
        in_path(name, found)
    } else if cfg!(windows) || has_dir {
        with_executable(name, found)
    } else {
        None
    }
}

/// Whether the program `name` can be run; without `use_path` only the file of that name counts.
pub fn os_can_exe(name: &CStr, use_path: bool) -> bool {
    find_executable(name, use_path, |_| ()).is_some()
}

/// `os_can_exe()`: `path` gets the absolute name in memory of the caller. Exported for plugin
/// `ffi.cdef` callers (guard.nvim).
#[unsafe(export_name = "os_can_exe")]
pub extern "C" fn c_os_can_exe(
    name: reovim_base::cstr_arg::CStrArg<'_>,
    path: Option<&mut *mut u8>,
    use_path: bool,
) -> bool {
    let Some(path) = path else {
        return os_can_exe(name.text(), use_path);
    };
    let found = find_executable(name.text(), use_path, absolute_name);
    let is_found = found.is_some();
    if let Some(found) = found {
        *path = crate::value::duplicate_bytes(found.to_bytes());
    }
    is_found
}

/// The absolute name of the program `name`, `None` when there is none that can be run.
pub fn executable_path(name: &CStr) -> Option<CString> {
    find_executable(name, true, absolute_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tail_dir_offset_tracks_last_separator_before_tail() {
        let sep = |b: u8| b == b'/';
        let one = |_: &[u8]| 1usize;
        assert_eq!(tail_dir_offset(b"nvim", sep, one), 0);
        assert_eq!(tail_dir_offset(b"/usr/bin/nvim", sep, one), 8);
        assert_eq!(tail_dir_offset(b"/usr/bin///nvim", sep, one), 8);
        assert_eq!(tail_dir_offset(b"/usr/bin/", sep, one), 4);
        assert_eq!(tail_dir_offset(b"", sep, one), 0);
    }

    #[test]
    fn chdir_verbose_formats_path() {
        assert_eq!(format_chdir_verbose(b"/tmp/work"), b"chdir(/tmp/work)");
    }

    #[cfg(unix)]
    #[test]
    fn classify_unix_nodetype_distinguishes_normal_block_and_special() {
        const MASK: u64 = 0o170000;
        const DIR: u64 = 0o040000;
        const CHR: u64 = 0o020000;
        assert_eq!(
            classify_unix_nodetype(S_IFREG | 0o644, MASK, DIR),
            NodeType::Normal
        );
        assert_eq!(
            classify_unix_nodetype(DIR | 0o755, MASK, DIR),
            NodeType::Normal
        );
        assert_eq!(
            classify_unix_nodetype(S_IFBLK | 0o600, MASK, DIR),
            NodeType::Other
        );
        assert_eq!(
            classify_unix_nodetype(CHR | 0o600, MASK, DIR),
            NodeType::Writable
        );
    }

    #[test]
    fn find_executable_in_path_bytes_walks_dirs_and_stops_on_match() {
        let mut tried = Vec::new();
        let found = find_executable_in_path_bytes(
            b"rvim",
            b"/usr/local/bin:/usr/bin/:/bin",
            b':',
            b'/',
            |b| b == b'/',
            false,
            |cand| {
                tried.push(cand.to_vec());
                (cand == b"/usr/bin/rvim\0").then_some(tried.len())
            },
        );
        assert_eq!(found, Some(2));
        assert_eq!(
            tried,
            vec![
                b"/usr/local/bin/rvim\0".to_vec(),
                b"/usr/bin/rvim\0".to_vec()
            ]
        );

        let mut tried_dot = Vec::new();
        let found_dot = find_executable_in_path_bytes(
            b"tool",
            b"/bin",
            b':',
            b'/',
            |b| b == b'/',
            true,
            |cand| {
                tried_dot.push(cand.to_vec());
                None::<()>
            },
        );
        assert_eq!(found_dot, None);
        assert_eq!(
            tried_dot,
            vec![b"./tool\0".to_vec(), b"/bin/tool\0".to_vec()]
        );
    }
}
