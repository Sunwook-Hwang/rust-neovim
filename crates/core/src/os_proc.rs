//! Process enumeration, process-group termination and liveness.
use crate::allocation::{AllocationHost, reovim_xrealloc};
use core::{ffi::c_void, ptr};

unsafe extern "C" {
    static reovim_allocation_host: AllocationHost;
    static reovim_os_esrch: i32;
    fn uv_kill(pid: i32, signum: i32) -> i32;
}

unsafe fn add_child(list: &mut *mut i32, count: &mut usize, pid: i32) {
    unsafe {
        *list = reovim_xrealloc(
            (*list).cast(),
            (*count + 1) * size_of::<i32>(),
            &raw const reovim_allocation_host,
        )
        .cast();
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
    use crate::allocation::{reovim_xfree, reovim_xmalloc};
    #[repr(C)]
    struct Table {
        size: usize,
        pid: usize,
        ppid: usize,
        mib_count: u32,
        mib: [i32; 6],
    }
    unsafe extern "C" {
        static reovim_proc_table: Table;
        fn sysctl(
            mib: *const i32,
            count: u32,
            old: *mut c_void,
            len: *mut usize,
            new: *mut c_void,
            new_len: usize,
        ) -> i32;
    }
    unsafe {
        let table = &reovim_proc_table;
        let mut len = 0;
        let load = |out, len| {
            sysctl(
                table.mib.as_ptr(),
                table.mib_count,
                out,
                len,
                ptr::null_mut(),
                0,
            )
        };
        if load(ptr::null_mut(), &mut len) != 0 {
            return 2;
        }
        let procs = reovim_xmalloc(len, &raw const reovim_allocation_host);
        if load(procs, &mut len) != 0 {
            reovim_xfree(procs, &raw const reovim_allocation_host);
            return 2;
        }
        let mut exists = false;
        for i in 0..len / table.size {
            let row = procs.byte_add(i * table.size);
            let child = row.byte_add(table.pid).cast::<i32>().read();
            exists |= child == pid;
            if row.byte_add(table.ppid).cast::<i32>().read() == pid {
                add_child(list, count, child);
            }
        }
        reovim_xfree(procs, &raw const reovim_allocation_host);
        i32::from(!exists)
    }
}
#[cfg(any(target_os = "linux", target_os = "android"))]
unsafe fn children(pid: i32, list: &mut *mut i32, count: &mut usize) -> i32 {
    unsafe extern "C" {
        fn fopen(name: *const u8, mode: *const u8) -> *mut c_void;
        fn fscanf(file: *mut c_void, format: *const u8, ...) -> i32;
        fn fclose(file: *mut c_void) -> i32;
    }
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

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_proc_children(
    pid: i32,
    out: *mut *mut i32,
    count: *mut usize,
) -> i32 {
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
            crate::allocation::reovim_xfree(list.cast(), &raw const reovim_allocation_host);
        }
        status
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_proc_running(pid: i32) -> bool {
    unsafe { uv_kill(pid, 0) != reovim_os_esrch }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_proc_tree_kill(
    pid: i32,
    sig: i32,
    log: unsafe extern "C" fn(i32, i32),
) -> bool {
    #[cfg(not(windows))]
    unsafe {
        if pid == 0 {
            return false;
        }
        log(pid, sig);
        uv_kill(pid.wrapping_neg(), sig) == 0
    }
    #[cfg(windows)]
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
    unsafe extern "C" {
        static reovim_api_helpers_host: helpers::Host;
        static reovim_process_access: u32;
    }
    pub(super) unsafe fn open(pid: u32) -> Handle {
        unsafe { OpenProcess(reovim_process_access, 0, pid) }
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
                let h = &reovim_api_helpers_host;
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
