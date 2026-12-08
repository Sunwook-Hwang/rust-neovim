//! Per-editor private temporary directory, name counter, and directory lock.
use super::{
    operations::{mkdtemp, reovim_os_mkdir, reovim_os_rmdir},
    reovim_os_file_owned, reovim_os_getperm, reovim_os_isdir,
};
use crate::allocation::reovim_xmemdupz;
use crate::environment::{reovim_expand_env, reovim_os_env_exists, reovim_os_get_username};
use crate::fileio::retired::{
    MAXPATHL, TEMP_CANDIDATES, TEMP_FILE_PATH_MAXLEN, TempLogEvent, temp_log as log, temp_mask,
    vim_tempdir_dp,
};
use core::{cell::RefCell, ffi::CStr, ptr};
use std::io::Write;

/// Safe Rust state for the per-editor private temporary directory, replacing raw
/// `VIM_TEMPDIR: SyncCell<*mut u8>`, `DISAPPEARED`, and `COUNT` globals.
#[derive(Debug, Default)]
struct TempDirState {
    /// NUL-terminated directory path ending with the native path separator.
    /// Stored as a boxed slice so its address remains stable while live.
    dir: Option<Box<[u8]>>,
    disappeared: i32,
    count: u64,
}

impl TempDirState {
    fn dir_ptr(&self) -> *mut u8 {
        self.dir
            .as_deref()
            .map_or(ptr::null_mut(), |b| b.as_ptr().cast_mut())
    }

    fn set_dir(&mut self, full_path: &[u8], trailing_sep: Option<u8>) {
        let mut buf = Vec::with_capacity(full_path.len() + usize::from(trailing_sep.is_some()) + 1);
        buf.extend_from_slice(full_path);
        if let Some(sep) = trailing_sep {
            buf.push(sep);
        }
        buf.push(0);
        self.dir = Some(buf.into_boxed_slice());
    }

    fn record_disappeared(&mut self) -> i32 {
        self.disappeared += 1;
        self.disappeared
    }

    fn clear_dir(&mut self) {
        self.dir = None;
    }

    fn take_dir_without_trailing_sep(&mut self) -> Option<Vec<u8>> {
        let boxed = self.dir.take()?;
        let mut bytes = boxed.into_vec();
        if bytes.last() == Some(&0) {
            bytes.pop();
        }
        if bytes.last().is_some_and(|&b| b == b'/' || b == b'\\') {
            bytes.pop();
        }
        bytes.push(0);
        Some(bytes)
    }

    fn next_tempname_bytes(&mut self) -> Option<Vec<u8>> {
        let dir = self.dir.as_deref()?;
        let prefix = &dir[..dir.len().saturating_sub(1)];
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
    let dir_ptr = TEMP_DIR.with(|cell| cell.borrow().dir_ptr());
    if dir_ptr.is_null() {
        return;
    }
    // SAFETY: `vim_tempdir_dp` is main-thread module state and `dir_ptr` is NUL-terminated.
    unsafe {
        if vim_tempdir_dp
            .load(core::sync::atomic::Ordering::Relaxed)
            .is_null()
        {
            let dir = crate::ffi::libc_ext::opendir(dir_ptr);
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
                .then(|| crate::paths::native::native_separator());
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
            if !reovim_os_isdir(data) {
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
            reovim_os_mkdir(data, 0o700);
            let owned = reovim_os_file_owned(data);
            let is_dir = reovim_os_isdir(data);
            let perm = if cfg!(unix) {
                reovim_os_getperm(data)
            } else {
                0o700
            };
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
                    reovim_os_rmdir(created_cstr.as_ptr().cast());
                }
            }
        }
        temp_mask(mask);
    }
}

/// `vim_gettempdir()`: the private temp directory, created on first use.
pub unsafe fn get() -> *mut u8 {
    let cur = TEMP_DIR.with(|cell| cell.borrow().dir_ptr());
    // SAFETY: `cur` is either null or a live NUL-terminated path owned by `TEMP_DIR`.
    unsafe {
        if cur.is_null() || !reovim_os_isdir(cur) {
            if !cur.is_null() {
                let count = TEMP_DIR.with(|cell| cell.borrow_mut().record_disappeared());
                let event = if count == 1 {
                    TempLogEvent::Disappeared
                } else {
                    TempLogEvent::DisappearedNotice(count)
                };
                let cur_str = CStr::from_ptr(cur.cast()).to_str().unwrap_or("");
                log(event, cur_str, "");
                TEMP_DIR.with(|cell| cell.borrow_mut().clear_dir());
            }
            make();
        }
    }
    TEMP_DIR.with(|cell| cell.borrow().dir_ptr())
}

/// `vim_tempname()`: a fresh name inside the private temp directory.
pub unsafe fn tempname() -> *mut u8 {
    // SAFETY: Ensures `TEMP_DIR` is initialized and returns a caller-owned NUL-terminated copy.
    unsafe {
        if get().is_null() {
            return ptr::null_mut();
        }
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
        assert!(state.dir_ptr().is_null());
        assert!(state.next_tempname_bytes().is_none());
        assert!(state.take_dir_without_trailing_sep().is_none());

        state.set_dir(b"/tmp/nvim.user/abc", Some(b'/'));
        assert!(!state.dir_ptr().is_null());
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
        assert!(state.dir_ptr().is_null());

        state.set_dir(b"/tmp/already/", None);
        state.clear_dir();
        assert!(state.dir_ptr().is_null());
    }
}
