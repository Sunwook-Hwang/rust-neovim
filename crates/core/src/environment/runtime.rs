//! Discovery of the runtime installation and executable search paths.
use super::access::getenv_bytes;
use crate::filesystem::os_isdir;
use crate::paths::native::{
    is_after_pathsep_slice, is_separator, native_separator, path_tail_slice,
};
use core::ffi::CStr;
use reovim_base::paths::{HOST_PATH_FLAGS, append_bytes, tail_sep_bytes, tail_start_offset};
use std::ffi::CString;

const VV_PROGPATH: i32 = 60;
const MAXPATHL: usize = 4096;
const RUNTIME_DIRNAME: &[u8] = b"runtime";
#[cfg(windows)]
const ENV_SEPCHAR: u8 = b';';
#[cfg(not(windows))]
#[allow(dead_code)]
const ENV_SEPCHAR: u8 = b':';

/// Pure Safe Rust replacement for `reovim_remove_tail`: strips trailing `<dir>/` component if matched.
fn remove_path_tail(
    path: &[u8],
    end: usize,
    dir: &[u8],
    is_sep: impl Fn(u8) -> bool,
    eq_fn: impl Fn(&[u8], &[u8]) -> bool,
) -> usize {
    let len = dir.len();
    if end > len {
        let start = end - (len + 1);
        if eq_fn(&path[start..start + len], dir) && (start == 0 || is_sep(path[start - 1])) {
            return start;
        }
    }
    end
}

/// Pure Safe Rust `PATH` builder for `os_setenv_append_path`. Returns a NUL-terminated `Vec<u8>`.
#[allow(dead_code)]
fn append_env_path(
    existing: Option<&[u8]>,
    dir: &[u8],
    sep: u8,
    maximum: usize,
) -> Option<Vec<u8>> {
    let n = existing.map_or(0, <[u8]>::len);
    let total = n.checked_add(dir.len())?.checked_add(2)?;
    if total >= maximum {
        return None;
    }
    let mut joined = Vec::with_capacity(total);
    if let Some(old) = existing
        && !old.is_empty()
    {
        joined.extend_from_slice(old);
        if old[old.len() - 1] != sep {
            joined.push(sep);
        }
    }
    joined.extend_from_slice(dir);
    joined.push(0);
    Some(joined)
}

fn path_from_bytes(bytes: &[u8]) -> Option<std::path::PathBuf> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Some(std::path::PathBuf::from(std::ffi::OsStr::from_bytes(bytes)))
    }
    #[cfg(not(unix))]
    {
        core::str::from_utf8(bytes)
            .ok()
            .map(std::path::PathBuf::from)
    }
}

fn path_to_bytes(path: &std::path::Path) -> Option<Vec<u8>> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Some(path.as_os_str().as_bytes().to_vec())
    }
    #[cfg(not(unix))]
    {
        path.to_str().map(|s| s.as_bytes().to_vec())
    }
}

fn vim_runtime_dir_bytes(dir: &[u8]) -> Option<Vec<u8>> {
    if dir.is_empty() {
        return None;
    }
    let joined = path_from_bytes(dir)?.join("runtime");
    joined.is_dir().then(|| path_to_bytes(&joined)).flatten()
}

fn prefix_from_exepath(progpath: &[u8]) -> &[u8] {
    let clamped = &progpath[..progpath.len().min(MAXPATHL - 1)];
    let tail_sep_len = tail_sep_bytes(clamped, HOST_PATH_FLAGS, |b| b.is_ascii_alphabetic()).len();
    let without_exe = &clamped[..clamped.len() - tail_sep_len];
    let prefix_len = tail_start_offset(without_exe, HOST_PATH_FLAGS, |b| b.is_ascii_alphabetic());
    &without_exe[..prefix_len]
}

/// The directory above that of the running program, with the separator at its end.
pub fn exepath_prefix() -> Vec<u8> {
    let progpath = crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_text(VV_PROGPATH);
    prefix_from_exepath(progpath.to_bytes()).to_vec()
}

fn is_complete_runtime_dir(dir: &[u8]) -> bool {
    let Some(path) = path_from_bytes(dir) else {
        return false;
    };
    path.is_dir() && path.join("syntax/syntax.vim").exists() && path.join("lua").is_dir()
}

