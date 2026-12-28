//! Swap filename selection, symlink traversal and header metadata inspection.
use super::{lifecycle, native, *};
use crate::{
    fileio::names::{NameDirectory, modname_bytes},
    paths::native::concat,
    value::{self, Dict},
};
use core::ffi::CStr;
use reovim_base::found_names::FoundNames;
use reovim_base::paths;
use std::ffi::CString;

/// Typed resolution chosen via `SwapExists` (`v:swapchoice`) or the `E325` attention dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SwapExistsChoice {
    None,
    OpenReadOnly,
    EditAnyway,
    Recover,
    Delete,
    Quit,
    Abort,
}

impl SwapExistsChoice {
    #[inline]
    pub(super) const fn from_v_swapchoice(byte: u8) -> Self {
        match byte {
            b'o' => Self::OpenReadOnly,
            b'e' => Self::EditAnyway,
            b'r' => Self::Recover,
            b'd' => Self::Delete,
            b'q' => Self::Quit,
            b'a' => Self::Abort,
            _ => Self::None,
        }
    }

    /// Maps the 1-based button index returned by `swap_dialog` (which omits `Delete it`
    /// when the owning process is still running) to a typed choice.
    #[inline]
    pub(super) const fn from_dialog_result(result: i32, running: bool) -> Self {
        let adjusted = if running && result >= 4 {
            result + 1
        } else {
            result
        };
        match adjusted {
            1 => Self::OpenReadOnly,
            2 => Self::EditAnyway,
            3 => Self::Recover,
            4 => Self::Delete,
            5 => Self::Quit,
            6 => Self::Abort,
            _ => Self::None,
        }
    }
}
/// The full name of the file the symbolic link `name` leads to; `None` when it is no link or does
/// not lead anywhere, which is an error message when the links never end.
pub(crate) fn resolve_symlink(name: &CStr) -> Option<CString> {
    const CAPACITY: usize = lifecycle::PATH_CAPACITY;
    if !cfg!(unix) {
        return None;
    }
    let bytes = name.to_bytes();
    let mut path = CString::new(&bytes[..bytes.len().min(CAPACITY - 1)]).ok()?;
    let mut out = vec![0u8; CAPACITY];
    for depth in 1..100 {
        let (size, stop) = native::read_link(&path, &mut out[..CAPACITY - 1]);
        if size <= 0 {
            if !stop
                || depth == 1
                || reovim_storage::paths::resolve::full_name_into(
                    &path,
                    &mut out,
                    true,
                    paths::HOST_PATH_FLAGS,
                ) == 0
            {
                return None;
            }
            return Some(CStr::from_bytes_until_nul(&out).ok()?.to_owned());
        }
        let target = &out[..size as usize];
        let next = if paths::is_absolute_bytes(target, paths::HOST_PATH_FLAGS) {
            target.to_vec()
        } else {
            // A relative link is relative to the directory the link is in.
            let link = path.to_bytes();
            let tail = crate::paths::native::path_tail_slice(link).len();
            if tail + target.len() >= CAPACITY {
                return None;
            }
            [&link[..link.len() - tail], target].concat()
        };
        path = CString::new(next).ok()?;
    }
    native::symlink_error(name);
    None
}
/// nvim's `makeswapname()`: the swap file in `directory` for `name`, or for the file it links to.
pub fn make_swap_name(name: Option<&CStr>, directory: &[u8]) -> Option<CString> {
    swap_name(name, &NameDirectory::new(directory))
}
/// nvim's `makeswapname()`: the swap file in `directory` for the file `name`, or for the file that it
/// is a link to.
pub(crate) fn swap_name(name: Option<&CStr>, directory: &NameDirectory<'_>) -> Option<CString> {
    let target = name.and_then(resolve_symlink);
    let name = target.as_deref().or(name);
    let swap = if directory.has_full_names() {
        let percent = directory.percent_name(name.unwrap_or_default());
        modname_bytes(Some(&percent), b".swp", false)?
    } else {
        let file = modname_bytes(name.map(CStr::to_bytes), b".swp", directory.is_local())?;
        lifecycle::file_in_directory(&file, directory.path())
    };
    CString::new(swap).ok()
}
/// nvim's `recov_file_names()`: the patterns for the swap files of `path`, in its own directory with
/// a dot in front of the name too.
fn recovery_patterns(path: &[u8], local: bool) -> Vec<Vec<u8>> {
    let plain = [path, b".sw?"].concat();
    if !local {
        return vec![plain];
    }
    match modname_bytes(Some(path), b".sw?", true) {
        None => Vec::new(),
        // The name can have been made a full one.
        Some(dotted) if dotted.ends_with(&plain) => vec![dotted],
        Some(dotted) => vec![dotted, plain],
    }
}
/// # Safety
/// Buffer stays live through the SwapExists event; variable services retain Native ownership.
pub(super) fn reovim_storage_swap_exists(
    buffer: reovim_base::typed_refs::LiveBuffer<'_>,
    name: &core::ffi::CStr,
) -> SwapExistsChoice {
    // SAFETY: `buffer` is a live `buf_T` and `name` is a valid NUL-terminated CStr on the main thread.
    unsafe {
        native::set_vim_var_text(47i32, Some(name.to_bytes()));
        native::set_vim_var_text(48i32, None);
        reovim_base::editor_globals::set_allbuf_lock(
            reovim_base::editor_globals::allbuf_lock() + 1,
        );
        let fname = buffer
            .text_ptr(reovim_base::typed_refs::buf::FNAME)
            .cast_const();
        native::swap_event((!fname.is_null()).then(|| CStr::from_ptr(fname.cast())));
        reovim_base::editor_globals::set_allbuf_lock(
            reovim_base::editor_globals::allbuf_lock() - 1,
        );
        native::set_vim_var_text(47i32, None);
        let choice = native::get_vim_var_text(48i32);
        SwapExistsChoice::from_v_swapchoice(choice.to_bytes_with_nul()[0])
    }
}
/// Populates `dict` with metadata from swapfile `name` (`swapfile_dict`).
pub fn swap_dictionary(name: Option<&CStr>, dict: &mut Dict) {
    let error = match name.map(native::read_zero_block) {
        None | Some(Err(native::SwapReadError::Open)) => Some(c"Cannot open file"),
        Some(Err(native::SwapReadError::Read)) => Some(c"Cannot read file"),
        Some(Ok(block)) => {
            if !zero_block_has_valid_id(&block) {
                Some(c"Not a swap file")
            } else if zero_block_magic_wrong(&block) != 0 {
                Some(c"Magic number mismatch")
            } else {
                let process = lifecycle::reovim_storage_process_running(&block, name);
                dict.add_bytes(b"version", &block.version);
                dict.add_bytes(b"user", &block.user);
                dict.add_bytes(b"host", &block.hostname);
                dict.add_bytes(b"fname", &block.filename);
                dict.add_number(b"pid", i64::from(process));
                dict.add_number(b"mtime", le4_to_long(block.mtime));
                dict.add_number(b"dirty", i64::from(block.filename[899] != 0));
                dict.add_number(b"inode", le4_to_long(block.inode));
                None
            }
        }
    };
    if let Some(error) = error {
        dict.add_text(b"error", Some(error));
    }
}

