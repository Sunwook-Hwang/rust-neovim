//! Centralized `libc`, POSIX, and `iconv` external C bindings.

use core::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void};

#[cfg(unix)]
#[repr(C)]
pub struct Iovec {
    pub base: *mut u8,
    pub len: usize,
}

/// The one way to call `msync` that changes nothing: Linux starts no write for it.
#[cfg(target_os = "linux")]
#[repr(i32)]
#[derive(Clone, Copy)]
pub enum SyncMode {
    Async = 1,
}

/// `struct rlimit` of 64-bit macOS and Linux.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limit {
    pub soft: u64,
    pub hard: u64,
}

/// Room for a `struct tm`, whose first fields are nine `int` everywhere: at most 56 bytes of 64.
/// Private field prevents safe code from forging `tm_zone` pointers.
#[repr(C, align(8))]
pub struct Tm([i32; 16]);

impl Tm {
    #[inline]
    pub const fn zeroed() -> Self {
        Self([0; 16])
    }

    #[cfg(unix)]
    #[inline]
    pub const fn with_unknown_dst() -> Self {
        let mut raw = [0; 16];
        raw[8] = -1;
        Self(raw)
    }

    #[inline]
    pub const fn as_ptr(&self) -> *const c_void {
        (&raw const self.0).cast()
    }
}

/// The longest text that `strftime()` of Vimscript gives, with its NUL.
pub type TimeText = [u8; 256];

/// Exact size of a [`TimeText`].
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct TimeTextLen(usize);

pub const TIME_TEXT_LEN: TimeTextLen = TimeTextLen(size_of::<TimeText>());

/// `struct passwd`: an account, whose texts stay for `'a`.
#[cfg(unix)]
#[repr(C)]
#[derive(Default)]
pub struct Passwd<'a> {
    pub name: Option<crate::cstr_arg::CStrArg<'a>>,
    password: Option<crate::cstr_arg::CStrArg<'a>>,
    pub uid: u32,
    pub gid: u32,
    #[cfg(not(target_os = "linux"))]
    change: i64,
    #[cfg(not(target_os = "linux"))]
    class: Option<crate::cstr_arg::CStrArg<'a>>,
    gecos: Option<crate::cstr_arg::CStrArg<'a>>,
    pub dir: Option<crate::cstr_arg::CStrArg<'a>>,
    pub shell: Option<crate::cstr_arg::CStrArg<'a>>,
    #[cfg(not(target_os = "linux"))]
    expire: i64,
}

