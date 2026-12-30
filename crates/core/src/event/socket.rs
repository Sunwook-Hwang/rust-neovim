//! Servers that listen on a pipe or a TCP address, and connections to them.
use super::{
    loop_state,
    stream::{self, StreamId},
};
use crate::runtime_rs::uv::{
    error::UvError,
    fs,
    legacy::{self, StreamHandle},
};
use core::{cell::Cell, ffi::CStr};
use std::{ffi::CString, net::SocketAddr, rc::Rc};

/// The size of the longest address with its NUL: `ADDRESS_MAX_SIZE` of nvim.
pub(super) const ADDRESS_SIZE: usize = 256;
const INVALID: i32 = legacy::INVALID_STATUS;
// The errors of libuv: the negative number of the system, and numbers of its own on Windows.
const ACCESS: i32 = if cfg!(windows) { -4092 } else { -13 };
const IN_USE: i32 = if cfg!(windows) {
    -4091
} else if cfg!(any(target_os = "linux", target_os = "android")) {
    -98
} else {
    -48
};
const NO_ENTRY: i32 = if cfg!(windows) { -4058 } else { -2 };

/// A server before and while it listens. The handle is closed by `close` only.
pub(super) struct Listener {
    handle: StreamHandle,
    /// Where a TCP server can listen. Empty for a pipe.
    candidates: Vec<SocketAddr>,
    /// The name of the pipe, or the host. The port comes back behind it when the server listens.
    address: CString,
}

pub fn is_tcp_address(bytes: &[u8]) -> bool {
    find_host_port_colon(bytes).is_some()
}

fn find_host_port_colon(bytes: &[u8]) -> Option<usize> {
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        return None;
    }
    bytes.iter().rposition(|&b| b == b':').filter(|&i| i != 0)
}

/// `bytes` up to a NUL and to the longest address.
fn cut_address(bytes: &[u8]) -> CString {
    let end = bytes.len().min(ADDRESS_SIZE - 1);
    let text = bytes[..end].split(|&b| b == 0).next().unwrap_or_default();
    CString::new(text).unwrap_or_default()
}

fn with_port(host: &CStr, port: u16) -> CString {
    cut_address(&[host.to_bytes(), format!(":{port}").as_bytes()].concat())
}

fn is_valid_tcp_port(port_bytes: &[u8]) -> bool {
    let (parsed, _consumed, ok) = reovim_base::text::try_getdigits_bytes(port_bytes);
    ok && (0..=65535).contains(&parsed)
}

fn split_host_port(address: &CStr) -> Option<(Vec<u8>, usize)> {
    let index = address.to_bytes().iter().rposition(|&b| b == b':')?;
    let mut host_port = address.to_bytes_with_nul().to_vec();
    host_port[index] = 0;
    Some((host_port, index))
}

fn remove_stale_pipe_socket(addr: &CStr) -> bool {
    let removed = UvError::status(fs::unlink(addr));
    if removed != 0 {
        super::libuv_proc::retired::log_socket_event(
            super::libuv_proc::retired::SocketLogEvent::RemoveStaleFailed {
                addr: addr.to_bytes(),
                status: removed,
            },
        );
        return false;
    }
    true
}

/// The directory of a pipe name, with the separator at its end.
fn directory(address: &CStr) -> CString {
    let bytes = address.to_bytes();
    let tail = reovim_base::paths::tail_bytes(bytes, reovim_base::paths::HOST_PATH_FLAGS, |b| {
        b.is_ascii_alphabetic()
    });
    cut_address(&bytes[..bytes.len() - tail.len()])
}
fn until(ms: i64, mut done: impl FnMut() -> bool) {
    let mut remaining = ms;
    let mut before = if ms > 0 {
        reovim_base::uv_native::os::uv_hrtime()
    } else {
        0
    };
    while !done() {
        loop_state::poll_main_loop(remaining);
        if remaining == 0 {
            break;
        }
        if remaining > 0 {
            let now = reovim_base::uv_native::os::uv_hrtime();
            remaining = remaining.wrapping_sub((now.wrapping_sub(before) / 1_000_000) as i64);
            before = now;
            if remaining <= 0 {
                break;
            }
        }
    }
}
impl Listener {
    /// A server for `endpoint`, whose host is looked up here. The error of libuv is logged.
    pub(super) fn new(endpoint: &CStr) -> Result<Self, i32> {
        let address = cut_address(endpoint.to_bytes());
        let bytes = address.to_bytes();
        let Some(colon) = find_host_port_colon(bytes) else {
            return Ok(Self {
                handle: StreamHandle::pipe().map_err(|error| error.0)?,
                candidates: Vec::new(),
                address,
            });
        };
        let (host, port) = (
            cut_address(&bytes[..colon]),
            cut_address(&bytes[colon + 1..]),
        );
        if !is_valid_tcp_port(port.to_bytes()) {
            super::libuv_proc::retired::log_socket_event(
                super::libuv_proc::retired::SocketLogEvent::InvalidPort(port.to_bytes()),
            );
            return Err(INVALID);
        }
        // An empty port is none: the resolver would look a service of that name up, and fail.
        let port = Some(port.as_c_str()).filter(|port| !port.is_empty());
        let candidates =
            legacy::resolve_stream_addresses(&host, port, false).inspect_err(|_| {
                super::libuv_proc::retired::log_socket_event(
                    super::libuv_proc::retired::SocketLogEvent::HostLookupFailed(
                        endpoint.to_bytes(),
                    ),
                );
            })?;
        Ok(Self {
            handle: StreamHandle::tcp().map_err(|error| error.0)?,
            candidates,
            address: host,
        })
    }

