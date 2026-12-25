//! Native Windows pseudoconsole lookup, process startup and attribute ownership.
use crate::allocation::{xcalloc, xfree, xmalloc, xmemdupz};
use crate::runtime_rs::uv::{error::UvError, os::DynamicLibrary};
use core::{
    ffi::{CStr, c_void},
    mem::{self, size_of},
    ptr,
};
use std::sync::{
    OnceLock,
    atomic::{AtomicU32, Ordering},
};

pub(crate) type Handle = *mut c_void;
#[repr(C)]
pub(crate) struct Coord {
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
pub(crate) struct Layout {
    pub(crate) size: usize,
    pub(crate) startup: usize,
    pub(crate) startup_size: usize,
    pub(crate) attributes: usize,
}
pub(crate) type Create = unsafe extern "system" fn(Coord, Handle, Handle, u32, *mut Handle) -> i32;
pub(crate) type Resize = unsafe extern "system" fn(Handle, Coord) -> i32;
pub(crate) type Close = unsafe extern "system" fn(Handle);
const INVALID: Handle = usize::MAX as Handle;

use super::retired::{
    pClosePseudoConsole, pCreatePseudoConsole, pResizePseudoConsole, reovim_conpty_layout,
};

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
pub(crate) extern "C" fn reovim_os_dyn_conpty_init() -> i32 {
    static INIT: OnceLock<bool> = OnceLock::new();
    let ok = *INIT.get_or_init(|| {
        // SAFETY: `OnceLock` guarantees single-threaded one-time initialization; `kernel32.dll`
        // is already loaded in every Windows process, and each slot has pointer layout.
        unsafe {
            let Ok(mut library) = DynamicLibrary::open(c"kernel32.dll") else {
                return false;
            };
            for (name, dest) in [
                (
                    c"CreatePseudoConsole",
                    pCreatePseudoConsole.get().cast::<c_void>(),
                ),
                (
                    c"ResizePseudoConsole",
                    pResizePseudoConsole.get().cast::<c_void>(),
                ),
                (
                    c"ClosePseudoConsole",
                    pClosePseudoConsole.get().cast::<c_void>(),
                ),
            ] {
                let Ok(address) = library.symbol(name) else {
                    return false;
                };
                dest.cast::<*mut c_void>().write(address);
            }
            // Keep the loaded module alive for the process lifetime.
            library.keep_loaded();
            true
        }
    });
    i32::from(ok)
}
pub(crate) extern "C" fn reovim_os_has_conpty_working() -> bool {
    reovim_os_dyn_conpty_init() != 0
}
fn coord(width: u16, height: u16) -> Coord {
    debug_assert!(width <= i16::MAX as u16 && height <= i16::MAX as u16);
    Coord {
        x: width as i16,
        y: height as i16,
    }
}
fn pipe(direction: &str, count: u32) -> (*mut u8, Handle) {
    let text = format!(
        r"\\.\pipe\nvim-term-{direction}-{}-{count}",
        std::process::id()
    );
    let mut attrs = Attributes {
        len: size_of::<Attributes>() as u32,
        descriptor: ptr::null_mut(),
        inherit: 0,
    };
    // SAFETY: `text` is a valid UTF-8 string; `xmemdupz` returns a NUL-terminated heap copy
    // suitable for `CreateNamedPipeA`, and `attrs` is a valid default-security `Attributes`.
    unsafe {
        let name = xmemdupz(text.as_ptr().cast(), text.len()).cast::<u8>();
        // Duplex byte pipe, first instance, blocking, with one server instance.
        let handle = CreateNamedPipeA(name, 0x80003, 0, 1, 0, 0, 30000, &mut attrs);
        (name, handle)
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
        let list = xmalloc(size);
        if InitializeProcThreadAttributeList(list, 1, 0, &mut size) == 0 {
            let err = GetLastError();
            xfree(list);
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
pub(crate) unsafe extern "C" fn reovim_os_conpty_init(
    input: *mut *mut u8,
    output: *mut *mut u8,
    width: u16,
    height: u16,
) -> Handle {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    unsafe {
        let count = COUNT.load(Ordering::Relaxed);
        let p = xcalloc(1, reovim_conpty_layout.size);
        let (in_name, from) = pipe("in", count);
        *input = in_name;
        let mut to = INVALID;
        let result = if from == INVALID {
            Err((c"create input pipe failed", GetLastError()))
        } else {
            let (out_name, handle) = pipe("out", count);
            *output = out_name;
            to = handle;
            if to == INVALID {
                Err((c"create output pipe failed", GetLastError()))
            } else if (*pCreatePseudoConsole.get()).unwrap()(
                coord(width, height),
                from,
                to,
                0,
                p.cast(),
            ) < 0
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
                crate::logging::log_line(
                    4,
                    c"os_conpty_init",
                    line!(),
                    true,
                    format_args!(
                        "os_conpty_init:{} : error code: {}",
                        msg.to_string_lossy(),
                        UvError::from_sys_error(err as i32).0,
                    ),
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
pub(crate) unsafe extern "C" fn reovim_os_conpty_set_size(p: Handle, width: u16, height: u16) {
    unsafe {
        if (*pResizePseudoConsole.get()).unwrap()(p.cast::<Handle>().read(), coord(width, height))
            != 0
        {
            crate::logging::log_line(
                4,
                c"os_conpty_set_size",
                line!(),
                true,
                format_args!(
                    "ResizePseudoConsole failed: error code: {}",
                    UvError::from_sys_error(GetLastError() as i32).0,
                ),
            );
        }
    }
}
pub(crate) unsafe extern "C" fn reovim_os_conpty_free(p: Handle) {
    unsafe {
        if !p.is_null() {
            let list = p
                .byte_add(reovim_conpty_layout.attributes)
                .cast::<Handle>()
                .read();
            if !list.is_null() {
                DeleteProcThreadAttributeList(list);
                xfree(list);
            }
            let terminal = p.cast::<Handle>().read();
            if !terminal.is_null() {
                (*pClosePseudoConsole.get()).unwrap()(terminal);
            }
        }
        xfree(p);
    }
}