#[cfg(target_os = "macos")]
const _: () = assert!(size_of::<Passwd<'_>>() == 72);
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
const _: () = assert!(size_of::<Passwd<'_>>() == 48);

/// Room for the texts of one account.
#[cfg(unix)]
pub type PasswdText = [u8; 1 << 16];

/// Exact size of a [`PasswdText`].
#[cfg(unix)]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct PasswdTextLen(usize);

#[cfg(unix)]
pub const PASSWD_TEXT_LEN: PasswdTextLen = PasswdTextLen(size_of::<PasswdText>());

#[cfg(unix)]
#[repr(C)]
pub struct Timespec {
    pub tv_sec: i64,
    pub tv_nsec: c_long,
}

#[cfg(unix)]
#[repr(C)]
#[derive(Default)]
pub struct Timeval {
    pub tv_sec: i64,
    #[cfg(target_os = "macos")]
    pub tv_usec: c_int,
    #[cfg(not(target_os = "macos"))]
    pub tv_usec: c_long,
}

#[cfg(unix)]
#[repr(C)]
#[derive(Default)]
pub struct SysRusage {
    pub ru_utime: Timeval,
    pub ru_stime: Timeval,
    pub ru_maxrss: c_long,
    pub ru_ixrss: c_long,
    pub ru_idrss: c_long,
    pub ru_isrss: c_long,
    pub ru_minflt: c_long,
    pub ru_majflt: c_long,
    pub ru_nswap: c_long,
    pub ru_inblock: c_long,
    pub ru_oublock: c_long,
    pub ru_msgsnd: c_long,
    pub ru_msgrcv: c_long,
    pub ru_nsignals: c_long,
    pub ru_nvcsw: c_long,
    pub ru_nivcsw: c_long,
}

#[cfg(target_os = "macos")]
#[repr(C)]
pub struct Utsname {
    pub sysname: [u8; 256],
    pub nodename: [u8; 256],
    pub release: [u8; 256],
    pub version: [u8; 256],
    pub machine: [u8; 256],
}

#[cfg(all(unix, not(target_os = "macos")))]
#[repr(C)]
pub struct Utsname {
    pub sysname: [u8; 65],
    pub nodename: [u8; 65],
    pub release: [u8; 65],
    pub version: [u8; 65],
    pub machine: [u8; 65],
    pub domainname: [u8; 65],
}

#[cfg(target_os = "macos")]
impl Default for Utsname {
    fn default() -> Self {
        Self {
            sysname: [0; 256],
            nodename: [0; 256],
            release: [0; 256],
            version: [0; 256],
            machine: [0; 256],
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
impl Default for Utsname {
    fn default() -> Self {
        Self {
            sysname: [0; 65],
            nodename: [0; 65],
            release: [0; 65],
            version: [0; 65],
            machine: [0; 65],
            domainname: [0; 65],
        }
    }
}

/// Guaranteed count token `3` for `getloadavg(&mut [f64; 3], LOAD_AVG_THREE)`.
#[cfg(unix)]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct LoadAvgCount(c_int);

#[cfg(unix)]
pub const LOAD_AVG_THREE: LoadAvgCount = LoadAvgCount(3);

/// 257-byte buffer for `gethostname` (256 bytes + trailing NUL).
#[cfg(unix)]
#[repr(transparent)]
pub struct HostnameBuf(pub [u8; 257]);

#[cfg(unix)]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct HostnameCap(usize);

#[cfg(unix)]
pub const HOSTNAME_CAP: HostnameCap = HostnameCap(256);

/// 64-byte buffer for `if_indextoname` (`>= IF_NAMESIZE` on all Unix platforms).
#[cfg(unix)]
#[repr(transparent)]
pub struct IfNameBuf(pub [u8; 64]);

/// Guaranteed `unsigned char` value (`0..=255`) for C `<ctype.h>` functions (`toupper`/`tolower`).
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct UnsignedChar(c_int);

impl UnsignedChar {
    #[inline]
    pub const fn from_u8(byte: u8) -> Self {
        Self(byte as c_int)
    }
}

/// Guaranteed `TASK_CATEGORY_POLICY` flavor (`1`) for `task_policy_set`.
#[cfg(target_vendor = "apple")]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct TaskCategoryFlavor(i32);

#[cfg(target_vendor = "apple")]
pub const TASK_CATEGORY_POLICY: TaskCategoryFlavor = TaskCategoryFlavor(1);

/// Guaranteed `TASK_CATEGORY_POLICY_COUNT` (`1`) for `task_policy_set`.
#[cfg(target_vendor = "apple")]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct TaskCategoryCount(u32);

#[cfg(target_vendor = "apple")]
pub const TASK_CATEGORY_POLICY_COUNT: TaskCategoryCount = TaskCategoryCount(1);

/// Guaranteed `NULL` (`LocaleRef`) selecting the system locale for `LocaleRefGetPartString`.
#[cfg(target_vendor = "apple")]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct SystemLocaleRef(*const c_void);

#[cfg(target_vendor = "apple")]
pub const SYSTEM_LOCALE: SystemLocaleRef = SystemLocaleRef(core::ptr::null());

/// Guaranteed `ByteCount` (`40`) within [`LocalePartBuf`] for `LocaleRefGetPartString`.
#[cfg(target_vendor = "apple")]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct LocalePartCap(c_ulong);

#[cfg(target_vendor = "apple")]
pub const LOCALE_PART_CAP: LocalePartCap = LocalePartCap(40);

/// 50-byte buffer for `LocaleRefGetPartString` (cap 40 + suffix + NUL).
#[cfg(target_vendor = "apple")]
#[repr(transparent)]
pub struct LocalePartBuf(pub [u8; 50]);

/// Typed mimalloc v2 `mi_option_t` selector (`include/mimalloc.h`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MiOption(i32);

impl MiOption {
    /// `mi_option_purge_delay` in mimalloc v2 (`include/mimalloc.h`).
    pub const PURGE_DELAY: Self = Self(15);
    /// `mi_option_arena_reserve` in mimalloc v2, in KiB.
    pub const ARENA_RESERVE: Self = Self(23);
}

/// Typed null `void *` for C functions that accept an unused opaque pointer.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct NullPtr(*mut c_void);

pub const NULL_PTR: NullPtr = NullPtr(core::ptr::null_mut());

/// Compile-time zero length paired with [`NULL_PTR`] for read-only `sysctl` queries.
#[cfg(target_os = "macos")]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct ZeroLen(usize);

#[cfg(target_os = "macos")]
pub const ZERO_LEN: ZeroLen = ZeroLen(0);

/// Compile-time MIB length `2` for two-element `sysctl` queries.
#[cfg(target_os = "macos")]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct MibLen2(u32);

#[cfg(target_os = "macos")]
pub const MIB_LEN_2: MibLen2 = MibLen2(2);

/// Two-element macOS `sysctl` MIB guaranteed to return a single `u64`.
#[cfg(target_os = "macos")]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct SysctlU64Mib([c_int; 2]);

#[cfg(target_os = "macos")]
impl SysctlU64Mib {
    /// `CTL_HW` (6), `HW_MEMSIZE` (24).
    pub const HW_MEMSIZE: Self = Self([6, 24]);
}

/// Byte-length token (`sizeof(u64)`) for [`sysctl_u64`].
#[cfg(target_os = "macos")]
#[repr(transparent)]
pub struct SysctlU64Len(usize);

#[cfg(target_os = "macos")]
impl SysctlU64Len {
    #[inline]
    pub const fn new() -> Self {
        Self(core::mem::size_of::<u64>())
    }
}

#[cfg(target_os = "macos")]
impl Default for SysctlU64Len {
    fn default() -> Self {
        Self::new()
    }
}

/// Two-element macOS `sysctl` MIB guaranteed to return a `Timeval`.
#[cfg(target_os = "macos")]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct SysctlTimevalMib([c_int; 2]);

#[cfg(target_os = "macos")]
impl SysctlTimevalMib {
    /// `CTL_KERN` (1), `KERN_BOOTTIME` (21).
    pub const KERN_BOOTTIME: Self = Self([1, 21]);
}

/// Byte-length token (`sizeof(Timeval)`) for [`sysctl_timeval`].
#[cfg(target_os = "macos")]
#[repr(transparent)]
pub struct SysctlTimevalLen(usize);

#[cfg(target_os = "macos")]
impl SysctlTimevalLen {
    #[inline]
    pub const fn new() -> Self {
        Self(core::mem::size_of::<Timeval>())
    }
}

#[cfg(target_os = "macos")]
impl Default for SysctlTimevalLen {
    fn default() -> Self {
        Self::new()
    }
}

/// macOS `vm_statistics64_data_t` output buffer for [`host_vm_info64`].
#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Default)]
pub struct VmStat64 {
    pub free_count: u32,
    pub active_count: u32,
    pub inactive_count: u32,
    pub wire_count: u32,
    rest: [u64; 24],
}

#[cfg(target_os = "macos")]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct VmInfo64Flavor(c_int);

#[cfg(target_os = "macos")]
pub const HOST_VM_INFO64: VmInfo64Flavor = VmInfo64Flavor(4);

#[cfg(target_os = "macos")]
#[repr(transparent)]
pub struct VmStat64Count(c_uint);

#[cfg(target_os = "macos")]
impl VmStat64Count {
    #[inline]
    pub const fn new() -> Self {
        Self((core::mem::size_of::<VmStat64>() / core::mem::size_of::<u32>()) as c_uint)
    }
}

#[cfg(target_os = "macos")]
impl Default for VmStat64Count {
    fn default() -> Self {
        Self::new()
    }
}

/// macOS `task_basic_info_64_data_t` output buffer for [`task_basic_info64`].
#[cfg(target_os = "macos")]
#[repr(C, packed(4))]
#[derive(Default)]
pub struct TaskBasicInfo64 {
    pub suspend_count: i32,
    pub virtual_size: u64,
    pub resident_size: u64,
    pub user_time: [i32; 2],
    pub system_time: [i32; 2],
    pub policy: i32,
}

#[cfg(target_os = "macos")]
const _: () = assert!(core::mem::size_of::<TaskBasicInfo64>() == 40);

#[cfg(target_os = "macos")]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct TaskBasicInfo64Flavor(c_uint);

/// `TASK_BASIC_INFO_64` on LP64 (`TASK_BASIC_INFO_64_2` = 18 on arm64, 5 on x86_64).
#[cfg(target_os = "macos")]
pub const TASK_BASIC_INFO_64: TaskBasicInfo64Flavor =
    TaskBasicInfo64Flavor(if cfg!(target_arch = "aarch64") { 18 } else { 5 });

#[cfg(target_os = "macos")]
#[repr(transparent)]
pub struct TaskBasicInfo64Count(c_uint);

#[cfg(target_os = "macos")]
impl TaskBasicInfo64Count {
    #[inline]
    pub const fn new() -> Self {
        Self((core::mem::size_of::<TaskBasicInfo64>() / core::mem::size_of::<u32>()) as c_uint)
    }
}

#[cfg(target_os = "macos")]
impl Default for TaskBasicInfo64Count {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Default)]
pub struct MachTimeValue {
    pub seconds: i32,
    pub microseconds: i32,
}

/// macOS `thread_basic_info_data_t` output buffer for [`thread_basic_info`].
#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Default)]
pub struct ThreadBasicInfo {
    pub user_time: MachTimeValue,
    pub system_time: MachTimeValue,
    pub cpu_usage: i32,
    pub policy: i32,
    pub run_state: i32,
    pub flags: i32,
    pub suspend_count: i32,
    pub sleep_time: i32,
}

#[cfg(target_os = "macos")]
const _: () = assert!(core::mem::size_of::<ThreadBasicInfo>() == 40);

#[cfg(target_os = "macos")]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct ThreadBasicInfoFlavor(c_uint);

#[cfg(target_os = "macos")]
pub const THREAD_BASIC_INFO: ThreadBasicInfoFlavor = ThreadBasicInfoFlavor(3);

#[cfg(target_os = "macos")]
#[repr(transparent)]
pub struct ThreadBasicInfoCount(c_uint);

#[cfg(target_os = "macos")]
impl ThreadBasicInfoCount {
    #[inline]
    pub const fn new() -> Self {
        Self((core::mem::size_of::<ThreadBasicInfo>() / core::mem::size_of::<u32>()) as c_uint)
    }
}

#[cfg(target_os = "macos")]
impl Default for ThreadBasicInfoCount {
    fn default() -> Self {
        Self::new()
    }
}

/// Linear Mach thread port send right obtained from `mach_thread_self` and released once on drop.
#[cfg(target_os = "macos")]
#[repr(transparent)]
struct MachPortRight(c_uint);

/// Owns a Mach thread port send right for the calling thread; deallocates it on drop.
#[cfg(target_os = "macos")]
pub struct OwnedMachThreadPort(Option<MachPortRight>);

#[cfg(target_os = "macos")]
impl OwnedMachThreadPort {
    #[inline]
    pub fn current() -> Self {
        Self(Some(mach_thread_self()))
    }

    #[inline]
    pub fn raw(&self) -> c_uint {
        self.0.as_ref().expect("Mach port is live until drop").0
    }
}

#[cfg(target_os = "macos")]
impl Drop for OwnedMachThreadPort {
    fn drop(&mut self) {
        if let Some(port) = self.0.take() {
            let _ = mach_port_deallocate(task_self_trap(), port);
        }
    }
}

/// Linear token for an open `dlopen` handle, consumed once by `dlclose` in [`DynamicLibrary::drop`].
#[cfg(unix)]
#[repr(transparent)]
struct OwnedDlHandle(core::ptr::NonNull<c_void>);

/// Borrowed view of an open [`DynamicLibrary`] for `dlsym`.
#[cfg(unix)]
#[repr(transparent)]
#[derive(Clone, Copy)]
struct DlHandle<'a>(
    core::ptr::NonNull<c_void>,
    core::marker::PhantomData<&'a DynamicLibrary>,
);

/// A shared library that is open (`uv_dlopen`/`uv_dlsym`/`uv_dlclose`); dropping it closes it.
#[cfg(unix)]
pub struct DynamicLibrary(Option<OwnedDlHandle>);

#[cfg(unix)]
impl DynamicLibrary {
    /// # Safety
    /// Opening a library runs its initializers in this process.
    pub unsafe fn open(path: &core::ffi::CStr) -> Result<Self, std::ffi::CString> {
        const RTLD_LAZY: c_int = 1;
        dl_last_error();
        // SAFETY: the path ends with a NUL, and the caller answers for the initializers.
        let handle = unsafe { dlopen(path.as_ptr(), RTLD_LAZY) };
        core::ptr::NonNull::new(handle)
            .map(|raw| Self(Some(OwnedDlHandle(raw))))
            .ok_or_else(|| dl_last_error().unwrap_or_else(|| c"no error".to_owned()))
    }

    #[inline]
    fn as_handle(&self) -> DlHandle<'_> {
        let raw = self
            .0
            .as_ref()
            .expect("DynamicLibrary is open until drop")
            .0;
        DlHandle(raw, core::marker::PhantomData)
    }

    /// The address of `name`. A symbol may have the address NULL: only the error text says that it is missing.
    pub fn symbol(&self, name: &core::ffi::CStr) -> Result<*mut c_void, std::ffi::CString> {
        dl_last_error();
        let address = dlsym(self.as_handle(), crate::cstr_arg::CStrArg::new(name));
        dl_last_error().map_or(Ok(address), Err)
    }

    /// Leaves the library open to the end of the process.
    pub fn keep_loaded(self) {
        core::mem::forget(self);
    }
}

#[cfg(unix)]
impl Drop for DynamicLibrary {
    fn drop(&mut self) {
        if let Some(handle) = self.0.take() {
            let _ = dlclose(handle);
        }
    }
}

/// Takes the pending `dl*` error text; the system clears it with this call.
#[cfg(unix)]
fn dl_last_error() -> Option<std::ffi::CString> {
    let text = dlerror();
    // SAFETY: `dlerror` returns NULL or a NUL-terminated C string valid until the next `dl*` call on this thread.
    (!text.is_null()).then(|| unsafe { core::ffi::CStr::from_ptr(text) }.to_owned())
}

/// A borrowed reference to a live `pthread_t` guaranteed to remain alive for `'a`.
///
/// Constructible only via [`LiveThread::from_raw`], which places the liveness obligation
/// on the caller (analogous to `std::os::fd::BorrowedFd::borrow_raw`).
#[cfg(unix)]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct LiveThread<'a> {
    tid: usize,
    _life: core::marker::PhantomData<(*const (), &'a ())>,
}

#[cfg(unix)]
impl<'a> LiveThread<'a> {
    /// # Safety
    /// `tid` must identify a live `pthread_t` for the entire lifetime `'a`.
    #[inline]
    pub const unsafe fn from_raw(tid: usize) -> Self {
        Self {
            tid,
            _life: core::marker::PhantomData,
        }
    }

    /// Whether this is the thread `tid`.
    pub const fn is(self, tid: usize) -> bool {
        self.tid == tid
    }
}

/// The calling thread's `pthread_t`; `!Send + !Sync` so it is always live on the thread
/// that created it.
#[cfg(target_os = "linux")]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct CurrentThread {
    tid: usize,
    _not_send_sync: core::marker::PhantomData<*const ()>,
}

#[cfg(target_os = "linux")]
impl CurrentThread {
    #[inline]
    pub fn current() -> Self {
        Self {
            tid: pthread_self(),
            _not_send_sync: core::marker::PhantomData,
        }
    }
}

/// ABI-compatible `struct sched_param` buffer (8 bytes on macOS, 4 bytes on Linux).
#[cfg(unix)]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SchedParam {
    pub sched_priority: c_int,
    _opaque: [u8; 4],
}

