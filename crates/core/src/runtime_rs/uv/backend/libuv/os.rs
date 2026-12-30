//! OS operations whose native types and storage are private to libuv.

use super::{
    ffi,
    handles::{can_dispatch, fast_callback_boundary, stream::decode_sockaddr_bytes, with_loop},
};
use crate::runtime_rs::uv::error::{UvError, UvResult};
use core::{
    cell::Cell,
    ffi::{CStr, c_void},
    marker::PhantomData,
    ptr,
};
use reovim_base::cstr_arg::CStrArg;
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
    super::main_loop::now_or_zero()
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
    std::env::set_current_dir(super::cstr_to_path(path)?).map_err(super::io_to_uv_error)?;
    reovim_base::paths::bump_cwd_generation();
    Ok(())
}

/// The current directory, written to `buf`.
///
/// As in libuv, a path that does not fit is `ENOBUFS`, and `ERANGE` when it is longer than `PATH_MAX`
/// too. Nothing asks with a larger buffer: for a long path macOS reads each folder above, however
/// many entries it has, until the buffer is full.
pub fn current_dir(buf: &mut [u8]) -> UvResult<&CStr> {
    const PATH_MAX: usize = if cfg!(target_os = "linux") {
        4096
    } else {
        1024
    };
    if buf.is_empty() {
        return Err(UvError::INVALID);
    }
    match ffi::getcwd(buf) {
        Ok(len) => CStr::from_bytes_with_nul(&buf[..=len]).map_err(|_| UvError::INVALID),
        Err(why) if why == -ERANGE => {
            ffi::getcwd(&mut [0; 1 + PATH_MAX]).map_err(UvError)?;
            Err(UvError::NO_BUFFER_SPACE)
        }
        Err(why) => Err(UvError(why)),
    }
}

pub fn cwd() -> UvResult<Vec<u8>> {
    Ok(current_dir(&mut [0; LUV_PATH_CAPACITY])?
        .to_bytes()
        .to_vec())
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
struct NativeCpuInfo<'a> {
    model: Option<CStrArg<'a>>,
    speed: i32,
    times: CpuTimes,
}

pub struct CpuInfo {
    pub model: Option<CString>,
    pub speed: i32,
    pub times: CpuTimes,
}

/// What a function of libuv makes a list of.
trait Listed {
    /// The layout of an entry, whose texts live as long as the list.
    type Entry<'a>;
    const LIST: extern "C" fn(&mut *mut c_void, &mut i32) -> i32;
    const FREE: unsafe extern "C" fn(*mut c_void, i32);
}

struct Cpus;
impl Listed for Cpus {
    type Entry<'a> = NativeCpuInfo<'a>;
    const LIST: extern "C" fn(&mut *mut c_void, &mut i32) -> i32 = ffi::uv_cpu_info;
    const FREE: unsafe extern "C" fn(*mut c_void, i32) = ffi::uv_free_cpu_info;
}

struct Interfaces;
impl Listed for Interfaces {
    type Entry<'a> = NativeInterface<'a>;
    const LIST: extern "C" fn(&mut *mut c_void, &mut i32) -> i32 = ffi::uv_interface_addresses;
    const FREE: unsafe extern "C" fn(*mut c_void, i32) = ffi::uv_free_interface_addresses;
}

/// A list that libuv made, until it is dropped.
struct NativeList<T: Listed> {
    first: *mut c_void,
    count: i32,
    _of: PhantomData<T>,
}

impl<T: Listed> NativeList<T> {
    fn read() -> UvResult<Self> {
        let (mut first, mut count) = (ptr::null_mut(), 0);
        UvError::from_status(T::LIST(&mut first, &mut count))?;
        Ok(Self {
            first,
            count,
            _of: PhantomData,
        })
    }

    fn entries(&self) -> &[T::Entry<'_>] {
        if self.count <= 0 || self.first.is_null() {
            return &[];
        }
        // SAFETY: libuv made `count` entries of this layout, and they stay until `self` is dropped.
        unsafe { core::slice::from_raw_parts(self.first.cast(), self.count as usize) }
    }
}

