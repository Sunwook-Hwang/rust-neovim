//! Stateless OS, process, environment, time, memory, WTF-8, and extra FS bindings for `rvim/uv`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::{CStr, c_void};
use std::os::unix::ffi::OsStrExt;
use std::ptr;
use std::rc::Rc;

use ::steel::{
    SteelVal,
    gc::Gc,
    rvals::{Custom, FromSteelVal, IntoSteelVal, SteelHashMap},
    steel_vm::builtin::BuiltInModule,
};

use super::{
    Result, absent, bind, bytes, field, integer, invalid, lua_bytes, luv_result,
    luv_result_or_false, path, record, string,
};
use crate::ffi::{libc_ext, libuv};
use crate::filesystem::operations::Owner;
use crate::runtime_rs::uv::{
    error::{UvError, UvResult},
    fs, native,
};

const UV_FS_REQ: i32 = 6;

fn is_enobufs(code: i32) -> bool {
    if code >= 0 {
        return false;
    }
    let err = UvError(code);
    // SAFETY: `name_ptr` returns a static NUL-terminated error name string.
    unsafe { CStr::from_ptr(err.name_ptr().cast()) }.to_bytes() == b"ENOBUFS"
}

fn status_ok(code: i32) -> UvResult<()> {
    if code < 0 { Err(UvError(code)) } else { Ok(()) }
}

fn errno_err() -> UvError {
    let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(22);
    UvError::from_sys_error(err)
}

fn owner(value: &SteelVal) -> Result<Owner> {
    let id = i64::from_steelval(value)?;
    if id == -1 {
        return Ok(Owner::MAX);
    }
    Owner::try_from(id).map_err(|_| invalid("integer is out of range"))
}

fn f64_arg(value: &SteelVal) -> Result<f64> {
    match value {
        SteelVal::IntV(n) => Ok(*n as f64),
        SteelVal::NumV(f) => Ok(*f),
        _ => Err(invalid("expected a number")),
    }
}

struct SyncFsReq(Vec<u64>);

impl SyncFsReq {
    fn new() -> Self {
        // SAFETY: `uv_req_size` is a pure size query.
        let bytes = unsafe { libuv::uv_req_size(UV_FS_REQ) };
        let words = bytes.div_ceil(std::mem::size_of::<u64>());
        Self(vec![0u64; words])
    }

    fn as_mut_ptr(&mut self) -> *mut c_void {
        self.0.as_mut_ptr().cast()
    }

    fn as_ptr(&self) -> *const c_void {
        self.0.as_ptr().cast()
    }
}

impl Drop for SyncFsReq {
    fn drop(&mut self) {
        // SAFETY: `uv_fs_req_cleanup` safely cleans up any initialized `uv_fs_t`.
        unsafe { libuv::uv_fs_req_cleanup(self.as_mut_ptr()) };
    }
}

#[repr(C)]
struct UvTimeval {
    tv_sec: i64,
    tv_usec: i32,
    _pad: i32,
}

#[repr(C)]
struct UvTimespec {
    tv_sec: i64,
    tv_nsec: i32,
    _pad: i32,
}

#[repr(C)]
struct UvRusage {
    ru_utime: UvTimeval,
    ru_stime: UvTimeval,
    ru_maxrss: u64,
    ru_ixrss: u64,
    ru_idrss: u64,
    ru_isrss: u64,
    ru_minflt: u64,
    ru_majflt: u64,
    ru_nswap: u64,
    ru_inblock: u64,
    ru_oublock: u64,
    ru_msgsnd: u64,
    ru_msgrcv: u64,
    ru_nsignals: u64,
    ru_nvcsw: u64,
    ru_nivcsw: u64,
}

#[repr(C)]
struct UvStatfs {
    f_type: u64,
    f_bsize: u64,
    f_blocks: u64,
    f_bfree: u64,
    f_bavail: u64,
    f_files: u64,
    f_ffree: u64,
    f_spare: [u64; 4],
}

