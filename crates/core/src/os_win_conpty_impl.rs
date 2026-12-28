//! Native Windows pseudoconsole lookup, process startup and attribute ownership.
use crate::runtime_rs::uv::{error::UvError, os::DynamicLibrary};
use core::{
    ffi::{CStr, c_void},
    marker::PhantomData,
    mem::{self, size_of},
    ptr::{self, NonNull},
};
use reovim_base::cstr_arg::CStrArg;
use std::{
    ffi::CString,
    sync::{
        OnceLock,
        atomic::{AtomicU32, Ordering},
    },
};

pub type Handle = *mut c_void;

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

impl Attributes {
    const fn default_security() -> Self {
        Self {
            len: size_of::<Self>() as u32,
            descriptor: ptr::null_mut(),
            inherit: 0,
        }
    }
}

#[repr(C)]
struct ProcessInfo {
    process: Handle,
    thread: Handle,
    pid: u32,
    thread_id: u32,
}

/// 64-bit Windows `STARTUPINFOEXW`: 104-byte `STARTUPINFOW` followed by `lpAttributeList` at offset 104.
#[repr(C, align(8))]
struct StartupInfoExW {
    cb: u32,
    _pad_and_fields: [u8; 100],
    attribute_list: Handle,
}

const _: () = assert!(
    size_of::<StartupInfoExW>() == 112
        && core::mem::offset_of!(StartupInfoExW, attribute_list) == 104
);

impl StartupInfoExW {
    const fn new() -> Self {
        Self {
            cb: size_of::<Self>() as u32,
            _pad_and_fields: [0; 100],
            attribute_list: ptr::null_mut(),
        }
    }
}

#[repr(transparent)]
#[derive(Clone, Copy)]
struct ProcessRef<'a>(NonNull<c_void>, PhantomData<&'a OwnedProcessHandle>);

#[repr(transparent)]
#[derive(Clone, Copy)]
struct WinHandleRef<'a>(NonNull<c_void>, PhantomData<&'a OwnedWinHandle>);

#[repr(transparent)]
struct Hpcon(NonNull<c_void>);

impl Hpcon {
    const fn as_raw(&self) -> Handle {
        self.0.as_ptr()
    }
}

#[repr(transparent)]
#[derive(Clone, Copy)]
struct HpconRef<'a>(NonNull<c_void>, PhantomData<&'a ConPty>);

#[repr(transparent)]
pub struct OwnedWinHandle(NonNull<c_void>);

impl OwnedWinHandle {
    fn from_raw(raw: Handle) -> Option<Self> {
        NonNull::new(raw)
            .filter(|ptr| ptr.as_ptr() != INVALID)
            .map(Self)
    }

    /// Opens a Win32 Toolhelp32 snapshot handle closed via `CloseHandle` on drop.
    pub fn toolhelp_snapshot(flags: u32, pid: u32) -> Option<Self> {
        Self::from_raw(CreateToolhelp32Snapshot(flags, pid))
    }

    fn as_ref(&self) -> WinHandleRef<'_> {
        WinHandleRef(self.0, PhantomData)
    }

    pub fn as_non_null(&self) -> NonNull<c_void> {
        self.0
    }

    pub fn as_raw(&self) -> Handle {
        self.0.as_ptr()
    }
}

impl Drop for OwnedWinHandle {
    fn drop(&mut self) {
        // SAFETY: `self.0` is an open Win32 kernel handle owned exclusively by `Self`.
        unsafe {
            CloseHandle(self.0.as_ptr());
        }
    }
}

/// Owned Win32 process handle closed via `CloseHandle` on drop.
pub struct OwnedProcessHandle(OwnedWinHandle);

impl OwnedProcessHandle {
    pub fn open(access: u32, pid: u32) -> Option<Self> {
        OpenProcess(access, 0, pid).map(Self)
    }

    fn as_ref(&self) -> ProcessRef<'_> {
        ProcessRef(self.0.0, PhantomData)
    }

    pub fn pid(&self) -> u32 {
        GetProcessId(self.as_ref())
    }

    pub fn exit_code(&self) -> u32 {
        let mut code = 0;
        GetExitCodeProcess(self.as_ref(), &mut code);
        code
    }

    pub fn terminate(&self, status: u32) -> bool {
        TerminateProcess(self.as_ref(), status) != 0
    }

    pub fn debug_break(&self) -> bool {
        DebugBreakProcess(self.as_ref()) != 0
    }

    pub fn as_raw(&self) -> Handle {
        self.0.as_raw()
    }
}