    /// The address that the server has now.
    pub(super) fn address(&self) -> &CStr {
        &self.address
    }

    /// Takes the address and listens there. `client` runs from the loop with the server, which has a client
    /// for `accept`, or with an error of libuv.
    pub(super) fn listen(
        &mut self,
        backlog: i32,
        client: impl Fn(StreamHandle, i32) + Clone + 'static,
    ) -> i32 {
        let result = if self.handle.is_tcp() {
            self.listen_tcp(backlog, client)
        } else {
            self.listen_pipe(backlog, client)
        };
        assert!(result <= 0);
        if result != ACCESS {
            return result;
        }
        // The address stays cut to its directory, whether that exists or not.
        self.address = directory(&self.address);
        if fs::stat(&self.address).is_err() {
            NO_ENTRY
        } else {
            result
        }
    }

    fn listen_tcp(
        &mut self,
        backlog: i32,
        client: impl Fn(StreamHandle, i32) + Clone + 'static,
    ) -> i32 {
        let server = self.handle;
        let mut result = INVALID;
        for address in core::mem::take(&mut self.candidates) {
            result = server.bind_tcp(address);
            if result != 0 {
                continue;
            }
            let client = client.clone();
            result = server.listen(backlog, move |status| client(server, status));
            if result == 0 {
                self.address = with_port(&self.address, server.port().unwrap_or(0));
                break;
            }
        }
        result
    }

    fn listen_pipe(&mut self, backlog: i32, client: impl Fn(StreamHandle, i32) + 'static) -> i32 {
        let mut result = self.handle.bind_pipe(&self.address);
        if result == ACCESS || result == IN_USE {
            if is_alive(&self.address) {
                super::libuv_proc::retired::log_socket_event(
                    super::libuv_proc::retired::SocketLogEvent::AlreadyInUse(
                        self.address.to_bytes(),
                    ),
                );
            } else if remove_stale_pipe_socket(&self.address) {
                let closed = Rc::new(Cell::new(false));
                let told = closed.clone();
                if self.handle.close(move || told.set(true)) {
                    until(-1, || closed.get());
                }
                self.handle = match StreamHandle::pipe() {
                    Ok(pipe) => pipe,
                    Err(error) => return error.0,
                };
                result = self.handle.bind_pipe(&self.address);
            }
        }
        if result == 0 {
            let server = self.handle;
            result = server.listen(backlog, move |status| client(server, status));
        }
        result
    }

    /// Ends the server. Clients that it accepted stay.
    pub(super) fn close(self) {
        self.handle.close(|| {});
    }
}

/// The next client of a server as a stream, or the error of libuv.
pub fn accept(server: StreamHandle) -> Result<StreamId, i32> {
    server
        .accept()
        .map(|client| stream::add(client, None))
        .map_err(|error| error.0)
}

