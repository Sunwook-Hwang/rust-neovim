//! Unix pseudoterminal lifetime and window size.
use crate::event::proc::{ChildPid, Pty, PtyStart, StartedPty};
use crate::ffi::libc_ext::{ioctl, killpg, ptsname};
use core::{
    cell::RefCell,
    ffi::{CStr, c_ulong},
};
use std::{
    ffi::CString,
    os::fd::{AsRawFd, OwnedFd},
};

pub struct Config {
    pub(super) set_winsize: c_ulong,
    pub(super) cont: i32,
    #[cfg(target_os = "linux")]
    pub(super) interrupted: i32,
}

use retired::reovim_unix_pty;

/// `struct winsize`: rows, columns, and two sizes in pixels that nobody knows.
type WindowSize = [u16; 4];

fn window_size(width: u16, height: u16) -> WindowSize {
    [height, width, 0, 0]
}

/// The side of a pseudoterminal that the editor keeps, until it is closed.
struct UnixPty {
    master: RefCell<Option<OwnedFd>>,
}

impl Pty for UnixPty {
    fn resize(&self, width: u16, height: u16) {
        let size = window_size(width, height);
        if let Some(master) = &*self.master.borrow() {
            // SAFETY: The descriptor is open, and the request reads a `struct winsize`.
            unsafe {
                ioctl(
                    master.as_raw_fd(),
                    reovim_unix_pty.set_winsize,
                    &raw const size,
                )
            };
        }
    }

    fn resume(&self, child: ChildPid) {
        // The child leads a group of its own since its start.
        killpg(child.get(), reovim_unix_pty.cont);
    }

    /// Linux moves what is pending at the master when it is polled.
    fn flush_master(&self) {
        #[cfg(target_os = "linux")]
        if let Some(master) = &*self.master.borrow() {
            #[repr(C)]
            struct PollFd {
                fd: i32,
                events: i16,
                revents: i16,
            }
            let mut fd = PollFd {
                fd: master.as_raw_fd(),
                events: 1,
                revents: 0,
            };
            // SAFETY: One record of `struct pollfd` is lent for the call.
            while unsafe { crate::ffi::libc_ext::poll((&raw mut fd).cast(), 1, 0) } < 0
                && std::io::Error::last_os_error().raw_os_error()
                    == Some(reovim_unix_pty.interrupted)
            {}
        }
    }

    fn close_master(&self) {
        drop(self.master.take());
    }

    fn tty_name(&self) -> Option<CString> {
        let master = self.master.borrow();
        // SAFETY: The descriptor is open.
        let name = unsafe { ptsname(master.as_ref()?.as_raw_fd()) };
        // SAFETY: The name is a text of the C library that stays until the next call, or null.
        (!name.is_null()).then(|| unsafe { CStr::from_ptr(name.cast()) }.to_owned())
    }

    fn close(&self, closed: Box<dyn FnOnce()>) {
        self.close_master();
        closed();
    }
}

pub(crate) fn spawn_pty(start: &PtyStart<'_>) -> Result<StartedPty, i32> {
    let (master, child) = spawn::spawn(start)?;
    let master = RefCell::new(Some(master));
    Ok((Box::new(UnixPty { master }), child))
}

#[allow(unused_imports)]
use reovim_base::os_pty_fallback as fallback;
#[cfg(unix)]
pub mod retired;
mod spawn;
