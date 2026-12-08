//! Process enumeration, process-group termination and liveness.
#[allow(unused_imports)]
use core::{ffi::c_void, ptr};

#[cfg(unix)]
const UV_ESRCH: i32 = -3;
#[cfg(windows)]
const UV_ESRCH: i32 = -4040;
#[cfg(not(windows))]
const SIGTERM: i32 = 15;

#[cfg(any(
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly"
))]
use crate::ffi::libc_ext::sysctl;
use crate::runtime_rs::uv::{error::UvError, os};

/// Extracts the NUL-terminated prefix of a fixed-size C byte buffer.
fn cstr_prefix(bytes: &[u8]) -> &[u8] {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    &bytes[..end]
}

fn read_ne_i32(row: &[u8], offset: usize) -> Option<i32> {
    let end = offset.checked_add(4)?;
    let bytes: [u8; 4] = row.get(offset..end)?.try_into().ok()?;
    Some(i32::from_ne_bytes(bytes))
}

/// Pure Safe Rust parser for BSD/Apple `kinfo_proc` byte buffers: extracts whether `pid`
/// exists in the process table and collects all direct child PIDs whose `ppid == pid`.
#[allow(dead_code)]
pub(crate) fn extract_children_from_kinfo(
    buf: &[u8],
    pid: i32,
    row_size: usize,
    pid_offset: usize,
    ppid_offset: usize,
) -> (bool, Vec<i32>) {
    if row_size == 0
        || pid_offset.checked_add(4).is_none_or(|end| end > row_size)
        || ppid_offset.checked_add(4).is_none_or(|end| end > row_size)
    {
        return (false, Vec::new());
    }
    let mut exists = false;
    let mut children = Vec::new();
    for row in buf.chunks_exact(row_size) {
        let (Some(child), Some(parent)) =
            (read_ne_i32(row, pid_offset), read_ne_i32(row, ppid_offset))
        else {
            continue;
        };
        exists |= child == pid;
        if parent == pid {
            children.push(child);
        }
    }
    (exists, children)
}

/// Pure Safe Rust parser for Linux `/proc/<pid>/task/<pid>/children` whitespace-delimited PIDs.
#[allow(dead_code)]
pub(crate) fn parse_proc_children_text(text: &str) -> Vec<i32> {
    text.split_whitespace()
        .filter_map(|tok| tok.parse::<i32>().ok())
        .collect()
}

#[cfg(any(
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly"
))]
fn children(pid: i32) -> Result<Vec<i32>, i32> {
    struct Table {
        size: usize,
        pid: usize,
        ppid: usize,
        mib_count: u32,
        mib: [i32; 6],
    }
    #[cfg(target_vendor = "apple")]
    const TABLE: Table = Table {
        size: 648,
        pid: 40,
        ppid: 560,
        mib_count: 3,
        mib: [1, 14, 0, 0, 0, 0], // CTL_KERN, KERN_PROC, KERN_PROC_ALL
    };
    #[cfg(target_os = "freebsd")]
    const TABLE: Table = Table {
        size: 1088,
        pid: 72,
        ppid: 76,
        mib_count: 3,
        mib: [1, 14, 0, 0, 0, 0],
    };
    #[cfg(target_os = "netbsd")]
    const TABLE: Table = Table {
        size: 648,
        pid: 40,
        ppid: 44,
        mib_count: 5,
        mib: [1, 47, 0, 0, 648, 0],
    };
    #[cfg(any(target_os = "openbsd", target_os = "dragonfly"))]
    const TABLE: Table = Table {
        size: 648,
        pid: 40,
        ppid: 44,
        mib_count: 3,
        mib: [1, 14, 0, 0, 0, 0],
    };
    fn sysctl_read(mib: &[i32], out: Option<&mut [u8]>) -> Option<usize> {
        let mut len = out.as_deref().map_or(0, <[u8]>::len);
        let out_ptr = out
            .map_or(ptr::null_mut(), |buf| buf.as_mut_ptr().cast::<c_void>());
        // SAFETY: `mib` has `mib.len()` valid elements (`<= u32::MAX`) and `out_ptr` is
        // either null (size query) or points to `len` writable bytes in `out`.
        let rc = unsafe {
            sysctl(
                mib.as_ptr(),
                mib.len() as u32,
                out_ptr,
                &mut len,
                ptr::null_mut(),
                0,
            )
        };
        (rc == 0).then_some(len)
    }
    let mib = &TABLE.mib[..TABLE.mib_count as usize];
    let Some(len) = sysctl_read(mib, None) else {
        return Err(2);
    };
    let mut procs = vec![0u8; len];
    let Some(actual_len) = sysctl_read(mib, Some(&mut procs)) else {
        return Err(2);
    };
    procs.truncate(actual_len);
    let (exists, list) =
        extract_children_from_kinfo(&procs, pid, TABLE.size, TABLE.pid, TABLE.ppid);
    if exists { Ok(list) } else { Err(1) }
}
#[cfg(any(target_os = "linux", target_os = "android"))]
fn children(pid: i32) -> Result<Vec<i32>, i32> {
    let path = format!("/proc/{pid}/task/{pid}/children");
    let text = std::fs::read_to_string(path).map_err(|_| 2)?;
    Ok(parse_proc_children_text(&text))
}
#[cfg(not(any(
    target_os = "linux",
    target_os = "android",
    windows,
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly"
)))]
fn children(_: i32) -> Result<Vec<i32>, i32> {
    Ok(Vec::new())
}