#[cfg(unix)]
impl SchedParam {
    #[inline]
    pub const fn zeroed() -> Self {
        Self {
            sched_priority: 0,
            _opaque: [0; 4],
        }
    }
}

/// 64-byte buffer for `pthread_getname_np`.
#[cfg(unix)]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct ThreadNameBuf(pub [u8; 64]);

/// Exact length parameter (`64`) paired with [`ThreadNameBuf`].
#[cfg(unix)]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct ThreadNameLen(usize);

#[cfg(unix)]
pub const THREAD_NAME_LEN: ThreadNameLen = ThreadNameLen(64);

/// 128-byte, 8-byte-aligned `cpu_set_t` buffer (`CPU_SETSIZE = 1024` bits on Linux).
#[cfg(target_os = "linux")]
#[repr(C, align(8))]
#[derive(Clone, Copy)]
pub struct LinuxCpuSet(pub [u8; 128]);

/// Exact size parameter (`128`) paired with [`LinuxCpuSet`].
#[cfg(target_os = "linux")]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct CpuSetSize(usize);

#[cfg(target_os = "linux")]
pub const LINUX_CPU_SET_SIZE: CpuSetSize = CpuSetSize(128);

/// Name of a socket option whose value is one `c_int`.
#[cfg(unix)]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct SockOptIntName(c_int);

#[cfg(target_os = "macos")]
pub const SO_TYPE: SockOptIntName = SockOptIntName(0x1008);
#[cfg(all(unix, not(target_os = "macos")))]
pub const SO_TYPE: SockOptIntName = SockOptIntName(3);

#[cfg(target_os = "macos")]
pub const SO_NOSIGPIPE: SockOptIntName = SockOptIntName(0x1022);

/// Exact option length (`size_of::<c_int>()`) paired with a `c_int` in `setsockopt_int` and `getsockopt_int`, which
/// never makes it longer.
#[cfg(unix)]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct SockOptIntLen(u32);

#[cfg(unix)]
pub const SOCKOPT_INT_LEN: SockOptIntLen = SockOptIntLen(core::mem::size_of::<c_int>() as u32);

/// Room for the longest address that a socket can have: 128 bytes on Linux, and 255 on macOS, where one byte holds
/// its length. The length that `getsockname` writes, which may be that of an address it cut, is right for it too.
#[cfg(unix)]
#[repr(C, align(8))]
pub struct SockAddrBuf(pub [u8; 256]);

#[cfg(unix)]
#[repr(transparent)]
pub struct SockAddrLen(u32);

#[cfg(unix)]
impl SockAddrLen {
    pub const fn new() -> Self {
        Self(core::mem::size_of::<SockAddrBuf>() as u32)
    }
}

#[cfg(unix)]
impl Default for SockAddrLen {
    fn default() -> Self {
        Self::new()
    }
}

