//! Swap filename selection, symlink traversal and header metadata inspection.
use super::{lifecycle, native, *};
use crate::{
    allocation,
    value::{self, Dict},
};
use core::ffi::CStr;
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
/// [`resolve_symlink`] of a nullable name, NUL-terminated for the swap name builders.
///
/// # Safety
/// `name` is null or NUL-terminated.
unsafe fn symlink_target(name: *const u8) -> Option<Vec<u8>> {
    if name.is_null() {
        return None;
    }
    // SAFETY: Not null, so NUL-terminated by the caller's contract.
    let name = unsafe { CStr::from_ptr(name.cast()) };
    resolve_symlink(name).map(CString::into_bytes_with_nul)
}
/// # Safety
/// Names and directory obey makeswapname's mutable path contracts.
pub(crate) unsafe fn reovim_storage_make_swap(
    name: *mut u8,
    directory: *mut u8,
) -> Option<CString> {
    // SAFETY: Caller passes valid NUL-terminated `name` and `directory` buffers per `makeswapname`.
    unsafe {
        let mut target = symlink_target(name);
        let resolved = target.as_mut().map_or(name, |target| target.as_mut_ptr());
        let len = string_len(directory) as i32;
        let end = directory.offset(len as isize);
        let raw =
            if native::after_separator(directory, end) && len > 1 && *end.sub(1) == *end.sub(2) {
                let percent = lifecycle::reovim_storage_percent_name(directory, end, resolved);
                let result = if percent.is_null() {
                    ptr::null_mut()
                } else {
                    native::modname(percent, c".swp".as_ptr().cast(), false)
                };
                allocation::reovim_xfree(percent.cast());
                result
            } else {
                let file = native::modname(
                    resolved,
                    c".swp".as_ptr().cast(),
                    *directory == b'.' && *directory.add(1) == 0,
                );
                let result = if file.is_null() {
                    ptr::null_mut()
                } else {
                    lifecycle::reovim_storage_file_in_directory(file, directory)
                };
                allocation::reovim_xfree(file.cast());
                result
            };
        let swap = (!raw.is_null()).then(|| CStr::from_ptr(raw.cast()).to_owned());
        allocation::reovim_xfree(raw.cast());
        swap
    }
}
/// # Safety
/// Output has two pointer slots; path is terminated. Returned names belong to Native.
pub unsafe extern "C" fn reovim_storage_recovery_names(
    names: *mut *mut u8,
    path: *mut u8,
    dot: bool,
) -> i32 {
    // SAFETY: Caller provides at least two pointer slots in `names` and a NUL-terminated `path`.
    unsafe {
        let mut count = 0;
        if dot {
            *names = native::modname(path, c".sw?".as_ptr().cast(), true);
            if (*names).is_null() {
                return 0;
            }
            count = 1;
        }
        *names.add(count) =
            crate::paths::retired::entry_concat_fnames(path, c".sw?".as_ptr().cast(), false);
        if count > 0 {
            let mut previous = *names.add(count - 1);
            let delta =
                (string_len(previous) as i32).wrapping_sub(string_len(*names.add(count)) as i32);
            if delta > 0 {
                previous = previous.add(delta as usize);
            }
            if CStr::from_ptr(previous.cast()) != CStr::from_ptr((*names.add(count)).cast()) {
                count += 1;
            } else {
                allocation::reovim_xfree((*names.add(count)).cast());
            }
        } else {
            count += 1;
        }
        count as i32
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
        native::set_vim_var_string(47i32, name.as_ptr().cast(), -1);
        native::set_vim_var_string(48i32, ptr::null(), -1);
        reovim_base::editor_globals::set_allbuf_lock(
            reovim_base::editor_globals::allbuf_lock() + 1,
        );
        let fname = buffer
            .read(reovim_base::typed_refs::buf::FNAME)
            .cast_const();
        native::swap_event((!fname.is_null()).then(|| CStr::from_ptr(fname.cast())));
        reovim_base::editor_globals::set_allbuf_lock(
            reovim_base::editor_globals::allbuf_lock() - 1,
        );
        native::set_vim_var_string(47i32, ptr::null(), -1);
        SwapExistsChoice::from_v_swapchoice(*native::get_vim_var_str(48i32))
    }
}
fn string(d: &mut Dict, key: &[u8], text: *const u8, length: i32) {
    // SAFETY: `d` is a valid mutable `Dict` and `text` is a valid C string or length-bounded byte pointer.
    unsafe {
        value::reovim_tv_dict_add_str_len(d, key.as_ptr(), key.len(), text, length);
    }
}
/// # Safety
/// Name is terminated; dictionary is live for allocation and insertion services.
pub unsafe extern "C" fn reovim_storage_swap_dictionary(name: *const u8, d: *mut Dict) {
    // SAFETY: Caller passes a NUL-terminated path and a live mutable `Dict` on the main thread.
    unsafe {
        let name_cstr = (!name.is_null()).then(|| CStr::from_ptr(name.cast()));
        let error = match name_cstr.map(native::read_zero_block) {
            None | Some(Err(native::SwapReadError::Open)) => Some(c"Cannot open file"),
            Some(Err(native::SwapReadError::Read)) => Some(c"Cannot read file"),
            Some(Ok(block)) => {
                if !zero_block_has_valid_id(&block) {
                    Some(c"Not a swap file")
                } else if zero_block_magic_wrong(&block) != 0 {
                    Some(c"Magic number mismatch")
                } else {
                    for (key, text, len) in [
                        (b"version".as_slice(), block.version.as_ptr(), 10),
                        (b"user".as_slice(), block.user.as_ptr(), 40),
                        (b"host".as_slice(), block.hostname.as_ptr(), 40),
                        (b"fname".as_slice(), block.filename.as_ptr(), 900),
                    ] {
                        string(&mut *d, key, text, len);
                    }
                    for (key, n) in [
                        (
                            b"pid".as_slice(),
                            i64::from(lifecycle::reovim_storage_process_running(&block, name_cstr)),
                        ),
                        (b"mtime".as_slice(), le4_to_long(block.mtime)),
                        (b"dirty".as_slice(), i64::from(block.filename[899] != 0)),
                        (b"inode".as_slice(), le4_to_long(block.inode)),
                    ] {
                        value::reovim_tv_dict_add_nr(d, key.as_ptr(), key.len(), n);
                    }
                    None
                }
            }
        };
        if let Some(error) = error {
            string(&mut *d, b"error", error.as_ptr().cast(), -1);
        }
    }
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
    let filename: *mut u8 =
        filename.map_or(ptr::null_mut(), |name| name.as_ptr().cast_mut().cast());
    // SAFETY: `filename` is null or NUL-terminated; the lists of names are allocated and freed here.
    unsafe {
        let mut target = symlink_target(filename);
        let name = target
            .as_mut()
            .map_or(filename, |target| target.as_mut_ptr());
        reovim_base::editor_globals::set_msg_ext_skip_flush(true);
        if listing {
            native::recovery_start();
        }
        let directory = reovim_base::option_values::DIRECTORY.read();
        let dir_bytes = directory.to_bytes();
        let mut directory_buf = vec![0u8; dir_bytes.len() + 1];
        let mut rest = dir_bytes;
        let mut total = 0;
        while !rest.is_empty() {
            let (length, mut consumed) =
                reovim_base::text::copy_option_part_bytes(rest, b",", &mut directory_buf);
            consumed += reovim_base::text::skip_to_option_part_offset(&rest[consumed..]);
            rest = &rest[consumed..];
            let directory = directory_buf.as_mut_ptr();
            let mut names = [ptr::null_mut::<u8>(); 6];
            let local = *directory == b'.' && *directory.add(1) == 0;
            let count = if name.is_null() {
                for (slot, pattern) in names.iter_mut().zip([c"*.sw?", c".*.sw?", c".sw?"]) {
                    *slot = if local {
                        allocation::reovim_xstrdup(pattern.as_ptr().cast())
                    } else {
                        crate::paths::retired::entry_concat_fnames(
                            directory,
                            pattern.as_ptr().cast(),
                            true,
                        )
                    };
                }
                3
            } else if local {
                reovim_storage_recovery_names(names.as_mut_ptr(), name, true)
            } else {
                let end = directory.add(length);
                let tail = if native::after_separator(directory, end)
                    && length > 1
                    && *end.sub(1) == *end.sub(2)
                {
                    lifecycle::reovim_storage_percent_name(directory, end, name)
                } else {
                    crate::paths::retired::entry_concat_fnames(
                        directory,
                        crate::paths::retired::entry_path_tail(name),
                        true,
                    )
                };
                let count = reovim_storage_recovery_names(names.as_mut_ptr(), tail, false);
                allocation::reovim_xfree(tail.cast());
                count
            };
            let mut files = ptr::null_mut();
            let mut found = 0;
            if count != 0
                && native::expand_wildcards(
                    count,
                    names.as_mut_ptr(),
                    &mut found,
                    &mut files,
                    50i32,
                ) == 0
            {
                found = 0;
            }
            if rest.is_empty() && total + found == 0 && !filename.is_null() {
                let swap = native::modname(name, c".swp".as_ptr().cast(), true);
                if !swap.is_null() {
                    if crate::filesystem::os_path_exists(CStr::from_ptr(swap.cast())) {
                        files = allocation::reovim_xmalloc(mem::size_of::<*mut u8>()).cast();
                        *files = swap;
                        found = 1;
                    } else {
                        allocation::reovim_xfree(swap.cast());
                    }
                }
            }
            // Comparing names allocates, so this is a copy.
            let own = crate::value::window::host::curbuf_live().and_then(lifecycle::swap_file_name);
            if let Some(own) = own
                && list.is_none()
            {
                let own = own.as_ptr().cast_mut().cast();
                let mut i = 0;
                while i < found {
                    if native::path_full_compare(own, *files.add(i as usize), true, false) & 1i32
                        != 0
                    {
                        allocation::reovim_xfree((*files.add(i as usize)).cast());
                        found -= 1;
                        if found == 0 {
                            allocation::reovim_xfree(files.cast());
                        } else {
                            while i < found {
                                *files.add(i as usize) = *files.add(i as usize + 1);
                                i += 1;
                            }
                        }
                    }
                    i += 1;
                }
            }
            if ordinal > 0 {
                total += found;
                if ordinal <= total {
                    let file = *files.add((ordinal - 1 + found - total) as usize);
                    *chosen = Some(CStr::from_ptr(file.cast()).to_owned());
                    rest = &[];
                }
            } else if listing {
                native::recovery_directory(CStr::from_ptr(directory.cast()), filename.is_null());
                if found != 0 {
                    for i in 0..found {
                        total += 1;
                        native::recovery_file(
                            total,
                            CStr::from_ptr((*files.add(i as usize)).cast()),
                        );
                    }
                } else {
                    native::recovery_none();
                }
                native::ui_flush();
            } else if let Some(list) = list.as_deref_mut() {
                for i in 0..found {
                    let name = crate::paths::retired::entry_concat_fnames(
                        directory,
                        *files.add(i as usize),
                        true,
                    );
                    value::reovim_tv_list_append_allocated_string(list, name);
                }
            } else {
                total += found;
            }
            for name in names.iter().take(count as usize) {
                allocation::reovim_xfree((*name).cast());
            }
            if found > 0 {
                native::FreeWild(found, files);
            }
        }
        reovim_base::editor_globals::set_msg_ext_skip_flush(false);
        total
    }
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
