//! The servers of the editor, and the names that they get.
use super::socket::{ADDRESS_SIZE, Listener};
use crate::runtime_rs::uv::legacy::StreamHandle;
use crate::{
    environment::{
        access::{env_exists, getenv_bytes, unsetenv_cstr},
        identity::os_get_pid,
        stdpaths,
    },
    paths::native::fix_name_text,
};
use core::{
    cell::{Cell, RefCell},
    ptr,
};
use std::ffi::{CStr, CString};
pub(crate) const WINDOWS: bool = cfg!(windows);

/// The servers that listen, in the order of `serverlist()`.
#[derive(Default)]
struct ServerRegistry {
    listeners: Vec<Listener>,
    count: u32,
}

impl ServerRegistry {
    fn next_count(&mut self) -> u32 {
        let current = self.count;
        self.count = current.wrapping_add(1);
        current
    }

    fn position(&self, address: &[u8]) -> Option<usize> {
        self.listeners
            .iter()
            .position(|listener| address == listener.address().to_bytes())
    }
}

/// Takes a client of the server that is given.
pub type Accept = fn(StreamHandle);

thread_local! {
    static SERVERS: RefCell<ServerRegistry> = RefCell::new(ServerRegistry::default());
    static ACCEPT: Cell<Option<Accept>> = const { Cell::new(None) };
}

/// The channels come above this crate, and tell here who makes one of a client.
pub fn on_client(accept: Accept) {
    ACCEPT.set(Some(accept));
}