// A call that opens a descriptor writes it over the -1 that `None` is.
#[cfg(unix)]
const _: () = assert!(size_of::<Option<std::os::fd::OwnedFd>>() == size_of::<c_int>());

/// The three descriptors that every process has and nobody owns: they may be made to name something else at any time.
#[cfg(unix)]
#[repr(i32)]
#[derive(Clone, Copy, Debug)]
pub enum StdDescriptor {
    Input = 0,
    Output = 1,
    Error = 2,
}

/// What `fcntl` is asked for a descriptor. Each takes a number or nothing, and none reads memory.
#[cfg(unix)]
#[derive(Clone, Copy, Debug)]
pub enum DescriptorCommand {
    /// A copy with this number or the next free one, closed in a child.
    DuplicateFrom(i32),
    GetFlags,
    SetFlags(i32),
    GetStatus,
    SetStatus(i32),
    /// Orders the writes so far before all later ones, without the full flush of the device.
    #[cfg(target_os = "macos")]
    WriteBarrier,
}

/// `FD_CLOEXEC` of [`DescriptorCommand::SetFlags`].
#[cfg(unix)]
pub const CLOSE_ON_EXEC: i32 = 1;

/// `fcntl(2)`; -1 is a failure, also for a number that names no descriptor.
#[cfg(unix)]
pub fn control_descriptor(fd: i32, command: DescriptorCommand) -> i32 {
    #[cfg(target_os = "macos")]
    const F_DUPFD_CLOEXEC: i32 = 67;
    #[cfg(not(target_os = "macos"))]
    const F_DUPFD_CLOEXEC: i32 = 1030;
    let (number, argument) = match command {
        DescriptorCommand::DuplicateFrom(least) => (F_DUPFD_CLOEXEC, least),
        DescriptorCommand::GetFlags => (1, 0),
        DescriptorCommand::SetFlags(flags) => (2, flags),
        DescriptorCommand::GetStatus => (3, 0),
        DescriptorCommand::SetStatus(flags) => (4, flags),
        #[cfg(target_os = "macos")]
        DescriptorCommand::WriteBarrier => (85, 0),
    };
    // SAFETY: each of these commands takes an `int` or ignores its argument, and uses no memory of the process.
    unsafe { fcntl(fd, number, argument) }
}

/// What a terminal is asked to do by `ioctl`.
#[cfg(unix)]
#[derive(Clone, Copy, Debug)]
pub enum TerminalRequest {
    /// Rows, columns, and two sizes in pixels: `struct winsize`.
    SetWindowSize([u16; 4]),
    /// Becomes the terminal of the session that the process leads.
    BecomeControlling,
}

/// `ioctl(2)` for a terminal; -1 is a failure, also for what is no terminal.
#[cfg(unix)]
pub fn request_terminal(fd: i32, request: TerminalRequest) -> i32 {
    #[cfg(target_os = "macos")]
    const NUMBERS: [c_ulong; 2] = [0x8008_7467, 0x2000_7461];
    #[cfg(not(target_os = "macos"))]
    const NUMBERS: [c_ulong; 2] = [0x5414, 0x540E];
    let (number, argument) = match &request {
        TerminalRequest::SetWindowSize(size) => (NUMBERS[0], size.as_ptr()),
        TerminalRequest::BecomeControlling => (NUMBERS[1], core::ptr::null()),
    };
    // SAFETY: the first request reads the eight bytes of a `struct winsize`, which live until the end of this
    // function; the second takes the number zero in the place of an address.
    unsafe { ioctl(fd, number, argument) }
}

/// What a process that `posix_spawn` starts does with its descriptors and its directory before the program runs.
#[cfg(target_os = "macos")]
#[repr(transparent)]
pub struct SpawnActions(Option<core::ptr::NonNull<c_void>>);

#[cfg(target_os = "macos")]
impl SpawnActions {
    /// None when there is no memory.
    pub fn new() -> Option<Self> {
        let mut actions = Self(None);
        (posix_spawn_file_actions_init(&mut actions) == 0).then_some(actions)
    }
}

#[cfg(target_os = "macos")]
impl Drop for SpawnActions {
    fn drop(&mut self) {
        // SAFETY: nothing uses the actions after their owner, and C does nothing for one that it never filled.
        unsafe { posix_spawn_file_actions_destroy(self) };
    }
}

/// The signals and the session of a process that `posix_spawn` starts. C has them on its heap; the program has the
/// one record that every terminal is started with, and keeps it.
#[cfg(target_os = "macos")]
#[repr(transparent)]
pub struct SpawnAttributes(Option<core::ptr::NonNull<c_void>>);

#[cfg(target_os = "macos")]
impl SpawnAttributes {
    /// None when there is no memory.
    pub fn new() -> Option<Self> {
        let mut attributes = Self(None);
        (posix_spawnattr_init(&mut attributes) == 0).then_some(attributes)
    }
}

/// `st_mode` of what is open as `fd`: its kind and its permissions. `None` when the descriptor cannot be asked.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn open_mode(fd: i32) -> Option<u32> {
    let mut stat = StatBuf([0; 18]);
    if fstat(fd, &mut stat) != 0 {
        return None;
    }
    // The device takes four bytes on macOS, and the number of links comes before the mode on x86_64 Linux only.
    #[cfg(target_os = "macos")]
    let mode = (stat.0[0] >> 32) as u32 & 0xffff;
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    let mode = stat.0[3] as u32;
    #[cfg(all(target_os = "linux", not(target_arch = "x86_64")))]
    let mode = stat.0[2] as u32;
    Some(mode)
}

/// 72-byte, 8-byte-aligned buffer matching `struct termios` on Unix targets
/// (`sizeof(struct termios)` is 72 bytes on macOS arm64 and 60 bytes on Linux).
#[cfg(unix)]
#[repr(C, align(8))]
#[derive(Clone, Copy)]
pub struct TermiosBuf {
    pub bytes: [u8; 72],
}

#[cfg(unix)]
impl TermiosBuf {
    pub const fn zeroed() -> Self {
        Self { bytes: [0; 72] }
    }
}

/// `struct stat`: 144 bytes on macOS with 64-bit inodes, where `st_size` is at byte 96, and on x86_64 Linux; less on
/// other Linux systems.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[repr(C)]
pub struct StatBuf([i64; 18]);

/// The size of what is open as `fd`; of a kqueue that is the number of the events that wait in it. `None` when the
/// descriptor cannot be asked. It costs the system call and nothing more: the reader of keys asks before each key.
#[cfg(target_os = "macos")]
pub fn open_size(fd: i32) -> Option<i64> {
    let mut stat = StatBuf([0; 18]);
    (fstat(fd, &mut stat) == 0).then_some(stat.0[12])
}

/// 128-byte, 8-byte-aligned buffer large enough for `sigset_t` on all Unix targets.
#[cfg(not(windows))]
#[repr(C, align(8))]
#[derive(Clone, Copy)]
pub struct SigSet([u64; 16]);

#[cfg(not(windows))]
impl SigSet {
    pub const fn zeroed() -> Self {
        Self([0; 16])
    }
}

/// POSIX `struct pollfd`.
#[cfg(not(windows))]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PollFd {
    pub fd: i32,
    pub events: i16,
    pub revents: i16,
}

/// Guaranteed count token `1` for [`poll_one`].
#[cfg(not(windows))]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct PollOne(c_ulong);

#[cfg(not(windows))]
pub const POLL_ONE: PollOne = PollOne(1);

/// 128-byte buffer for `ptsname_r`.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[repr(transparent)]
pub struct PtsNameBuf(pub [u8; 128]);

/// Guaranteed buffer length token `128` for [`ptsname_r`].
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct PtsNameCap(usize);

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub const PTSNAME_CAP: PtsNameCap = PtsNameCap(128);