pub(crate) fn os_proc_children(pid: i32, out: *mut *mut i32, count: *mut usize) -> i32 {
    if pid < 0 || out.is_null() || count.is_null() {
        return 2;
    }
    #[cfg(windows)]
    use win::children;
    let result = children(pid);
    // SAFETY: Caller passes valid non-null writable `out` and `count` pointers; `xmalloc`
    // allocation transfers ownership to the C/Neovim caller when status == 0.
    unsafe {
        *out = ptr::null_mut();
        *count = 0;
        match result {
            Ok(pids) => {
                if !pids.is_empty() {
                    let buf =
                        crate::allocation::xmalloc(pids.len() * size_of::<i32>()).cast::<i32>();
                    ptr::copy_nonoverlapping(pids.as_ptr(), buf, pids.len());
                    *out = buf;
                    *count = pids.len();
                }
                0
            }
            Err(status) => status,
        }
    }
}

/// Checks whether process `pid` is currently running via `uv_kill(pid, 0)`.
pub extern "C" fn os_proc_running(pid: i32) -> bool {
    os::kill(pid, 0) != Err(UvError(UV_ESRCH))
}

/// Signals the process group led by `pid`.
pub extern "C" fn os_proc_tree_kill(pid: i32, sig: i32) -> bool {
    #[cfg(not(windows))]
    {
        if pid == 0 {
            return false;
        }
        let name = if sig == SIGTERM { "SIGTERM" } else { "SIGKILL" };
        // SAFETY: `log_fmt` accepts a null filename and static C function name.
        unsafe {
            crate::logging::log_fmt(
                2,
                ptr::null(),
                c"os_proc_tree_kill",
                line!(),
                true,
                format_args!("sending {name} to PID {}", pid.wrapping_neg()),
            );
        }
        os::kill(pid.wrapping_neg(), sig).is_ok()
    }
    #[cfg(windows)]
    {
        // SAFETY: `log_fmt` accepts a null filename and static C function name.
        unsafe {
            if pid > 0 {
                crate::logging::log_fmt(
                    2,
                    ptr::null(),
                    c"os_proc_tree_kill",
                    line!(),
                    true,
                    format_args!("terminating process tree: {pid}"),
                );
            } else {
                crate::logging::log_fmt(
                    4,
                    ptr::null(),
                    c"os_proc_tree_kill",
                    line!(),
                    true,
                    format_args!("invalid pid: {pid}"),
                );
            }
        }
        pid > 0 && win::kill_tree(pid as u32, sig)
    }
}

