//! OS operations whose native types and storage are private to libuv.

use super::{
    ffi,
    handles::{Request, can_dispatch, fast_callback_boundary, stream::decode_sockaddr, with_loop},
};
use crate::runtime_rs::uv::error::{UvError, UvResult};
use core::{
    cell::Cell,
    ffi::{CStr, c_char, c_void},
    mem::MaybeUninit,
    ptr,
};
use std::{
    ffi::CString,
    net::{IpAddr, SocketAddr},
    rc::Rc,
};

const REALTIME_CLOCK: i32 = 1;

#[repr(C)]
struct TimeParts {
    seconds: i64,
    subsecond: i32,
}

pub(crate) fn hrtime_ns() -> u64 {
    // SAFETY: This clock accepts no arguments and has no loop affinity.
    unsafe { ffi::uv_hrtime() }
}

/// # Safety
/// The main loop must have been initialized and the caller must be on its owner thread.
pub(crate) unsafe fn now_ms() -> u64 {
    // SAFETY: The editor ABI embeds uv_loop_t at LOOP_UV in the initialized main loop.
    unsafe { ffi::uv_now(super::raw_main_loop()) }
}

pub(crate) fn realtime_ns() -> UvResult<i64> {
    let mut time = MaybeUninit::<TimeParts>::uninit();
    // SAFETY: time has the libuv timespec64 layout and is initialized on success.
    unsafe {
        UvError::from_status(ffi::uv_clock_gettime(
            REALTIME_CLOCK,
            time.as_mut_ptr().cast(),
        ))?;
        let time = time.assume_init();
        Ok(time.seconds * 1_000_000_000 + i64::from(time.subsecond))
    }
}

pub(crate) fn wall_clock_millis() -> UvResult<i32> {
    let mut time = MaybeUninit::<TimeParts>::uninit();
    // SAFETY: time has the libuv timeval64 layout and is initialized on success.
    unsafe {
        UvError::from_status(ffi::uv_gettimeofday(time.as_mut_ptr().cast()))?;
        Ok(time.assume_init().subsecond / 1000)
    }
}

pub(crate) fn sleep_ms(ms: u32) {
    // SAFETY: libuv sleeps for the given scalar millisecond count.
    unsafe { ffi::uv_sleep(ms) }
}

pub(crate) fn uptime_seconds() -> UvResult<f64> {
    let mut uptime = 0.0;
    // SAFETY: libuv writes the uptime into the provided f64.
    UvError::from_status(unsafe { ffi::uv_uptime(&mut uptime) })?;
    Ok(uptime)
}

pub(crate) fn total_memory() -> u64 {
    // SAFETY: This system query takes no arguments.
    unsafe { ffi::uv_get_total_memory() }
}

/// # Safety
/// A non-null path must point to a NUL-terminated string.
pub(crate) unsafe fn chdir_legacy(path: *const u8) -> i32 {
    // SAFETY: The caller supplies the original C ABI path, including its null case.
    unsafe { ffi::uv_chdir(path) }
}

pub(crate) fn chdir(path: &CStr) -> UvResult<()> {
    // SAFETY: A CStr supplies a readable NUL-terminated path.
    UvError::from_status(unsafe { chdir_legacy(path.as_ptr().cast()) }).map(|_| ())
}

/// # Safety
/// buf must be writable for the capacity passed in size, per the editor ABI.
pub(crate) unsafe fn cwd_into(buf: *mut u8, size: &mut usize) -> i32 {
    // SAFETY: libuv updates size with the length or required capacity.
    unsafe { ffi::uv_cwd(buf, size) }
}

/// # Safety
/// size must point to the capacity and buf must be writable for that capacity.
pub(crate) unsafe fn exepath_into(buf: *mut u8, size: *mut usize) -> i32 {
    // SAFETY: The caller supplies the output storage and length expected by libuv.
    unsafe { ffi::uv_exepath(buf, size) }
}