/// Linear token for an open `iconv_t` descriptor, consumed once by `iconv_close` on drop.
#[repr(transparent)]
#[derive(Debug)]
struct OwnedIconv(core::ptr::NonNull<c_void>);

/// Owns an open `iconv_t` conversion descriptor and closes it on drop.
#[derive(Debug)]
pub struct IconvHandle(Option<OwnedIconv>);

impl IconvHandle {
    /// Opens an `iconv` descriptor from `from` to `to`, returning `None` on failure.
    pub fn open(to: &core::ffi::CStr, from: &core::ffi::CStr) -> Option<Self> {
        let descriptor = iconv_open(to.into(), from.into());
        if descriptor.addr() == usize::MAX {
            return None;
        }
        core::ptr::NonNull::new(descriptor).map(|raw| Self(Some(OwnedIconv(raw))))
    }

    #[inline]
    pub fn as_ptr(&self) -> *mut c_void {
        self.0
            .as_ref()
            .expect("IconvHandle is open until drop")
            .0
            .as_ptr()
    }
}

impl Drop for IconvHandle {
    fn drop(&mut self) {
        if let Some(cd) = self.0.take() {
            let _ = iconv_close(cd);
        }
    }
}

/// Linear non-null token for an open C `FILE *`, consumed once by `fclose` on drop.
#[repr(transparent)]
#[derive(Debug)]
struct RawFile(core::ptr::NonNull<c_void>);

/// Borrowed non-null C `FILE *` stream valid for `'a`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub struct FileStream<'a>(
    core::ptr::NonNull<c_void>,
    core::marker::PhantomData<&'a c_void>,
);

/// Owns an open C `FILE *` returned by `fopen` and closes it via `fclose` on drop.
#[derive(Debug)]
pub struct OwnedFile(Option<RawFile>);

impl OwnedFile {
    /// Opens `path` with C stdio `mode`, returning `None` on failure.
    pub fn open(path: &core::ffi::CStr, mode: &core::ffi::CStr) -> Option<Self> {
        fopen_owned(path.into(), mode.into()).map(|raw| Self(Some(raw)))
    }

    #[inline]
    pub fn as_stream(&self) -> FileStream<'_> {
        let raw = self.0.as_ref().expect("OwnedFile is open until drop").0;
        FileStream(raw, core::marker::PhantomData)
    }
}

impl Drop for OwnedFile {
    fn drop(&mut self) {
        if let Some(file) = self.0.take() {
            let _ = fclose_owned(file);
        }
    }
}

/// Process standard error as a borrowed [`FileStream`], or `None` if null.
pub fn stderr_stream<'a>() -> Option<FileStream<'a>> {
    core::ptr::NonNull::new(stderr).map(|raw| FileStream(raw, core::marker::PhantomData))
}

/// Process standard output as a borrowed [`FileStream`], or `None` if null.
pub fn stdout_stream<'a>() -> Option<FileStream<'a>> {
    core::ptr::NonNull::new(stdout).map(|raw| FileStream(raw, core::marker::PhantomData))
}

/// Standard POSIX signal disposition (`SIG_DFL` or `SIG_IGN`) for [`signal`].
#[cfg(unix)]
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct SignalAction(usize);

#[cfg(unix)]
impl SignalAction {
    pub const DEFAULT: Self = Self(0);
    pub const IGNORE: Self = Self(1);
}

