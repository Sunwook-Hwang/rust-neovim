//! Process enumeration, process-group termination and liveness.
use crate::allocation::xrealloc;
use core::{ffi::c_void, ptr};

#[cfg(unix)]
const UV_ESRCH: i32 = -3;
#[cfg(windows)]
const UV_ESRCH: i32 = -4040;
#[cfg(not(windows))]
const SIGTERM: i32 = 15;

unsafe extern "C" {
    fn uv_kill(pid: i32, signum: i32) -> i32;
    #[cfg(any(
        target_vendor = "apple",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "dragonfly"
    ))]
    fn sysctl(
        mib: *const i32,
        count: u32,
        old: *mut c_void,
        len: *mut usize,
        new: *mut c_void,
        new_len: usize,
    ) -> i32;
    #[cfg(any(target_os = "linux", target_os = "android"))]
    fn fopen(name: *const u8, mode: *const u8) -> *mut c_void;
    #[cfg(any(target_os = "linux", target_os = "android"))]
    fn fscanf(file: *mut c_void, format: *const u8, ...) -> i32;
    #[cfg(any(target_os = "linux", target_os = "android"))]
    fn fclose(file: *mut c_void) -> i32;
}

unsafe fn add_child(list: &mut *mut i32, count: &mut usize, pid: i32) {
    unsafe {
        *list = xrealloc((*list).cast(), (*count + 1) * size_of::<i32>()).cast();
        (*list).add(*count).write(pid);
        *count += 1;
    }
}