/// # Safety
/// buf must be writable for the capacity passed in size, per the editor ABI.
pub(crate) unsafe fn homedir_into(buf: *mut u8, size: &mut usize) -> i32 {
    // SAFETY: libuv writes only within the caller-provided capacity.
    unsafe { ffi::uv_os_homedir(buf, size) }
}

fn luv_path(query: unsafe extern "C" fn(*mut u8, *mut usize) -> i32) -> UvResult<Vec<u8>> {
    // Luv uses a fixed 2048-byte buffer and returns ENOBUFS for longer paths.
    let mut buffer = [0; 2048];
    let mut size = buffer.len();
    // SAFETY: The three libuv path queries initialize at most the input capacity bytes
    // and update size to the byte length without the terminator on success.
    UvError::from_status(unsafe { query(buffer.as_mut_ptr(), &mut size) })?;
    Ok(buffer[..size].to_vec())
}

pub(crate) fn cwd() -> UvResult<Vec<u8>> {
    luv_path(ffi::uv_cwd)
}

pub(crate) fn homedir() -> UvResult<Vec<u8>> {
    luv_path(ffi::uv_os_homedir)
}

pub(crate) fn tmpdir() -> UvResult<Vec<u8>> {
    luv_path(ffi::uv_os_tmpdir)
}

pub(crate) struct Uname {
    pub(crate) sysname: CString,
    pub(crate) release: CString,
    pub(crate) version: CString,
    pub(crate) machine: CString,
}