#[allow(clashing_extern_declarations, dead_code)]
#[cfg_attr(target_os = "macos", link(name = "iconv"))]
unsafe extern "C" {
    pub safe fn abort() -> !;
    pub safe fn atan2(a: f64, b: f64) -> f64;
    pub fn atoi(s: *const u8) -> i32;
    pub fn atol(s: *const u8) -> c_long;
    pub safe fn calloc(count: usize, size: usize) -> *mut c_void;
    pub fn close(fd: i32) -> i32;
    #[cfg(not(windows))]
    pub safe fn dup(fd: i32) -> i32;
    pub fn exit(status: i32) -> !;
    pub fn fclose(file: *mut c_void) -> i32;
    #[link_name = "fclose"]
    safe fn fclose_owned(file: RawFile) -> i32;
    pub safe fn fflush(file: FileStream<'_>) -> i32;
    pub fn fileno(stream: *mut c_void) -> i32;
    pub safe fn fmod(a: f64, b: f64) -> f64;
    pub fn fopen(path: *const u8, mode: *const u8) -> *mut c_void;
    #[link_name = "fopen"]
    safe fn fopen_owned(
        path: crate::cstr_arg::CStrArg<'_>,
        mode: crate::cstr_arg::CStrArg<'_>,
    ) -> Option<RawFile>;
    pub safe fn fputs(text: crate::cstr_arg::CStrArg<'_>, stream: FileStream<'_>) -> i32;
    pub fn free(ptr: *mut c_void);
    #[cfg(unix)]
    pub safe fn setuid(uid: u32) -> c_int;
    #[cfg(unix)]
    pub safe fn setgid(gid: u32) -> c_int;

    #[cfg(unix)]
    pub fn access(path: *const c_char, amode: c_int) -> c_int;
    #[cfg(unix)]
    pub safe fn getgid() -> u32;
    #[cfg(unix)]
    pub safe fn getuid() -> u32;
    pub fn iconv(
        cd: *mut c_void,
        inbuf: *mut *const u8,
        inbytesleft: *mut usize,
        outbuf: *mut *mut u8,
        outbytesleft: *mut usize,
    ) -> usize;
    safe fn iconv_close(cd: OwnedIconv) -> i32;
    safe fn iconv_open(
        tocode: crate::cstr_arg::CStrArg<'_>,
        fromcode: crate::cstr_arg::CStrArg<'_>,
    ) -> *mut c_void;
    pub safe fn isalnum(c: UnsignedChar) -> i32;
    pub fn isalpha(c: i32) -> i32;
    pub safe fn islower(c: UnsignedChar) -> i32;
    pub fn isspace(c: i32) -> i32;
    pub fn isupper(c: i32) -> i32;
    #[cfg(unix)]
    pub safe fn kill(pid: i32, signal: i32) -> i32;
    pub fn malloc(size: usize) -> *mut c_void;
    pub fn memchr(data: *const c_void, byte: i32, length: usize) -> *mut c_void;
    pub safe fn mktime(tm: &mut Tm) -> i64;
    #[cfg(unix)]
    pub safe fn nl_langinfo(item: i32) -> *const u8;
    pub safe fn pow(a: f64, b: f64) -> f64;
    pub fn realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    pub fn setlocale(category: i32, locale: *const u8) -> *const u8;
    #[cfg_attr(target_os = "macos", link_name = "__stderrp")]
    #[cfg_attr(not(target_os = "macos"), link_name = "stderr")]
    pub safe static stderr: *mut c_void;
    pub fn snprintf(output: *mut u8, capacity: usize, format: *const u8, ...) -> i32;
    #[cfg_attr(windows, link_name = "_stricmp")]
    pub fn strcasecmp(a: *const u8, b: *const u8) -> i32;
    pub fn strchr(s: *const u8, c: i32) -> *mut u8;
    pub fn strcmp(a: *const u8, b: *const u8) -> i32;
    pub safe fn strcoll(a: crate::cstr_arg::CStrArg<'_>, b: crate::cstr_arg::CStrArg<'_>) -> i32;
    pub safe fn strftime(
        text: &mut TimeText,
        size: TimeTextLen,
        format: crate::cstr_arg::CStrArg<'_>,
        time: &Tm,
    ) -> usize;
    #[cfg_attr(windows, link_name = "_strnicmp")]
    pub fn strncasecmp(a: *const u8, b: *const u8, n: usize) -> i32;
    pub fn strncmp(a: *const c_char, b: *const c_char, n: usize) -> c_int;
    pub fn strnlen(s: *const c_char, limit: usize) -> usize;
    pub safe fn strtod(text: crate::cstr_arg::CStrArg<'_>, end: &mut *mut u8) -> f64;
    pub fn strtoimax(source: *const c_char, end: *mut *mut c_char, base: c_int) -> i64;
    pub fn strtoul(s: *const u8, end: *mut *mut u8, base: i32) -> c_ulong;
    #[cfg(unix)]
    pub safe fn tcgetattr(fd: i32, termios_p: &mut TermiosBuf) -> i32;
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[cfg_attr(
        all(target_os = "macos", target_arch = "x86_64"),
        link_name = "fstat$INODE64"
    )]
    safe fn fstat(fd: i32, stat: &mut StatBuf) -> i32;
    pub safe fn time(seconds: Option<&mut i64>) -> i64;
    pub safe fn tolower(c: UnsignedChar) -> i32;
    pub safe fn toupper(c: UnsignedChar) -> i32;
    pub safe fn towlower(c: u32) -> u32;
    pub safe fn towupper(c: u32) -> u32;
    #[cfg(target_vendor = "apple")]
    pub fn _NSGetEnviron() -> *mut *mut *mut u8;
    #[cfg(target_os = "macos")]
    pub safe fn __error() -> *mut i32;
    #[cfg(target_os = "macos")]
    #[link_name = "__error"]
    pub safe fn errno_cell() -> &'static core::cell::Cell<i32>;
    #[cfg(target_os = "linux")]
    pub safe fn __errno_location() -> *mut i32;
    #[cfg(target_os = "linux")]
    #[link_name = "__errno_location"]
    pub safe fn errno_cell() -> &'static core::cell::Cell<i32>;
    #[cfg(any(target_os = "ios", target_os = "freebsd"))]
    pub safe fn __error() -> *mut i32;
    #[cfg(target_os = "android")]
    pub safe fn __errno_location() -> *mut i32;
    #[cfg(windows)]
    pub safe fn _errno() -> *mut i32;
    #[cfg(windows)]
    pub safe fn _get_errno(value: &mut i32) -> i32;
    #[cfg(windows)]
    pub safe fn _putenv_s(
        name: crate::cstr_arg::CStrArg<'_>,
        value: crate::cstr_arg::CStrArg<'_>,
    ) -> i32;
    #[cfg(windows)]
    pub fn _strnicmp(a: *const u8, b: *const u8, n: usize) -> i32;
    pub fn fseek(f: *mut c_void, offset: c_long, whence: i32) -> i32;
    pub fn ftell(f: *mut c_void) -> c_long;
    pub fn fdopen(fd: i32, mode: *const u8) -> *mut c_void;
    pub safe fn strerror(code: i32) -> *mut u8;
    #[cfg(not(windows))]
    pub safe fn lseek(fd: i32, offset: i64, whence: i32) -> i64;
    #[cfg(windows)]
    #[link_name = "_lseeki64"]
    pub safe fn lseek(fd: i32, offset: i64, whence: i32) -> i64;
    #[cfg(unix)]
    pub fn open(path: *const c_char, flags: i32, ...) -> i32;
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub safe fn ptsname_r(fd: i32, buf: &mut PtsNameBuf, len: PtsNameCap) -> i32;
    #[cfg(unix)]
    fn ioctl(fd: i32, request: c_ulong, ...) -> i32;
    #[cfg(unix)]
    pub safe fn setsid() -> i32;
    pub safe fn getrlimit(resource: i32, limit: &mut Limit) -> i32;
    pub safe fn setrlimit(resource: i32, limit: &Limit) -> i32;
    /// The addresses are only looked up by the kernel, which answers ENOMEM where nothing is mapped.
    #[cfg(target_os = "linux")]
    pub safe fn msync(start: usize, length: usize, flags: SyncMode) -> i32;
    #[cfg(unix)]
    pub fn fork() -> i32;
    #[cfg(unix)]
    pub safe fn execvp(
        file: crate::cstr_arg::CStrArg<'_>,
        argv: crate::cstr_arg::CStrArrayArg<'_>,
    ) -> i32;
    #[cfg(unix)]
    pub safe fn _exit(code: i32) -> !;
    #[cfg(unix)]
    pub safe fn waitpid(pid: i32, status: Option<&mut i32>, opts: i32) -> i32;
    #[cfg(unix)]
    pub safe fn signal(sig: i32, handler: SignalAction) -> usize;
    #[cfg(target_os = "macos")]
    pub safe fn cfsetispeed(termios: &mut TermiosBuf, speed: c_ulong) -> i32;
    #[cfg(all(unix, not(target_os = "macos")))]
    pub safe fn cfsetispeed(termios: &mut TermiosBuf, speed: u32) -> i32;
    #[cfg(target_os = "macos")]
    pub safe fn cfsetospeed(termios: &mut TermiosBuf, speed: c_ulong) -> i32;
    #[cfg(all(unix, not(target_os = "macos")))]
    pub safe fn cfsetospeed(termios: &mut TermiosBuf, speed: u32) -> i32;
    #[cfg(unix)]
    pub fn forkpty(
        master: &mut Option<std::os::fd::OwnedFd>,
        name: NullPtr,
        attributes: &TermiosBuf,
        size: &[u16; 4],
    ) -> i32;
    #[cfg(target_os = "macos")]
    pub safe fn openpty(
        master: &mut Option<std::os::fd::OwnedFd>,
        slave: &mut Option<std::os::fd::OwnedFd>,
        name: &mut PtsNameBuf,
        attributes: &TermiosBuf,
        size: &[u16; 4],
    ) -> i32;
    #[cfg(target_os = "macos")]
    pub safe fn posix_spawn(
        pid: &mut i32,
        path: crate::cstr_arg::CStrArg<'_>,
        actions: &SpawnActions,
        attributes: &SpawnAttributes,
        argv: crate::cstr_arg::CStrArrayArg<'_>,
        envp: crate::cstr_arg::CStrArrayArg<'_>,
    ) -> i32;
    #[cfg(target_os = "macos")]
    safe fn posix_spawn_file_actions_init(actions: &mut SpawnActions) -> i32;
    #[cfg(target_os = "macos")]
    fn posix_spawn_file_actions_destroy(actions: &mut SpawnActions) -> i32;
    #[cfg(target_os = "macos")]
    pub safe fn posix_spawn_file_actions_addopen(
        actions: &mut SpawnActions,
        fd: i32,
        path: crate::cstr_arg::CStrArg<'_>,
        flags: i32,
        mode: u16,
    ) -> i32;
    #[cfg(target_os = "macos")]
    pub safe fn posix_spawn_file_actions_adddup2(
        actions: &mut SpawnActions,
        fd: i32,
        newfd: i32,
    ) -> i32;
    #[cfg(target_os = "macos")]
    pub safe fn posix_spawn_file_actions_addchdir_np(
        actions: &mut SpawnActions,
        path: crate::cstr_arg::CStrArg<'_>,
    ) -> i32;
    #[cfg(target_os = "macos")]
    safe fn posix_spawnattr_init(attributes: &mut SpawnAttributes) -> i32;
    #[cfg(target_os = "macos")]
    pub safe fn posix_spawnattr_setflags(attributes: &mut SpawnAttributes, flags: i16) -> i32;
    #[cfg(target_os = "macos")]
    pub safe fn posix_spawnattr_setsigdefault(
        attributes: &mut SpawnAttributes,
        signals: &u32,
    ) -> i32;
    #[cfg(all(unix, not(target_os = "macos")))]
    pub static mut environ: *mut c_void;
    #[cfg(unix)]
    pub safe fn gethostname(name: &mut HostnameBuf, len: HostnameCap) -> i32;
    #[cfg(target_vendor = "apple")]
    pub safe fn task_self_trap() -> u32;
    #[cfg(target_vendor = "apple")]
    pub safe fn task_policy_set(
        task: u32,
        flavor: TaskCategoryFlavor,
        policy: &i32,
        count: TaskCategoryCount,
    ) -> i32;
    #[cfg(target_vendor = "apple")]
    pub safe fn LocaleRefGetPartString(
        locale: SystemLocaleRef,
        mask: u32,
        max_len: LocalePartCap,
        out: &mut LocalePartBuf,
    ) -> i32;
    #[cfg(unix)]
    pub safe fn setpwent();
    #[cfg(unix)]
    pub safe fn getpwent() -> *const Passwd<'static>;
    #[cfg(unix)]
    pub safe fn endpwent();
    #[cfg(unix)]
    pub safe fn getpwnam_r<'a>(
        name: crate::cstr_arg::CStrArg<'_>,
        account: &'a mut Passwd<'a>,
        text: &'a mut PasswdText,
        len: PasswdTextLen,
        found: &mut Option<&'a Passwd<'a>>,
    ) -> c_int;
    #[cfg(unix)]
    pub fn readlink(path: *const u8, out: *mut u8, len: usize) -> isize;
    #[cfg(unix)]
    pub safe fn dup2(from: std::os::fd::BorrowedFd<'_>, to: StdDescriptor) -> i32;
    #[cfg(unix)]
    fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    #[cfg_attr(target_os = "macos", link_name = "__stdoutp")]
    pub safe static stdout: *mut c_void;
    pub safe fn setbuf(stream: FileStream<'_>, buf: NullPtr);
    #[cfg(unix)]
    pub safe fn tcdrain(fd: c_int) -> c_int;
    #[cfg(target_os = "linux")]
    pub fn listxattr(path: *const u8, list: *mut u8, size: usize) -> isize;
    #[cfg(target_os = "linux")]
    pub fn getxattr(path: *const u8, name: *const u8, value: *mut u8, size: usize) -> isize;
    #[cfg(target_os = "linux")]
    pub fn setxattr(
        path: *const u8,
        name: *const u8,
        value: *const u8,
        size: usize,
        flags: i32,
    ) -> i32;
    #[cfg(target_os = "dragonfly")]
    pub safe fn __error() -> *mut i32;
    #[cfg(any(target_os = "openbsd", target_os = "netbsd"))]
    pub safe fn __errno() -> *mut i32;
    #[cfg(windows)]
    #[link_name = "_dup"]
    pub safe fn dup(fd: i32) -> i32;
    #[cfg(unix)]
    pub fn read(fd: i32, buf: *mut c_void, len: usize) -> isize;
    #[cfg(unix)]
    pub fn write(fd: i32, buf: *const c_void, len: usize) -> isize;
    #[cfg(unix)]
    pub fn readv(fd: i32, iov: *mut Iovec, n: i32) -> isize;
    #[cfg(windows)]
    pub fn _read(fd: i32, buf: *mut u8, len: u32) -> i32;
    #[cfg(windows)]
    pub fn _write(fd: i32, buf: *const u8, len: u32) -> i32;
    #[cfg(windows)]
    pub safe fn _open_osfhandle(handle: isize, flags: i32) -> i32;
    #[cfg(windows)]
    pub safe fn _get_osfhandle(fd: i32) -> isize;
    #[cfg(windows)]
    pub safe fn _close(fd: i32) -> i32;
    #[cfg(windows)]
    pub safe fn _getdrive() -> i32;
    pub fn fputc(byte: i32, stream: *mut c_void) -> i32;
    pub fn fgets(buf: *mut u8, size: i32, stream: *mut c_void) -> *mut u8;
    pub fn ferror(stream: *mut c_void) -> i32;
    pub fn feof(stream: *mut c_void) -> i32;
    pub fn rewind(stream: *mut c_void);
    #[cfg(unix)]
    pub safe fn umask(mask: u16) -> u16;
    #[cfg(unix)]
    pub safe fn flock(fd: i32, op: i32) -> i32;
    #[cfg(unix)]
    pub fn symlink(target: *const u8, linkpath: *const u8) -> i32;
    pub fn getnameinfo(
        addr: *const c_void,
        addrlen: u32,
        host: *mut c_char,
        hostlen: u32,
        serv: *mut c_char,
        servlen: u32,
        flags: i32,
    ) -> i32;
}

// `pthread_exit` force-unwinds the calling thread, so it keeps the `C-unwind` ABI its callers
// declared.
#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    pub fn pthread_exit(value: *mut c_void) -> !;
}

// Consolidated libc declarations moved from os_pty/os_proc/os_signal/os_time/tag/ex_session.
#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C" {
    pub safe fn mi_collect(force: bool);
    pub safe fn mi_register_error(
        handler: Option<extern "C" fn(error: i32, argument: *mut c_void)>,
        argument: NullPtr,
    );
    pub safe fn mi_option_set(option: MiOption, value: core::ffi::c_long);
    pub safe fn mi_option_set_default(option: MiOption, value: core::ffi::c_long);
    pub safe fn mi_option_get(option: MiOption) -> core::ffi::c_long;
    pub fn putc(character: i32, file: *mut c_void) -> i32;
    #[cfg(not(windows))]
    pub safe fn killpg(pid: i32, signal: i32) -> i32;
    #[cfg(not(windows))]
    #[link_name = "poll"]
    pub safe fn poll_one(fd: &mut PollFd, count: PollOne, timeout: i32) -> i32;
    #[cfg(any(
        target_vendor = "apple",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "dragonfly"
    ))]
    pub fn sysctl(
        mib: *const i32,
        count: u32,
        old: *mut c_void,
        len: *mut usize,
        new: *mut c_void,
        new_len: usize,
    ) -> i32;
    #[cfg(target_os = "macos")]
    #[link_name = "sysctl"]
    pub safe fn sysctl_u64(
        mib: &SysctlU64Mib,
        count: MibLen2,
        old: &mut u64,
        len: &mut SysctlU64Len,
        new: NullPtr,
        new_len: ZeroLen,
    ) -> i32;
    #[cfg(target_os = "macos")]
    #[link_name = "sysctl"]
    pub safe fn sysctl_timeval(
        mib: &SysctlTimevalMib,
        count: MibLen2,
        old: &mut Timeval,
        len: &mut SysctlTimevalLen,
        new: NullPtr,
        new_len: ZeroLen,
    ) -> i32;
    #[cfg(not(windows))]
    pub safe fn sigemptyset(set: &mut SigSet) -> i32;
    #[cfg(not(windows))]
    pub safe fn pthread_sigmask(how: i32, set: Option<&SigSet>, oldset: Option<&mut SigSet>)
    -> i32;
    #[cfg(unix)]
    pub safe fn pthread_self() -> usize;
    #[cfg(unix)]
    pub safe fn pthread_getschedparam(
        thread: LiveThread<'_>,
        policy: &mut c_int,
        param: &mut SchedParam,
    ) -> c_int;
    #[cfg(unix)]
    pub safe fn pthread_setschedparam(
        thread: LiveThread<'_>,
        policy: c_int,
        param: &SchedParam,
    ) -> c_int;
    #[cfg(unix)]
    pub safe fn sched_get_priority_min(policy: c_int) -> c_int;
    #[cfg(unix)]
    pub safe fn sched_get_priority_max(policy: c_int) -> c_int;
    #[cfg(unix)]
    pub safe fn pthread_getname_np(
        thread: LiveThread<'_>,
        name: &mut ThreadNameBuf,
        len: ThreadNameLen,
    ) -> c_int;
    #[cfg(target_os = "macos")]
    pub safe fn pthread_setname_np(name: crate::cstr_arg::CStrArg<'_>) -> c_int;
    #[cfg(target_os = "linux")]
    pub safe fn pthread_setname_np(
        thread: CurrentThread,
        name: crate::cstr_arg::CStrArg<'_>,
    ) -> c_int;
    /// Changes the calling thread alone.
    #[cfg(target_os = "macos")]
    pub safe fn pthread_set_qos_class_self_np(class: c_uint, relative_priority: c_int) -> c_int;
    #[cfg(target_os = "linux")]
    pub safe fn sched_getcpu() -> c_int;
    #[cfg(target_os = "linux")]
    pub safe fn pthread_getaffinity_np(
        thread: LiveThread<'_>,
        cpusetsize: CpuSetSize,
        cpuset: &mut LinuxCpuSet,
    ) -> c_int;
    #[cfg(target_os = "linux")]
    pub safe fn pthread_setaffinity_np(
        thread: LiveThread<'_>,
        cpusetsize: CpuSetSize,
        cpuset: &LinuxCpuSet,
    ) -> c_int;
    #[cfg(unix)]
    pub fn pipe(fds: *mut c_int) -> c_int;
    #[cfg(unix)]
    pub safe fn socketpair(
        domain: c_int,
        kind: c_int,
        protocol: c_int,
        sv: &mut [Option<std::os::fd::OwnedFd>; 2],
    ) -> c_int;
    #[cfg(unix)]
    pub safe fn isatty(fd: c_int) -> c_int;
    #[cfg(unix)]
    #[link_name = "getsockopt"]
    pub safe fn getsockopt_int(
        socket: c_int,
        level: c_int,
        name: SockOptIntName,
        value: &mut c_int,
        option_len: &mut SockOptIntLen,
    ) -> c_int;
    #[cfg(target_os = "macos")]
    #[link_name = "setsockopt"]
    pub safe fn setsockopt_int(
        socket: c_int,
        level: c_int,
        name: SockOptIntName,
        value: &c_int,
        option_len: SockOptIntLen,
    ) -> c_int;
    #[cfg(unix)]
    pub safe fn getsockname(
        socket: c_int,
        address: &mut SockAddrBuf,
        address_len: &mut SockAddrLen,
    ) -> c_int;
    #[cfg(target_os = "macos")]
    pub safe fn arc4random() -> u32;
    #[cfg(unix)]
    pub safe fn tzset();
    #[cfg(unix)]
    pub safe fn localtime_r(clock: &c_long, result: &mut Tm) -> *mut Tm;
    #[cfg(unix)]
    pub safe fn strptime(
        input: crate::cstr_arg::CStrArg<'_>,
        fmt: crate::cstr_arg::CStrArg<'_>,
        out: &mut Tm,
    ) -> *mut u8;
    #[cfg(windows)]
    pub safe fn _localtime64_s(result: &mut Tm, clock: &i64) -> i32;
    pub fn vsnprintf(
        out: *mut u8,
        size: usize,
        format: *const u8,
        args: core::ffi::VaList<'_>,
    ) -> i32;
    pub fn isdigit(c: i32) -> i32;
    // Consolidated libuv native stateless OS / IP / dl bindings.
    #[cfg(unix)]
    pub safe fn if_nametoindex(ifname: crate::cstr_arg::CStrArg<'_>) -> u32;
    #[cfg(unix)]
    pub safe fn if_indextoname(ifindex: c_uint, ifname: &mut IfNameBuf) -> *mut c_char;
    #[cfg(unix)]
    fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
    #[cfg(unix)]
    safe fn dlclose(handle: OwnedDlHandle) -> c_int;
    #[cfg(unix)]
    safe fn dlsym(handle: DlHandle<'_>, symbol: crate::cstr_arg::CStrArg<'_>) -> *mut c_void;
    #[cfg(unix)]
    safe fn dlerror() -> *const c_char;
    pub fn strdup(s: *const c_char) -> *mut c_char;
    #[cfg(unix)]
    pub safe fn clock_gettime(clk_id: c_int, tp: &mut Timespec) -> c_int;
    #[cfg(unix)]
    pub fn gettimeofday(tv: *mut c_void, tz: *mut c_void) -> c_int;
    #[cfg(unix)]
    pub fn getcwd(buf: *mut c_char, size: usize) -> *mut c_char;
    #[cfg(unix)]
    pub fn chdir(path: *const c_char) -> c_int;
    #[cfg(unix)]
    pub safe fn getpid() -> c_int;
    #[cfg(unix)]
    pub safe fn getppid() -> c_int;
    pub fn getenv(name: *const c_char) -> *const c_char;
    #[cfg(unix)]
    pub fn setenv(name: *const c_char, value: *const c_char, overwrite: c_int) -> c_int;
    #[cfg(unix)]
    pub fn unsetenv(name: *const c_char) -> c_int;
    #[cfg(unix)]
    pub safe fn getloadavg(loadavg: &mut [f64; 3], nelem: LoadAvgCount) -> c_int;
    #[cfg(unix)]
    pub safe fn getpriority(which: c_int, who: c_uint) -> c_int;
    #[cfg(unix)]
    pub safe fn setpriority(which: c_int, who: c_uint, prio: c_int) -> c_int;
    #[cfg(unix)]
    pub safe fn getrusage(who: c_int, usage: &mut SysRusage) -> c_int;
    #[cfg(unix)]
    pub safe fn uname(buf: &mut Utsname) -> c_int;
    #[cfg(unix)]
    pub safe fn getpwuid_r<'a>(
        uid: u32,
        account: &'a mut Passwd<'a>,
        text: &'a mut PasswdText,
        len: PasswdTextLen,
        found: &mut Option<&'a Passwd<'a>>,
    ) -> c_int;
    #[cfg(unix)]
    pub fn realpath(path: *const c_char, resolved: *mut c_char) -> *mut c_char;
    #[cfg(unix)]
    pub safe fn sysconf(name: c_int) -> c_long;
    #[cfg(target_os = "macos")]
    pub safe fn clock_gettime_nsec_np(clk_id: c_int) -> u64;
    #[cfg(target_os = "macos")]
    pub safe fn mach_host_self() -> c_uint;
    #[cfg(target_os = "macos")]
    #[link_name = "host_statistics64"]
    pub safe fn host_vm_info64(
        host: c_uint,
        flavor: VmInfo64Flavor,
        info: &mut VmStat64,
        count: &mut VmStat64Count,
    ) -> c_int;
    #[cfg(target_os = "macos")]
    #[link_name = "task_info"]
    pub safe fn task_basic_info64(
        task: c_uint,
        flavor: TaskBasicInfo64Flavor,
        info: &mut TaskBasicInfo64,
        count: &mut TaskBasicInfo64Count,
    ) -> c_int;
    #[cfg(target_os = "macos")]
    safe fn mach_thread_self() -> MachPortRight;
    #[cfg(target_os = "macos")]
    #[link_name = "thread_info"]
    pub safe fn thread_basic_info(
        target_act: c_uint,
        flavor: ThreadBasicInfoFlavor,
        info: &mut ThreadBasicInfo,
        count: &mut ThreadBasicInfoCount,
    ) -> c_int;
    #[cfg(target_os = "macos")]
    safe fn mach_port_deallocate(task: c_uint, name: MachPortRight) -> c_int;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iconv_handle_opens_and_rejects_unknown_encoding() {
        assert!(IconvHandle::open(c"utf-8", c"no-such-encoding").is_none());
        let handle = IconvHandle::open(c"utf-8", c"latin1").expect("latin1 -> utf-8");
        assert!(!handle.as_ptr().is_null());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn open_size_is_the_size_of_the_file() {
        use std::os::fd::AsRawFd as _;
        let file = std::fs::File::open(std::env::current_exe().unwrap()).unwrap();
        let size = i64::try_from(file.metadata().unwrap().len()).unwrap();
        assert_eq!(open_size(file.as_raw_fd()), Some(size));
        assert_eq!(open_size(-1), None);
    }
}