/// # Safety
/// Name is terminated; dictionary is live for allocation and insertion services.
pub unsafe extern "C" fn reovim_storage_swap_dictionary(name: *const u8, d: *mut Dict) {
    // SAFETY: Caller passes a NUL-terminated path and a live mutable `Dict` on the main thread.
    let (name_cstr, dict) = unsafe {
        (
            (!name.is_null()).then(|| CStr::from_ptr(name.cast())),
            &mut *d,
        )
    };
    swap_dictionary(name_cstr, dict);
}
/// Counts the swap files of `filename`, or all without one. They are also shown if `listing`, or else
/// added to `list`. With an `ordinal` that swap file, counted from 1, is put in `chosen` instead.
pub(crate) fn reovim_storage_find_recovery(
    filename: Option<&CStr>,
    listing: bool,
    mut list: Option<&mut value::List>,
    ordinal: i32,
    chosen: &mut Option<CString>,
) -> i32 {
    let target = filename.and_then(resolve_symlink);
    let name = target.as_deref().or(filename).map(CStr::to_bytes);
    reovim_base::editor_globals::set_msg_ext_skip_flush(true);
    if listing {
        native::recovery_start();
    }
    let option = reovim_base::option_values::DIRECTORY.read();
    let mut parts = reovim_base::text::option_parts(option.to_bytes());
    let mut total = 0;
    while !parts.rest().is_empty() {
        let part = parts.next().unwrap_or_default();
        let directory = NameDirectory::new(&part);
        // Without a name the directory is shown and used as it is in the option.
        let path = match name {
            Some(_) => directory.path(),
            None => &part,
        };
        let patterns = match name {
            None => [b"*.sw?".as_slice(), b".*.sw?", b".sw?"]
                .map(|pattern| match directory.is_local() {
                    true => pattern.to_vec(),
                    false => concat(path, pattern, true),
                })
                .into(),
            Some(name) if directory.is_local() => recovery_patterns(name, true),
            Some(name) => {
                let file = if directory.has_full_names() {
                    directory.percent_name(target.as_deref().or(filename).unwrap_or_default())
                } else {
                    concat(path, crate::paths::native::path_tail_slice(name), true)
                };
                recovery_patterns(&file, false)
            }
        };
        let patterns: Vec<CString> = patterns
            .into_iter()
            .filter_map(|pattern| CString::new(pattern).ok())
            .collect();
        let patterns: Vec<&CStr> = patterns.iter().map(CString::as_c_str).collect();
        let mut found = if patterns.is_empty() {
            FoundNames::default()
        } else {
            crate::paths::native::expand_wildcards(&patterns, 50).unwrap_or_default()
        };
        if parts.rest().is_empty()
            && total == 0
            && found.is_empty()
            && filename.is_some()
            && let Some(swap) = modname_bytes(name, b".swp", true)
            && let Ok(swap) = CString::new(swap)
            && crate::filesystem::os_path_exists(&swap)
        {
            found.push(swap.to_bytes());
        }
        // Comparing names allocates, so this is a copy.
        let own = crate::value::window::host::curbuf_live().and_then(lifecycle::swap_file_name);
        if let Some(own) = own
            && list.is_none()
        {
            let itself = found.names().position(|name| {
                crate::paths::native::full_compare(&own, name, true, false) & 1 != 0
            });
            if let Some(itself) = itself {
                found.arrange((0..found.len()).filter(|&other| other != itself));
            }
        }
        let new = found.len() as i32;
        if ordinal > 0 {
            total += new;
            if ordinal <= total {
                *chosen = found
                    .get((ordinal - 1 + new - total) as usize)
                    .map(CStr::to_owned);
                break;
            }
        } else if listing {
            let path = CString::new(path).unwrap_or_default();
            native::recovery_directory(&path, filename.is_none());
            if !found.is_empty() {
                for name in found.names() {
                    total += 1;
                    native::recovery_file(total, name);
                }
            } else {
                native::recovery_none();
            }
            native::ui_flush();
        } else if let Some(list) = list.as_deref_mut() {
            for file in found.names() {
                list.append_bytes(&concat(path, file.to_bytes(), true));
            }
        } else {
            total += new;
        }
    }
    reovim_base::editor_globals::set_msg_ext_skip_flush(false);
    total
}