fn rusage_to_steel(ru: &UvRusage) -> Result<SteelVal> {
    let tv = |t: &UvTimeval| {
        record([
            ("sec", t.tv_sec.into_steelval()?),
            ("usec", i64::from(t.tv_usec).into_steelval()?),
        ])
    };
    record([
        ("utime", tv(&ru.ru_utime)?),
        ("stime", tv(&ru.ru_stime)?),
        ("maxrss", (ru.ru_maxrss as i64).into_steelval()?),
        ("ixrss", (ru.ru_ixrss as i64).into_steelval()?),
        ("idrss", (ru.ru_idrss as i64).into_steelval()?),
        ("isrss", (ru.ru_isrss as i64).into_steelval()?),
        ("minflt", (ru.ru_minflt as i64).into_steelval()?),
        ("majflt", (ru.ru_majflt as i64).into_steelval()?),
        ("nswap", (ru.ru_nswap as i64).into_steelval()?),
        ("inblock", (ru.ru_inblock as i64).into_steelval()?),
        ("oublock", (ru.ru_oublock as i64).into_steelval()?),
        ("msgsnd", (ru.ru_msgsnd as i64).into_steelval()?),
        ("msgrcv", (ru.ru_msgrcv as i64).into_steelval()?),
        ("nsignals", (ru.ru_nsignals as i64).into_steelval()?),
        ("nvcsw", (ru.ru_nvcsw as i64).into_steelval()?),
        ("nivcsw", (ru.ru_nivcsw as i64).into_steelval()?),
    ])
}

#[derive(Clone)]
struct DirHandle(Rc<RefCell<DirHandleState>>);
impl Custom for DirHandle {}

struct DirHandleState {
    entries: VecDeque<(String, &'static str)>,
    batch: usize,
    closed: bool,
}

fn file_type_name(ft: std::fs::FileType) -> &'static str {
    if ft.is_file() {
        "file"
    } else if ft.is_dir() {
        "directory"
    } else if ft.is_symlink() {
        "link"
    } else {
        #[cfg(unix)]
        {
            use std::os::unix::fs::FileTypeExt;
            if ft.is_fifo() {
                return "fifo";
            }
            if ft.is_socket() {
                return "socket";
            }
            if ft.is_char_device() {
                return "char";
            }
            if ft.is_block_device() {
                return "block";
            }
        }
        "unknown"
    }
}

fn guess_handle_name(kind: i32) -> Option<&'static str> {
    let ptr = native::helpers::uv_handle_type_name(kind);
    if ptr.is_null() {
        None
    } else {
        // SAFETY: non-null return from `uv_handle_type_name` is a static NUL-terminated string.
        unsafe { CStr::from_ptr(ptr.cast()) }.to_str().ok()
    }
}

fn utf16_units_from_bytes(raw: &[u8]) -> Vec<u16> {
    raw.chunks_exact(2)
        .map(|chunk| u16::from_ne_bytes([chunk[0], chunk[1]]))
        .collect()
}

fn encode_wtf8_from_utf16(units: &[u16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(units.len() * 3);
    let mut i = 0;
    while i < units.len() {
        let u = units[i];
        let cp: u32 = if (0xD800..=0xDBFF).contains(&u)
            && i + 1 < units.len()
            && (0xDC00..=0xDFFF).contains(&units[i + 1])
        {
            let hi = u32::from(u - 0xD800);
            let lo = u32::from(units[i + 1] - 0xDC00);
            i += 2;
            0x10000 + ((hi << 10) | lo)
        } else {
            i += 1;
            u32::from(u)
        };
        if cp < 0x80 {
            out.push(cp as u8);
        } else if cp < 0x800 {
            out.push((0xC0 | (cp >> 6)) as u8);
            out.push((0x80 | (cp & 0x3F)) as u8);
        } else if cp < 0x10000 {
            out.push((0xE0 | (cp >> 12)) as u8);
            out.push((0x80 | ((cp >> 6) & 0x3F)) as u8);
            out.push((0x80 | (cp & 0x3F)) as u8);
        } else {
            out.push((0xF0 | (cp >> 18)) as u8);
            out.push((0x80 | ((cp >> 12) & 0x3F)) as u8);
            out.push((0x80 | ((cp >> 6) & 0x3F)) as u8);
            out.push((0x80 | (cp & 0x3F)) as u8);
        }
    }
    out
}

fn encode_utf16_from_wtf8(raw: &[u8]) -> Vec<u16> {
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let b0 = raw[i];
        let cp: u32 = if b0 < 0x80 {
            i += 1;
            u32::from(b0)
        } else if (b0 & 0xE0) == 0xC0 && i + 1 < raw.len() {
            let v = (u32::from(b0 & 0x1F) << 6) | u32::from(raw[i + 1] & 0x3F);
            i += 2;
            v
        } else if (b0 & 0xF0) == 0xE0 && i + 2 < raw.len() {
            let v = (u32::from(b0 & 0x0F) << 12)
                | (u32::from(raw[i + 1] & 0x3F) << 6)
                | u32::from(raw[i + 2] & 0x3F);
            i += 3;
            v
        } else if (b0 & 0xF8) == 0xF0 && i + 3 < raw.len() {
            let v = (u32::from(b0 & 0x07) << 18)
                | (u32::from(raw[i + 1] & 0x3F) << 12)
                | (u32::from(raw[i + 2] & 0x3F) << 6)
                | u32::from(raw[i + 3] & 0x3F);
            i += 4;
            v
        } else {
            i += 1;
            0xFFFD
        };
        if cp < 0x10000 {
            out.push(cp as u16);
        } else {
            let adj = cp - 0x10000;
            out.push((0xD800 + (adj >> 10)) as u16);
            out.push((0xDC00 + (adj & 0x3FF)) as u16);
        }
    }
    out
}

