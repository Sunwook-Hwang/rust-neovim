//! Native Windows pseudoconsole lookup, process startup and attribute ownership.
use crate::allocation::{
    AllocationHost, reovim_xcalloc, reovim_xfree, reovim_xmalloc, reovim_xmemdupz,
};
use core::{
    ffi::{CStr, c_void},
    mem::{self, size_of},
    ptr,
};
use std::sync::{
    OnceLock,
    atomic::{AtomicU32, Ordering},
};

type Handle = *mut c_void;
#[repr(C)]
struct Coord {
    x: i16,
    y: i16,
}
#[repr(C)]
struct Attributes {
    len: u32,
    descriptor: Handle,
    inherit: i32,
}
#[repr(C)]
struct ProcessInfo {
    process: Handle,
    thread: Handle,
    pid: u32,
    thread_id: u32,
}
#[repr(C)]
struct Layout {
    size: usize,
    startup: usize,
    startup_size: usize,
    attributes: usize,
}
type Create = unsafe extern "system" fn(Coord, Handle, Handle, u32, *mut Handle) -> i32;
type Resize = unsafe extern "system" fn(Handle, Coord) -> i32;
type Close = unsafe extern "system" fn(Handle);
const INVALID: Handle = usize::MAX as Handle;
unsafe extern "C" {
    static reovim_conpty_layout: Layout;
    static reovim_allocation_host: AllocationHost;
    static mut pCreatePseudoConsole: Option<Create>;
    static mut pResizePseudoConsole: Option<Resize>;
    static mut pClosePseudoConsole: Option<Close>;
    fn uv_dlopen(name: *const u8, lib: *mut c_void) -> i32;
    fn uv_dlsym(lib: *mut c_void, name: *const u8, out: *mut *mut c_void) -> i32;
    fn uv_dlclose(lib: *mut c_void);
    fn uv_translate_sys_error(code: i32) -> i32;
    fn logmsg(
        level: i32,
        context: *const u8,
        function: *const u8,
        line: i32,
        eol: bool,
        format: *const u8,
        ...
    ) -> bool;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CloseHandle(h: Handle) -> i32;
    fn GetLastError() -> u32;
    fn CreateNamedPipeA(
        name: *const u8,
        open: u32,
        mode: u32,
        max: u32,
        out: u32,
        input: u32,
        timeout: u32,
        attrs: *mut Attributes,
    ) -> Handle;
    fn InitializeProcThreadAttributeList(
        list: Handle,
        count: u32,
        flags: u32,
        size: *mut usize,
    ) -> i32;
    fn UpdateProcThreadAttribute(
        list: Handle,
        flags: u32,
        attribute: usize,
        value: Handle,
        bytes: usize,
        previous: Handle,
        size: *mut usize,
    ) -> i32;
    fn DeleteProcThreadAttributeList(list: Handle);
    fn CreateProcessW(
        name: *const u16,
        line: *mut u16,
        process: Handle,
        thread: Handle,
        inherit: i32,
        flags: u32,
        env: Handle,
        cwd: *const u16,
        start: Handle,
        result: *mut ProcessInfo,
    ) -> i32;
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_dyn_conpty_init() -> i32 {
    unsafe {
        let mut lib = [ptr::null_mut::<c_void>(); 2];
        let lib = lib.as_mut_ptr().cast();
        if uv_dlopen(c"kernel32.dll".as_ptr().cast(), lib) != 0 {
            uv_dlclose(lib);
            return 0;
        }
        for (name, dest) in [
            (
                c"CreatePseudoConsole",
                (&raw mut pCreatePseudoConsole).cast(),
            ),
            (
                c"ResizePseudoConsole",
                (&raw mut pResizePseudoConsole).cast(),
            ),
            (c"ClosePseudoConsole", (&raw mut pClosePseudoConsole).cast()),
        ] {
            if uv_dlsym(lib, name.as_ptr().cast(), dest) != 0 {
                uv_dlclose(lib);
                return 0;
            }
        }
        // Keep the loaded module alive for the process lifetime.
        1
    }
}
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_os_has_conpty_working() -> bool {
    static WORKING: OnceLock<bool> = OnceLock::new();
    *WORKING.get_or_init(|| unsafe { reovim_os_dyn_conpty_init() != 0 })
}
fn coord(width: u16, height: u16) -> Coord {
    debug_assert!(width <= i16::MAX as u16 && height <= i16::MAX as u16);
    Coord {
        x: width as i16,
        y: height as i16,
    }
}
unsafe fn pipe(name: *mut *mut u8, direction: &str, count: u32, attrs: &mut Attributes) -> Handle {
    unsafe {
        let text = format!(
            r"\\.\pipe\nvim-term-{direction}-{}-{count}",
            std::process::id()
        );
        *name = reovim_xmemdupz(
            text.as_ptr().cast(),
            text.len(),
            &raw const reovim_allocation_host,
        )
        .cast();
        // Duplex byte pipe, first instance, blocking, with one server instance.
        CreateNamedPipeA(*name, 0x80003, 0, 1, 0, 0, 30000, attrs)
    }
}
unsafe fn init_attributes(p: Handle) -> Result<(), (&'static CStr, u32)> {
    unsafe {
        let l = &reovim_conpty_layout;
        p.byte_add(l.startup)
            .cast::<u32>()
            .write(l.startup_size as u32);
        let dest = p.byte_add(l.attributes).cast::<Handle>();
        let mut size = 0usize;
        InitializeProcThreadAttributeList(ptr::null_mut(), 1, 0, &mut size);
        let list = reovim_xmalloc(size, &raw const reovim_allocation_host);
        if InitializeProcThreadAttributeList(list, 1, 0, &mut size) == 0 {
            let err = GetLastError();
            reovim_xfree(list, &raw const reovim_allocation_host);
            return Err((c"InitializeProcThreadAttributeList failed", err));
        }
        dest.write(list);
        if UpdateProcThreadAttribute(
            list,
            0,
            0x20016,
            p.cast::<Handle>().read(),
            size_of::<Handle>(),
            ptr::null_mut(),
            ptr::null_mut(),
        ) == 0
        {
            return Err((c"UpdateProcThreadAttribute failed", GetLastError()));
        }
        Ok(())
    }
}
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_os_conpty_init(
    input: *mut *mut u8,
    output: *mut *mut u8,
    width: u16,
    height: u16,
) -> Handle {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    unsafe {
        let count = COUNT.load(Ordering::Relaxed);
        let p = reovim_xcalloc(
            1,
            reovim_conpty_layout.size,
            &raw const reovim_allocation_host,
        );
        let mut attrs = Attributes {
            len: size_of::<Attributes>() as u32,
            descriptor: ptr::null_mut(),
            inherit: 0,
        };
        let from = pipe(input, "in", count, &mut attrs);
        let mut to = INVALID;
        let result = if from == INVALID {
            Err((c"create input pipe failed", GetLastError()))
        } else {
            to = pipe(output, "out", count, &mut attrs);
            if to == INVALID {
                Err((c"create output pipe failed", GetLastError()))
            } else if pCreatePseudoConsole.unwrap()(coord(width, height), from, to, 0, p.cast()) < 0
            {
                Err((c"create pseudo console failed", GetLastError()))
            } else {
                init_attributes(p)
            }
        };
        let result = match result {
            Ok(()) => {
                COUNT.fetch_add(1, Ordering::Relaxed);
                p
            }
            Err((msg, err)) => {
                logmsg(
                    4,
                    ptr::null(),
                    c"os_conpty_init".as_ptr().cast(),
                    line!() as i32,
                    true,
                    c"os_conpty_init:%s : error code: %d".as_ptr().cast(),
                    msg.as_ptr(),
                    uv_translate_sys_error(err as i32),
                );
                reovim_os_conpty_free(p);
                ptr::null_mut()
            }
        };
        if from != INVALID {
            CloseHandle(from);
        }
        if to != INVALID {
            CloseHandle(to);
        }
        result
    }
}
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_os_conpty_spawn(
    p: Handle,
    process: *mut Handle,
    name: *const u16,
    line: *mut u16,
    cwd: *const u16,
    env: *mut u16,
) -> bool {
    unsafe {
        let mut info: ProcessInfo = mem::zeroed();
        if CreateProcessW(
            name,
            line,
            ptr::null_mut(),
            ptr::null_mut(),
            0,
            0x80000 | 0x400,
            env.cast(),
            cwd,
            p.byte_add(reovim_conpty_layout.startup),
            &mut info,
        ) == 0
        {
            return false;
        }
        *process = info.process;
        CloseHandle(info.thread);
        true
    }
}
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_os_conpty_set_size(p: Handle, width: u16, height: u16) {
    unsafe {
        if pResizePseudoConsole.unwrap()(p.cast::<Handle>().read(), coord(width, height)) != 0 {
            logmsg(
                4,
                ptr::null(),
                c"os_conpty_set_size".as_ptr().cast(),
                line!() as i32,
                true,
                c"ResizePseudoConsole failed: error code: %d"
                    .as_ptr()
                    .cast(),
                uv_translate_sys_error(GetLastError() as i32),
            );
        }
    }
}
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_os_conpty_free(p: Handle) {
    unsafe {
        if !p.is_null() {
            let list = p
                .byte_add(reovim_conpty_layout.attributes)
                .cast::<Handle>()
                .read();
            if !list.is_null() {
                DeleteProcThreadAttributeList(list);
                reovim_xfree(list, &raw const reovim_allocation_host);
            }
            let terminal = p.cast::<Handle>().read();
            if !terminal.is_null() {
                pClosePseudoConsole.unwrap()(terminal);
            }
        }
        reovim_xfree(p, &raw const reovim_allocation_host);
    }
}
