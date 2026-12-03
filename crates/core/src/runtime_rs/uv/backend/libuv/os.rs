//! OS operations whose native types and storage are private to libuv.

use super::{
    ffi,
    handles::{Request, can_dispatch, fast_callback_boundary, stream::decode_sockaddr, with_loop},
    luv_req::UvGetAddrInfo,
};
use crate::runtime_rs::uv::error::{UvError, UvResult};
use core::{
    cell::Cell,
    ffi::{CStr, c_char, c_void},
    mem::{MaybeUninit, size_of},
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

pub fn hrtime_ns() -> u64 {
    ffi::uv_hrtime()
}

/// # Safety
/// The main loop must have been initialized and the caller must be on its owner thread.
pub unsafe fn now_ms() -> u64 {
    // SAFETY: The editor ABI embeds uv_loop_t at LOOP_UV in the initialized main loop.
    unsafe { ffi::uv_now(super::raw_main_loop()) }
}

pub fn realtime_ns() -> UvResult<i64> {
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

pub fn wall_clock_millis() -> UvResult<i32> {
    let mut time = MaybeUninit::<TimeParts>::uninit();
    // SAFETY: time has the libuv timeval64 layout and is initialized on success.
    unsafe {
        UvError::from_status(ffi::uv_gettimeofday(time.as_mut_ptr().cast()))?;
        Ok(time.assume_init().subsecond / 1000)
    }
}

pub fn sleep_ms(ms: u32) {
    ffi::uv_sleep(ms)
}

pub fn uptime_seconds() -> UvResult<f64> {
    let mut uptime = 0.0;
    // SAFETY: libuv writes the uptime into the provided f64.
    UvError::from_status(unsafe { ffi::uv_uptime(&mut uptime) })?;
    Ok(uptime)
}

pub fn total_memory() -> u64 {
    ffi::uv_get_total_memory()
}

/// # Safety
/// A non-null path must point to a NUL-terminated string.
pub unsafe fn chdir_legacy(path: *const u8) -> i32 {
    // SAFETY: The caller supplies the original C ABI path, including its null case.
    unsafe { ffi::uv_chdir(path) }
}

pub fn chdir(path: &CStr) -> UvResult<()> {
    // SAFETY: A CStr supplies a readable NUL-terminated path.
    UvError::from_status(unsafe { chdir_legacy(path.as_ptr().cast()) }).map(|_| ())
}

/// # Safety
/// buf must be writable for the capacity passed in size, per the editor ABI.
pub unsafe fn cwd_into(buf: *mut u8, size: &mut usize) -> i32 {
    // SAFETY: libuv updates size with the length or required capacity.
    unsafe { ffi::uv_cwd(buf, size) }
}

/// # Safety
/// size must point to the capacity and buf must be writable for that capacity.
pub unsafe fn exepath_into(buf: *mut u8, size: *mut usize) -> i32 {
    // SAFETY: The caller supplies the output storage and length expected by libuv.
    unsafe { ffi::uv_exepath(buf, size) }
}

/// # Safety
/// buf must be writable for the capacity passed in size, per the editor ABI.
pub unsafe fn homedir_into(buf: *mut u8, size: &mut usize) -> i32 {
    // SAFETY: libuv writes only within the caller-provided capacity.
    unsafe { ffi::uv_os_homedir(buf, size) }
}

fn luv_path(query: unsafe extern "C" fn(*mut u8, *mut usize) -> i32) -> UvResult<Vec<u8>> {
    // Luv uses a fixed 2048-byte buffer and returns ENOBUFS for longer paths.
    let mut buffer = core::mem::MaybeUninit::<[u8; 2048]>::uninit();
    let mut size = 2048;
    let ptr = buffer.as_mut_ptr().cast::<u8>();
    // SAFETY: The libuv path queries write at most the input capacity bytes and, on success,
    // set size to the byte length they wrote (without the terminator), so `ptr[..size]` is
    // initialized. No zero fill: it showed up as most of `uv.cwd()` under QEMU emulation.
    UvError::from_status(unsafe { query(ptr, &mut size) })?;
    Ok(unsafe { core::slice::from_raw_parts(ptr, size) }.to_vec())
}

pub fn cwd() -> UvResult<Vec<u8>> {
    luv_path(ffi::uv_cwd)
}

pub fn homedir() -> UvResult<Vec<u8>> {
    luv_path(ffi::uv_os_homedir)
}

pub fn tmpdir() -> UvResult<Vec<u8>> {
    luv_path(ffi::uv_os_tmpdir)
}

pub struct Uname {
    pub sysname: CString,
    pub release: CString,
    pub version: CString,
    pub machine: CString,
}

pub fn uname() -> UvResult<Uname> {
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
pub struct CpuTimes {
    pub user: u64,
    pub nice: u64,
    pub sys: u64,
    pub idle: u64,
    pub irq: u64,
}

#[repr(C)]
struct NativeCpuInfo {
    model: *const c_char,
    speed: i32,
    times: CpuTimes,
}

pub struct CpuInfo {
    pub model: Option<CString>,
    pub speed: i32,
    pub times: CpuTimes,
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

pub fn cpu_info() -> UvResult<Vec<CpuInfo>> {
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
pub unsafe fn getenv_into(name: *const u8, buf: *mut u8, size: &mut usize) -> i32 {
    // SAFETY: Name and output storage are supplied by the caller and survive the call.
    unsafe { ffi::uv_os_getenv(name, buf, size) }
}

/// # Safety
/// name and value must be C strings. The caller must uphold the editor's environment access rules.
pub unsafe fn setenv(name: *const u8, value: *const u8) -> i32 {
    // SAFETY: Name and value remain readable for the call.
    unsafe { ffi::uv_os_setenv(name, value) }
}

/// # Safety
/// name must be a C string. The caller must uphold the editor's environment access rules.
pub unsafe fn unsetenv(name: *const u8) -> i32 {
    // SAFETY: Name remains readable for the call.
    unsafe { ffi::uv_os_unsetenv(name) }
}

pub fn kill(pid: i32, signal: i32) -> UvResult<()> {
    UvError::from_status(crate::runtime_rs::uv::native::helpers::uv_kill(pid, signal)).map(|_| ())
}

/// # Safety
/// bytes must be valid for size bytes of writes.
pub unsafe fn random_into(bytes: *mut u8, size: usize) -> UvResult<()> {
    // SAFETY: The caller supplies output storage for synchronous random fill.
    UvError::from_status(unsafe {
        crate::runtime_rs::uv::native::helpers::uv_random_sync(bytes.cast(), size, 0)
    })
    .map(|_| ())
}

#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct ThreadId(usize);

impl ThreadId {
    pub const UNRECORDED: Self = Self(0);

    pub fn current() -> Self {
        Self(crate::runtime_rs::uv::native::thread::uv_thread_self())
    }

    pub fn same_as(self, other: Self) -> bool {
        // SAFETY: Both thread IDs are valid scalar values.
        unsafe { crate::runtime_rs::uv::native::thread::uv_thread_equal(&self.0, &other.0) != 0 }
    }
}

/// # Safety
/// mutex must point to writable storage matching the native mutex layout.
pub unsafe fn mutex_init(mutex: *mut c_void) -> i32 {
    // SAFETY: The caller supplies uninitialized native mutex storage.
    unsafe { crate::runtime_rs::uv::native::thread::uv_mutex_init(mutex) }
}

/// # Safety
/// mutex must be initialized and unlocked, with no future users.
pub unsafe fn mutex_destroy(mutex: *mut c_void) {
    // SAFETY: The caller owns the mutex and has stopped all access.
    unsafe { crate::runtime_rs::uv::native::thread::uv_mutex_destroy(mutex) }
}

/// # Safety
/// mutex must be initialized and must outlive the subsequent unlock.
pub unsafe fn mutex_lock(mutex: *mut c_void) {
    // SAFETY: The caller supplies an initialized mutex.
    unsafe { crate::runtime_rs::uv::native::thread::uv_mutex_lock(mutex) }
}

/// # Safety
/// mutex must be initialized and currently locked by the calling thread.
pub unsafe fn mutex_unlock(mutex: *mut c_void) {
    // SAFETY: The caller holds the mutex.
    unsafe { crate::runtime_rs::uv::native::thread::uv_mutex_unlock(mutex) }
}

pub fn error_name(status: i32) -> *const u8 {
    ffi::uv_err_name(status)
}

// uv_lib_t is a native handle and error pointer on Unix and Windows.
pub struct DynamicLibrary([*mut c_void; 2]);

impl DynamicLibrary {
    /// # Safety
    /// The caller must trust code that may execute while the library loads or unloads.
    pub unsafe fn open(path: &CStr) -> Result<Self, CString> {
        let mut library = Self([ptr::null_mut(); 2]);
        // SAFETY: path is NUL-terminated and library provides the uv_lib_t storage.
        if unsafe { ffi::uv_dlopen(path.as_ptr().cast(), library.0.as_mut_ptr().cast()) } != 0 {
            return Err(library.error().to_owned());
        }
        Ok(library)
    }

    pub fn symbol(&mut self, name: &CStr) -> Result<*mut c_void, &CStr> {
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
    pub fn keep_loaded(self) {
        core::mem::forget(self);
    }
}

impl Drop for DynamicLibrary {
    fn drop(&mut self) {
        // SAFETY: libuv accepts both a successfully opened library and failed-open storage.
        unsafe { ffi::uv_dlclose(self.0.as_mut_ptr().cast()) }
    }
}

pub fn random(size: usize) -> UvResult<Vec<u8>> {
    let mut bytes = vec![0; size];
    // SAFETY: bytes owns size writable bytes.
    unsafe { random_into(bytes.as_mut_ptr(), size) }?;
    Ok(bytes)
}

pub fn gethostname() -> UvResult<CString> {
    // Darwin allows 256 hostname bytes plus the terminating NUL.
    let mut buffer = [0; 257];
    let mut size = buffer.len();
    // SAFETY: The buffer is writable for the supplied capacity.
    UvError::from_status(unsafe { ffi::uv_os_gethostname(buffer.as_mut_ptr(), &mut size) })?;
    // SAFETY: libuv returned a NUL-terminated hostname in buffer.
    Ok(unsafe { CStr::from_ptr(buffer.as_ptr().cast()) }.to_owned())
}

pub fn getpid() -> i32 {
    ffi::uv_os_getpid()
}

#[cfg(unix)]
pub fn getuid() -> u32 {
    // SAFETY: This system query returns the real user ID on Unix.
    unsafe { crate::ffi::libc_ext::getuid() }
}

#[cfg(unix)]
pub fn getgid() -> u32 {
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

pub struct PasswdInfo {
    pub username: CString,
    pub uid: Option<u64>,
    pub gid: Option<u64>,
    pub shell: Option<CString>,
    pub homedir: Option<CString>,
}

pub fn get_passwd() -> UvResult<PasswdInfo> {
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

pub struct InterfaceAddr {
    pub name: CString,
    pub mac: [u8; 6],
    pub internal: bool,
    pub address: IpAddr,
    pub netmask: IpAddr,
    pub scope_id: u32,
}

pub fn interface_addresses() -> UvResult<Vec<InterfaceAddr>> {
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
pub struct AddrHints {
    pub stream: bool,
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

impl ResolvedAddresses {
    fn decode(&self) -> Vec<AddrInfo> {
        let mut next = self.0.cast::<NativeAddrinfo>().cast_const();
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
    }
}

impl Drop for ResolvedAddresses {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: libuv gives DNS completion sole ownership of the returned list.
            unsafe { ffi::uv_freeaddrinfo(self.0) };
        }
    }
}

impl AddrHints {
    fn native(self) -> NativeAddrinfo {
        NativeAddrinfo {
            flags: 0,
            family: 0,
            socket_type: if self.stream { SOCK_STREAM } else { 0 },
            protocol: 0,
            length: 0,
            canonname: ptr::null(),
            address: ptr::null(),
            next: ptr::null(),
        }
    }
}

const GETADDRINFO_REQUEST: i32 = 8;
const SOCK_STREAM: i32 = 1;
#[derive(Clone)]
pub struct DnsRequest(Rc<Cell<bool>>);

impl DnsRequest {
    pub fn is_pending(&self) -> bool {
        self.0.get()
    }
}

pub struct AddrInfo {
    pub address: SocketAddr,
    pub socket_type: i32,
    pub protocol: i32,
    pub canonname: Option<CString>,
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

pub fn getaddrinfo_async(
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

pub fn getaddrinfo_sync(
    node: Option<&CStr>,
    service: Option<&CStr>,
    hints: Option<AddrHints>,
) -> UvResult<Vec<AddrInfo>> {
    let node = node.map_or(ptr::null(), |name| name.as_ptr().cast());
    let service = service.map_or(ptr::null(), |name| name.as_ptr().cast());
    let hints = hints.map(AddrHints::native);
    let hints_ptr = hints
        .as_ref()
        .map_or(ptr::null(), |hints| ptr::from_ref(hints).cast());
    // SAFETY: libuv's size query accepts the UV_GETADDRINFO constant.
    assert_eq!(
        unsafe { ffi::uv_req_size(GETADDRINFO_REQUEST) },
        size_of::<UvGetAddrInfo>()
    );
    let mut request = MaybeUninit::<UvGetAddrInfo>::zeroed();
    // SAFETY: a null callback selects synchronous lookup. All input and request storage lives
    // through the call, and the request owns addrinfo after successful resolution.
    unsafe {
        UvError::from_status(ffi::uv_getaddrinfo(
            ptr::null_mut(),
            request.as_mut_ptr().cast(),
            ptr::null(),
            node,
            service,
            hints_ptr,
        ))?;
        let addresses = ResolvedAddresses((*request.as_ptr()).addrinfo);
        Ok(addresses.decode())
    }
}

pub fn getaddrinfo_details(
    node: Option<&CStr>,
    service: Option<&CStr>,
    hints: AddrHints,
    callback: impl FnOnce(UvResult<Vec<AddrInfo>>) + 'static,
) -> UvResult<DnsRequest> {
    let hints = hints.native();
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
        let result = UvError::from_status(status).map(|_| addresses.decode());
        drop(addresses);
        if let Some(callback) = request.data.callback.take() {
            callback(result);
        }
    });
}