fn installed_path(runtime: bool, progpath: &[u8]) -> Option<Vec<u8>> {
    let helpfile = reovim_base::option_values::HELPFILE.read();
    let use_help = reovim_base::option_values::HELPFILE.is_initialized()
        && !helpfile.to_bytes().contains(&b'$');
    let mut exe;
    let path_bytes: &[u8] = if use_help {
        helpfile.to_bytes()
    } else {
        let prefix = prefix_from_exepath(progpath);
        exe = vec![0u8; MAXPATHL];
        exe[..prefix.len()].copy_from_slice(prefix);
        let sep = [native_separator()];
        if append_bytes(
            &mut exe,
            prefix.len(),
            b"share/nvim/runtime/",
            HOST_PATH_FLAGS,
            &sep,
        ) != 1
        {
            return None;
        }
        CStr::from_bytes_until_nul(&exe).map_or(&[], CStr::to_bytes)
    };
    let tail_len = path_tail_slice(path_bytes).len();
    let mut end = path_bytes.len().saturating_sub(tail_len);
    let ic = reovim_base::option_values::FILEIGNORECASE.get();
    let cmp = |a: &[u8], b: &[u8]| (ic && a.eq_ignore_ascii_case(b)) || a == b;
    if use_help {
        end = remove_path_tail(path_bytes, end, b"doc", is_separator, cmp);
    }
    if !runtime {
        end = remove_path_tail(path_bytes, end, RUNTIME_DIRNAME, is_separator, cmp);
    }
    if end > 0 && is_after_pathsep_slice(path_bytes, end) {
        end -= 1;
    }
    let mut candidate_z = Vec::with_capacity(end + 1);
    candidate_z.extend_from_slice(&path_bytes[..end]);
    candidate_z.push(0);
    if CStr::from_bytes_until_nul(&candidate_z).is_ok_and(os_isdir) {
        return Some(path_bytes[..end].to_vec());
    }
    if !use_help {
        // Fallback for staged snapshots (`<prefix>/bin/nvim` + `<prefix>/runtime`) so the
        // native binary can run directly without a `/bin/sh` wrapper exporting `VIMRUNTIME`.
        let prefix_bytes = prefix_from_exepath(progpath);
        if let Some(fallback) = vim_runtime_dir_bytes(prefix_bytes) {
            if !is_complete_runtime_dir(&fallback) {
                return None;
            }
            if runtime {
                return Some(fallback);
            }
            let mut pend =
                tail_start_offset(prefix_bytes, HOST_PATH_FLAGS, |b| b.is_ascii_alphabetic());
            if pend > 0 && is_after_pathsep_slice(prefix_bytes, pend) {
                pend -= 1;
            }
            return Some(prefix_bytes[..pend].to_vec());
        }
    }
    None
}

/// The value of the environment variable `name`. $VIM and $VIMRUNTIME are found and set when they have none.
pub fn vim_getenv(name: &CStr) -> Option<Vec<u8>> {
    debug_assert!(!crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_text(VV_PROGPATH).is_empty());
    #[cfg(windows)]
    if name == c"HOME" {
        return super::expand::homedir_bytes();
    }
    if let Some(value) = getenv_bytes(name) {
        return Some(value);
    }
    let runtime = name == c"VIMRUNTIME";
    if !runtime && name != c"VIM" {
        return None;
    }
    let default_vim_dir = reovim_base::editor_globals::DEFAULT_VIM_DIR.to_bytes();
    let default_vimruntime_dir = reovim_base::editor_globals::DEFAULT_VIMRUNTIME_DIR.to_bytes();
    let from_vim = || {
        let dir = (runtime && default_vimruntime_dir.is_empty())
            .then(|| getenv_bytes(c"VIM"))
            .flatten()?;
        Some(vim_runtime_dir_bytes(&dir).unwrap_or(dir))
    };
    let from_program = || {
        let progpath = crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_text(VV_PROGPATH);
        installed_path(runtime, progpath.to_bytes())
    };
    let from_build = || {
        if !runtime {
            None
        } else if !default_vimruntime_dir.is_empty() {
            Some(default_vimruntime_dir.to_vec())
        } else {
            vim_runtime_dir_bytes(default_vim_dir)
                .or_else(|| (!default_vim_dir.is_empty()).then(|| default_vim_dir.to_vec()))
        }
    };
    let path = from_vim().or_else(from_program).or_else(from_build)?;
    super::access::os_setenv(
        name,
        &CString::new(path.as_slice()).unwrap_or_default(),
        true,
    );
    if runtime {
        reovim_base::editor_globals::set_didset_vimruntime(true);
    } else {
        reovim_base::editor_globals::set_didset_vim(true);
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::{append_env_path, prefix_from_exepath, remove_path_tail};

    #[test]
    fn prefix_from_exepath_strips_binary_and_parent_dir() {
        assert_eq!(prefix_from_exepath(b"/usr/local/bin/nvim"), b"/usr/local/");
        assert_eq!(
            prefix_from_exepath(b"/usr/local//bin//nvim"),
            b"/usr/local//"
        );
        assert_eq!(prefix_from_exepath(b"/nvim"), b"/");
        assert_eq!(prefix_from_exepath(b"nvim"), b"");
    }

    #[test]
    fn remove_path_tail_strips_matching_directory_component() {
        let p = b"/usr/share/nvim/runtime/doc/help.txt";
        let end = b"/usr/share/nvim/runtime/doc/".len();
        let after_doc = remove_path_tail(p, end, b"doc", |b| b == b'/', |a, b| a == b);
        assert_eq!(&p[..after_doc], b"/usr/share/nvim/runtime/");
        let after_rt = remove_path_tail(p, after_doc, b"runtime", |b| b == b'/', |a, b| a == b);
        assert_eq!(&p[..after_rt], b"/usr/share/nvim/");
        // Non-matching component leaves end unchanged.
        assert_eq!(
            remove_path_tail(p, after_rt, b"other", |b| b == b'/', |a, b| a == b),
            after_rt
        );
    }

    #[test]
    fn append_env_path_handles_empty_existing_separator_and_limit() {
        assert_eq!(
            append_env_path(None, b"/bin", b':', 64),
            Some(b"/bin\0".to_vec())
        );
        assert_eq!(
            append_env_path(Some(b"/usr/bin"), b"/opt/bin", b':', 64),
            Some(b"/usr/bin:/opt/bin\0".to_vec())
        );
        assert_eq!(
            append_env_path(Some(b"/usr/bin:"), b"/opt/bin", b':', 64),
            Some(b"/usr/bin:/opt/bin\0".to_vec())
        );
        assert_eq!(
            append_env_path(Some(b"/usr/bin"), b"/opt/bin", b':', 10),
            None
        );
    }
}
