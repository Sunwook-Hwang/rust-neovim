//! OS operations whose native types and storage are private to libuv.

use super::{
    ffi,
    handles::{
        Request, can_dispatch, fast_callback_boundary, stream::decode_sockaddr_bytes, with_loop,
    },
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
    time::{SystemTime, UNIX_EPOCH},
};

/// `ERANGE` of errno(3).
const ERANGE: i32 = 34;

const LUV_PATH_CAPACITY: usize = 2048;

fn check_luv_path_len(bytes: Vec<u8>) -> UvResult<Vec<u8>> {
    if bytes.len() >= LUV_PATH_CAPACITY {
        return Err(UvError::NO_BUFFER_SPACE);
    }
    Ok(bytes)
}

pub fn hrtime_ns() -> u64 {
    ffi::uv_hrtime()
}

pub fn now_ms() -> u64 {
    let raw = core::ptr::NonNull::new(super::raw_main_loop()).expect("the main loop is a static");
    // SAFETY: The editor ABI embeds uv_loop_t at LOOP_UV in the initialized main loop.
    ffi::uv_now(unsafe { ffi::Loop::from_raw(raw) })
}

pub fn realtime_ns() -> UvResult<i64> {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(elapsed) => {
            Ok(elapsed.as_secs() as i64 * 1_000_000_000 + i64::from(elapsed.subsec_nanos()))
        }
        Err(before) => {
            let delta = before.duration();
            Ok(-(delta.as_secs() as i64 * 1_000_000_000 + i64::from(delta.subsec_nanos())))
        }
    }
}

pub fn wall_clock_millis() -> UvResult<i32> {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(elapsed) => Ok(elapsed.subsec_millis() as i32),
        Err(before) => {
            let sub_nanos = before.duration().subsec_nanos();
            let usec = if sub_nanos == 0 {
                0
            } else {
                (1_000_000_000 - sub_nanos) / 1000
            };
            Ok((usec / 1000) as i32)
        }
    }
}

pub fn sleep_ms(ms: u32) {
    ffi::uv_sleep(ms)
}

pub fn uptime_seconds() -> UvResult<f64> {
    ffi::uptime().map_err(UvError)
}

pub fn total_memory() -> u64 {
    ffi::uv_get_total_memory()
}

pub use ffi::{uv_os_setenv as setenv, uv_os_unsetenv as unsetenv};

pub fn chdir(path: &CStr) -> UvResult<()> {
    std::env::set_current_dir(super::cstr_to_path(path)?).map_err(super::io_to_uv_error)
}

/// The current directory, written to `buf`.
pub fn current_dir(buf: &mut [u8]) -> UvResult<&CStr> {
    if buf.is_empty() {
        return Err(UvError::INVALID);
    }
    let path = working_dir()?;
    if path.len() >= buf.len() {
        return Err(UvError::NO_BUFFER_SPACE);
    }
    buf[..path.len()].copy_from_slice(&path);
    buf[path.len()] = 0;
    CStr::from_bytes_with_nul(&buf[..=path.len()]).map_err(|_| UvError::INVALID)
}

pub fn cwd() -> UvResult<Vec<u8>> {
    // libuv asks again with a buffer of PATH_MAX and says ERANGE for what does not fit there either.
    const PATH_MAX: usize = if cfg!(target_os = "linux") {
        4096
    } else {
        1024
    };
    let path = working_dir()?;
    if path.len() >= LUV_PATH_CAPACITY && path.len() > PATH_MAX {
        return Err(UvError(-ERANGE));
    }
    check_luv_path_len(path)
}

/// The file that this process runs, without links.
pub fn exepath() -> UvResult<Vec<u8>> {
    let path = std::env::current_exe().map_err(super::io_to_uv_error)?;
    // Linux gives the target of /proc/self/exe, which has no links left.
    let path = if cfg!(target_os = "macos") {
        path.canonicalize().unwrap_or(path)
    } else {
        path
    };
    Ok(path.into_os_string().into_encoded_bytes())
}

fn working_dir() -> UvResult<Vec<u8>> {
    Ok(std::env::current_dir()
        .map_err(super::io_to_uv_error)?
        .into_os_string()
        .into_encoded_bytes())
}

pub fn homedir() -> UvResult<Vec<u8>> {
    let bytes = if let Some(home) = std::env::var_os("HOME") {
        home.into_encoded_bytes()
    } else {
        get_passwd()?
            .homedir
            .ok_or(UvError::NOT_FOUND)?
            .into_bytes()
    };
    check_luv_path_len(bytes)
}

