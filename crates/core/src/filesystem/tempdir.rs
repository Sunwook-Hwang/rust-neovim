//! Per-editor private temporary directory, name counter, and directory lock.
use super::{
    file_owned,
    operations::{mkdtemp, os_mkdir, os_rmdir},
    os_getperm, os_isdir,
};
use crate::allocation::reovim_xmemdupz;
use crate::environment::{reovim_expand_env, reovim_os_env_exists, reovim_os_get_username};
use crate::fileio::retired::{
    MAXPATHL, TEMP_CANDIDATES, TEMP_FILE_PATH_MAXLEN, TempLogEvent, temp_log as log, temp_mask,
    vim_tempdir_dp,
};
use core::{cell::RefCell, ffi::CStr, ptr};
use std::{ffi::CString, io::Write};

/// Safe Rust state for the per-editor private temporary directory, replacing raw
/// `VIM_TEMPDIR: SyncCell<*mut u8>`, `DISAPPEARED`, and `COUNT` globals.
#[derive(Debug, Default)]
struct TempDirState {
    /// The directory, ending in a path separator.
    dir: Option<CString>,
    disappeared: i32,
    count: u64,
}

impl TempDirState {
    fn set_dir(&mut self, full_path: &[u8], trailing_sep: Option<u8>) {
        let mut buf = Vec::with_capacity(full_path.len() + 2);
        buf.extend_from_slice(full_path);
        buf.extend(trailing_sep);
        self.dir = CString::new(buf).ok();
    }

    fn record_disappeared(&mut self) -> i32 {
        self.disappeared += 1;
        self.disappeared
    }

    fn take_dir_without_trailing_sep(&mut self) -> Option<Vec<u8>> {
        let mut bytes = self.dir.take()?.into_bytes();
        if bytes.last().is_some_and(|&b| b == b'/' || b == b'\\') {
            bytes.pop();
        }
        bytes.push(0);
        Some(bytes)
    }

    fn next_tempname_bytes(&mut self) -> Option<Vec<u8>> {
        let prefix = self.dir.as_deref()?.to_bytes();
        let counter = self.count;
        self.count = counter.wrapping_add(1);
        let mut name = Vec::with_capacity(prefix.len() + 20);
        name.extend_from_slice(prefix);
        write!(name, "{counter}").ok()?;
        Some(name)
    }
}

thread_local! {
    static TEMP_DIR: RefCell<TempDirState> = RefCell::new(TempDirState::default());
}

pub(crate) fn take_dir_for_delete() -> Option<Vec<u8>> {
    TEMP_DIR.with(|cell| cell.borrow_mut().take_dir_without_trailing_sep())
}

#[cfg(unix)]
fn open_dir() {
    let Some(dir) = TEMP_DIR.with(|cell| cell.borrow().dir.clone()) else {
        return;
    };
    // SAFETY: `vim_tempdir_dp` is main-thread module state and `dir` is NUL-terminated.
    unsafe {
        if vim_tempdir_dp
            .load(core::sync::atomic::Ordering::Relaxed)
            .is_null()
        {
            let dir = crate::ffi::libc_ext::opendir(dir.as_ptr().cast());
            if !dir.is_null() {
                vim_tempdir_dp.store(dir, core::sync::atomic::Ordering::Relaxed);
                crate::fileio::retired::temp_lock(dir);
            }
        }
    }
}

#[cfg(not(unix))]
fn open_dir() {}

fn set(name: &CStr) -> bool {
    let mut tmp = vec![0u8; MAXPATHL + 2];
    // SAFETY: `name` is a valid NUL-terminated CStr; `tmp` has capacity `MAXPATHL + 2`.
    unsafe {
        crate::paths::native::full_into(name.as_ptr().cast(), tmp.as_mut_ptr(), MAXPATHL);
        let len = CStr::from_ptr(tmp.as_ptr().cast()).to_bytes().len();
        let trailing_sep =
            (!crate::paths::native::after_separator(tmp.as_ptr(), tmp.as_ptr().add(len)))
                .then(crate::paths::native::native_separator);
        TEMP_DIR.with(|cell| cell.borrow_mut().set_dir(&tmp[..len], trailing_sep));
        open_dir();
    }
    true
}