fn set_primary() {
    let first = addresses().into_iter().next();
    super::libuv_proc::retired::reovim_server_primary_set(first.as_deref());
}
pub(crate) fn teardown() {
    let listeners = SERVERS.with_borrow_mut(|servers| core::mem::take(&mut servers.listeners));
    for listener in listeners {
        listener.close();
    }
}
/// The addresses of `serverlist()`, the newest last.
pub fn addresses() -> Vec<CString> {
    SERVERS.with_borrow(|servers| {
        servers
            .listeners
            .iter()
            .map(|listener| listener.address().to_owned())
            .collect()
    })
}
// snprintf-style truncation counts all bytes while storing at most capacity-1.
fn append(out: &mut [u8; 256], used: &mut usize, bytes: &[u8]) {
    for &b in bytes {
        if *used < out.len() - 1 {
            out[*used] = b;
        }
        *used += 1;
    }
}
fn decimal(out: &mut [u8; 256], used: &mut usize, mut n: u64) {
    let mut buf = [0; 20];
    let mut pos = 20;
    loop {
        pos -= 1;
        buf[pos] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    append(out, used, &buf[pos..]);
}
fn is_server_name_only(endpoint: &[u8]) -> bool {
    !endpoint.iter().any(|&b| matches!(b, b':' | b'/' | b'\\'))
}
fn format_server_address(
    dir: Option<&[u8]>,
    name: &[u8],
    pid: u64,
    count: u32,
    windows: bool,
) -> ([u8; 256], usize) {
    let mut out = [0u8; 256];
    let mut used = 0;
    if windows {
        append(&mut out, &mut used, b"\\\\.\\pipe\\");
    } else {
        if let Some(d) = dir {
            append(&mut out, &mut used, d);
        }
        append(&mut out, &mut used, b"/");
    }
    append(&mut out, &mut used, name);
    append(&mut out, &mut used, b".");
    decimal(&mut out, &mut used, pid);
    append(&mut out, &mut used, b".");
    decimal(&mut out, &mut used, u64::from(count));
    (out, used)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ServerInitSource {
    CliArg,
    EnvVar,
    Generated,
}

impl ServerInitSource {
    const fn is_start_ok(self, status: i32) -> bool {
        status == 0 || matches!(self, Self::Generated)
    }

    const fn is_cli_arg(self) -> bool {
        matches!(self, Self::CliArg)
    }
}

fn generate_address(name: Option<&[u8]>) -> [u8; 256] {
    let count = SERVERS.with_borrow_mut(ServerRegistry::next_count);
    let dir = (!WINDOWS).then(|| stdpaths::stdpaths_get_xdg_var_bytes(4).unwrap_or_default());
    let default_name = name.is_none().then(|| stdpaths::appname_bytes(true));
    let name_slice = name.unwrap_or_else(|| default_name.as_deref().unwrap_or(b"rvim"));
    let (out, used) = format_server_address(
        dir.as_deref(),
        name_slice,
        os_get_pid() as u64,
        count,
        WINDOWS,
    );
    if used >= out.len() {
        let truncated = CStr::from_bytes_until_nul(&out)
            .map(CStr::to_bytes)
            .unwrap_or(&out);
        super::libuv_proc::retired::log_server_event(
            super::libuv_proc::retired::ServerLogEvent::TruncatedAddress(truncated),
        );
    }
    out
}
/// A new address for a server called `name`, or after the editor.
pub fn new_address(name: Option<&CStr>) -> CString {
    text_of(&generate_address(name.map(CStr::to_bytes)))
}
fn text_of(address: &[u8; 256]) -> CString {
    CStr::from_bytes_until_nul(address)
        .map(CStr::to_owned)
        .unwrap_or_default()
}
/// Whether the pipe `endpoint` is one of our own servers.
pub fn owns(endpoint: &CStr) -> bool {
    let path = fix_name_text(endpoint);
    addresses()
        .iter()
        .any(|address| path == fix_name_text(address))
}
fn client(server: StreamHandle, status: i32) {
    if status != 0 {
        super::libuv_proc::retired::log_server_event(
            super::libuv_proc::retired::ServerLogEvent::AcceptFailed(status),
        );
    } else if let Some(accept) = ACCEPT.get() {
        accept(server);
    }
}
/// Starts a server. 0, an error of libuv, 1 for an empty address and 2 for one that is taken.
pub fn start(endpoint: Option<&CStr>) -> i32 {
    let Some(endpoint) = endpoint.filter(|e| !e.to_bytes().is_empty()) else {
        super::libuv_proc::retired::log_server_event(
            super::libuv_proc::retired::ServerLogEvent::EmptyAddress,
        );
        return 1;
    };
    let named = is_server_name_only(endpoint.to_bytes()).then(|| new_address(Some(endpoint)));
    let mut listener = match Listener::new(named.as_deref().unwrap_or(endpoint)) {
        Ok(listener) => listener,
        Err(status) => return status,
    };
    let address = listener.address().to_bytes();
    if SERVERS.with_borrow(|servers| servers.position(address).is_some()) {
        super::libuv_proc::retired::log_server_event(
            super::libuv_proc::retired::ServerLogEvent::AlreadyListening(address),
        );
        listener.close();
        return 2;
    }
    let status = listener.listen(32, client);
    if status < 0 {
        super::libuv_proc::retired::log_server_event(
            super::libuv_proc::retired::ServerLogEvent::StartFailed {
                addr: listener.address().to_bytes(),
                status,
            },
        );
        listener.close();
        return status;
    }
    SERVERS.with_borrow_mut(|servers| servers.listeners.push(listener));
    if super::libuv_proc::retired::with_server_primary(|s| s.is_empty()) {
        set_primary();
    }
    0
}
/// The server of the start: `--listen`, $NVIM_LISTEN_ADDRESS, or a name of our own. The error is the
/// text for the user.
pub(crate) fn init(endpoint: Option<&CStr>) -> Result<(), CString> {
    let mut source = ServerInitSource::CliArg;
    let env_cstr: CString;
    let generated_buf: [u8; 256];
    let effective: Option<&CStr> = match endpoint.filter(|e| !e.to_bytes().is_empty()) {
        Some(ep) => Some(ep),
        None => {
            if env_exists(c"NVIM_LISTEN_ADDRESS", true) {
                source = ServerInitSource::EnvVar;
                env_cstr = getenv_bytes(c"NVIM_LISTEN_ADDRESS")
                    .and_then(|b| CString::new(b).ok())
                    .unwrap_or_default();
                Some(env_cstr.as_c_str())
            } else {
                source = ServerInitSource::Generated;
                generated_buf = generate_address(None);
                CStr::from_bytes_until_nul(&generated_buf).ok()
            }
        }
    };
    let result = start(effective);
    if env_exists(c"__NVIM_TEST_LOG", false) {
        super::libuv_proc::retired::log_server_event(
            super::libuv_proc::retired::ServerLogEvent::TestLog,
        );
    }
    let answer = if source.is_start_ok(result) {
        Ok(())
    } else {
        Err(super::libuv_proc::retired::server_init_error(
            source.is_cli_arg(),
            result,
            effective,
        ))
    };
    if env_exists(c"NVIM_LISTEN_ADDRESS", false) {
        let _ = unsetenv_cstr(c"NVIM_LISTEN_ADDRESS");
    }
    answer
}
/// Stops the server at `endpoint`; `keep` leaves v:servername as it is.
pub fn stop(endpoint: &CStr, keep: bool) -> bool {
    let source = endpoint.to_bytes();
    let target = &source[..source.len().min(ADDRESS_SIZE - 1)];
    let removed = SERVERS.with_borrow_mut(|servers| {
        let at = servers.position(target)?;
        Some(servers.listeners.swap_remove(at))
    });
    let Some(listener) = removed else {
        super::libuv_proc::retired::log_server_event(
            super::libuv_proc::retired::ServerLogEvent::NotListening(target),
        );
        return false;
    };
    listener.close();
    if !keep && super::libuv_proc::retired::with_server_primary(|s| target == s.to_bytes()) {
        set_primary();
    }
    true
}

macro_rules! export {
    ($c_name:literal, $entry:ident, |$endpoint:ident $(, $arg:ident: $ty:ty)*| -> $ret:ty $body:block) => {
        /// The C name of nvim. Nothing here calls it.
        ///
        /// # Safety
        /// `endpoint` is null or a C string.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry(endpoint: *const u8 $(, $arg: $ty)*) -> $ret {
            // SAFETY: as above.
            let $endpoint =
                (!endpoint.is_null()).then(|| unsafe { CStr::from_ptr(endpoint.cast()) });
            $body
        }
    };
}
export!("server_init", entry_server_init, |endpoint| -> bool {
    init(endpoint).is_ok()
});
export!(
    "server_address_new",
    entry_server_address_new,
    |name| -> *mut u8 { crate::value::duplicate_bytes(new_address(name).to_bytes()) }
);
export!(
    "server_owns_pipe_address",
    entry_server_owns_pipe_address,
    |endpoint| -> bool { endpoint.is_some_and(owns) }
);
export!("server_start", entry_server_start, |endpoint| -> i32 {
    start(endpoint)
});
export!("server_stop", entry_server_stop, |endpoint,
                                           keep: bool|
 -> bool {
    endpoint.is_some_and(|endpoint| stop(endpoint, keep))
});

/// The C name of nvim: the addresses as C strings of their own, and how many there are.
///
/// # Safety
/// `size` is writable.
#[unsafe(export_name = "server_address_list")]
pub unsafe extern "C" fn entry_server_address_list(size: *mut usize) -> *mut *mut u8 {
    let list: Vec<*mut u8> = addresses()
        .iter()
        .map(|address| crate::value::duplicate_bytes(address.to_bytes()))
        .collect();
    let bytes = size_of_val(list.as_slice());
    // SAFETY: the caller gives the place of the count, and the list is copied to C memory of its size.
    unsafe {
        size.write(list.len());
        if list.is_empty() {
            return ptr::null_mut();
        }
        crate::allocation::reovim_xmemdupz(list.as_ptr().cast(), bytes).cast()
    }
}

#[unsafe(export_name = "server_teardown")]
pub extern "C" fn entry_server_teardown() {
    teardown();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_address_formats_unix_windows_and_truncates_with_nul() {
        let (buf, used) = format_server_address(Some(b"/tmp/rvi"), b"nvim", 1234, 0, false);
        assert_eq!(&buf[..used], b"/tmp/rvi/nvim.1234.0");
        assert_eq!(buf[used], 0);

        let (buf, used) = format_server_address(None, b"nvim", 42, 7, true);
        assert_eq!(&buf[..used], br"\\.\pipe\nvim.42.7");
        assert_eq!(buf[used], 0);

        let long_dir = [b'x'; 260];
        let (buf, used) = format_server_address(Some(&long_dir), b"nvim", 1, 0, false);
        assert!(used >= buf.len());
        assert_eq!(buf[255], 0);
    }

    #[test]
    fn server_name_only_rejects_paths_and_tcp_endpoints() {
        assert!(is_server_name_only(b"nvim"));
        assert!(!is_server_name_only(b"/tmp/nvim.sock"));
        assert!(!is_server_name_only(b"127.0.0.1:6666"));
        assert!(!is_server_name_only(br"\\.\pipe\nvim"));
    }

    #[test]
    fn the_count_in_a_server_name_goes_up() {
        let mut reg = ServerRegistry::default();
        assert_eq!(reg.next_count(), 0);
        assert_eq!(reg.next_count(), 1);
        assert_eq!(reg.position(b"/tmp/none"), None);
    }

    #[test]
    fn server_init_source_policy_matches_cli_env_and_generated_modes() {
        assert!(ServerInitSource::CliArg.is_start_ok(0));
        assert!(!ServerInitSource::CliArg.is_start_ok(-1));
        assert!(ServerInitSource::CliArg.is_cli_arg());

        assert!(ServerInitSource::EnvVar.is_start_ok(0));
        assert!(!ServerInitSource::EnvVar.is_start_ok(2));
        assert!(!ServerInitSource::EnvVar.is_cli_arg());

        assert!(ServerInitSource::Generated.is_start_ok(0));
        assert!(ServerInitSource::Generated.is_start_ok(-13));
        assert!(!ServerInitSource::Generated.is_cli_arg());
    }
}
