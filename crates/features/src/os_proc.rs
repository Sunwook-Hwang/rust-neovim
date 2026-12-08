//! Process enumeration, process-group termination and liveness.
use core::ptr;

use crate::runtime_rs::uv::{error::UvError, os};

const UV_ESRCH: UvError = UvError(if cfg!(windows) { -4040 } else { -3 });
const SIGTERM: i32 = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
enum ChildrenError {
    NotFound = 1,
    Failed = 2,
}

impl ChildrenError {
    const fn status_code(self) -> i32 {
        self as i32
    }
}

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

/// Pure Safe Rust filter over `(pid, ppid)` snapshot pairs; fails when the snapshot is empty.
fn collect_children_from_pairs(
    target_pid: u32,
    mut pairs: impl Iterator<Item = (u32, u32)>,
) -> Result<Vec<i32>, ChildrenError> {
    let Some(first) = pairs.next() else {
        return Err(ChildrenError::Failed);
    };
    let list = core::iter::once(first)
        .chain(pairs)
        .filter_map(|(child_pid, ppid)| {
            (ppid == target_pid)
                .then(|| i32::try_from(child_pid).ok())
                .flatten()
        })
        .collect();
    Ok(list)
}

#[cfg(any(
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly"
))]
fn children(pid: i32) -> Result<Vec<i32>, ChildrenError> {
    use core::ffi::c_void;

    use crate::ffi::libc_ext::sysctl;

    struct KinfoLayout {
        row_size: usize,
        pid_offset: usize,
        ppid_offset: usize,
        mib: &'static [i32],
    }
    #[cfg(target_vendor = "apple")]
    const LAYOUT: KinfoLayout = KinfoLayout {
        row_size: 648,
        pid_offset: 40,
        ppid_offset: 560,
        mib: &[1, 14, 0], // CTL_KERN, KERN_PROC, KERN_PROC_ALL
    };
    #[cfg(target_os = "freebsd")]
    const LAYOUT: KinfoLayout = KinfoLayout {
        row_size: 1088,
        pid_offset: 72,
        ppid_offset: 76,
        mib: &[1, 14, 0],
    };
    #[cfg(target_os = "netbsd")]
    const LAYOUT: KinfoLayout = KinfoLayout {
        row_size: 648,
        pid_offset: 40,
        ppid_offset: 44,
        mib: &[1, 47, 0, 0, 648],
    };
    #[cfg(any(target_os = "openbsd", target_os = "dragonfly"))]
    const LAYOUT: KinfoLayout = KinfoLayout {
        row_size: 648,
        pid_offset: 40,
        ppid_offset: 44,
        mib: &[1, 14, 0],
    };

    fn sysctl_read(mib: &[i32], out: Option<&mut [u8]>) -> Option<usize> {
        let mib_len = u32::try_from(mib.len()).ok()?;
        let mut len = out.as_deref().map_or(0, <[u8]>::len);
        let out_ptr = out.map_or(ptr::null_mut(), |buf| buf.as_mut_ptr().cast::<c_void>());
        // SAFETY: `mib` has `mib_len` valid elements and `out_ptr` is either null
        // (size query) or points to `len` writable bytes in `out`.
        let rc = unsafe { sysctl(mib.as_ptr(), mib_len, out_ptr, &mut len, ptr::null_mut(), 0) };
        (rc == 0).then_some(len)
    }

    let len = sysctl_read(LAYOUT.mib, None).ok_or(ChildrenError::Failed)?;
    let mut procs = vec![0u8; len];
    let actual_len = sysctl_read(LAYOUT.mib, Some(&mut procs)).ok_or(ChildrenError::Failed)?;
    procs.truncate(actual_len);
    let (exists, list) = extract_children_from_kinfo(
        &procs,
        pid,
        LAYOUT.row_size,
        LAYOUT.pid_offset,
        LAYOUT.ppid_offset,
    );
    if exists {
        Ok(list)
    } else {
        Err(ChildrenError::NotFound)
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn children(pid: i32) -> Result<Vec<i32>, ChildrenError> {
    let path = format!("/proc/{pid}/task/{pid}/children");
    let text = std::fs::read_to_string(path).map_err(|_| ChildrenError::Failed)?;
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
fn children(_: i32) -> Result<Vec<i32>, ChildrenError> {
    Ok(Vec::new())
}

pub(crate) fn os_proc_children(pid: i32, out: *mut *mut i32, count: *mut usize) -> i32 {
    if pid < 0 || out.is_null() || count.is_null() {
        return ChildrenError::Failed.status_code();
    }
    #[cfg(windows)]
    use win::children;
    let (pids, status) = match children(pid) {
        Ok(pids) => (pids, 0),
        Err(err) => (Vec::new(), err.status_code()),
    };
    let byte_len = pids.len().checked_mul(size_of::<i32>());
    // SAFETY: Caller passes valid non-null writable `out` and `count` pointers; `xmalloc`
    // allocation transfers ownership to the C/Neovim caller when status == 0.
    unsafe {
        *out = ptr::null_mut();
        *count = 0;
        if let Some(bytes) = byte_len.filter(|&b| b > 0) {
            let buf = crate::allocation::xmalloc(bytes).cast::<i32>();
            if !buf.is_null() {
                ptr::copy_nonoverlapping(pids.as_ptr(), buf, pids.len());
                *out = buf;
                *count = pids.len();
            }
        }
    }
    status
}

/// Checks whether process `pid` is currently running via `uv_kill(pid, 0)`.
pub extern "C" fn os_proc_running(pid: i32) -> bool {
    os::kill(pid, 0) != Err(UV_ESRCH)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TargetOs {
    Unix,
    Windows,
}

impl TargetOs {
    const fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Unix
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KillTarget {
    UnixPgid(i32),
    WindowsPid(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TreeKillLog {
    UnixSignal {
        signal_name: &'static str,
        pgid: i32,
    },
    WindowsTerminate {
        pid: u32,
    },
    WindowsInvalidPid {
        pid: i32,
    },
}

impl TreeKillLog {
    const fn level(self) -> i32 {
        match self {
            Self::UnixSignal { .. } | Self::WindowsTerminate { .. } => 2,
            Self::WindowsInvalidPid { .. } => 4,
        }
    }
}

impl core::fmt::Display for TreeKillLog {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match *self {
            Self::UnixSignal { signal_name, pgid } => {
                write!(f, "sending {signal_name} to PID {pgid}")
            }
            Self::WindowsTerminate { pid } => write!(f, "terminating process tree: {pid}"),
            Self::WindowsInvalidPid { pid } => write!(f, "invalid pid: {pid}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TreeKillAction {
    AbortSilent,
    AbortWithLog(TreeKillLog),
    Kill {
        target: KillTarget,
        log: TreeKillLog,
    },
}

fn plan_tree_kill(target_os: TargetOs, pid: i32, sig: i32) -> TreeKillAction {
    match target_os {
        TargetOs::Unix => {
            if pid == 0 {
                return TreeKillAction::AbortSilent;
            }
            let signal_name = if sig == SIGTERM { "SIGTERM" } else { "SIGKILL" };
            let pgid = pid.wrapping_neg();
            TreeKillAction::Kill {
                target: KillTarget::UnixPgid(pgid),
                log: TreeKillLog::UnixSignal { signal_name, pgid },
            }
        }
        TargetOs::Windows => match u32::try_from(pid).ok().filter(|&p| p > 0) {
            Some(win_pid) => TreeKillAction::Kill {
                target: KillTarget::WindowsPid(win_pid),
                log: TreeKillLog::WindowsTerminate { pid: win_pid },
            },
            None => TreeKillAction::AbortWithLog(TreeKillLog::WindowsInvalidPid { pid }),
        },
    }
}

fn dispatch_tree_kill(target: KillTarget, sig: i32) -> bool {
    match target {
        KillTarget::UnixPgid(pgid) => {
            #[cfg(not(windows))]
            {
                os::kill(pgid, sig).is_ok()
            }
            #[cfg(windows)]
            {
                let _ = (pgid, sig);
                false
            }
        }
        KillTarget::WindowsPid(pid) => {
            #[cfg(windows)]
            {
                win::kill_tree(pid, sig)
            }
            #[cfg(not(windows))]
            {
                let _ = (pid, sig);
                false
            }
        }
    }
}

/// Signals the process group led by `pid`.
pub extern "C" fn os_proc_tree_kill(pid: i32, sig: i32) -> bool {
    let action = plan_tree_kill(TargetOs::current(), pid, sig);
    let log = match action {
        TreeKillAction::AbortSilent => return false,
        TreeKillAction::AbortWithLog(log) | TreeKillAction::Kill { log, .. } => log,
    };
    // SAFETY: `log_fmt` accepts a null filename and static C function name.
    unsafe {
        crate::logging::log_fmt(
            log.level(),
            ptr::null(),
            c"os_proc_tree_kill",
            line!(),
            true,
            format_args!("{log}"),
        );
    }
    match action {
        TreeKillAction::Kill { target, .. } => dispatch_tree_kill(target, sig),
        TreeKillAction::AbortSilent | TreeKillAction::AbortWithLog(_) => false,
    }
}

#[cfg(windows)]
pub(crate) use win::os_proc_info;

#[cfg(windows)]
mod win {
    use core::{ffi::c_void, ptr::NonNull};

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
    const TH32CS_SNAPPROCESS: u32 = 2;

    struct OwnedHandle(NonNull<c_void>);

    impl OwnedHandle {
        fn open_process(pid: u32) -> Option<Self> {
            // SAFETY: `OpenProcess` is a standard Win32 syscall taking a PID integer.
            let h = unsafe { OpenProcess(PROCESS_ALL_ACCESS, 0, pid) };
            NonNull::new(h).map(Self)
        }

        fn as_raw(&self) -> Handle {
            self.0.as_ptr()
        }

        fn terminate(&self, exit_code: u32) -> bool {
            // SAFETY: `self.0` is a valid open process handle owned by `Self`.
            unsafe { TerminateProcess(self.0.as_ptr(), exit_code) != 0 }
        }
    }

    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            // SAFETY: `self.0` is an open Win32 handle owned by `Self`.
            unsafe {
                CloseHandle(self.0.as_ptr());
            }
        }
    }

    struct Snapshot(OwnedHandle);

    impl Snapshot {
        fn new() -> Option<Self> {
            // SAFETY: `CreateToolhelp32Snapshot` takes constant flags and returns INVALID_HANDLE_VALUE on error.
            let h = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
            NonNull::new(h)
                .filter(|ptr| ptr.addr().get() != usize::MAX)
                .map(|ptr| Self(OwnedHandle(ptr)))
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

    pub(super) fn children(pid: i32) -> Result<Vec<i32>, ChildrenError> {
        let target_pid = u32::try_from(pid).map_err(|_| ChildrenError::Failed)?;
        let snapshot = Snapshot::new().ok_or(ChildrenError::Failed)?;
        collect_children_from_pairs(
            target_pid,
            snapshot.iter().map(|entry| (entry.pid, entry.ppid)),
        )
    }

    fn find_proc_entry(pid: u32) -> Option<Process> {
        Snapshot::new()?.iter().find(|entry| entry.pid == pid)
    }

    pub use reovim_os_proc_info as os_proc_info;

    pub(crate) fn reovim_os_proc_info(pid: i32, arena: *mut Arena) -> ApiDict {
        if arena.is_null() {
            return vim::empty_dict();
        }
        let Ok(target_pid) = u32::try_from(pid) else {
            return vim::empty_dict();
        };
        let Some(entry) = find_proc_entry(target_pid) else {
            return vim::empty_dict();
        };
        let name = entry.name_bytes();
        // SAFETY: `arena` is a valid non-null arena pointer from the caller, `out` has
        // capacity 3 for the three `put` calls, and `name` points into `entry.name` which
        // outlives `reovim_upcall_l6a_arena_string` (which copies the bytes into `arena`).
        unsafe {
            let mut out = crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_arena_dict(arena, 3);
            vim::put(&mut out, c"pid", vim::integer(i64::from(pid)));
            vim::put(&mut out, c"ppid", vim::integer(i64::from(entry.ppid)));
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
    use super::{
        ChildrenError, KillTarget, SIGTERM, TargetOs, TreeKillAction, TreeKillLog,
        collect_children_from_pairs, cstr_prefix, extract_children_from_kinfo,
        parse_proc_children_text, plan_tree_kill, read_ne_i32,
    };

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

    #[test]
    fn read_ne_i32_checks_bounds_and_overflow() {
        let bytes = 42i32.to_ne_bytes();
        assert_eq!(read_ne_i32(&bytes, 0), Some(42));
        assert_eq!(read_ne_i32(&bytes, 1), None);
        assert_eq!(read_ne_i32(&bytes, usize::MAX), None);
    }

    #[test]
    fn collect_children_from_pairs_handles_empty_and_matching_entries() {
        assert_eq!(
            collect_children_from_pairs(100, core::iter::empty()),
            Err(ChildrenError::Failed)
        );
        let pairs = [(100, 1), (101, 100), (102, 100), (200, 101)];
        assert_eq!(
            collect_children_from_pairs(100, pairs.into_iter()),
            Ok(vec![101, 102])
        );
        assert_eq!(
            collect_children_from_pairs(999, pairs.into_iter()),
            Ok(Vec::new())
        );
    }

    #[test]
    fn plan_tree_kill_covers_unix_and_windows_paths() {
        assert_eq!(
            plan_tree_kill(TargetOs::Unix, 0, SIGTERM),
            TreeKillAction::AbortSilent
        );
        assert_eq!(
            plan_tree_kill(TargetOs::Unix, 42, SIGTERM),
            TreeKillAction::Kill {
                target: KillTarget::UnixPgid(-42),
                log: TreeKillLog::UnixSignal {
                    signal_name: "SIGTERM",
                    pgid: -42,
                },
            }
        );
        assert_eq!(
            plan_tree_kill(TargetOs::Unix, 42, 9),
            TreeKillAction::Kill {
                target: KillTarget::UnixPgid(-42),
                log: TreeKillLog::UnixSignal {
                    signal_name: "SIGKILL",
                    pgid: -42,
                },
            }
        );
        assert_eq!(
            plan_tree_kill(TargetOs::Windows, 0, SIGTERM),
            TreeKillAction::AbortWithLog(TreeKillLog::WindowsInvalidPid { pid: 0 })
        );
        assert_eq!(
            plan_tree_kill(TargetOs::Windows, -5, SIGTERM),
            TreeKillAction::AbortWithLog(TreeKillLog::WindowsInvalidPid { pid: -5 })
        );
        assert_eq!(
            plan_tree_kill(TargetOs::Windows, 77, SIGTERM),
            TreeKillAction::Kill {
                target: KillTarget::WindowsPid(77),
                log: TreeKillLog::WindowsTerminate { pid: 77 },
            }
        );
    }

    #[test]
    fn tree_kill_log_formats_and_levels_match_expected_text() {
        let unix = TreeKillLog::UnixSignal {
            signal_name: "SIGTERM",
            pgid: -12,
        };
        assert_eq!(unix.level(), 2);
        assert_eq!(unix.to_string(), "sending SIGTERM to PID -12");

        let win_ok = TreeKillLog::WindowsTerminate { pid: 88 };
        assert_eq!(win_ok.level(), 2);
        assert_eq!(win_ok.to_string(), "terminating process tree: 88");

        let win_err = TreeKillLog::WindowsInvalidPid { pid: -1 };
        assert_eq!(win_err.level(), 4);
        assert_eq!(win_err.to_string(), "invalid pid: -1");
    }
}