fn make() {
    // SAFETY: Creates the editor's private temp directory on the main thread using valid local buffers.
    unsafe {
        let mut username = [0u8; 40];
        reovim_os_get_username(username.as_mut_ptr(), username.len());
        for byte in &mut username {
            if matches!(*byte, b'/' | b'\\') {
                *byte = b'_';
            }
        }
        let user_cstr = CStr::from_ptr(username.as_ptr().cast());
        let user = user_cstr.to_bytes();
        let user_str = user_cstr.to_str().unwrap_or("");
        let capacity = TEMP_FILE_PATH_MAXLEN;
        let mask = temp_mask(0o077);
        let mut tmp = vec![0u8; capacity];
        let data = tmp.as_mut_ptr();
        let append_sep = |n: &mut usize| {
            if !crate::paths::native::after_separator(data, data.add(*n)) {
                *data.add(*n) = crate::paths::native::native_separator();
                *n += 1;
                *data.add(*n) = 0;
            }
        };
        for &dir in &TEMP_CANDIDATES {
            let mut n = reovim_expand_env(dir, data, (capacity - 64) as i32);
            if !CStr::from_bytes_until_nul(&tmp).is_ok_and(os_isdir) {
                if CStr::from_ptr(dir.cast()) == c"$TMPDIR" {
                    let event = if reovim_os_env_exists(c"TMPDIR".as_ptr().cast(), true) {
                        TempLogEvent::TmpdirNotDir
                    } else {
                        TempLogEvent::TmpdirUnset
                    };
                    let data_str = CStr::from_ptr(data.cast()).to_str().unwrap_or("");
                    log(event, data_str, user_str);
                }
                continue;
            }
            append_sep(&mut n);
            {
                let mut rest = &mut tmp[n..];
                rest.write_all(b"nvim.").unwrap();
                rest.write_all(user).unwrap();
                rest.write_all(&[0]).unwrap();
            }
            n += 5 + user.len();
            let root = CStr::from_bytes_until_nul(&tmp).unwrap_or(c"");
            os_mkdir(root, 0o700);
            let owned = file_owned(root);
            let is_dir = os_isdir(root);
            let perm = if cfg!(unix) { os_getperm(root) } else { 0o700 };
            if is_dir && owned && (perm & 0o777) == 0o700 {
                append_sep(&mut n);
            } else {
                let data_str = CStr::from_ptr(data.cast()).to_str().unwrap_or("");
                if !owned {
                    log(TempLogEvent::RootNotOwned, data_str, user_str);
                } else if !is_dir {
                    log(TempLogEvent::RootNotDir, data_str, user_str);
                }
                if (perm & 0o777) != 0o700 {
                    log(TempLogEvent::RootBadPerms(perm), data_str, user_str);
                }
                n -= user.len();
            }
            tmp[n..n + 7].copy_from_slice(b"XXXXXX\0");
            let template_cstr = CStr::from_bytes_until_nul(&tmp[..=n + 6]).unwrap_or(c"");
            match mkdtemp(template_cstr) {
                Err(result) => {
                    let data_str = template_cstr.to_str().unwrap_or("");
                    log(TempLogEvent::CreateFailed(result), data_str, user_str);
                    continue;
                }
                Ok(created_nul) => {
                    let created_cstr = CStr::from_bytes_until_nul(&created_nul).unwrap_or(c"");
                    if set(created_cstr) {
                        break;
                    }
                    os_rmdir(created_cstr);
                }
            }
        }
        temp_mask(mask);
    }
}

/// Makes the private temp directory when there is none, or when somebody removed it.
fn ensure() {
    if TEMP_DIR.with(|cell| cell.borrow().dir.as_deref().is_some_and(os_isdir)) {
        return;
    }
    if let Some(gone) = TEMP_DIR.with(|cell| cell.borrow_mut().dir.take()) {
        let count = TEMP_DIR.with(|cell| cell.borrow_mut().record_disappeared());
        let event = if count == 1 {
            TempLogEvent::Disappeared
        } else {
            TempLogEvent::DisappearedNotice(count)
        };
        log(event, gone.to_str().unwrap_or(""), "");
    }
    make();
}

/// `vim_gettempdir()`: the private temp directory, ending in a separator; created on first use.
pub fn get() -> Option<CString> {
    ensure();
    TEMP_DIR.with(|cell| cell.borrow().dir.clone())
}

/// `vim_tempname()`: a fresh name inside the private temp directory.
pub unsafe fn tempname() -> *mut u8 {
    // SAFETY: Ensures `TEMP_DIR` is initialized and returns a caller-owned NUL-terminated copy.
    unsafe {
        ensure();
        let Some(name) = TEMP_DIR.with(|cell| cell.borrow_mut().next_tempname_bytes()) else {
            return ptr::null_mut();
        };
        reovim_xmemdupz(name.as_ptr().cast(), name.len()).cast()
    }
}

#[cfg(test)]
mod tests {
    use super::TempDirState;

    #[test]
    fn temp_dir_state_tracks_path_counter_disappearance_and_delete_strip() {
        let mut state = TempDirState::default();
        assert!(state.next_tempname_bytes().is_none());
        assert!(state.take_dir_without_trailing_sep().is_none());

        state.set_dir(b"/tmp/nvim.user/abc", Some(b'/'));
        assert_eq!(state.dir.as_deref(), Some(c"/tmp/nvim.user/abc/"));
        assert_eq!(
            state.next_tempname_bytes().as_deref(),
            Some(b"/tmp/nvim.user/abc/0".as_slice())
        );
        assert_eq!(
            state.next_tempname_bytes().as_deref(),
            Some(b"/tmp/nvim.user/abc/1".as_slice())
        );

        assert_eq!(state.record_disappeared(), 1);
        assert_eq!(state.record_disappeared(), 2);

        let del = state.take_dir_without_trailing_sep().unwrap();
        assert_eq!(del, b"/tmp/nvim.user/abc\0");
        assert_eq!(state.dir, None);

        state.set_dir(b"/tmp/already/", None);
        assert_eq!(state.dir.as_deref(), Some(c"/tmp/already/"));
    }
}