pub(crate) fn uname() -> UvResult<Uname> {
    // uv_utsname_t contains four consecutive char[256] fields in this order.
    let mut fields = [[0u8; 256]; 4];
    // SAFETY: fields matches uv_utsname_t size and byte alignment.
    UvError::from_status(unsafe { ffi::uv_os_uname(fields.as_mut_ptr().cast()) })?;
    let [sysname, release, version, machine] = fields.map(|field| {
        // SAFETY: On success uv_os_uname guarantees a NUL terminator in each field.
        unsafe { CStr::from_ptr(field.as_ptr().cast()) }.to_owned()
    });
    Ok(Uname {
        sysname,
        release,
        version,
        machine,
    })
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct CpuTimes {
    pub(crate) user: u64,
    pub(crate) nice: u64,
    pub(crate) sys: u64,
    pub(crate) idle: u64,
    pub(crate) irq: u64,
}

#[repr(C)]
struct NativeCpuInfo {
    model: *const c_char,
    speed: i32,
    times: CpuTimes,
}

pub(crate) struct CpuInfo {
    pub(crate) model: Option<CString>,
    pub(crate) speed: i32,
    pub(crate) times: CpuTimes,
}

struct NativeCpuList {
    entries: *mut c_void,
    count: i32,
}

impl Drop for NativeCpuList {
    fn drop(&mut self) {
        // SAFETY: Libuv's outputs are initially null/zero and freeable even on failure.
        unsafe { ffi::uv_free_cpu_info(self.entries, self.count) };
    }
}

pub(crate) fn cpu_info() -> UvResult<Vec<CpuInfo>> {
    let mut list = NativeCpuList {
        entries: ptr::null_mut(),
        count: 0,
    };
    // SAFETY: Both output pointers are writable for uv_cpu_info.
    UvError::from_status(unsafe { ffi::uv_cpu_info(&mut list.entries, &mut list.count) })?;
    if list.count == 0 {
        return Ok(Vec::new());
    }
    // SAFETY: A successful call returned count initialized uv_cpu_info_t entries.
    // NativeCpuInfo has the C layout, and list frees the array after conversion.
    let native = unsafe {
        core::slice::from_raw_parts(list.entries.cast::<NativeCpuInfo>(), list.count as usize)
    };
    Ok(native
        .iter()
        .map(|cpu| CpuInfo {
            model: (!cpu.model.is_null()).then(|| {
                // SAFETY: The non-null model is a NUL-terminated string owned by list.
                unsafe { CStr::from_ptr(cpu.model) }.to_owned()
            }),
            speed: cpu.speed,
            times: cpu.times,
        })
        .collect())
}

/// # Safety
/// name must be a C string and buf must be writable for the capacity passed in size.
pub(crate) unsafe fn getenv_into(name: *const u8, buf: *mut u8, size: &mut usize) -> i32 {
    // SAFETY: Name and output storage are supplied by the caller and survive the call.
    unsafe { ffi::uv_os_getenv(name, buf, size) }
}

/// # Safety
/// name and value must be C strings. The caller must uphold the editor's environment access rules.
pub(crate) unsafe fn setenv(name: *const u8, value: *const u8) -> i32 {
    // SAFETY: Name and value remain readable for the call.
    unsafe { ffi::uv_os_setenv(name, value) }
}

/// # Safety
/// name must be a C string. The caller must uphold the editor's environment access rules.
pub(crate) unsafe fn unsetenv(name: *const u8) -> i32 {
    // SAFETY: Name remains readable for the call.
    unsafe { ffi::uv_os_unsetenv(name) }
}

pub(crate) fn kill(pid: i32, signal: i32) -> UvResult<()> {
    // SAFETY: libuv validates the scalar process and signal arguments.
    UvError::from_status(unsafe { ffi::uv_kill(pid, signal) }).map(|_| ())
}

/// # Safety
/// bytes must be valid for size bytes of writes.
pub(crate) unsafe fn random_into(bytes: *mut u8, size: usize) -> UvResult<()> {
    // SAFETY: The caller supplies output storage. A null callback requests synchronous operation.
    UvError::from_status(unsafe {
        ffi::uv_random(
            ptr::null_mut(),
            ptr::null_mut(),
            bytes.cast(),
            size,
            0,
            ptr::null_mut(),
        )
    })
    .map(|_| ())
}

#[repr(transparent)]
#[derive(Clone, Copy)]
pub(crate) struct ThreadId(usize);

impl ThreadId {
    pub(crate) const UNRECORDED: Self = Self(0);

    pub(crate) fn current() -> Self {
        Self(crate::runtime_rs::uv::native::thread::uv_thread_self())
    }

    pub(crate) fn same_as(self, other: Self) -> bool {
        // SAFETY: Both thread IDs are valid scalar values.
        unsafe { crate::runtime_rs::uv::native::thread::uv_thread_equal(&self.0, &other.0) != 0 }
    }
}

/// # Safety
/// mutex must point to writable storage matching the native mutex layout.
pub(crate) unsafe fn mutex_init(mutex: *mut c_void) -> i32 {
    // SAFETY: The caller supplies uninitialized native mutex storage.
    unsafe { crate::runtime_rs::uv::native::thread::uv_mutex_init(mutex) }
}

/// # Safety
/// mutex must be initialized and unlocked, with no future users.
pub(crate) unsafe fn mutex_destroy(mutex: *mut c_void) {
    // SAFETY: The caller owns the mutex and has stopped all access.
    unsafe { crate::runtime_rs::uv::native::thread::uv_mutex_destroy(mutex) }
}

/// # Safety
/// mutex must be initialized and must outlive the subsequent unlock.
pub(crate) unsafe fn mutex_lock(mutex: *mut c_void) {
    // SAFETY: The caller supplies an initialized mutex.
    unsafe { crate::runtime_rs::uv::native::thread::uv_mutex_lock(mutex) }
}

/// # Safety
/// mutex must be initialized and currently locked by the calling thread.
pub(crate) unsafe fn mutex_unlock(mutex: *mut c_void) {
    // SAFETY: The caller holds the mutex.
    unsafe { crate::runtime_rs::uv::native::thread::uv_mutex_unlock(mutex) }
}

pub(crate) fn error_name(status: i32) -> *const u8 {
    // SAFETY: libuv maps scalar error codes to its own error name strings.
    unsafe { ffi::uv_err_name(status) }
}

// uv_lib_t is a native handle and error pointer on Unix and Windows.
pub(crate) struct DynamicLibrary([*mut c_void; 2]);

impl DynamicLibrary {
    /// # Safety
    /// The caller must trust code that may execute while the library loads or unloads.
    pub(crate) unsafe fn open(path: &CStr) -> Result<Self, CString> {
        let mut library = Self([ptr::null_mut(); 2]);
        // SAFETY: path is NUL-terminated and library provides the uv_lib_t storage.
        if unsafe { ffi::uv_dlopen(path.as_ptr().cast(), library.0.as_mut_ptr().cast()) } != 0 {
            return Err(library.error().to_owned());
        }
        Ok(library)
    }

    pub(crate) fn symbol(&mut self, name: &CStr) -> Result<*mut c_void, &CStr> {
        let mut address = ptr::null_mut();
        // SAFETY: self owns an open library, and name and address storage outlive the call.
        if unsafe {
            ffi::uv_dlsym(
                self.0.as_mut_ptr().cast(),
                name.as_ptr().cast(),
                &mut address,
            )
        } == 0
        {
            Ok(address)
        } else {
            Err(self.error())
        }
    }

    fn error(&self) -> &CStr {
        // SAFETY: The error string, when available, is NUL-terminated and owned by self.
        unsafe {
            let error = ffi::uv_dlerror(self.0.as_ptr().cast()).cast::<c_char>();
            if error.is_null() {
                c""
            } else {
                CStr::from_ptr(error)
            }
        }
    }

    /// Retain the module for symbols used by the editor after the wrapper goes out of scope.
    pub(crate) fn keep_loaded(self) {
        core::mem::forget(self);
    }
}

impl Drop for DynamicLibrary {
    fn drop(&mut self) {
        // SAFETY: libuv accepts both a successfully opened library and failed-open storage.
        unsafe { ffi::uv_dlclose(self.0.as_mut_ptr().cast()) }
    }
}

pub(crate) fn random(size: usize) -> UvResult<Vec<u8>> {
    let mut bytes = vec![0; size];
    // SAFETY: bytes owns size writable bytes.
    unsafe { random_into(bytes.as_mut_ptr(), size) }?;
    Ok(bytes)
}

pub(crate) fn gethostname() -> UvResult<CString> {
    // Darwin allows 256 hostname bytes plus the terminating NUL.
    let mut buffer = [0; 257];
    let mut size = buffer.len();
    // SAFETY: The buffer is writable for the supplied capacity.
    UvError::from_status(unsafe { ffi::uv_os_gethostname(buffer.as_mut_ptr(), &mut size) })?;
    // SAFETY: libuv returned a NUL-terminated hostname in buffer.
    Ok(unsafe { CStr::from_ptr(buffer.as_ptr().cast()) }.to_owned())
}

pub(crate) fn getpid() -> i32 {
    // SAFETY: libuv queries the current process without accepting any arguments.
    unsafe { ffi::uv_os_getpid() }
}

#[cfg(unix)]
pub(crate) fn getuid() -> u32 {
    // SAFETY: This system query returns the real user ID on Unix.
    unsafe { crate::ffi::libc_ext::getuid() }
}

#[cfg(unix)]
pub(crate) fn getgid() -> u32 {
    // SAFETY: This system query returns the real group ID on Unix.
    unsafe { crate::ffi::libc_ext::getgid() }
}

#[repr(C)]
struct NativePasswd {
    username: *const core::ffi::c_char,
    uid: core::ffi::c_ulong,
    gid: core::ffi::c_ulong,
    shell: *const core::ffi::c_char,
    homedir: *const core::ffi::c_char,
}

pub(crate) struct PasswdInfo {
    pub(crate) username: CString,
    pub(crate) uid: Option<u64>,
    pub(crate) gid: Option<u64>,
    pub(crate) shell: Option<CString>,
    pub(crate) homedir: Option<CString>,
}

pub(crate) fn get_passwd() -> UvResult<PasswdInfo> {
    let mut passwd = MaybeUninit::<NativePasswd>::zeroed();
    // SAFETY: NativePasswd matches uv_passwd_t. On success the four native fields belong to
    // this call and remain valid until uv_os_free_passwd.
    unsafe {
        UvError::from_status(ffi::uv_os_get_passwd(passwd.as_mut_ptr().cast()))?;
        let mut passwd = passwd.assume_init();
        let info = PasswdInfo {
            username: CStr::from_ptr(passwd.username).to_owned(),
            uid: passwd_id(passwd.uid),
            gid: passwd_id(passwd.gid),
            shell: (!passwd.shell.is_null()).then(|| CStr::from_ptr(passwd.shell).to_owned()),
            homedir: (!passwd.homedir.is_null()).then(|| CStr::from_ptr(passwd.homedir).to_owned()),
        };
        ffi::uv_os_free_passwd((&raw mut passwd).cast());
        Ok(info)
    }
}

#[allow(clippy::unnecessary_cast)]
fn passwd_id(id: core::ffi::c_ulong) -> Option<u64> {
    (id != core::ffi::c_ulong::MAX).then_some(id as u64)
}

#[repr(C)]
struct NativeInterface {
    name: *const core::ffi::c_char,
    mac: [u8; 6],
    internal: i32,
    // Each is a union of sockaddr_in and sockaddr_in6.
    address: MaybeUninit<[u32; 7]>,
    netmask: MaybeUninit<[u32; 7]>,
}

pub(crate) struct InterfaceAddr {
    pub(crate) name: CString,
    pub(crate) mac: [u8; 6],
    pub(crate) internal: bool,
    pub(crate) address: IpAddr,
    pub(crate) netmask: IpAddr,
    pub(crate) scope_id: u32,
}

pub(crate) fn interface_addresses() -> UvResult<Vec<InterfaceAddr>> {
    let mut entries = ptr::null_mut();
    let mut count = 0;
    // SAFETY: libuv returns an owned buffer of count entries via these two outputs.
    unsafe {
        UvError::from_status(ffi::uv_interface_addresses(&mut entries, &mut count))?;
        if count == 0 {
            ffi::uv_free_interface_addresses(entries, count);
            return Ok(Vec::new());
        }
        let native = core::slice::from_raw_parts(entries.cast::<NativeInterface>(), count as usize);
        let addresses = native
            .iter()
            .filter_map(|entry| {
                let address =
                    decode_sockaddr(entry.address.as_ptr().cast(), size_of_val(&entry.address))?;
                let netmask =
                    decode_sockaddr(entry.netmask.as_ptr().cast(), size_of_val(&entry.netmask))?;
                Some(InterfaceAddr {
                    name: CStr::from_ptr(entry.name).to_owned(),
                    mac: entry.mac,
                    internal: entry.internal != 0,
                    address: address.ip(),
                    netmask: netmask.ip(),
                    scope_id: match address {
                        SocketAddr::V4(_) => 0,
                        SocketAddr::V6(ip) => ip.scope_id(),
                    },
                })
            })
            .collect();
        ffi::uv_free_interface_addresses(entries, count);
        Ok(addresses)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct AddrHints {
    pub(crate) stream: bool,
}

#[repr(C)]
struct NativeAddrinfo {
    flags: i32,
    family: i32,
    socket_type: i32,
    protocol: i32,
    #[cfg(windows)]
    length: usize,
    #[cfg(not(windows))]
    length: u32,
    #[cfg(not(target_os = "linux"))]
    canonname: *const core::ffi::c_char,
    address: *const c_void,
    #[cfg(target_os = "linux")]
    canonname: *const core::ffi::c_char,
    next: *const Self,
}

struct ResolvedAddresses(*mut c_void);

impl Drop for ResolvedAddresses {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: libuv gives DNS completion sole ownership of the returned list.
            unsafe { ffi::uv_freeaddrinfo(self.0) };
        }
    }
}

const GETADDRINFO_REQUEST: i32 = 8;
const SOCK_STREAM: i32 = 1;
#[derive(Clone)]
pub(crate) struct DnsRequest(Rc<Cell<bool>>);

impl DnsRequest {
    pub(crate) fn is_pending(&self) -> bool {
        self.0.get()
    }
}

pub(crate) struct AddrInfo {
    pub(crate) address: SocketAddr,
    pub(crate) socket_type: i32,
    pub(crate) protocol: i32,
    pub(crate) canonname: Option<CString>,
}

type DnsCallback = Box<dyn FnOnce(UvResult<Vec<AddrInfo>>)>;
struct DnsCompletion {
    request: DnsRequest,
    callback: Option<DnsCallback>,
}

impl Drop for DnsCompletion {
    fn drop(&mut self) {
        self.request.0.set(false);
    }
}

pub(crate) fn getaddrinfo_async(
    node: Option<&CStr>,
    service: Option<&CStr>,
    hints: AddrHints,
    callback: impl FnOnce(UvResult<Vec<SocketAddr>>) + 'static,
) -> UvResult<()> {
    getaddrinfo_details(node, service, hints, move |result| {
        callback(result.map(|items| items.into_iter().map(|item| item.address).collect()));
    })
    .map(drop)
}

pub(crate) fn getaddrinfo_details(
    node: Option<&CStr>,
    service: Option<&CStr>,
    hints: AddrHints,
    callback: impl FnOnce(UvResult<Vec<AddrInfo>>) + 'static,
) -> UvResult<DnsRequest> {
    let hints = NativeAddrinfo {
        flags: 0,
        family: 0,
        socket_type: if hints.stream { SOCK_STREAM } else { 0 },
        protocol: 0,
        length: 0,
        canonname: ptr::null(),
        address: ptr::null(),
        next: ptr::null(),
    };
    let node = node.map_or(ptr::null(), |name| name.as_ptr().cast());
    let service = service.map_or(ptr::null(), |name| name.as_ptr().cast());
    let request = DnsRequest(Rc::new(Cell::new(true)));
    let data = DnsCompletion {
        request: request.clone(),
        callback: Some(Box::new(callback)),
    };
    with_loop(|loop_| {
        Request::submit(GETADDRINFO_REQUEST, data, |req| {
            // SAFETY: req is a UV_GETADDRINFO request. libuv copies the optional names and hints
            // before returning from submission and calls dns_complete on the loop owner thread.
            unsafe {
                ffi::uv_getaddrinfo(
                    loop_,
                    req,
                    dns_complete as *const c_void,
                    node,
                    service,
                    (&raw const hints).cast(),
                )
            }
        })
    })?;
    Ok(request)
}

unsafe extern "C" fn dns_complete(request: *mut c_void, status: i32, addresses: *mut c_void) {
    fast_callback_boundary(|| {
        // SAFETY: libuv completes the submitted request once; take transfers it back to Rust.
        let mut request = unsafe { Request::<DnsCompletion>::take(request) };
        request.data.request.0.set(false);
        let addresses = ResolvedAddresses(addresses);
        if !can_dispatch() {
            return;
        }
        let result = UvError::from_status(status).map(|_| {
            let mut next = addresses.0.cast::<NativeAddrinfo>().cast_const();
            let mut found = Vec::new();
            while !next.is_null() {
                // SAFETY: all nodes are valid until ResolvedAddresses is dropped.
                let info = unsafe { &*next };
                // SAFETY: libuv provides a sockaddr pointer valid for ai_addrlen bytes.
                if let Some(addr) = unsafe { decode_sockaddr(info.address, info.length as usize) } {
                    let canonname = if info.canonname.is_null() {
                        None
                    } else {
                        // SAFETY: canonname is an optional owned string in the live addrinfo.
                        Some(unsafe { CStr::from_ptr(info.canonname) }.to_owned())
                    };
                    found.push(AddrInfo {
                        address: addr,
                        socket_type: info.socket_type,
                        protocol: info.protocol,
                        canonname,
                    });
                }
                next = info.next;
            }
            found
        });
        drop(addresses);
        if let Some(callback) = request.data.callback.take() {
            callback(result);
        }
    });
}
