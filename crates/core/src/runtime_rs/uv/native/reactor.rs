//! Platform I/O poller (`kqueue` on macOS, `epoll` on Linux) for `NativeLoop`.

use core::ffi::{c_int, c_void};
use core::ptr;

#[cfg(target_os = "macos")]
use core::ffi::{c_long, c_short, c_uint, c_ushort};

use crate::ffi::libc_ext;

const EINTR: i32 = 4;
const EINVAL: i32 = 22;

#[derive(Clone, Copy, Debug)]
pub(crate) struct ReadyEvent {
    pub(crate) token: usize,
    pub(crate) readable: bool,
    pub(crate) writable: bool,
    pub(crate) eof: bool,
    pub(crate) error: bool,
}

fn last_errno() -> i32 {
    // SAFETY: Platform errno pointer is always valid for the current thread.
    unsafe {
        #[cfg(target_os = "macos")]
        let e = *libc_ext::__error();
        #[cfg(target_os = "linux")]
        let e = *libc_ext::__errno_location();
        if e > 0 { -e } else { -EINVAL }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;

    const EVFILT_READ: c_short = -1;
    const EVFILT_WRITE: c_short = -2;
    const EV_ADD: c_ushort = 0x0001;
    const EV_DELETE: c_ushort = 0x0002;
    const EV_ENABLE: c_ushort = 0x0004;
    const EV_EOF: c_ushort = 0x8000;
    const EV_ERROR: c_ushort = 0x4000;
    const F_SETFD: c_int = 2;
    const FD_CLOEXEC: c_int = 1;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Kevent {
        ident: usize,
        filter: c_short,
        flags: c_ushort,
        fflags: c_uint,
        data: isize,
        udata: *mut c_void,
    }

    #[repr(C)]
    struct Timespec {
        tv_sec: i64,
        tv_nsec: c_long,
    }

    pub(crate) struct Poller {
        kq: c_int,
    }

    impl Poller {
        pub(crate) fn new() -> Result<Self, i32> {
            // SAFETY: `kqueue` + `fcntl(FD_CLOEXEC)` are standard macOS syscalls.
            unsafe {
                let kq = libc_ext::kqueue();
                if kq < 0 {
                    return Err(last_errno());
                }
                let _ = libc_ext::fcntl(kq, F_SETFD, FD_CLOEXEC);
                Ok(Self { kq })
            }
        }

        pub(crate) fn backend_fd(&self) -> c_int {
            self.kq
        }

        pub(crate) fn set_interest(
            &self,
            fd: c_int,
            token: usize,
            readable: bool,
            writable: bool,
        ) -> Result<(), i32> {
            let mut changes = [
                Kevent {
                    ident: fd as usize,
                    filter: EVFILT_READ,
                    flags: if readable {
                        EV_ADD | EV_ENABLE
                    } else {
                        EV_DELETE
                    },
                    fflags: 0,
                    data: 0,
                    udata: token as *mut c_void,
                },
                Kevent {
                    ident: fd as usize,
                    filter: EVFILT_WRITE,
                    flags: if writable {
                        EV_ADD | EV_ENABLE
                    } else {
                        EV_DELETE
                    },
                    fflags: 0,
                    data: 0,
                    udata: token as *mut c_void,
                },
            ];
            for ch in &mut changes {
                // SAFETY: `self.kq` is a live kqueue fd; deleting an absent filter is harmless.
                let rc = unsafe {
                    libc_ext::kevent(
                        self.kq,
                        (ch as *const Kevent).cast(),
                        1,
                        ptr::null_mut(),
                        0,
                        ptr::null(),
                    )
                };
                if rc < 0 && (ch.flags & EV_ADD) != 0 {
                    return Err(last_errno());
                }
            }
            Ok(())
        }

        pub(crate) fn remove(&self, fd: c_int) {
            let _ = self.set_interest(fd, 0, false, false);
        }

        pub(crate) fn poll(
            &self,
            timeout_ms: i32,
            out: &mut Vec<ReadyEvent>,
        ) -> Result<usize, i32> {
            out.clear();
            let mut events = [Kevent {
                ident: 0,
                filter: 0,
                flags: 0,
                fflags: 0,
                data: 0,
                udata: ptr::null_mut(),
            }; 128];
            let ts = if timeout_ms >= 0 {
                Some(Timespec {
                    tv_sec: i64::from(timeout_ms / 1000),
                    tv_nsec: c_long::from(timeout_ms % 1000) * 1_000_000,
                })
            } else {
                None
            };
            let ts_ptr = ts
                .as_ref()
                .map_or(ptr::null(), |t| (t as *const Timespec).cast());
            // SAFETY: `self.kq` is live and `events` is writable for 128 entries.
            let n = unsafe {
                libc_ext::kevent(
                    self.kq,
                    ptr::null(),
                    0,
                    events.as_mut_ptr().cast(),
                    events.len() as c_int,
                    ts_ptr,
                )
            };
            if n < 0 {
                let e = last_errno();
                if e == -EINTR {
                    return Ok(0);
                }
                return Err(e);
            }
            for ev in &events[..n as usize] {
                out.push(ReadyEvent {
                    token: ev.udata as usize,
                    readable: ev.filter == EVFILT_READ,
                    writable: ev.filter == EVFILT_WRITE,
                    eof: (ev.flags & EV_EOF) != 0,
                    error: (ev.flags & EV_ERROR) != 0,
                });
            }
            Ok(n as usize)
        }
    }

    impl Drop for Poller {
        fn drop(&mut self) {
            // SAFETY: `self.kq` is owned by `Poller`.
            unsafe {
                let _ = libc_ext::close(self.kq);
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;

    const EPOLL_CLOEXEC: c_int = 0o2000000;
    const EPOLL_CTL_ADD: c_int = 1;
    const EPOLL_CTL_DEL: c_int = 2;
    const EPOLL_CTL_MOD: c_int = 3;
    const EPOLLIN: u32 = 0x001;
    const EPOLLOUT: u32 = 0x004;
    const EPOLLERR: u32 = 0x008;
    const EPOLLHUP: u32 = 0x010;
    const EEXIST: i32 = 17;

    #[cfg_attr(target_arch = "x86_64", repr(C, packed))]
    #[cfg_attr(not(target_arch = "x86_64"), repr(C))]
    #[derive(Clone, Copy)]
    struct EpollEvent {
        events: u32,
        data: u64,
    }

    #[cfg(target_arch = "x86_64")]
    const _: () = assert!(core::mem::size_of::<EpollEvent>() == 12);
    #[cfg(not(target_arch = "x86_64"))]
    const _: () = assert!(core::mem::size_of::<EpollEvent>() == 16);

    pub(crate) struct Poller {
        epfd: c_int,
    }

    impl Poller {
        pub(crate) fn new() -> Result<Self, i32> {
            // SAFETY: `epoll_create1(EPOLL_CLOEXEC)` is a standard Linux syscall.
            let epfd = unsafe { libc_ext::epoll_create1(EPOLL_CLOEXEC) };
            if epfd < 0 {
                return Err(last_errno());
            }
            Ok(Self { epfd })
        }

        pub(crate) fn backend_fd(&self) -> c_int {
            self.epfd
        }

        pub(crate) fn set_interest(
            &self,
            fd: c_int,
            token: usize,
            readable: bool,
            writable: bool,
        ) -> Result<(), i32> {
            if !readable && !writable {
                self.remove(fd);
                return Ok(());
            }
            let mut mask = 0u32;
            if readable {
                mask |= EPOLLIN;
            }
            if writable {
                mask |= EPOLLOUT;
            }
            let mut ev = EpollEvent {
                events: mask,
                data: token as u64,
            };
            // SAFETY: `self.epfd` is live; try ADD then fallback to MOD on EEXIST.
            unsafe {
                if libc_ext::epoll_ctl(self.epfd, EPOLL_CTL_ADD, fd, (&raw mut ev).cast()) != 0 {
                    if last_errno() == -EEXIST {
                        if libc_ext::epoll_ctl(self.epfd, EPOLL_CTL_MOD, fd, (&raw mut ev).cast())
                            != 0
                        {
                            return Err(last_errno());
                        }
                    } else {
                        return Err(last_errno());
                    }
                }
            }
            Ok(())
        }

        pub(crate) fn remove(&self, fd: c_int) {
            // SAFETY: `self.epfd` is live; deleting an unregistered fd is ignored.
            unsafe {
                let _ = libc_ext::epoll_ctl(self.epfd, EPOLL_CTL_DEL, fd, ptr::null_mut());
            }
        }

        pub(crate) fn poll(
            &self,
            timeout_ms: i32,
            out: &mut Vec<ReadyEvent>,
        ) -> Result<usize, i32> {
            out.clear();
            let mut events = [EpollEvent { events: 0, data: 0 }; 128];
            // SAFETY: `self.epfd` is live and `events` is writable for 128 entries.
            let n = unsafe {
                libc_ext::epoll_wait(
                    self.epfd,
                    events.as_mut_ptr().cast(),
                    events.len() as c_int,
                    timeout_ms,
                )
            };
            if n < 0 {
                let e = last_errno();
                if e == -EINTR {
                    return Ok(0);
                }
                return Err(e);
            }
            for ev in &events[..n as usize] {
                let mask = ev.events;
                out.push(ReadyEvent {
                    token: ev.data as usize,
                    readable: (mask & EPOLLIN) != 0,
                    writable: (mask & EPOLLOUT) != 0,
                    eof: (mask & EPOLLHUP) != 0,
                    error: (mask & EPOLLERR) != 0,
                });
            }
            Ok(n as usize)
        }
    }

    impl Drop for Poller {
        fn drop(&mut self) {
            // SAFETY: `self.epfd` is owned by `Poller`.
            unsafe {
                let _ = libc_ext::close(self.epfd);
            }
        }
    }
}

pub(crate) use platform::Poller;

#[cfg(test)]
mod tests {
    #[test]
    fn epoll_event_layout_matches_linux_kernel_abi() {
        #[repr(C, packed)]
        struct EpollEventX86_64 {
            _events: u32,
            _data: u64,
        }
        #[repr(C)]
        struct EpollEventAarch64 {
            _events: u32,
            _data: u64,
        }
        assert_eq!(core::mem::size_of::<EpollEventX86_64>(), 12);
        assert_eq!(core::mem::size_of::<EpollEventAarch64>(), 16);
    }
}