#[cfg(test)]
mod tests {
    use super::SwapExistsChoice;

    #[test]
    fn swap_exists_choice_decodes_v_swapchoice_and_dialog_buttons() {
        assert_eq!(
            SwapExistsChoice::from_v_swapchoice(b'o'),
            SwapExistsChoice::OpenReadOnly
        );
        assert_eq!(
            SwapExistsChoice::from_v_swapchoice(b'e'),
            SwapExistsChoice::EditAnyway
        );
        assert_eq!(
            SwapExistsChoice::from_v_swapchoice(b'r'),
            SwapExistsChoice::Recover
        );
        assert_eq!(
            SwapExistsChoice::from_v_swapchoice(b'd'),
            SwapExistsChoice::Delete
        );
        assert_eq!(
            SwapExistsChoice::from_v_swapchoice(b'q'),
            SwapExistsChoice::Quit
        );
        assert_eq!(
            SwapExistsChoice::from_v_swapchoice(b'a'),
            SwapExistsChoice::Abort
        );
        assert_eq!(
            SwapExistsChoice::from_v_swapchoice(0),
            SwapExistsChoice::None
        );

        // When owning process is not running, button 4 is Delete, 5 Quit, 6 Abort.
        assert_eq!(
            SwapExistsChoice::from_dialog_result(4, false),
            SwapExistsChoice::Delete
        );
        assert_eq!(
            SwapExistsChoice::from_dialog_result(5, false),
            SwapExistsChoice::Quit
        );
        assert_eq!(
            SwapExistsChoice::from_dialog_result(6, false),
            SwapExistsChoice::Abort
        );
        // When owning process is still running, Delete is omitted so 4 -> Quit, 5 -> Abort.
        assert_eq!(
            SwapExistsChoice::from_dialog_result(3, true),
            SwapExistsChoice::Recover
        );
        assert_eq!(
            SwapExistsChoice::from_dialog_result(4, true),
            SwapExistsChoice::Quit
        );
        assert_eq!(
            SwapExistsChoice::from_dialog_result(5, true),
            SwapExistsChoice::Abort
        );
        assert_eq!(
            SwapExistsChoice::from_dialog_result(0, true),
            SwapExistsChoice::None
        );
    }
}