#[cfg(windows)]
pub(crate) use win::os_proc_info;

#[cfg(windows)]
mod win {
    use super::*;
    use crate::{allocation::Arena, decoration::ApiDict, script::api_object as vim};
    type Handle = *mut c_void;
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Process {
        size: u32,
        uses: u32,
        pid: u32,
        default_heap: usize,
        module: u32,
        threads: u32,
        ppid: u32,
        priority: i32,
        flags: u32,
        name: [u8; 260],
    }
    impl Default for Process {
        fn default() -> Self {
            Self {
                size: size_of::<Self>() as u32,
                uses: 0,
                pid: 0,
                default_heap: 0,
                module: 0,
                threads: 0,
                ppid: 0,
                priority: 0,
                flags: 0,
                name: [0; 260],
            }
        }
    }
    impl Process {
        fn name_bytes(&self) -> &[u8] {
            cstr_prefix(&self.name)
        }
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
        fn Process32First(h: Handle, entry: *mut Process) -> i32;
        fn Process32Next(h: Handle, entry: *mut Process) -> i32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn TerminateProcess(h: Handle, status: u32) -> i32;
        fn CloseHandle(h: Handle) -> i32;
    }
    const PROCESS_ALL_ACCESS: u32 = 0x001F_0FFF;
    struct OwnedHandle(Handle);
    impl OwnedHandle {
        fn open_process(pid: u32) -> Option<Self> {
            // SAFETY: `OpenProcess` is a standard Win32 syscall taking a PID integer.
            let h = unsafe { OpenProcess(PROCESS_ALL_ACCESS, 0, pid) };
            (!h.is_null()).then_some(Self(h))
        }
        fn as_raw(&self) -> Handle {
            self.0
        }
        fn terminate(&self, exit_code: u32) -> bool {
            // SAFETY: `self.0` is a valid open process handle owned by `Self`.
            unsafe { TerminateProcess(self.0, exit_code) != 0 }
        }
    }
    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            // SAFETY: `self.0` is an open Win32 handle owned by `Self`.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
    struct Snapshot(OwnedHandle);
    impl Snapshot {
        fn new() -> Option<Self> {
            // SAFETY: `CreateToolhelp32Snapshot` takes constant flags and returns INVALID_HANDLE_VALUE on error.
            let h = unsafe { CreateToolhelp32Snapshot(2, 0) };
            if h.addr() == usize::MAX || h.is_null() {
                None
            } else {
                Some(Self(OwnedHandle(h)))
            }
        }
        fn iter(&self) -> SnapshotIter<'_> {
            SnapshotIter {
                snap: self,
                entry: Process::default(),
                started: false,
            }
        }
    }
    struct SnapshotIter<'a> {
        snap: &'a Snapshot,
        entry: Process,
        started: bool,
    }
    impl Iterator for SnapshotIter<'_> {
        type Item = Process;
        fn next(&mut self) -> Option<Self::Item> {
            let step: unsafe extern "system" fn(Handle, *mut Process) -> i32 = if !self.started {
                self.started = true;
                Process32First
            } else {
                Process32Next
            };
            // SAFETY: `self.snap.0` is a valid open Toolhelp32 snapshot handle and
            // `self.entry` is initialized with `size == size_of::<Process>()`.
            if unsafe { step(self.snap.0.as_raw(), &mut self.entry) == 0 } {
                return None;
            }
            Some(self.entry)
        }
    }
    pub(super) fn kill_tree(pid: u32, sig: i32) -> bool {
        let Some(proc) = OwnedHandle::open_process(pid) else {
            return false;
        };
        if pid != 0
            && let Some(snapshot) = Snapshot::new()
        {
            for entry in snapshot.iter() {
                if entry.ppid == pid {
                    kill_tree(entry.pid, sig);
                }
            }
        }
        proc.terminate(sig as u32)
    }
    pub(super) fn children(pid: i32) -> Result<Vec<i32>, i32> {
        let Some(snapshot) = Snapshot::new() else {
            return Err(2);
        };
        let mut iter = snapshot.iter();
        let Some(first) = iter.next() else {
            return Err(2);
        };
        let target_ppid = pid as u32;
        let list = core::iter::once(first)
            .chain(iter)
            .filter(|entry| entry.ppid == target_ppid)
            .map(|entry| entry.pid as i32)
            .collect();
        Ok(list)
    }
    pub use reovim_os_proc_info as os_proc_info;
    pub(crate) fn reovim_os_proc_info(pid: i32, arena: *mut Arena) -> ApiDict {
        if arena.is_null() {
            return vim::empty_dict();
        }
        let Some(snapshot) = Snapshot::new() else {
            return vim::empty_dict();
        };
        let Some(entry) = snapshot.iter().find(|entry| entry.pid == pid as u32) else {
            return vim::empty_dict();
        };
        let name = entry.name_bytes();
        // SAFETY: `arena` is a valid non-null arena pointer from the caller, `out` has
        // capacity 3 for the three `put` calls, and `name` points into `entry.name` which
        // outlives `reovim_upcall_l6a_arena_string` (which copies the bytes into `arena`).
        unsafe {
            let mut out = crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_arena_dict(arena, 3);
            vim::put(&mut out, c"pid", vim::integer(i64::from(pid)));
            vim::put(
                &mut out,
                c"ppid",
                vim::integer(i64::from(entry.ppid as i32)),
            );
            let api_name = vim::ApiString {
                data: name.as_ptr().cast_mut(),
                size: name.len(),
            };
            vim::put(
                &mut out,
                c"name",
                vim::string(crate::upcalls_l6_api::reovim_upcall_l6a_arena_string(
                    arena, api_name,
                )),
            );
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{cstr_prefix, extract_children_from_kinfo, parse_proc_children_text};

    #[test]
    fn extract_children_from_kinfo_finds_parent_and_direct_children() {
        let row_size = 16;
        let mut buf = vec![0u8; row_size * 3];
        // Row 0: pid=100, ppid=1
        buf[4..8].copy_from_slice(&100i32.to_ne_bytes());
        buf[8..12].copy_from_slice(&1i32.to_ne_bytes());
        // Row 1: pid=101, ppid=100
        buf[row_size + 4..row_size + 8].copy_from_slice(&101i32.to_ne_bytes());
        buf[row_size + 8..row_size + 12].copy_from_slice(&100i32.to_ne_bytes());
        // Row 2: pid=102, ppid=100
        buf[row_size * 2 + 4..row_size * 2 + 8].copy_from_slice(&102i32.to_ne_bytes());
        buf[row_size * 2 + 8..row_size * 2 + 12].copy_from_slice(&100i32.to_ne_bytes());

        assert_eq!(
            extract_children_from_kinfo(&buf, 100, row_size, 4, 8),
            (true, vec![101, 102])
        );
        assert_eq!(
            extract_children_from_kinfo(&buf, 999, row_size, 4, 8),
            (false, vec![])
        );
        assert_eq!(
            extract_children_from_kinfo(&buf, 100, 0, 4, 8),
            (false, vec![])
        );
        assert_eq!(
            extract_children_from_kinfo(&buf, 100, row_size, usize::MAX, 8),
            (false, vec![])
        );
    }

    #[test]
    fn parse_proc_children_text_parses_whitespace_separated_pids() {
        assert_eq!(parse_proc_children_text(""), Vec::<i32>::new());
        assert_eq!(parse_proc_children_text("12 34\t56\n"), vec![12, 34, 56]);
        assert_eq!(parse_proc_children_text("10 bad 20"), vec![10, 20]);
    }

    #[test]
    fn cstr_prefix_stops_at_first_nul_or_slice_end() {
        assert_eq!(cstr_prefix(b"nvim.exe\0garbage"), b"nvim.exe");
        assert_eq!(cstr_prefix(b"\0ignored"), b"");
        assert_eq!(cstr_prefix(b"unterminated"), b"unterminated");
    }
}
