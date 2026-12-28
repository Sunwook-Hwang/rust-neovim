//! Shortening live buffer names and constructing alternate names for backups.
use super::retired;
use crate::{
    paths::{HOST_PATH_FLAGS, is_absolute_bytes, with_url_bytes},
    storage::memline::{lifecycle, lines_mut},
    upcalls_l6_screen::reovim_upcall_l6s_status_redraw_all,
    value::window::bt_nofilename,
};
use core::ffi::CStr;
use reovim_base::typed_refs::LiveBuffer;
use std::ffi::CString;

fn is_dev_fd_bytes(path: &[u8]) -> bool {
    path.strip_prefix(b"/dev/fd/").is_some_and(|fd| {
        !fd.is_empty() && fd.iter().all(u8::is_ascii_digit) && !matches!(fd, b"0" | b"1" | b"2")
    })
}

fn build_modname_bytes(
    base_path: &[u8],
    ext: &[u8],
    prepend_dot: bool,
    orig_name: Option<&[u8]>,
    is_sep: impl Fn(u8) -> bool,
) -> Vec<u8> {
    let base = base_path
        .iter()
        .rposition(|&b| is_sep(b))
        .map_or(0, |i| i + 1);
    let base_len = (base_path.len() - base).min(retired::BASENAMELEN);
    let end = base + base_len;
    let mut out = Vec::with_capacity(end + ext.len() + 2);
    out.extend_from_slice(&base_path[..end]);
    out.extend_from_slice(ext);
    if prepend_dot {
        let tail = out.iter().rposition(|&b| is_sep(b)).map_or(0, |i| i + 1);
        if out.get(tail) != Some(&b'.') {
            out.insert(tail, b'.');
        }
    }
    if orig_name == Some(out.as_slice()) {
        if let Some(pos) = out[base..end].iter().rposition(|&b| b != b'_') {
            out[base + pos] = b'_';
        } else if base < out.len() {
            out[base] = b'v';
        } else {
            out.push(b'v');
        }
    }
    out
}

pub(super) fn reovim_fileio_is_dev_fd(name: &CStr) -> bool {
    is_dev_fd_bytes(name.to_bytes())
}

/// Gives `buffer` the name that it has seen from the directory `dir`: a short one inside of it, else
/// the full one. Without `force` only one that shows a full name.
pub fn shorten(buffer: LiveBuffer<'_>, dir: &CStr, force: i32) {
    use reovim_base::option_text::OptionText;
    use reovim_base::typed_refs::{WhichName, buf as bf};
    let is_url = |name: &CStr| with_url_bytes(name.to_bytes()) != 0;
    if buffer.read_cstr(bf::FNAME).is_none_or(|name| is_url(&name))
        || bt_nofilename(Some(buffer))
        || (force == 0
            && buffer
                .read_cstr(bf::SFNAME)
                .is_some_and(|short| !is_absolute_bytes(short.to_bytes(), HOST_PATH_FLAGS)))
    {
        return;
    }
    let mut buffer = buffer.to_mut();
    buffer.set_text(bf::SFNAME, None);
    let short = buffer.read_cstr(bf::FULL_NAME).and_then(|full| {
        crate::paths::native::text_in_directory(&full, dir)
            .map(|short| OptionText::copy_of(short.to_bytes()))
    });
    if short.is_none() {
        buffer.show_name(WhichName::Full);
    } else {
        buffer.set_text(bf::SFNAME, short);
        buffer.show_name(WhichName::Short);
    }
}

pub(super) fn shorten_all(force: i32, dir: &mut [u8]) {
    let dir = crate::runtime_rs::uv::os::current_dir(dir).unwrap_or_else(|why| why.text());
    for buffer in crate::value::window::host::buffers_live_iter() {
        shorten(buffer, dir, force);
        if let Some(file) = &mut lines_mut(&mut buffer.to_mut()).file {
            file.use_full_name();
        }
    }
    reovim_upcall_l6s_status_redraw_all();
    reovim_base::editor_globals::set_redraw_tabline(true);
}

fn append_pathsep_to_dir(dir: &[u8], max_len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(dir.len() + 1);
    out.extend_from_slice(dir);
    if !dir.is_empty()
        && !crate::paths::native::is_after_pathsep_slice(dir, dir.len())
        && dir.len() + 2 <= max_len
    {
        out.push(crate::paths::native::separator_byte());
    }
    out
}

/// `name` with the extension `ext`; without a name the file is in the current directory. `None`
/// when that is not known.
pub fn modname_bytes(name: Option<&[u8]>, ext: &[u8], prepend: bool) -> Option<Vec<u8>> {
    let cwd_dir;
    let (base_path, orig_name, prepend) = match name {
        None | Some(b"") => {
            let mut cwd_buf = vec![0u8; retired::MAXPATHL];
            let dir = crate::runtime_rs::uv::os::current_dir(&mut cwd_buf).ok()?;
            let dir_bytes = dir.to_bytes();
            if dir_bytes.is_empty() {
                return None;
            }
            cwd_dir = append_pathsep_to_dir(dir_bytes, retired::MAXPATHL);
            (cwd_dir.as_slice(), None, false)
        }
        Some(bytes) => (bytes, Some(bytes), prepend),
    };
    Some(build_modname_bytes(
        base_path,
        ext,
        prepend,
        orig_name,
        crate::paths::native::is_separator,
    ))
}

