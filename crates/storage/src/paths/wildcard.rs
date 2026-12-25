//! Filter filesystem matches and collect the output of backtick expansion.
use super::retired::{
    K_SHELL_OPT_SILENT, PATHSEP_BYTE, get_cmd_output, os_can_exe, os_isdir, os_path_exists,
    path_link_exists,
};
use super::{separator, with_url_bytes};
use core::{
    ffi::{CStr, c_char},
    ptr, slice,
};
use reovim_base::allocation::reovim_xfree;
use reovim_base::found_names::FoundNames;
use reovim_base::text::{halve_with, length};

const EW_DIR: i32 = 0x01;
const EW_FILE: i32 = 0x02;
const EW_NOTFOUND: i32 = 0x04;
const EW_ADDSLASH: i32 = 0x08;
const EW_SILENT: i32 = 0x20;
const EW_EXEC: i32 = 0x40;
const EW_ALLLINKS: i32 = 0x1000;
const EW_SHELLCMD: i32 = 0x2000;

/// Returns `true` if `bytes` is a backtick-quoted command (`len >= 2`, starts and ends with `` ` ``).
pub(super) fn is_backtick_quoted(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0] == b'`' && bytes[bytes.len() - 1] == b'`'
}

/// Replaces every occurrence of `opposite` with `normal` in `bytes` unless `has_url` is set or
/// `bytes` is a backtick-quoted command of length > 2.
pub fn adjust_slashes_bytes(bytes: &mut [u8], normal: u8, opposite: u8, has_url: bool) {
    if has_url || (bytes.len() > 2 && is_backtick_quoted(bytes)) {
        return;
    }
    for b in bytes {
        if *b == opposite {
            *b = normal;
        }
    }
}

pub unsafe extern "C" fn reovim_path_adjust_slashes(
    path: *mut u8,
    normal: c_char,
    opposite: c_char,
) {
    // SAFETY: Caller passes a valid writable NUL-terminated path string.
    unsafe {
        let len = length(path);
        let bytes = slice::from_raw_parts_mut(path, len);
        let has_url = with_url_bytes(bytes) != 0;
        adjust_slashes_bytes(bytes, normal as u8, opposite as u8, has_url);
    }
}

/// Adds a path whose existence and directory status are already known (e.g. from `d_type`),
/// skipping redundant `os_path_exists` and `os_isdir` syscalls.
pub(super) fn add_file_known(
    found: &mut FoundNames,
    name: &CStr,
    expand: i32,
    platform: u32,
    dir: bool,
) {
    if expand & (if dir { EW_DIR } else { EW_FILE }) == 0
        || (!dir && expand & EW_EXEC != 0 && !os_can_exe(name, expand & EW_SHELLCMD == 0))
    {
        return;
    }
    let bytes = name.to_bytes();
    let add_separator = dir
        && expand & EW_ADDSLASH != 0
        && bytes
            .last()
            .is_some_and(|&b| !separator(i32::from(b as c_char), platform, false));
    found.push_with(|text| {
        text.extend_from_slice(bytes);
        if add_separator {
            text.push(PATHSEP_BYTE);
        }
    });
}

/// Whether there is a file `name`: with `EW_ALLLINKS` a link to nothing is one too.
pub(super) fn file_exists(name: &CStr, expand: i32) -> bool {
    if expand & EW_ALLLINKS != 0 {
        path_link_exists(name)
    } else {
        os_path_exists(name)
    }
}

/// Adds the file `name` when it exists and is of a kind that `expand` asks for.
pub(super) fn add_file(found: &mut FoundNames, name: &CStr, expand: i32, platform: u32) {
    if expand & EW_NOTFOUND != 0 || file_exists(name, expand) {
        add_file_known(found, name, expand, platform, os_isdir(name));
    }
}

