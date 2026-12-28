//! Unix pseudoterminal lifetime and window size.
use crate::event::proc::{ChildPid, Pty, PtyStart, StartedPty};
#[cfg(target_os = "linux")]
use crate::ffi::libc_ext::{POLL_ONE, PollFd, poll_one};
use crate::ffi::libc_ext::{PTSNAME_CAP, PtsNameBuf, ioctl, killpg, ptsname_r};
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
            let mut fd = PollFd {
                fd: master.as_raw_fd(),
                events: 1,
                revents: 0,
            };
            while poll_one(&mut fd, POLL_ONE, 0) < 0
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
        let mut buf = PtsNameBuf([0u8; 128]);
        if ptsname_r(master.as_ref()?.as_raw_fd(), &mut buf, PTSNAME_CAP) != 0 {
            return None;
        }
        CStr::from_bytes_until_nul(&buf.0).ok().map(CStr::to_owned)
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
