//! A Vim script read into memory once for `:source` (RS-018).
//!
//! The old path read each line through stdio `fgets`. The whole file is now read through its
//! descriptor once, and the line reader hands out lines from that buffer, keeping the exact
//! `fgets` contract (stop after `\n` or at `capacity - 1` bytes, NUL-terminate).

use std::{
    ffi::c_void,
    sync::atomic::{AtomicU64, Ordering},
};

static MEMORY_LINE_READS: AtomicU64 = AtomicU64::new(0);
static SCRIPT_FILE_READS: AtomicU64 = AtomicU64::new(0);

pub fn dump_source_stats() {
    if let Ok(path) = std::env::var("RVI_SOURCE_STATS_PATH")
        && !path.is_empty()
    {
        let lines = MEMORY_LINE_READS.load(Ordering::Relaxed);
        let files = SCRIPT_FILE_READS.load(Ordering::Relaxed);
        let _ = std::fs::write(
            &path,
            format!("{{\"script_file_reads\":{files},\"memory_line_reads\":{lines}}}\n"),
        );
    }
}

pub(super) struct ScriptBytes {
    /// Open descriptor until the first line is asked for; -1 once read. Intercepted runtime
    /// scripts are opened but never read, so they cost no read.
    fd: i32,
    data: Box<[u8]>,
    pos: usize,
}

impl ScriptBytes {
    pub(super) fn from_fd(fd: i32) -> Self {
        Self {
            fd,
            data: Box::default(),
            pos: 0,
        }
    }

    /// Reads all of `fd` and closes it. A read error ends the script there, as `fgets` did.
    fn read_all(&mut self) {
        use crate::ffi::libc_ext::{close, read};
        let fd = self.fd;
        if fd < 0 {
            return;
        }
        let mut data = Vec::with_capacity(8192);
        loop {
            if data.capacity() - data.len() < 4096 {
                data.reserve(data.capacity());
            }
            let spare = data.spare_capacity_mut();
            // SAFETY: `fd` is open and owned by this call; `spare` is writable for its length.
            let n = unsafe { read(fd, spare.as_mut_ptr().cast(), spare.len()) };
            if n > 0 {
                // SAFETY: `read` initialized the first `n` spare bytes.
                unsafe { data.set_len(data.len() + n as usize) };
            } else if n < 0
                && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted
            {
                continue;
            } else {
                break;
            }
        }
        // SAFETY: `fd` was opened by the caller for this read and is closed exactly once.
        unsafe { close(fd) };
        self.fd = -1;
        SCRIPT_FILE_READS.fetch_add(1, Ordering::Relaxed);
        self.data = data.into_boxed_slice();
    }

    /// `fgets` on the in-memory script: returns false at end of file.
    fn next_line_into(&mut self, dest: &mut [u8]) -> bool {
        self.read_all();
        let rest = &self.data[self.pos..];
        if rest.is_empty() || dest.is_empty() {
            return false;
        }
        let room = dest.len() - 1;
        let take = rest[..rest.len().min(room)]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(rest.len().min(room), |nl| nl + 1);
        dest[..take].copy_from_slice(&rest[..take]);
        dest[take] = 0;
        self.pos += take;
        take != 0
    }
}

/// Line reader for `Reader::read`: `script` is a `ScriptBytes` from `reovim_open_script`.
pub(super) unsafe extern "C" fn script_read_line(
    script: *mut c_void,
    buf: *mut u8,
    capacity: i32,
) -> i32 {
    if capacity <= 0 {
        return 0;
    }
    // SAFETY: the source cookie stores only `ScriptBytes` pointers in its file slot, and the
    // reader passes a buffer with `capacity` writable bytes.
    unsafe {
        MEMORY_LINE_READS.fetch_add(1, Ordering::Relaxed);
        let script = &mut *script.cast::<ScriptBytes>();
        let dest = core::slice::from_raw_parts_mut(buf, capacity as usize);
        i32::from(script.next_line_into(dest))
    }
}

/// Frees a script returned by `reovim_open_script`.
pub(super) unsafe fn close_script(script: *mut c_void) {
    // SAFETY: `script` came from `Box::into_raw` in `reovim_open_script` and is freed once.
    let script = unsafe { Box::from_raw(script.cast::<ScriptBytes>()) };
    if script.fd >= 0 {
        // SAFETY: the descriptor was never read, so it is still open and owned by `script`.
        unsafe { crate::ffi::libc_ext::close(script.fd) };
    }
}

#[cfg(test)]
mod tests {
    use super::ScriptBytes;

    fn lines(data: &[u8], cap: usize) -> Vec<Vec<u8>> {
        let mut s = ScriptBytes {
            fd: -1,
            data: data.into(),
            pos: 0,
        };
        let mut buf = vec![0xAA; cap];
        let mut out = Vec::new();
        while s.next_line_into(&mut buf) {
            let n = buf.iter().position(|&b| b == 0).unwrap();
            out.push(buf[..n].to_vec());
        }
        out
    }

    #[test]
    fn matches_fgets_contract() {
        assert_eq!(lines(b"ab\ncd", 8), [b"ab\n".to_vec(), b"cd".to_vec()]);
        assert_eq!(
            lines(b"abcdef\n", 4),
            [b"abc".to_vec(), b"def".to_vec(), b"\n".to_vec()]
        );
        assert_eq!(lines(b"\n\n", 8), [b"\n".to_vec(), b"\n".to_vec()]);
        assert!(lines(b"", 8).is_empty());
    }
}