pub(super) fn register(module: &mut BuiltInModule) {
    // Version & system info
    bind!(module, "uv-version", 0, 0, |_args| {
        // SAFETY: `uv_version` is a pure constant query.
        i64::from(unsafe { libuv::uv_version() }).into_steelval()
    });
    bind!(module, "uv-version-string", 0, 0, |_args| {
        // SAFETY: `uv_version_string` returns a static NUL-terminated string.
        let s = unsafe { CStr::from_ptr(libuv::uv_version_string()) }
            .to_string_lossy()
            .into_owned();
        Ok(s.into())
    });
    bind!(module, "uv-available-parallelism", 0, 0, |_args| {
        // SAFETY: `uv_available_parallelism` is thread-safe and stateless.
        i64::from(unsafe { libuv::uv_available_parallelism() }).into_steelval()
    });
    bind!(module, "uv-cpumask-size", 0, 0, |_args| {
        let code = native::thread::uv_cpumask_size();
        luv_result(
            if code < 0 {
                Err(UvError(code))
            } else {
                Ok(code)
            },
            &[],
            |n| i64::from(n).into_steelval(),
        )
    });
    bind!(module, "uv-disable-stdio-inheritance", 0, 0, |_args| {
        native::helpers::uv_disable_stdio_inheritance();
        Ok(SteelVal::Void)
    });
    bind!(module, "uv-guess-handle", 1, 1, |args| {
        let fd: i32 = integer(&args[0])?;
        let kind = native::helpers::uv_guess_handle(fd);
        Ok(match guess_handle_name(kind) {
            Some(name) => name.to_owned().into(),
            None => SteelVal::BoolV(false),
        })
    });
    bind!(module, "uv-translate-sys-error", 1, 1, |args| {
        let sys_err: i32 = integer(&args[0])?;
        let err = UvError::from_sys_error(sys_err);
        // SAFETY: `name_ptr` returns a static NUL-terminated error name string.
        let name = unsafe { CStr::from_ptr(err.name_ptr().cast()) };
        Ok(string(name))
    });

    // Memory, resources, and time
    bind!(module, "uv-resident-set-memory", 0, 0, |_args| {
        let mut rss: usize = 0;
        // SAFETY: `rss` is a valid writable `usize`.
        let code = unsafe { libuv::uv_resident_set_memory(&mut rss) };
        luv_result(status_ok(code).map(|()| rss), &[], |v| {
            (v as i64).into_steelval()
        })
    });
    bind!(module, "uv-get-free-memory", 0, 0, |_args| {
        // SAFETY: stateless libuv query.
        (unsafe { libuv::uv_get_free_memory() } as i64).into_steelval()
    });
    bind!(module, "uv-get-total-memory", 0, 0, |_args| {
        // SAFETY: stateless libuv query.
        (unsafe { libuv::uv_get_total_memory() } as i64).into_steelval()
    });
    bind!(module, "uv-get-constrained-memory", 0, 0, |_args| {
        // SAFETY: stateless libuv query.
        (unsafe { libuv::uv_get_constrained_memory() } as i64).into_steelval()
    });
    bind!(module, "uv-get-available-memory", 0, 0, |_args| {
        // SAFETY: stateless libuv query.
        (unsafe { libuv::uv_get_available_memory() } as i64).into_steelval()
    });
    bind!(module, "uv-loadavg", 0, 0, |_args| {
        let mut avg = [0.0f64; 3];
        // SAFETY: `avg` has 3 `f64` elements as required by `uv_loadavg`.
        unsafe { libuv::uv_loadavg(avg.as_mut_ptr()) };
        avg.to_vec().into_steelval()
    });
    bind!(module, "uv-uptime", 0, 0, |_args| {
        let mut up = 0.0f64;
        // SAFETY: `up` is a valid writable `f64`.
        let code = unsafe { libuv::uv_uptime(&mut up) };
        luv_result(status_ok(code).map(|()| up), &[], |v| v.into_steelval())
    });
    bind!(module, "uv-sleep", 1, 1, |args| {
        let ms: u32 = integer(&args[0])?;
        // SAFETY: `uv_sleep` sleeps the current thread for `ms` milliseconds.
        unsafe { libuv::uv_sleep(ms) };
        Ok(SteelVal::Void)
    });
    bind!(module, "uv-gettimeofday", 0, 0, |_args| {
        let mut tv = UvTimeval {
            tv_sec: 0,
            tv_usec: 0,
            _pad: 0,
        };
        // SAFETY: `tv` matches `uv_timeval64_t` layout.
        let code = unsafe { libuv::uv_gettimeofday((&raw mut tv).cast()) };
        luv_result(status_ok(code), &[], |()| {
            vec![tv.tv_sec, i64::from(tv.tv_usec)].into_steelval()
        })
    });
    bind!(module, "uv-clock-gettime", 1, 1, |args| {
        let id = match String::from_steelval(&args[0])?.as_str() {
            "monotonic" => 0,
            "realtime" => 1,
            other => return Err(invalid(format!("invalid clock id: {other}"))),
        };
        let mut ts = UvTimespec {
            tv_sec: 0,
            tv_nsec: 0,
            _pad: 0,
        };
        // SAFETY: `ts` matches `uv_timespec64_t` layout.
        let code = unsafe { libuv::uv_clock_gettime(id, (&raw mut ts).cast()) };
        luv_result(status_ok(code), &[], |()| {
            record([
                ("sec", ts.tv_sec.into_steelval()?),
                ("nsec", i64::from(ts.tv_nsec).into_steelval()?),
            ])
        })
    });
    bind!(module, "uv-getrusage", 0, 0, |_args| {
        let mut ru = std::mem::MaybeUninit::<UvRusage>::zeroed();
        // SAFETY: `ru` matches `uv_rusage_t` layout.
        let code = unsafe { libuv::uv_getrusage(ru.as_mut_ptr().cast()) };
        luv_result(status_ok(code), &[], |()| {
            // SAFETY: initialized on success.
            rusage_to_steel(unsafe { ru.assume_init_ref() })
        })
    });
    bind!(module, "uv-getrusage-thread", 0, 0, |_args| {
        let mut ru = std::mem::MaybeUninit::<UvRusage>::zeroed();
        // SAFETY: `ru` matches `uv_rusage_t` layout.
        let code = unsafe { libuv::uv_getrusage_thread(ru.as_mut_ptr().cast()) };
        luv_result(status_ok(code), &[], |()| {
            // SAFETY: initialized on success.
            rusage_to_steel(unsafe { ru.assume_init_ref() })
        })
    });

    // Process & environment
    bind!(module, "uv-getpid", 0, 0, |_args| {
        // SAFETY: stateless query.
        i64::from(unsafe { libuv::uv_os_getpid() }).into_steelval()
    });
    bind!(module, "uv-os-getppid", 0, 0, |_args| {
        // SAFETY: stateless query.
        i64::from(unsafe { libuv::uv_os_getppid() }).into_steelval()
    });
    bind!(module, "uv-exepath", 0, 0, |_args| {
        let mut size = 4096usize;
        let mut buf = vec![0u8; size];
        // SAFETY: `buf` has `size` writable bytes.
        let code = unsafe { libuv::uv_exepath(buf.as_mut_ptr(), &mut size) };
        luv_result(status_ok(code), &[], |()| {
            buf.truncate(size);
            Ok(lua_bytes(buf))
        })
    });
    bind!(module, "uv-chdir", 1, 1, |args| {
        let dir = path(&args[0])?;
        // SAFETY: `dir` is NUL-terminated.
        let code = unsafe { libuv::uv_chdir(dir.as_ptr().cast()) };
        luv_result(status_ok(code), &[&dir], |()| Ok(SteelVal::BoolV(true)))
    });
    bind!(module, "uv-get-process-title", 0, 0, |_args| {
        let mut size = 4096usize;
        loop {
            let mut buf = vec![0u8; size];
            // SAFETY: `buf` has `size` writable bytes.
            let code = unsafe { libuv::uv_get_process_title(buf.as_mut_ptr().cast(), buf.len()) };
            if is_enobufs(code) && size < 65536 {
                size *= 2;
                continue;
            }
            return luv_result(status_ok(code), &[], |()| {
                let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                buf.truncate(len);
                Ok(lua_bytes(buf))
            });
        }
    });
    bind!(module, "uv-set-process-title", 1, 1, |args| {
        let title = path(&args[0])?;
        // SAFETY: `title` is NUL-terminated.
        let code = unsafe { libuv::uv_set_process_title(title.as_ptr()) };
        luv_result(status_ok(code), &[], |()| Ok(SteelVal::BoolV(true)))
    });
    bind!(module, "uv-os-getenv", 1, 1, |args| {
        let name = path(&args[0])?;
        let mut size = 256usize;
        let mut buf = vec![0u8; size];
        // SAFETY: `name` is NUL-terminated and `buf` has `size` writable bytes.
        let mut code =
            unsafe { libuv::uv_os_getenv(name.as_ptr().cast(), buf.as_mut_ptr(), &mut size) };
        if is_enobufs(code) {
            buf.resize(size, 0);
            code =
                unsafe { libuv::uv_os_getenv(name.as_ptr().cast(), buf.as_mut_ptr(), &mut size) };
        }
        if code < 0 {
            return Ok(SteelVal::BoolV(false));
        }
        buf.truncate(size);
        Ok(lua_bytes(buf))
    });
    bind!(module, "uv-os-setenv", 2, 2, |args| {
        let name = path(&args[0])?;
        let value = path(&args[1])?;
        // SAFETY: both arguments are NUL-terminated.
        let code = unsafe { libuv::uv_os_setenv(name.as_ptr().cast(), value.as_ptr().cast()) };
        luv_result(status_ok(code), &[], |()| Ok(SteelVal::BoolV(true)))
    });
    bind!(module, "uv-os-unsetenv", 1, 1, |args| {
        let name = path(&args[0])?;
        // SAFETY: `name` is NUL-terminated.
        let code = unsafe { libuv::uv_os_unsetenv(name.as_ptr().cast()) };
        luv_result(status_ok(code), &[], |()| Ok(SteelVal::BoolV(true)))
    });
    bind!(module, "uv-os-environ", 0, 0, |_args| {
        let pairs = std::env::vars_os()
            .map(|(k, v)| {
                Ok((
                    lua_bytes(k.as_bytes().to_vec()),
                    lua_bytes(v.as_bytes().to_vec()),
                ))
            })
            .collect::<Result<_>>()?;
        Ok(SteelVal::HashMapV(SteelHashMap::from(Gc::new(pairs))))
    });
    bind!(module, "uv-os-getpriority", 0, 1, |args| {
        let pid: i32 = match args.first() {
            Some(v) if !absent(v) => integer(v)?,
            _ => 0,
        };
        let mut prio: i32 = 0;
        // SAFETY: `prio` is a valid writable `i32`.
        let code = unsafe { libuv::uv_os_getpriority(pid, &mut prio) };
        luv_result(status_ok(code).map(|()| prio), &[], |v| {
            i64::from(v).into_steelval()
        })
    });
    bind!(module, "uv-os-setpriority", 2, 2, |args| {
        let pid: i32 = integer(&args[0])?;
        let prio: i32 = integer(&args[1])?;
        // SAFETY: stateless libuv call.
        let code = unsafe { libuv::uv_os_setpriority(pid, prio) };
        luv_result(status_ok(code), &[], |()| Ok(SteelVal::BoolV(true)))
    });
    bind!(module, "uv-setuid", 1, 1, |args| {
        let uid: u32 = integer(&args[0])?;
        #[cfg(unix)]
        {
            // SAFETY: direct POSIX `setuid`.
            let rc = unsafe { libc_ext::setuid(uid) };
            let res = if rc == 0 { Ok(()) } else { Err(errno_err()) };
            luv_result(res, &[], |()| Ok(SteelVal::BoolV(true)))
        }
        #[cfg(not(unix))]
        {
            let _ = uid;
            Err(invalid("uv-setuid is only supported on Unix"))
        }
    });
    bind!(module, "uv-setgid", 1, 1, |args| {
        let gid: u32 = integer(&args[0])?;
        #[cfg(unix)]
        {
            // SAFETY: direct POSIX `setgid`.
            let rc = unsafe { libc_ext::setgid(gid) };
            let res = if rc == 0 { Ok(()) } else { Err(errno_err()) };
            luv_result(res, &[], |()| Ok(SteelVal::BoolV(true)))
        }
        #[cfg(not(unix))]
        {
            let _ = gid;
            Err(invalid("uv-setgid is only supported on Unix"))
        }
    });

    // Pipes, socketpair, net interface lookup
    bind!(module, "uv-pipe", 0, 2, |args| {
        let mut fds = [0i32; 2];
        let parse_nonblock = |v: Option<&SteelVal>| -> Result<i32> {
            match v {
                Some(v) if !absent(v) => {
                    if let Some(nb) = field(v, "nonblock")? {
                        Ok(if !absent(nb) { 0x40 } else { 0 })
                    } else {
                        Ok(0)
                    }
                }
                _ => Ok(0),
            }
        };
        let rf = parse_nonblock(args.first())?;
        let wf = parse_nonblock(args.get(1))?;
        // SAFETY: `fds` points to 2 writable `i32` slots.
        let code = unsafe { native::helpers::uv_pipe(fds.as_mut_ptr(), rf, wf) };
        luv_result(status_ok(code), &[], |()| {
            record([
                ("read", i64::from(fds[0]).into_steelval()?),
                ("write", i64::from(fds[1]).into_steelval()?),
            ])
        })
    });
    bind!(module, "uv-socketpair", 0, 4, |args| {
        let sock_type = match args.first() {
            Some(SteelVal::StringV(s)) => match s.as_str() {
                "stream" => 1,
                "dgram" => 2,
                other => return Err(invalid(format!("invalid socket type: {other}"))),
            },
            Some(v) if !absent(v) => integer(v)?,
            _ => 1,
        };
        let protocol: i32 = match args.get(1) {
            Some(v) if !absent(v) => integer(v)?,
            _ => 0,
        };
        let parse_nb = |v: Option<&SteelVal>| -> Result<i32> {
            match v {
                Some(v) if !absent(v) => {
                    if let Some(nb) = field(v, "nonblock")? {
                        Ok(if !absent(nb) { 0x40 } else { 0 })
                    } else {
                        Ok(0)
                    }
                }
                _ => Ok(0),
            }
        };
        let f0 = parse_nb(args.get(2))?;
        let f1 = parse_nb(args.get(3))?;
        let mut fds = [0i32; 2];
        // SAFETY: `fds` points to 2 writable `i32` slots.
        let code = unsafe {
            native::helpers::uv_socketpair(sock_type, protocol, fds.as_mut_ptr(), f0, f1)
        };
        luv_result(status_ok(code), &[], |()| {
            vec![i64::from(fds[0]), i64::from(fds[1])].into_steelval()
        })
    });
    bind!(module, "uv-if-indextoname", 1, 1, |args| {
        let idx: u32 = integer(&args[0])?;
        let mut buf = [0u8; 64];
        let mut size = buf.len();
        // SAFETY: `buf` has `size` writable bytes.
        let code = unsafe { libuv::uv_if_indextoname(idx, buf.as_mut_ptr().cast(), &mut size) };
        luv_result(status_ok(code), &[], |()| {
            Ok(lua_bytes(buf[..size].to_vec()))
        })
    });
    bind!(module, "uv-if-indextoiid", 1, 1, |args| {
        let idx: u32 = integer(&args[0])?;
        let mut buf = [0u8; 64];
        let mut size = buf.len();
        // SAFETY: `buf` has `size` writable bytes.
        let code = unsafe { libuv::uv_if_indextoiid(idx, buf.as_mut_ptr().cast(), &mut size) };
        luv_result(status_ok(code), &[], |()| {
            Ok(lua_bytes(buf[..size].to_vec()))
        })
    });

    // WTF-8 <-> UTF-16 helpers
    bind!(module, "uv-utf16-length-as-wtf8", 1, 1, |args| {
        let units = utf16_units_from_bytes(&bytes(&args[0])?);
        (encode_wtf8_from_utf16(&units).len() as i64).into_steelval()
    });
    bind!(module, "uv-utf16-to-wtf8", 1, 1, |args| {
        let units = utf16_units_from_bytes(&bytes(&args[0])?);
        Ok(lua_bytes(encode_wtf8_from_utf16(&units)))
    });
    bind!(module, "uv-wtf8-length-as-utf16", 1, 1, |args| {
        let units = encode_utf16_from_wtf8(&bytes(&args[0])?);
        (units.len() as i64).into_steelval()
    });
    bind!(module, "uv-wtf8-to-utf16", 1, 1, |args| {
        let units = encode_utf16_from_wtf8(&bytes(&args[0])?);
        let mut out = Vec::with_capacity(units.len() * 2);
        for u in units {
            out.extend_from_slice(&u.to_ne_bytes());
        }
        Ok(lua_bytes(out))
    });

    // Extra FS operations (falsy #f on error matching #889; via libuv sync fs requests)
    bind!(module, "uv-fs-chown", 3, 3, |args| {
        let p = path(&args[0])?;
        let uid = owner(&args[1])?;
        let gid = owner(&args[2])?;
        luv_result_or_false(fs::chown(&p, uid, gid), |_| Ok(SteelVal::BoolV(true)))
    });
    bind!(module, "uv-fs-lchown", 3, 3, |args| {
        let p = path(&args[0])?;
        let uid = owner(&args[1])?;
        let gid = owner(&args[2])?;
        let mut req = SyncFsReq::new();
        // SAFETY: `p` is NUL-terminated and `req` is sized for `uv_fs_t`.
        let code = unsafe {
            libuv::fs_lchown_unwind(
                ptr::null_mut(),
                req.as_mut_ptr(),
                p.as_ptr().cast(),
                uid,
                gid,
                None,
            )
        };
        luv_result_or_false(status_ok(code), |()| Ok(SteelVal::BoolV(true)))
    });
    bind!(module, "uv-fs-fsync", 1, 1, |args| {
        let fd: i32 = integer(&args[0])?;
        luv_result_or_false(fs::fsync(fd), |_| Ok(SteelVal::BoolV(true)))
    });
    bind!(module, "uv-fs-fdatasync", 1, 1, |args| {
        let fd: i32 = integer(&args[0])?;
        let mut req = SyncFsReq::new();
        // SAFETY: `req` is sized for `uv_fs_t`.
        let code =
            unsafe { libuv::fs_fdatasync_unwind(ptr::null_mut(), req.as_mut_ptr(), fd, None) };
        luv_result_or_false(status_ok(code), |()| Ok(SteelVal::BoolV(true)))
    });
    bind!(module, "uv-fs-ftruncate", 2, 2, |args| {
        let fd: i32 = integer(&args[0])?;
        let offset: i64 = integer(&args[1])?;
        let mut req = SyncFsReq::new();
        // SAFETY: `req` is sized for `uv_fs_t`.
        let code = unsafe {
            libuv::fs_ftruncate_unwind(ptr::null_mut(), req.as_mut_ptr(), fd, offset, None)
        };
        luv_result_or_false(status_ok(code), |()| Ok(SteelVal::BoolV(true)))
    });
    bind!(module, "uv-fs-utime", 3, 3, |args| {
        let p = path(&args[0])?;
        let atime = f64_arg(&args[1])?;
        let mtime = f64_arg(&args[2])?;
        luv_result_or_false(fs::utime(&p, atime, mtime), |_| Ok(SteelVal::BoolV(true)))
    });
    bind!(module, "uv-fs-futime", 3, 3, |args| {
        let fd: i32 = integer(&args[0])?;
        let atime = f64_arg(&args[1])?;
        let mtime = f64_arg(&args[2])?;
        let mut req = SyncFsReq::new();
        // SAFETY: `req` is sized for `uv_fs_t`.
        let code = unsafe {
            libuv::fs_futime_unwind(ptr::null_mut(), req.as_mut_ptr(), fd, atime, mtime, None)
        };
        luv_result_or_false(status_ok(code), |()| Ok(SteelVal::BoolV(true)))
    });
    bind!(module, "uv-fs-lutime", 3, 3, |args| {
        let p = path(&args[0])?;
        let atime = f64_arg(&args[1])?;
        let mtime = f64_arg(&args[2])?;
        let mut req = SyncFsReq::new();
        // SAFETY: `p` is NUL-terminated and `req` is sized for `uv_fs_t`.
        let code = unsafe {
            libuv::fs_lutime_unwind(
                ptr::null_mut(),
                req.as_mut_ptr(),
                p.as_ptr().cast(),
                atime,
                mtime,
                None,
            )
        };
        luv_result_or_false(status_ok(code), |()| Ok(SteelVal::BoolV(true)))
    });
    bind!(module, "uv-fs-mkstemp", 1, 1, |args| {
        let tpl = path(&args[0])?;
        let mut req = SyncFsReq::new();
        // SAFETY: `tpl` is NUL-terminated and `req` is sized for `uv_fs_t`.
        let code = unsafe {
            libuv::fs_mkstemp_unwind(ptr::null_mut(), req.as_mut_ptr(), tpl.as_ptr().cast(), None)
        };
        luv_result_or_false(status_ok(code).map(|()| code), |fd| {
            // SAFETY: on success `uv_fs_get_path` returns the created NUL-terminated path.
            let created = unsafe { CStr::from_ptr(libuv::uv_fs_get_path(req.as_ptr()).cast()) };
            vec![i64::from(fd).into_steelval()?, string(created)].into_steelval()
        })
    });
    bind!(module, "uv-fs-opendir", 1, 2, |args| {
        let p = path(&args[0])?;
        let batch: usize = match args.get(1) {
            Some(v) if !absent(v) => integer::<usize>(v)?.max(1),
            _ => 1,
        };
        let path_str = std::ffi::OsStr::from_bytes(p.as_bytes());
        match std::fs::read_dir(path_str) {
            Ok(rd) => {
                let mut entries = VecDeque::new();
                for item in rd.flatten() {
                    let name = item.file_name().to_string_lossy().into_owned();
                    let ty = item.file_type().map(file_type_name).unwrap_or("unknown");
                    entries.push_back((name, ty));
                }
                DirHandle(Rc::new(RefCell::new(DirHandleState {
                    entries,
                    batch,
                    closed: false,
                })))
                .into_steelval()
            }
            Err(_) => Ok(SteelVal::BoolV(false)),
        }
    });
    bind!(module, "uv-fs-readdir", 1, 1, |args| {
        let dir = DirHandle::from_steelval(&args[0])?;
        let mut state = dir.0.borrow_mut();
        if state.closed {
            return Err(invalid("uv-fs-readdir: directory handle is closed"));
        }
        let mut out = Vec::with_capacity(state.batch);
        for _ in 0..state.batch {
            let Some((name, ty)) = state.entries.pop_front() else {
                break;
            };
            out.push(record([
                ("name", name.into()),
                ("type", ty.to_owned().into()),
            ])?);
        }
        if out.is_empty() {
            Ok(SteelVal::BoolV(false))
        } else {
            out.into_steelval()
        }
    });
    bind!(module, "uv-fs-closedir", 1, 1, |args| {
        let dir = DirHandle::from_steelval(&args[0])?;
        let mut state = dir.0.borrow_mut();
        state.closed = true;
        state.entries.clear();
        Ok(SteelVal::BoolV(true))
    });
    bind!(module, "uv-fs-sendfile", 4, 4, |args| {
        let out_fd: i32 = integer(&args[0])?;
        let in_fd: i32 = integer(&args[1])?;
        let offset: i64 = integer(&args[2])?;
        let length: usize = integer(&args[3])?;
        let mut req = SyncFsReq::new();
        // SAFETY: `req` is sized for `uv_fs_t`.
        let code = unsafe {
            libuv::fs_sendfile_unwind(
                ptr::null_mut(),
                req.as_mut_ptr(),
                out_fd,
                in_fd,
                offset,
                length,
                None,
            )
        };
        luv_result_or_false(status_ok(code).map(|()| code), |n| {
            i64::from(n).into_steelval()
        })
    });
    bind!(module, "uv-fs-statfs", 1, 1, |args| {
        let p = path(&args[0])?;
        let mut req = SyncFsReq::new();
        // SAFETY: `p` is NUL-terminated and `req` is sized for `uv_fs_t`.
        let code = unsafe {
            libuv::fs_statfs_unwind(ptr::null_mut(), req.as_mut_ptr(), p.as_ptr().cast(), None)
        };
        luv_result_or_false(status_ok(code), |()| {
            // SAFETY: on success `uv_fs_get_ptr` points to a valid `uv_statfs_t`.
            let st = unsafe { &*libuv::uv_fs_get_ptr(req.as_ptr()).cast::<UvStatfs>() };
            record([
                ("type", (st.f_type as i64).into_steelval()?),
                ("bsize", (st.f_bsize as i64).into_steelval()?),
                ("blocks", (st.f_blocks as i64).into_steelval()?),
                ("bfree", (st.f_bfree as i64).into_steelval()?),
                ("bavail", (st.f_bavail as i64).into_steelval()?),
                ("files", (st.f_files as i64).into_steelval()?),
                ("ffree", (st.f_ffree as i64).into_steelval()?),
            ])
        })
    });
}
