use super::{
    error::{UvError, UvResult},
    os::{self, AddrHints},
    stream::{self, TcpId},
};
use std::{
    cell::RefCell,
    ffi::{CStr, CString},
    net::SocketAddr,
    rc::Rc,
    vec::IntoIter,
};

type Completion = Box<dyn FnOnce(UvResult<TcpId>)>;

pub(crate) fn tcp_connect_host(
    host: &CStr,
    port: u16,
    callback: impl FnOnce(UvResult<TcpId>) + 'static,
) -> UvResult<()> {
    let port = CString::new(port.to_string()).expect("decimal port has no NUL");
    os::getaddrinfo_async(
        Some(host),
        Some(&port),
        AddrHints { stream: true },
        move |resolved| match resolved {
            Ok(addrs) => connect_next(
                addrs.into_iter(),
                Rc::new(RefCell::new(Some(Box::new(callback)))),
                UvError::from_sys_error(22),
            ),
            Err(error) => callback(Err(error)),
        },
    )
}

fn connect_next(
    mut addrs: IntoIter<SocketAddr>,
    callback: Rc<RefCell<Option<Completion>>>,
    mut last: UvError,
) {
    while let Some(addr) = addrs.next() {
        let handle = match stream::tcp_new() {
            Ok(handle) => handle,
            Err(error) => {
                last = error;
                break;
            }
        };
        let remaining = Rc::new(RefCell::new(addrs));
        let remaining_for_callback = Rc::clone(&remaining);
        let callback_for_connect = Rc::clone(&callback);
        match stream::tcp_connect(handle, addr, move |result| match result {
            Ok(()) => finish(callback_for_connect, Ok(handle)),
            Err(error) => {
                stream::tcp_close(handle);
                let addrs = std::mem::take(&mut *remaining_for_callback.borrow_mut());
                connect_next(addrs, callback_for_connect, error);
            }
        }) {
            Ok(()) => return,
            Err(error) => {
                stream::tcp_close(handle);
                addrs = std::mem::take(&mut *remaining.borrow_mut());
                last = error;
            }
        }
    }
    finish(callback, Err(last));
}

fn finish(callback: Rc<RefCell<Option<Completion>>>, result: UvResult<TcpId>) {
    let callback = callback.borrow_mut().take();
    if let Some(callback) = callback {
        callback(result);
    }
}