impl<T: Listed> Drop for NativeList<T> {
    fn drop(&mut self) {
        if !self.first.is_null() {
            // SAFETY: the function that made the list has this one to free it, and nothing borrows it any more.
            unsafe { T::FREE(self.first, self.count) };
        }
    }
}

pub fn cpu_info() -> UvResult<Vec<CpuInfo>> {
    let list = NativeList::<Cpus>::read()?;
    Ok(list
        .entries()
        .iter()
        .map(|cpu| CpuInfo {
            model: cpu.model.map(|model| model.text().to_owned()),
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
struct NativeInterface<'a> {
    name: Option<CStrArg<'a>>,
    mac: [u8; 6],
    internal: i32,
    // Each is a union of sockaddr_in and sockaddr_in6.
    address: [u32; 7],
    netmask: [u32; 7],
}

/// The address in such a union.
fn socket_address(words: &[u32; 7]) -> Option<SocketAddr> {
    let mut bytes = [0; 28];
    for (part, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        *part = word.to_ne_bytes();
    }
    decode_sockaddr_bytes(&bytes)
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
    // libuv clears the list before it fills it, so also the bytes that an address of IPv4 leaves are written.
    let list = NativeList::<Interfaces>::read()?;
    Ok(list
        .entries()
        .iter()
        .filter_map(|entry| {
            let address = socket_address(&entry.address)?;
            let netmask = socket_address(&entry.netmask)?;
            Some(InterfaceAddr {
                name: CStrArg::text_or_empty(entry.name).to_owned(),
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
        .collect())
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AddrHints {
    pub stream: bool,
}

pub(super) struct ResolvedAddresses(ffi::OwnedAddrInfo);

impl ResolvedAddresses {
    /// Takes ownership of the `addrinfo` list populated by a successful synchronous
    /// `uv_getaddrinfo` call into a private [`ffi::GetAddrInfoReqBuf`].
    pub(super) fn from_sync_req(req: ffi::GetAddrInfoReqBuf) -> Self {
        Self(req.into_addrinfo())
    }

    pub(super) fn decode(&self) -> Vec<AddrInfo> {
        let mut found = Vec::new();
        for info in self.0.iter() {
            if let Some(addr) = info.addr_bytes().and_then(decode_sockaddr_bytes) {
                found.push(AddrInfo {
                    address: addr,
                    socket_type: info.socket_type,
                    protocol: info.protocol,
                    canonname: info.canonname().map(CStr::to_owned),
                });
            }
        }
        found
    }
}

impl AddrHints {
    fn native(self) -> ffi::AddrHintsNative {
        ffi::AddrHintsNative::new(0, 0, if self.stream { SOCK_STREAM } else { 0 }, 0)
    }
}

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
pub(super) struct DnsCompletion {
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
    let completion = DnsCompletion {
        request: request.clone(),
        callback: Some(Box::new(callback)),
    };
    let submitted = with_loop(|loop_| {
        Ok(ffi::submit_getaddrinfo(
            loop_,
            node,
            service,
            &hints,
            completion,
            dns_complete,
        ))
    })?;
    if let Err((code, completion)) = submitted {
        drop(completion);
        return Err(UvError(code));
    }
    Ok(request)
}

fn dns_complete(mut completion: DnsCompletion, status: i32, addresses: ffi::OwnedAddrInfo) {
    fast_callback_boundary(|| {
        completion.request.0.set(false);
        let addresses = ResolvedAddresses(addresses);
        if !can_dispatch() {
            return;
        }
        let result = UvError::from_status(status).map(|_| addresses.decode());
        drop(addresses);
        if let Some(callback) = completion.callback.take() {
            callback(result);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_of_libuv_are_read_and_given_back() {
        let cpus = cpu_info().unwrap();
        assert!(!cpus.is_empty());
        let addresses = interface_addresses().unwrap();
        let loopback = addresses.iter().find(|address| address.internal);
        assert!(loopback.is_none_or(|it| it.address.is_loopback() || it.address.is_ipv6()));
        assert!(addresses.iter().all(|it| !it.name.is_empty()));
    }

    #[test]
    fn an_address_of_the_union_is_read_by_its_family() {
        assert_eq!(socket_address(&[0; 7]), None);
    }
}