/// Connects to a server, and waits until that is done: for `timeout` milliseconds at each address of a host.
pub fn connect(tcp: bool, address: &CStr, timeout: i32) -> Result<StreamId, &'static CStr> {
    const REFUSED: &CStr = c"connection refused";
    if !tcp {
        return StreamHandle::pipe()
            .ok()
            .and_then(|pipe| connected(pipe, timeout, |done| pipe.connect_pipe(address, done)))
            .ok_or(REFUSED);
    }
    let Some((host_port, index)) = split_host_port(address) else {
        return Err(c"tcp address must be host:port");
    };
    let (host, port) = host_port.split_at(index + 1);
    let name = |bytes| CStr::from_bytes_until_nul(bytes).unwrap_or(c"");
    legacy::resolve_stream_addresses(name(host), Some(name(port)), true)
        .map_err(|_| c"failed to lookup host or port")?
        .into_iter()
        .find_map(|address| {
            let socket = StreamHandle::tcp().ok()?;
            connected(socket, timeout, |done| socket.connect_tcp(address, done))
        })
        .ok_or(REFUSED)
}
/// The stream over `handle` once `connect` succeeded. Otherwise the handle is closed, and None.
fn connected(
    handle: StreamHandle,
    timeout: i32,
    connect: impl FnOnce(Box<dyn FnOnce(i32)>) -> i32,
) -> Option<StreamId> {
    let stream = stream::add(handle, None);
    let status = Rc::new(Cell::new(1i32));
    let closed = closed_flag(stream);
    let answer = status.clone();
    // Nothing was started when this fails, so the wait for the answer ends with the timeout.
    connect(Box::new(move |status| {
        answer.set(status);
        if status != 0 {
            stream::may_close(Some(stream));
        }
    }));
    until(timeout as i64, || status.get() != 1);
    if status.get() == 0 {
        stream.forget_on_closed();
        return Some(stream);
    }
    stream::may_close(Some(stream));
    until(-1, || closed.get());
    None
}
/// Is set when `stream` is closed.
fn closed_flag(stream: StreamId) -> Rc<Cell<bool>> {
    let closed = Rc::new(Cell::new(false));
    let told = closed.clone();
    stream.on_closed(move || told.set(true));
    closed
}
/// Whether a server answers at the pipe `address`.
fn is_alive(address: &CStr) -> bool {
    let Ok(stream) = connect(false, address, 500) else {
        return false;
    };
    let closed = closed_flag(stream);
    stream::may_close(Some(stream));
    until(-1, || closed.get());
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_host_port_colon_handles_tcp_ipv6_unix_and_windows_drives() {
        assert_eq!(find_host_port_colon(b"127.0.0.1:6666"), Some(9));
        assert_eq!(find_host_port_colon(b"[::1]:8080"), Some(5));
        assert_eq!(find_host_port_colon(b":6666"), None);
        assert_eq!(find_host_port_colon(b"/tmp/nvim.sock"), None);
        assert_eq!(find_host_port_colon(br"C:\Users\nvim.pipe"), None);
        assert_eq!(find_host_port_colon(b"C:/Users/nvim.pipe"), None);
        assert!(is_tcp_address(b"127.0.0.1:6666"));
        assert!(is_tcp_address(b"[::1]:8080"));
        assert!(!is_tcp_address(b"/tmp/nvim.sock"));
        assert!(!is_tcp_address(br"C:\Users\nvim.pipe"));
    }

    #[test]
    fn an_address_is_cut_to_its_size_with_the_port_behind_it() {
        assert_eq!(with_port(c"127.0.0.1", 6666).as_c_str(), c"127.0.0.1:6666");
        let long = CString::new(vec![b'a'; ADDRESS_SIZE - 3]).unwrap();
        let cut = with_port(&long, 65535);
        assert_eq!(cut.as_bytes().len(), ADDRESS_SIZE - 1);
        assert!(cut.as_bytes().ends_with(b"a:6"));
        assert_eq!(cut_address(b"/tmp/a\0b").as_c_str(), c"/tmp/a");
        assert_eq!(cut_address(&[b'x'; 300]).as_bytes().len(), 255);
    }

    #[test]
    fn the_directory_of_a_pipe_ends_with_its_separator() {
        assert_eq!(directory(c"/tmp/nvim.sock").as_c_str(), c"/tmp/");
        assert_eq!(directory(c"nvim.sock").as_c_str(), c"");
    }

    #[test]
    fn port_and_address_helpers_validate_and_split_safely() {
        assert!(is_valid_tcp_port(b""));
        assert!(is_valid_tcp_port(b"0"));
        assert!(is_valid_tcp_port(b"65535"));
        assert!(!is_valid_tcp_port(b"65536"));
        assert!(!is_valid_tcp_port(b"-1"));

        let (split, idx) = split_host_port(c"127.0.0.1:6666").expect("host:port");
        assert_eq!(&split[..idx], b"127.0.0.1");
        assert_eq!(&split[idx + 1..], b"6666\0");
        assert!(split_host_port(c"/tmp/nvim.sock").is_none());
    }
}