/// `pattern` without the backslashes that only escape the next character.
pub(super) fn without_backslashes(pattern: &CStr) -> Vec<u8> {
    let mut text = pattern.to_bytes_with_nul().to_vec();
    // SAFETY: `text` ends with a NUL, and removing bytes moves that NUL to the front.
    unsafe {
        halve_with(text.as_mut_ptr(), |p| {
            crate::upcalls::reovim_upcall_l4e_t_rem_backslash(p)
        });
    }
    text.truncate(text.iter().position(|&b| b == 0).unwrap_or(0));
    text
}

pub unsafe extern "C" fn reovim_path_free_wild(count: i32, files: *mut *mut u8) {
    // SAFETY: Caller passes an owned `files[..count]` array of heap strings allocated by xmalloc.
    unsafe {
        if count <= 0 || files.is_null() {
            return;
        }
        for i in (0..count as usize).rev() {
            reovim_xfree((*files.add(i)).cast());
        }
        reovim_xfree(files.cast());
    }
}

/// What the command or, after a `=`, the expression in the backticks of `pattern` gives.
fn backtick_output(pattern: &[u8], expand: i32) -> Option<Vec<u8>> {
    let mut command = pattern.get(1..pattern.len().checked_sub(1)?)?.to_vec();
    command.push(0);
    // SAFETY: `command` ends with a NUL. The output is null or an allocated string, which is freed
    // after it was copied.
    unsafe {
        let output = if command[0] == b'=' {
            crate::upcalls::reovim_upcall_l4e_e_eval_to_string(
                command.as_mut_ptr().add(1).cast(),
                true,
                false,
            )
            .cast::<u8>()
        } else {
            let flags = if expand & EW_SILENT != 0 {
                K_SHELL_OPT_SILENT
            } else {
                0
            };
            get_cmd_output(
                command.as_mut_ptr(),
                ptr::null_mut(),
                flags,
                ptr::null_mut(),
            )
        };
        if output.is_null() {
            return None;
        }
        let text = CStr::from_ptr(output.cast()).to_bytes().to_vec();
        reovim_xfree(output.cast());
        Some(text)
    }
}

/// Adds the files that the lines name which the backticks of `pattern` give. Returns the number of
/// lines, or `None` when there is no output.
pub(super) fn expand_backtick(
    found: &mut FoundNames,
    pattern: &[u8],
    expand: i32,
    platform: u32,
) -> Option<usize> {
    let output = backtick_output(pattern, expand)?;
    let mut count = 0;
    let mut name = Vec::new();
    for line in output.split(|&b| matches!(b, b'\r' | b'\n')) {
        let blanks = line.iter().take_while(|&&b| matches!(b, b' ' | b'\t'));
        let line = &line[blanks.count()..];
        if !line.is_empty() {
            name.clear();
            name.extend_from_slice(line);
            name.push(0);
            if let Ok(name) = CStr::from_bytes_until_nul(&name) {
                add_file(found, name, expand, platform);
            }
            count += 1;
        }
    }
    Some(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backtick_quoted_checks_delimiters_and_length() {
        assert!(!is_backtick_quoted(b""));
        assert!(!is_backtick_quoted(b"`"));
        assert!(is_backtick_quoted(b"``"));
        assert!(is_backtick_quoted(b"`ls`"));
        assert!(!is_backtick_quoted(b"`ls"));
    }

    #[test]
    fn slash_adjust_respects_quoted_commands_and_urls() {
        for (input, has_url, expected) in [
            ("a/b\\c", false, "a\\b\\c"),
            ("file:/dir/a", true, "file:/dir/a"),
            ("`a/b`", false, "`a/b`"),
            ("`a/b", false, "`a\\b"),
            ("a/́/b", false, "a\\́\\b"),
        ] {
            let mut buf = input.as_bytes().to_vec();
            adjust_slashes_bytes(&mut buf, b'\\', b'/', has_url);
            assert_eq!(buf, expected.as_bytes());
        }
    }
}