/// The name of the backup file of `name`, with `extension`, in the directory `part` of 'backupdir'.
pub(crate) fn backup_name(part: &[u8], name: &CStr, extension: &[u8]) -> Option<CString> {
    let directory = NameDirectory::new(part);
    let in_directory = if directory.has_full_names() {
        directory.percent_name(name)
    } else {
        lifecycle::file_in_directory(name.to_bytes(), directory.path())
    };
    CString::new(modname_bytes(Some(&in_directory), extension, false)?).ok()
}

/// A directory of 'directory' or 'backupdir' in which files get names that are made from the name of
/// an edited file.
pub struct NameDirectory<'a> {
    path: &'a [u8],
    full_names: bool,
}

impl<'a> NameDirectory<'a> {
    /// `part` is an item of the option. When it ends with two separators, the files in it have the
    /// full name of the edited file, with "%" for every separator.
    pub fn new(part: &'a [u8]) -> Self {
        match part {
            [path @ .., before, last]
                if before == last
                    && crate::paths::native::is_after_pathsep_slice(part, part.len()) =>
            {
                Self {
                    path: &part[..path.len() + 1],
                    full_names: true,
                }
            }
            _ => Self {
                path: part,
                full_names: false,
            },
        }
    }

    /// The directory, with one separator at its end when it has two.
    pub fn path(&self) -> &'a [u8] {
        self.path
    }

    /// Whether this is the directory of the edited file.
    pub fn is_local(&self) -> bool {
        self.path == b"."
    }

    pub fn has_full_names(&self) -> bool {
        self.full_names
    }

    /// nvim's `make_percent_swname()`: the full name of `name`, with "%" for its separators, in this
    /// directory.
    pub fn percent_name(&self, name: &CStr) -> Vec<u8> {
        let mut full = crate::paths::native::fix_name_text(name).into_bytes();
        lifecycle::replace_pathseps_with_percent(&mut full);
        crate::paths::native::concat(self.path, &full, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dev_fd_detection() {
        assert!(is_dev_fd_bytes(b"/dev/fd/3"));
        assert!(is_dev_fd_bytes(b"/dev/fd/42"));
        assert!(!is_dev_fd_bytes(b"/dev/fd/0"));
        assert!(!is_dev_fd_bytes(b"/dev/fd/1"));
        assert!(!is_dev_fd_bytes(b"/dev/fd/2"));
        assert!(!is_dev_fd_bytes(b"/dev/fd/"));
        assert!(!is_dev_fd_bytes(b"/dev/fd/3a"));
        assert!(!is_dev_fd_bytes(b"/tmp/foo"));
    }

    #[test]
    fn backslash_replacement() {
        let mut s = *b"a\\b\\c";
        reovim_base::paths::forward_slash_bytes(&mut s);
        assert_eq!(&s, b"a/b/c");
    }

    #[test]
    fn modname_appends_prepends_and_avoids_collision() {
        let is_sep = |b| b == b'/';
        assert_eq!(
            build_modname_bytes(
                b"/dir/file.txt",
                b".swp",
                true,
                Some(b"/dir/file.txt"),
                is_sep
            ),
            b"/dir/.file.txt.swp"
        );
        assert_eq!(
            build_modname_bytes(b"/dir/.file", b".swp", true, Some(b"/dir/.file"), is_sep),
            b"/dir/.file.swp"
        );
        // Empty extension collides with original -> last non-'_' becomes '_'
        assert_eq!(
            build_modname_bytes(b"/dir/abc", b"", false, Some(b"/dir/abc"), is_sep),
            b"/dir/ab_"
        );
        assert_eq!(
            build_modname_bytes(b"/dir/___", b"", false, Some(b"/dir/___"), is_sep),
            b"/dir/v__"
        );
    }

    #[test]
    fn append_pathsep_respects_trailing_sep_and_max_len() {
        let sep = crate::paths::native::separator_byte();
        assert_eq!(append_pathsep_to_dir(b"", 64), b"");
        assert_eq!(
            append_pathsep_to_dir(b"/tmp/work", 64),
            [b"/tmp/work".as_slice(), &[sep]].concat()
        );
        assert_eq!(append_pathsep_to_dir(b"/tmp/work/", 64), b"/tmp/work/");
        assert_eq!(append_pathsep_to_dir(b"/tmp/work", 10), b"/tmp/work");
        assert_eq!(
            modname_bytes(Some(b"/dir/file.txt"), b".swp", true),
            Some(b"/dir/.file.txt.swp".to_vec())
        );
    }
}