pub fn tmpdir() -> UvResult<Vec<u8>> {
    let mut bytes = ["TMPDIR", "TMP", "TEMP", "TEMPDIR"]
        .into_iter()
        .find_map(std::env::var_os)
        .map_or_else(|| b"/tmp".to_vec(), |v| v.into_encoded_bytes());
    if bytes.len() >= LUV_PATH_CAPACITY {
        return Err(UvError::NO_BUFFER_SPACE);
    }
    if bytes.len() > 1 && bytes.last() == Some(&b'/') {
        bytes.pop();
    }
    Ok(bytes)
}

pub struct Uname {
    pub sysname: CString,
    pub release: CString,
    pub version: CString,
    pub machine: CString,
}

pub fn uname() -> UvResult<Uname> {
    let [sysname, release, version, machine] = ffi::uname().map_err(UvError)?;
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
    if list.count <= 0 || list.entries.is_null() {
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

pub fn kill(pid: i32, signal: i32) -> UvResult<()> {
    UvError::from_status(crate::runtime_rs::uv::native::helpers::uv_kill(pid, signal)).map(|_| ())
}

pub fn random_into(bytes: &mut [u8]) -> UvResult<()> {
    UvError::from_status(crate::runtime_rs::uv::native::helpers::random_fill(bytes)).map(|_| ())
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
        self.0 == other.0
    }
}

pub use ffi::DynamicLibrary;

pub fn random(size: usize) -> UvResult<Vec<u8>> {
    let mut bytes = vec![0; size];
    random_into(&mut bytes)?;
    Ok(bytes)
}

pub fn gethostname() -> UvResult<CString> {
    ffi::hostname().map_err(UvError)
}

pub fn getpid() -> i32 {
    ffi::uv_os_getpid()
}

#[cfg(unix)]
pub fn getuid() -> u32 {
    crate::ffi::libc_ext::getuid()
}

#[cfg(unix)]
pub fn getgid() -> u32 {
    crate::ffi::libc_ext::getgid()
}

pub use ffi::PasswdRecord as PasswdInfo;

pub fn get_passwd() -> UvResult<PasswdInfo> {
    ffi::current_passwd().map_err(UvError)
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
                let address = decode_sockaddr_bytes(core::slice::from_raw_parts(
                    entry.address.as_ptr().cast::<u8>(),
                    size_of_val(&entry.address),
                ))?;
                let netmask = decode_sockaddr_bytes(core::slice::from_raw_parts(
                    entry.netmask.as_ptr().cast::<u8>(),
                    size_of_val(&entry.netmask),
                ))?;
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
            let addr_bytes = (!info.address.is_null()).then(|| unsafe {
                core::slice::from_raw_parts(info.address.cast::<u8>(), info.length as usize)
            });
            if let Some(addr) = addr_bytes.and_then(decode_sockaddr_bytes) {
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

pub fn getaddrinfo_details(
    node: Option<&CStr>,
    service: Option<&CStr>,
    hints: AddrHints,
    callback: impl FnOnce(UvResult<Vec<AddrInfo>>) + 'static,
) -> UvResult<DnsRequest> {
    let hints = hints.native();
    let node = node.map(reovim_base::cstr_arg::CStrArg::new);
    let service = service.map(reovim_base::cstr_arg::CStrArg::new);
    let request = DnsRequest(Rc::new(Cell::new(true)));
    let data = DnsCompletion {
        request: request.clone(),
        callback: Some(Box::new(callback)),
    };
    let submitted = with_loop(|loop_| {
        Ok(Request::submit(GETADDRINFO_REQUEST, data, |req| {
            // SAFETY: req is a UV_GETADDRINFO request. libuv copies the optional names and hints
            // before returning from submission and calls dns_complete on the loop owner thread.
            unsafe {
                ffi::uv_getaddrinfo_async(
                    loop_,
                    req,
                    dns_complete,
                    node,
                    service,
                    (&raw const hints).cast(),
                )
            }
        }))
    })?;
    if let Err((error, completion)) = submitted {
        drop(completion);
        return Err(error);
    }
    Ok(request)
}

extern "C" fn dns_complete(request: ffi::DoneReq<'_>, status: i32, addresses: *mut c_void) {
    fast_callback_boundary(|| {
        // SAFETY: libuv completes the submitted `DnsCompletion` request once; take transfers it back to Rust.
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