type CreateFn =
    extern "system" fn(Coord, WinHandleRef<'_>, WinHandleRef<'_>, u32, &mut Option<Hpcon>) -> i32;
type ResizeFn = extern "system" fn(HpconRef<'_>, Coord) -> i32;
type CloseFn = unsafe extern "system" fn(Hpcon);

struct ConPtyApi {
    create: CreateFn,
    resize: ResizeFn,
    close: CloseFn,
}

const INVALID: Handle = usize::MAX as Handle;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CloseHandle(h: Handle) -> i32;
    safe fn GetLastError() -> u32;
    safe fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Option<OwnedWinHandle>;
    safe fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
    safe fn DebugBreakProcess(handle: ProcessRef<'_>) -> i32;
    safe fn GetProcessId(handle: ProcessRef<'_>) -> u32;
    safe fn GetExitCodeProcess(handle: ProcessRef<'_>, exit: &mut u32) -> i32;
    safe fn TerminateProcess(handle: ProcessRef<'_>, status: u32) -> i32;
    safe fn CreateNamedPipeA(
        name: CStrArg<'_>,
        open: u32,
        mode: u32,
        max: u32,
        out: u32,
        input: u32,
        timeout: u32,
        attrs: &mut Attributes,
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

fn conpty_api() -> Option<&'static ConPtyApi> {
    static API: OnceLock<Option<ConPtyApi>> = OnceLock::new();
    API.get_or_init(|| {
        // SAFETY: `OnceLock` guarantees single-threaded one-time initialization; `kernel32.dll`
        // exports these three functions with the exact Win32 ConPTY `extern "system"` ABI.
        unsafe {
            let library = DynamicLibrary::open(c"kernel32.dll").ok()?;
            let create = mem::transmute::<*mut c_void, CreateFn>(
                library.symbol(c"CreatePseudoConsole").ok()?,
            );
            let resize = mem::transmute::<*mut c_void, ResizeFn>(
                library.symbol(c"ResizePseudoConsole").ok()?,
            );
            let close =
                mem::transmute::<*mut c_void, CloseFn>(library.symbol(c"ClosePseudoConsole").ok()?);
            // Keep the loaded module alive for the process lifetime.
            library.keep_loaded();
            Some(ConPtyApi {
                create,
                resize,
                close,
            })
        }
    })
    .as_ref()
}

pub extern "C" fn reovim_os_dyn_conpty_init() -> i32 {
    i32::from(conpty_api().is_some())
}

pub extern "C" fn reovim_os_has_conpty_working() -> bool {
    reovim_os_dyn_conpty_init() != 0
}

fn coord(width: u16, height: u16) -> Coord {
    debug_assert!(width <= i16::MAX as u16 && height <= i16::MAX as u16);
    Coord {
        x: width as i16,
        y: height as i16,
    }
}

fn pipe(direction: &str, count: u32) -> (CString, Option<OwnedWinHandle>) {
    let text = format!(
        r"\\.\pipe\nvim-term-{direction}-{}-{count}",
        std::process::id()
    );
    let name = CString::new(text).expect("pipe name has no interior NUL");
    let mut attrs = Attributes::default_security();
    let handle = CreateNamedPipeA(CStrArg::new(&name), 0x80003, 0, 1, 0, 0, 30000, &mut attrs);
    (name, OwnedWinHandle::from_raw(handle))
}

/// Owned Windows ConPTY handle together with its `STARTUPINFOEXW` and attribute list backing buffer.
pub struct ConPty {
    pty: Option<Hpcon>,
    startup: StartupInfoExW,
    _attr_storage: Vec<usize>,
}

// SAFETY: `ConPty` exclusively owns its HPCON handle and heap-allocated attribute list storage,
// which Win32 allows closing from a worker thread (`ClosePseudoConsole`).
unsafe impl Send for ConPty {}

impl Drop for ConPty {
    fn drop(&mut self) {
        // SAFETY: `self.startup.attribute_list` was initialized by `InitializeProcThreadAttributeList`
        // when non-null, and `self.pty` was created by `CreatePseudoConsole` when `Some`.
        unsafe {
            if !self.startup.attribute_list.is_null() {
                DeleteProcThreadAttributeList(self.startup.attribute_list);
            }
            if let Some(pty) = self.pty.take()
                && let Some(api) = conpty_api()
            {
                (api.close)(pty);
            }
        }
    }
}

impl ConPty {
    fn init_attributes(&mut self) -> Result<(), (&'static CStr, u32)> {
        let pty_raw = self.pty.as_ref().expect("conpty initialized").as_raw();
        let mut size = 0usize;
        // SAFETY: First call queries the required byte size into `size`; second call initializes
        // our pointer-aligned `self._attr_storage` buffer; third binds `self.pty` into it.
        unsafe {
            InitializeProcThreadAttributeList(ptr::null_mut(), 1, 0, &mut size);
            self._attr_storage = vec![0usize; size.div_ceil(size_of::<usize>())];
            let list = self._attr_storage.as_mut_ptr().cast::<c_void>();
            if InitializeProcThreadAttributeList(list, 1, 0, &mut size) == 0 {
                return Err((c"InitializeProcThreadAttributeList failed", GetLastError()));
            }
            self.startup.attribute_list = list;
            if UpdateProcThreadAttribute(
                list,
                0,
                0x20016,
                pty_raw,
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

    pub fn new(width: u16, height: u16) -> Option<(Self, CString, CString)> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let count = COUNT.load(Ordering::Relaxed);
        let mut conpty = Self {
            pty: None,
            startup: StartupInfoExW::new(),
            _attr_storage: Vec::new(),
        };
        let (in_name, from) = pipe("in", count);
        let (out_name, to) = if from.is_some() {
            pipe("out", count)
        } else {
            (CString::default(), None)
        };
        let result = match (&from, &to, conpty_api()) {
            (None, _, _) => Err((c"create input pipe failed", GetLastError())),
            (_, None, _) => Err((c"create output pipe failed", GetLastError())),
            (_, _, None) => Err((c"conpty api not initialized", GetLastError())),
            (Some(from), Some(to), Some(api)) => {
                let hr = (api.create)(
                    coord(width, height),
                    from.as_ref(),
                    to.as_ref(),
                    0,
                    &mut conpty.pty,
                );
                if hr < 0 || conpty.pty.is_none() {
                    Err((c"create pseudo console failed", GetLastError()))
                } else {
                    conpty.init_attributes()
                }
            }
        };
        match result {
            Ok(()) => {
                COUNT.fetch_add(1, Ordering::Relaxed);
                Some((conpty, in_name, out_name))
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
                None
            }
        }
    }

    pub fn spawn(
        &mut self,
        cmd: &mut [u16],
        cwd: Option<&[u16]>,
        env: Option<&mut [u16]>,
    ) -> Result<OwnedProcessHandle, u32> {
        debug_assert!(cmd.last() == Some(&0));
        debug_assert!(cwd.is_none_or(|c| c.last() == Some(&0)));
        // SAFETY: `cmd`, optional `cwd`, and optional `env` are NUL-terminated UTF-16 buffers,
        // and `self.startup` is an initialized `STARTUPINFOEXW` bound to `self.pty`.
        unsafe {
            let mut info: ProcessInfo = mem::zeroed();
            if CreateProcessW(
                ptr::null(),
                cmd.as_mut_ptr(),
                ptr::null_mut(),
                ptr::null_mut(),
                0,
                0x80000 | 0x400,
                env.map_or(ptr::null_mut(), <[u16]>::as_mut_ptr).cast(),
                cwd.map_or(ptr::null(), <[u16]>::as_ptr),
                (&raw mut self.startup).cast(),
                &mut info,
            ) == 0
            {
                return Err(GetLastError());
            }
            drop(OwnedWinHandle::from_raw(info.thread));
            OwnedWinHandle::from_raw(info.process)
                .map(OwnedProcessHandle)
                .ok_or_else(GetLastError)
        }
    }

    pub fn set_size(&self, width: u16, height: u16) {
        let (Some(pty), Some(api)) = (self.pty.as_ref(), conpty_api()) else {
            return;
        };
        let rc = (api.resize)(HpconRef(pty.0, PhantomData), coord(width, height));
        if rc != 0 {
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
