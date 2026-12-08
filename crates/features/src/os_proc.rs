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
    if row_size == 0 || pid_offset + 4 > row_size || ppid_offset + 4 > row_size {
        return (false, Vec::new());
    }
    let mut exists = false;
    let mut children = Vec::new();
    for row in buf.chunks_exact(row_size) {
        let child = i32::from_ne_bytes(row[pid_offset..pid_offset + 4].try_into().unwrap());
        let parent = i32::from_ne_bytes(row[ppid_offset..ppid_offset + 4].try_into().unwrap());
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
    let mut len = 0usize;
    let load = |out: *mut c_void, len: *mut usize| {
        // SAFETY: `TABLE.mib` has at least `TABLE.mib_count` entries and `out` has `*len` writable bytes (or is null for size query).
        unsafe {
            sysctl(
                TABLE.mib.as_ptr(),
                TABLE.mib_count,
                out,
                len,
                ptr::null_mut(),
                0,
            )
        }
    };
    if load(ptr::null_mut(), &mut len) != 0 {
        return Err(2);
    }
    let mut procs = vec![0u8; len];
    if load(procs.as_mut_ptr().cast(), &mut len) != 0 {
        return Err(2);
    }
    procs.truncate(len);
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
    if pid < 0 {
        return 2;
    }
    #[cfg(windows)]
    use win::children;
    // SAFETY: Caller passes valid writable `out` and `count` pointers; `xmalloc` allocation
    // transfers ownership to the C/Neovim caller when status == 0.
    unsafe {
        *out = ptr::null_mut();
        *count = 0;
        match children(pid) {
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

#[cfg(windows)]
unsafe extern "C" fn reovim_os_proc_children(
    pid: i32,
    out: *mut *mut i32,
    count: *mut usize,
) -> i32 {
    unsafe { os_proc_children(pid, out, count) }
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
    // SAFETY: Windows process APIs get only a positive pid and a signal value; logging takes static C strings.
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
            win::kill_tree(pid as u32, sig)
        } else {
            crate::logging::log_fmt(
                4,
                ptr::null(),
                c"os_proc_tree_kill",
                line!(),
                true,
                format_args!("invalid pid: {pid}"),
            );
            false
        }
    }
}

#[cfg(windows)]
unsafe extern "C" fn reovim_os_proc_tree_kill(
    pid: i32,
    sig: i32,
    log: unsafe extern "C" fn(i32, i32),
) -> bool {
    unsafe {
        log(pid, sig);
        if pid <= 0 {
            return false;
        }
        win::kill_tree(pid as u32, sig)
    }
}
#[cfg(windows)]
mod win {
    use super::*;
    use crate::{allocation::Arena, decoration::ApiDict, script::api_object as vim};
    type Handle = *mut c_void;
    #[repr(C)]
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
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetProcessId(h: Handle) -> u32;
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
        fn Process32First(h: Handle, entry: *mut Process) -> i32;
        fn Process32Next(h: Handle, entry: *mut Process) -> i32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn TerminateProcess(h: Handle, status: u32) -> i32;
        fn CloseHandle(h: Handle) -> i32;
    }
    const PROCESS_ALL_ACCESS: u32 = 0x001F_0FFF;
    pub(super) fn open(pid: u32) -> Handle {
        // SAFETY: `OpenProcess` is a standard Win32 syscall taking a PID integer.
        unsafe { OpenProcess(PROCESS_ALL_ACCESS, 0, pid) }
    }
    struct Snapshot(Handle);
    impl Drop for Snapshot {
        fn drop(&mut self) {
            // SAFETY: `self.0` is an open Toolhelp32 snapshot handle owned by `Self`.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
    impl Snapshot {
        fn new() -> Option<Self> {
            // SAFETY: `CreateToolhelp32Snapshot` takes constant flags and returns INVALID_HANDLE_VALUE on error.
            let h = unsafe { CreateToolhelp32Snapshot(2, 0) };
            if h.addr() == usize::MAX {
                None
            } else {
                Some(Self(h))
            }
        }
        fn visit(&self, mut f: impl FnMut(&Process) -> bool) -> bool {
            // SAFETY: `self.0` is a valid Toolhelp32 snapshot handle and `entry` is initialized.
            unsafe {
                let mut entry = Process::default();
                if Process32First(self.0, &mut entry) == 0 {
                    return false;
                }
                loop {
                    if !f(&entry) || Process32Next(self.0, &mut entry) == 0 {
                        break;
                    }
                }
                true
            }
        }
    }
    pub(super) fn kill_tree(pid: u32, sig: i32) -> bool {
        // SAFETY: `open(pid)` returns null or a valid process handle closed before returning.
        unsafe {
            let h = open(pid);
            if h.is_null() {
                return false;
            }
            let killed = reovim_os_proc_tree_kill_rec(h, sig);
            CloseHandle(h);
            killed
        }
    }
    pub(super) fn children(pid: i32) -> Result<Vec<i32>, i32> {
        let mut list = Vec::new();
        let Some(snapshot) = Snapshot::new() else {
            return Err(2);
        };
        let ok = snapshot.visit(|entry| {
            if entry.ppid == pid as u32 {
                list.push(entry.pid as i32);
            }
            true
        });
        if ok { Ok(list) } else { Err(2) }
    }
    pub(super) unsafe extern "C" fn reovim_os_proc_tree_kill_rec(proc: Handle, sig: i32) -> bool {
        unsafe {
            if proc.is_null() {
                return false;
            }
            let pid = GetProcessId(proc);
            if pid != 0
                && let Some(snapshot) = Snapshot::new()
            {
                snapshot.visit(|entry| {
                    if entry.ppid == pid {
                        let h = open(entry.pid);
                        if !h.is_null() {
                            reovim_os_proc_tree_kill_rec(h, sig);
                            CloseHandle(h);
                        }
                    }
                    true
                });
            }
            TerminateProcess(proc, sig as u32) != 0
        }
    }
    pub use reovim_os_proc_info as os_proc_info;
    unsafe extern "C" fn reovim_os_proc_info(pid: i32, arena: *mut Arena) -> ApiDict {
        unsafe {
            let mut out = vim::empty_dict();
            let Some(snapshot) = Snapshot::new() else {
                return out;
            };
            snapshot.visit(|entry| {
                if entry.pid != pid as u32 {
                    return true;
                }
                out = crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_arena_dict(arena, 3);
                vim::put(&mut out, c"pid", vim::integer(i64::from(pid)));
                vim::put(
                    &mut out,
                    c"ppid",
                    vim::integer(i64::from(entry.ppid as i32)),
                );
                let name = crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_cstr_as_string(
                    entry.name.as_ptr(),
                );
                vim::put(
                    &mut out,
                    c"name",
                    vim::string(crate::upcalls_l6_api::reovim_upcall_l6a_arena_string(
                        arena, name,
                    )),
                );
                false
            });
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{extract_children_from_kinfo, parse_proc_children_text};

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
    }

    #[test]
    fn parse_proc_children_text_parses_whitespace_separated_pids() {
        assert_eq!(parse_proc_children_text(""), Vec::<i32>::new());
        assert_eq!(parse_proc_children_text("12 34\t56\n"), vec![12, 34, 56]);
        assert_eq!(parse_proc_children_text("10 bad 20"), vec![10, 20]);
    }
}