#[cfg(any(
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly"
))]
unsafe fn children(pid: i32, list: &mut *mut i32, count: &mut usize) -> i32 {
    use crate::allocation::{xfree, xmalloc};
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
    unsafe {
        let mut len = 0;
        let load = |out, len| {
            sysctl(
                TABLE.mib.as_ptr(),
                TABLE.mib_count,
                out,
                len,
                ptr::null_mut(),
                0,
            )
        };
        if load(ptr::null_mut(), &mut len) != 0 {
            return 2;
        }
        let procs = xmalloc(len);
        if load(procs, &mut len) != 0 {
            xfree(procs);
            return 2;
        }
        let mut exists = false;
        for i in 0..len / TABLE.size {
            let row = procs.byte_add(i * TABLE.size);
            let child = row.byte_add(TABLE.pid).cast::<i32>().read();
            exists |= child == pid;
            if row.byte_add(TABLE.ppid).cast::<i32>().read() == pid {
                add_child(list, count, child);
            }
        }
        xfree(procs);
        i32::from(!exists)
    }
}
#[cfg(any(target_os = "linux", target_os = "android"))]
unsafe fn children(pid: i32, list: &mut *mut i32, count: &mut usize) -> i32 {
    unsafe {
        let path = format!("/proc/{pid}/task/{pid}/children\0");
        let file = fopen(path.as_ptr(), c"r".as_ptr().cast());
        if file.is_null() {
            return 2;
        }
        let mut child = 0i32;
        while fscanf(file, c"%d".as_ptr().cast(), &mut child as *mut i32) > 0 {
            add_child(list, count, child);
        }
        fclose(file);
        0
    }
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
unsafe fn children(_: i32, _: &mut *mut i32, _: &mut usize) -> i32 {
    0
}

/// # Safety
/// `out` and `count` are valid writable pointers per Neovim's `os_proc_children` contract.
#[unsafe(export_name = "os_proc_children")]
pub unsafe extern "C" fn os_proc_children(pid: i32, out: *mut *mut i32, count: *mut usize) -> i32 {
    if pid < 0 {
        return 2;
    }
    unsafe {
        *out = ptr::null_mut();
        *count = 0;
        let mut list = ptr::null_mut();
        #[cfg(windows)]
        use win::children;
        let status = children(pid, &mut list, &mut *count);
        if status == 0 {
            *out = list;
        } else if !list.is_null() {
            crate::allocation::xfree(list.cast());
        }
        status
    }
}

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_proc_children(
    pid: i32,
    out: *mut *mut i32,
    count: *mut usize,
) -> i32 {
    unsafe { os_proc_children(pid, out, count) }
}

/// # Safety
/// Calls libuv `uv_kill(pid, 0)` per Neovim's `os_proc_running` contract.
#[unsafe(export_name = "os_proc_running")]
pub unsafe extern "C" fn os_proc_running(pid: i32) -> bool {
    unsafe { uv_kill(pid, 0) != UV_ESRCH }
}

/// # Safety
/// Signals the process group led by `pid` per Neovim's `os_proc_tree_kill` contract.
#[unsafe(export_name = "os_proc_tree_kill")]
pub unsafe extern "C" fn os_proc_tree_kill(pid: i32, sig: i32) -> bool {
    #[cfg(not(windows))]
    unsafe {
        if pid == 0 {
            return false;
        }
        let name = if sig == SIGTERM { "SIGTERM" } else { "SIGKILL" };
        crate::logging::log_fmt(
            2,
            ptr::null(),
            c"os_proc_tree_kill",
            line!(),
            true,
            format_args!("sending {name} to PID {}", pid.wrapping_neg()),
        );
        uv_kill(pid.wrapping_neg(), sig) == 0
    }
    #[cfg(windows)]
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
#[unsafe(no_mangle)]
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
    use crate::{
        allocation::Arena,
        api::{helpers, vim},
        decoration::ApiDict,
    };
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
    pub(super) unsafe fn open(pid: u32) -> Handle {
        unsafe { OpenProcess(PROCESS_ALL_ACCESS, 0, pid) }
    }
    struct Snapshot(Handle);
    impl Drop for Snapshot {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
    impl Snapshot {
        unsafe fn new() -> Option<Self> {
            let h = unsafe { CreateToolhelp32Snapshot(2, 0) };
            if h.addr() == usize::MAX {
                None
            } else {
                Some(Self(h))
            }
        }
        unsafe fn visit(&self, mut f: impl FnMut(&Process) -> bool) -> bool {
            unsafe {
                let mut entry: Process = core::mem::zeroed();
                entry.size = size_of::<Process>() as u32;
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
    pub(super) unsafe fn kill_tree(pid: u32, sig: i32) -> bool {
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
    pub(super) unsafe fn children(pid: i32, list: &mut *mut i32, count: &mut usize) -> i32 {
        unsafe {
            let Some(snapshot) = Snapshot::new() else {
                return 2;
            };
            if snapshot.visit(|entry| {
                if entry.ppid == pid as u32 {
                    add_child(list, count, entry.pid as i32);
                }
                true
            }) {
                0
            } else {
                2
            }
        }
    }
    #[unsafe(no_mangle)]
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
    #[unsafe(export_name = "os_proc_info")]
    pub unsafe extern "C" fn os_proc_info(pid: i32, arena: *mut Arena) -> ApiDict {
        unsafe { reovim_os_proc_info(pid, arena) }
    }
    #[unsafe(no_mangle)]
    unsafe extern "C" fn reovim_os_proc_info(pid: i32, arena: *mut Arena) -> ApiDict {
        unsafe {
            let mut out = helpers::empty_dict();
            let Some(snapshot) = Snapshot::new() else {
                return out;
            };
            snapshot.visit(|entry| {
                if entry.pid != pid as u32 {
                    return true;
                }
                let h = &crate::api::helpers::reovim_api_helpers_host;
                out = helpers::reovim_api_arena_dict(h, arena, 3);
                vim::put(&mut out, c"pid", vim::integer(i64::from(pid)));
                vim::put(
                    &mut out,
                    c"ppid",
                    vim::integer(i64::from(entry.ppid as i32)),
                );
                let name = helpers::reovim_api_cstr_as_string(entry.name.as_ptr());
                vim::put(
                    &mut out,
                    c"name",
                    vim::string(helpers::arena_string(h, arena, name)),
                );
                false
            });
            out
        }
    }
}
