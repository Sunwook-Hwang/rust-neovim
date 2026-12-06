//! Stateless `luv` OS, time, system-query, and process-identity bindings.
//!
//! Reuses `crate::runtime_rs::uv::os` wherever the underlying libuv call has
//! identical semantics, preserving C `luv`'s Lua return arity, table layouts,
//! and `(nil, "<NAME>: <desc>[: <src>]", "<NAME>")` error tuples.

use super::posix as libc;
use core::ffi::{CStr, c_int};
use std::ffi::CString;
use std::net::IpAddr;

use crate::ffi::luajit;
use crate::lua::converter::State;
use crate::runtime_rs::uv::error::UvError;
use crate::runtime_rs::uv::os;

use super::constants::push_uv_error;

#[inline(never)]
unsafe fn push_uv_err(l: *mut State, err: UvError, source: Option<&[u8]>) -> i32 {
    // SAFETY: Caller guarantees `l` is a valid Lua state.
    unsafe { push_uv_error(l, err.0, source) }
}

#[inline(never)]
unsafe fn set_str_field(l: *mut State, key: &CStr, bytes: &[u8]) {
    // SAFETY: Caller guarantees `l` has a table at stack top; `key` is NUL-terminated.
    unsafe {
        luajit::lua_pushlstring(l, bytes.as_ptr(), bytes.len());
        luajit::lua_setfield(l, -2, key.as_ptr().cast());
    }
}

#[inline(never)]
unsafe fn set_num_field(l: *mut State, key: &CStr, value: f64) {
    // SAFETY: Caller guarantees `l` has a table at stack top; `key` is NUL-terminated.
    unsafe {
        luajit::lua_pushnumber(l, value);
        luajit::lua_setfield(l, -2, key.as_ptr().cast());
    }
}

#[inline(never)]
unsafe fn set_int_field(l: *mut State, key: &CStr, value: isize) {
    // SAFETY: Caller guarantees `l` has a table at stack top; `key` is NUL-terminated.
    unsafe {
        luajit::lua_pushinteger(l, value);
        luajit::lua_setfield(l, -2, key.as_ptr().cast());
    }
}

#[inline(never)]
unsafe fn set_bool_field(l: *mut State, key: &CStr, value: bool) {
    // SAFETY: Caller guarantees `l` has a table at stack top; `key` is NUL-terminated.
    unsafe {
        luajit::lua_pushboolean(l, i32::from(value));
        luajit::lua_setfield(l, -2, key.as_ptr().cast());
    }
}

/// `uv.hrtime() -> number`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_hrtime(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        luajit::lua_pushnumber(l, os::hrtime_ns() as f64);
        1
    }
}

/// `uv.sleep(msec)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_sleep(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `luaL_checkinteger` validates arg 1.
    unsafe {
        let ms = luajit::luaL_checkinteger(l, 1);
        os::sleep_ms(ms.max(0) as u32);
        0
    }
}

/// `uv.uptime() -> number | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_uptime(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        match os::uptime_seconds() {
            Ok(secs) => {
                luajit::lua_pushnumber(l, secs);
                1
            }
            Err(err) => push_uv_err(l, err, None),
        }
    }
}

/// `uv.get_total_memory() -> number`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_get_total_memory(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        luajit::lua_pushnumber(l, os::total_memory() as f64);
        1
    }
}

/// `uv.cwd() -> string | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_cwd(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        match os::cwd() {
            Ok(bytes) => {
                luajit::lua_pushlstring(l, bytes.as_ptr(), bytes.len());
                1
            }
            Err(err) => push_uv_err(l, err, None),
        }
    }
}

/// `uv.chdir(dir) -> true | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_chdir(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `luaL_checklstring` returns a NUL-terminated buffer.
    unsafe {
        let mut len = 0usize;
        let ptr = luajit::luaL_checklstring(l, 1, &mut len);
        let slice = core::slice::from_raw_parts(ptr, len);
        let Ok(cpath) = CString::new(slice) else {
            return push_uv_error(l, -libc::EINVAL, Some(slice));
        };
        match os::chdir(&cpath) {
            Ok(()) => {
                luajit::lua_pushboolean(l, 1);
                1
            }
            Err(err) => push_uv_err(l, err, Some(slice)),
        }
    }
}

/// `uv.exepath() -> string | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_exepath(l: *mut State) -> i32 {
    const CAPACITY: usize = 2048;
    let mut buf = core::mem::MaybeUninit::<[u8; CAPACITY]>::uninit();
    let mut size = CAPACITY;
    let ptr = buf.as_mut_ptr().cast::<u8>();
    // SAFETY: `ptr` is writable for CAPACITY bytes and `l` is a valid Lua state.
    // On success libuv initializes the path prefix and returns its byte length.
    unsafe {
        let status = os::exepath_into(ptr, &mut size);
        if status < 0 {
            return push_uv_error(l, status as c_int, None);
        }
        luajit::lua_pushlstring(l, ptr, size);
        1
    }
}

/// `uv.os_homedir() -> string | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_os_homedir(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        match os::homedir() {
            Ok(bytes) => {
                luajit::lua_pushlstring(l, bytes.as_ptr(), bytes.len());
                1
            }
            Err(err) => push_uv_err(l, err, None),
        }
    }
}

/// `uv.os_tmpdir() -> string | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_os_tmpdir(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        match os::tmpdir() {
            Ok(bytes) => {
                luajit::lua_pushlstring(l, bytes.as_ptr(), bytes.len());
                1
            }
            Err(err) => push_uv_err(l, err, None),
        }
    }
}

/// `uv.os_gethostname() -> string | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_os_gethostname(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        match os::gethostname() {
            Ok(host) => {
                let b = host.as_bytes();
                luajit::lua_pushlstring(l, b.as_ptr(), b.len());
                1
            }
            Err(err) => push_uv_err(l, err, None),
        }
    }
}

/// `uv.os_getpid() -> integer` (also registered as `uv.getpid`)
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_os_getpid(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        luajit::lua_pushinteger(l, os::getpid() as isize);
        1
    }
}

/// `uv.getuid() -> integer`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
#[cfg(unix)]
pub(crate) unsafe extern "C-unwind" fn luv_getuid(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        luajit::lua_pushinteger(l, os::getuid() as isize);
        1
    }
}

/// `uv.getgid() -> integer`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
#[cfg(unix)]
pub(crate) unsafe extern "C-unwind" fn luv_getgid(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        luajit::lua_pushinteger(l, os::getgid() as isize);
        1
    }
}

/// `uv.os_getenv(name, [size]) -> string | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_os_getenv(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `luaL_checklstring` validates arg 1.
    unsafe {
        let mut len = 0usize;
        let ptr = luajit::luaL_checklstring(l, 1, &mut len);
        let name_bytes = core::slice::from_raw_parts(ptr, len);
        let Ok(cname) = CString::new(name_bytes) else {
            return push_uv_error(l, -libc::EINVAL, Some(name_bytes));
        };
        let mut size = 1024usize;
        let mut buf = vec![0u8; size];
        let mut status = os::getenv_into(cname.as_ptr().cast(), buf.as_mut_ptr(), &mut size);
        if status == -libc::ENOBUFS {
            buf.resize(size, 0);
            status = os::getenv_into(cname.as_ptr().cast(), buf.as_mut_ptr(), &mut size);
        }
        if status < 0 {
            return push_uv_error(l, status as c_int, Some(name_bytes));
        }
        luajit::lua_pushlstring(l, buf.as_ptr(), size);
        1
    }
}

/// `uv.os_setenv(name, value) -> true | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_os_setenv(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `luaL_checklstring` validates args 1 and 2.
    unsafe {
        let mut nlen = 0usize;
        let nptr = luajit::luaL_checklstring(l, 1, &mut nlen);
        let mut vlen = 0usize;
        let vptr = luajit::luaL_checklstring(l, 2, &mut vlen);
        let nbytes = core::slice::from_raw_parts(nptr, nlen);
        let vbytes = core::slice::from_raw_parts(vptr, vlen);
        let (Ok(cname), Ok(cval)) = (CString::new(nbytes), CString::new(vbytes)) else {
            return push_uv_error(l, -libc::EINVAL, Some(nbytes));
        };
        let status = os::setenv(cname.as_ptr().cast(), cval.as_ptr().cast());
        if status < 0 {
            return push_uv_error(l, status as c_int, Some(nbytes));
        }
        luajit::lua_pushboolean(l, 1);
        1
    }
}

/// `uv.os_unsetenv(name) -> true | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_os_unsetenv(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `luaL_checklstring` validates arg 1.
    unsafe {
        let mut nlen = 0usize;
        let nptr = luajit::luaL_checklstring(l, 1, &mut nlen);
        let nbytes = core::slice::from_raw_parts(nptr, nlen);
        let Ok(cname) = CString::new(nbytes) else {
            return push_uv_error(l, -libc::EINVAL, Some(nbytes));
        };
        let status = os::unsetenv(cname.as_ptr().cast());
        if status < 0 {
            return push_uv_error(l, status as c_int, Some(nbytes));
        }
        luajit::lua_pushboolean(l, 1);
        1
    }
}

/// `uv.os_uname() -> table | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_os_uname(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        match os::uname() {
            Ok(info) => {
                luajit::lua_createtable(l, 0, 4);
                set_str_field(l, c"sysname", info.sysname.as_bytes());
                set_str_field(l, c"release", info.release.as_bytes());
                set_str_field(l, c"version", info.version.as_bytes());
                set_str_field(l, c"machine", info.machine.as_bytes());
                1
            }
            Err(err) => push_uv_err(l, err, None),
        }
    }
}

/// `uv.os_get_passwd() -> table | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_os_get_passwd(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        match os::get_passwd() {
            Ok(info) => {
                luajit::lua_createtable(l, 0, 5);
                set_str_field(l, c"username", info.username.as_bytes());
                if let Some(uid) = info.uid {
                    set_int_field(l, c"uid", uid as isize);
                }
                if let Some(gid) = info.gid {
                    set_int_field(l, c"gid", gid as isize);
                }
                if let Some(shell) = info.shell {
                    set_str_field(l, c"shell", shell.as_bytes());
                }
                if let Some(homedir) = info.homedir {
                    set_str_field(l, c"homedir", homedir.as_bytes());
                }
                1
            }
            Err(err) => push_uv_err(l, err, None),
        }
    }
}

/// `uv.cpu_info() -> table | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_cpu_info(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        match os::cpu_info() {
            Ok(cpus) => {
                luajit::lua_createtable(l, cpus.len() as i32, 0);
                for (idx, cpu) in cpus.iter().enumerate() {
                    luajit::lua_createtable(l, 0, 3);
                    if let Some(ref model) = cpu.model {
                        set_str_field(l, c"model", model.as_bytes());
                    }
                    set_int_field(l, c"speed", cpu.speed as isize);
                    luajit::lua_createtable(l, 0, 5);
                    set_num_field(l, c"user", cpu.times.user as f64);
                    set_num_field(l, c"nice", cpu.times.nice as f64);
                    set_num_field(l, c"sys", cpu.times.sys as f64);
                    set_num_field(l, c"idle", cpu.times.idle as f64);
                    set_num_field(l, c"irq", cpu.times.irq as f64);
                    luajit::lua_setfield(l, -2, c"times".as_ptr().cast());
                    luajit::lua_rawseti(l, -2, (idx + 1) as i32);
                }
                1
            }
            Err(err) => push_uv_err(l, err, None),
        }
    }
}

/// `uv.interface_addresses() -> table | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_interface_addresses(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        match os::interface_addresses() {
            Ok(entries) => {
                luajit::lua_createtable(l, 0, entries.len() as i32);
                for entry in entries {
                    let name = entry.name.as_bytes();
                    luajit::lua_pushlstring(l, name.as_ptr(), name.len());
                    luajit::lua_rawget(l, -2);
                    if luajit::lua_type(l, -1) != 5 {
                        luajit::lua_settop(l, -2);
                        luajit::lua_createtable(l, 1, 0);
                        luajit::lua_pushlstring(l, name.as_ptr(), name.len());
                        luajit::lua_pushvalue(l, -2);
                        luajit::lua_rawset(l, -4);
                    }
                    let next_idx = (luajit::lua_objlen(l, -1) + 1) as i32;
                    luajit::lua_createtable(l, 0, 5);
                    let ip_str = entry.address.to_string();
                    let netmask_str = entry.netmask.to_string();
                    let family = match entry.address {
                        IpAddr::V4(_) => b"inet".as_slice(),
                        IpAddr::V6(_) => b"inet6".as_slice(),
                    };
                    set_str_field(l, c"ip", ip_str.as_bytes());
                    set_str_field(l, c"netmask", netmask_str.as_bytes());
                    set_str_field(l, c"family", family);
                    set_str_field(l, c"mac", &entry.mac);
                    set_bool_field(l, c"internal", entry.internal);
                    luajit::lua_rawseti(l, -2, next_idx);
                    luajit::lua_settop(l, -2);
                }
                1
            }
            Err(err) => push_uv_err(l, err, None),
        }
    }
}

/// `uv.version() -> integer`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_version(l: *mut State) -> i32 {
    // SAFETY: `uv_version` takes no args; `l` is a valid Lua state.
    unsafe {
        luajit::lua_pushinteger(l, crate::ffi::libuv::uv_version() as isize);
        1
    }
}

/// `uv.version_string() -> string`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_version_string(l: *mut State) -> i32 {
    // SAFETY: `uv_version_string` returns a static NUL-terminated string.
    unsafe {
        luajit::lua_pushstring(l, crate::ffi::libuv::uv_version_string().cast());
        1
    }
}

/// `uv.loadavg() -> n1, n5, n15`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_loadavg(l: *mut State) -> i32 {
    let mut avg = [0.0f64; 3];
    // SAFETY: `avg` has 3 writable `f64` elements as required by `uv_loadavg`.
    unsafe {
        crate::ffi::libuv::uv_loadavg(avg.as_mut_ptr());
        luajit::lua_pushnumber(l, avg[0]);
        luajit::lua_pushnumber(l, avg[1]);
        luajit::lua_pushnumber(l, avg[2]);
        3
    }
}

/// `uv.get_free_memory() -> number`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_get_free_memory(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        luajit::lua_pushnumber(l, crate::ffi::libuv::uv_get_free_memory() as f64);
        1
    }
}

/// `uv.get_constrained_memory() -> number`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_get_constrained_memory(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        luajit::lua_pushnumber(l, crate::ffi::libuv::uv_get_constrained_memory() as f64);
        1
    }
}

/// `uv.get_available_memory() -> number`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_get_available_memory(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        luajit::lua_pushnumber(l, crate::ffi::libuv::uv_get_available_memory() as f64);
        1
    }
}

/// `uv.resident_set_memory() -> number | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_resident_set_memory(l: *mut State) -> i32 {
    let mut rss = 0usize;
    // SAFETY: `rss` is writable; `l` is a valid Lua state.
    unsafe {
        let status = crate::ffi::libuv::uv_resident_set_memory(&mut rss);
        if status < 0 {
            return push_uv_error(l, status, None);
        }
        luajit::lua_pushnumber(l, rss as f64);
        1
    }
}

/// `uv.os_getppid() -> integer`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_os_getppid(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        luajit::lua_pushinteger(l, crate::ffi::libuv::uv_os_getppid() as isize);
        1
    }
}

/// `uv.available_parallelism() -> integer`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_available_parallelism(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        luajit::lua_pushinteger(l, crate::ffi::libuv::uv_available_parallelism() as isize);
        1
    }
}

/// `uv.cpumask_size() -> integer | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_cpumask_size(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let size = crate::runtime_rs::uv::native::thread::uv_cpumask_size();
        if size < 0 {
            return push_uv_error(l, size, None);
        }
        luajit::lua_pushinteger(l, size as isize);
        1
    }
}

/// `uv.disable_stdio_inheritance()`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_disable_stdio_inheritance(_l: *mut State) -> i32 {
    crate::runtime_rs::uv::native::helpers::uv_disable_stdio_inheritance();
    0
}

/// `uv.guess_handle(fd) -> string?`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_guess_handle(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `luaL_checkinteger` validates arg 1.
    unsafe {
        let fd = luajit::luaL_checkinteger(l, 1) as i32;
        let name: Option<&CStr> = match crate::runtime_rs::uv::native::helpers::uv_guess_handle(fd)
        {
            1 => Some(c"async"),
            2 => Some(c"check"),
            3 => Some(c"fs_event"),
            4 => Some(c"fs_poll"),
            5 => Some(c"handle"),
            6 => Some(c"idle"),
            7 => Some(c"pipe"),
            8 => Some(c"poll"),
            9 => Some(c"prepare"),
            10 => Some(c"process"),
            11 => Some(c"stream"),
            12 => Some(c"tcp"),
            13 => Some(c"timer"),
            14 => Some(c"tty"),
            15 => Some(c"udp"),
            16 => Some(c"signal"),
            17 => Some(c"file"),
            _ => None,
        };
        if let Some(s) = name {
            luajit::lua_pushstring(l, s.as_ptr().cast());
            1
        } else {
            0
        }
    }
}

/// `uv.get_process_title() -> string | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_get_process_title(l: *mut State) -> i32 {
    let mut buf = [0u8; 512];
    // SAFETY: `buf` is writable for `buf.len()` bytes; on success `uv_get_process_title` NUL-terminates.
    unsafe {
        let status = crate::ffi::libuv::uv_get_process_title(buf.as_mut_ptr().cast(), buf.len());
        if status < 0 {
            return push_uv_error(l, status, None);
        }
        luajit::lua_pushstring(l, buf.as_ptr());
        1
    }
}

/// `uv.set_process_title(title) -> true | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_set_process_title(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `luaL_checklstring` returns a NUL-terminated buffer.
    unsafe {
        let mut len = 0usize;
        let ptr = luajit::luaL_checklstring(l, 1, &mut len);
        let status = crate::ffi::libuv::uv_set_process_title(ptr.cast());
        if status < 0 {
            return push_uv_error(l, status, None);
        }
        luajit::lua_pushboolean(l, 1);
        1
    }
}

/// `uv.os_getpriority([pid]) -> integer | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_os_getpriority(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let pid = if luajit::lua_gettop(l) >= 1 && luajit::lua_type(l, 1) != 0 {
            luajit::luaL_checkinteger(l, 1) as i32
        } else {
            0
        };
        let mut prio = 0i32;
        let status = crate::ffi::libuv::uv_os_getpriority(pid, &mut prio);
        if status < 0 {
            return push_uv_error(l, status, None);
        }
        luajit::lua_pushinteger(l, prio as isize);
        1
    }
}

/// `uv.os_setpriority([pid,] priority) -> true | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_os_setpriority(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let (pid, prio) = if luajit::lua_gettop(l) >= 2 {
            (
                luajit::luaL_checkinteger(l, 1) as i32,
                luajit::luaL_checkinteger(l, 2) as i32,
            )
        } else {
            (0, luajit::luaL_checkinteger(l, 1) as i32)
        };
        let status = crate::ffi::libuv::uv_os_setpriority(pid, prio);
        if status < 0 {
            return push_uv_error(l, status, None);
        }
        luajit::lua_pushboolean(l, 1);
        1
    }
}

/// `uv.os_environ() -> table | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_os_environ(l: *mut State) -> i32 {
    #[repr(C)]
    struct EnvItem {
        name: *const core::ffi::c_char,
        value: *const core::ffi::c_char,
    }
    let mut items = core::ptr::null_mut();
    let mut count = 0i32;
    // SAFETY: `uv_os_environ` initializes `items` and `count` on success; freed via `uv_os_free_environ`.
    unsafe {
        let status = crate::ffi::libuv::uv_os_environ(&mut items, &mut count);
        if status < 0 {
            return push_uv_error(l, status, None);
        }
        luajit::lua_createtable(l, 0, count);
        if count > 0 && !items.is_null() {
            let slice = core::slice::from_raw_parts(items.cast::<EnvItem>(), count as usize);
            for item in slice {
                if !item.name.is_null() && !item.value.is_null() {
                    luajit::lua_pushstring(l, item.name.cast());
                    luajit::lua_pushstring(l, item.value.cast());
                    luajit::lua_rawset(l, -3);
                }
            }
        }
        crate::ffi::libuv::uv_os_free_environ(items, count);
        1
    }
}

/// `uv.if_indextoname(ifindex) -> string | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_if_indextoname(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `buf` is writable for `size` bytes.
    unsafe {
        let idx = luajit::luaL_checkinteger(l, 1) as u32;
        let mut buf = [0u8; 64];
        let mut size = buf.len();
        let status = crate::ffi::libuv::uv_if_indextoname(idx, buf.as_mut_ptr().cast(), &mut size);
        if status < 0 {
            return push_uv_error(l, status, None);
        }
        luajit::lua_pushlstring(l, buf.as_ptr(), size);
        1
    }
}

/// `uv.if_indextoiid(ifindex) -> string | (nil, err, name)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_if_indextoiid(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `buf` is writable for `size` bytes.
    unsafe {
        let idx = luajit::luaL_checkinteger(l, 1) as u32;
        let mut buf = [0u8; 64];
        let mut size = buf.len();
        let status = crate::ffi::libuv::uv_if_indextoiid(idx, buf.as_mut_ptr().cast(), &mut size);
        if status < 0 {
            return push_uv_error(l, status, None);
        }
        luajit::lua_pushlstring(l, buf.as_ptr(), size);
        1
    }
}

/// `uv.setgid(gid)`
#[cfg(unix)]
pub(crate) unsafe extern "C-unwind" fn luv_setgid(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let gid = luajit::luaL_checkinteger(l, 1) as libc::gid_t;
        if libc::setgid(gid) == -1 {
            luajit::luaL_error(l, c"Error setting GID".as_ptr().cast());
        }
        0
    }
}

#[repr(C)]
struct UvTimeval {
    tv_sec: libc::c_long,
    tv_usec: libc::c_long,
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

unsafe fn push_rusage_table(l: *mut State, r: &UvRusage) {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        luajit::lua_createtable(l, 0, 16);
        for (name, tv) in [(c"utime", &r.ru_utime), (c"stime", &r.ru_stime)] {
            luajit::lua_createtable(l, 0, 2);
            luajit::lua_pushinteger(l, tv.tv_sec as isize);
            luajit::lua_setfield(l, -2, c"sec".as_ptr().cast());
            luajit::lua_pushinteger(l, tv.tv_usec as isize);
            luajit::lua_setfield(l, -2, c"usec".as_ptr().cast());
            luajit::lua_setfield(l, -2, name.as_ptr().cast());
        }
        for (name, val) in [
            (c"maxrss", r.ru_maxrss),
            (c"ixrss", r.ru_ixrss),
            (c"idrss", r.ru_idrss),
            (c"isrss", r.ru_isrss),
            (c"minflt", r.ru_minflt),
            (c"majflt", r.ru_majflt),
            (c"nswap", r.ru_nswap),
            (c"inblock", r.ru_inblock),
            (c"oublock", r.ru_oublock),
            (c"msgsnd", r.ru_msgsnd),
            (c"msgrcv", r.ru_msgrcv),
            (c"nsignals", r.ru_nsignals),
            (c"nvcsw", r.ru_nvcsw),
            (c"nivcsw", r.ru_nivcsw),
        ] {
            luajit::lua_pushinteger(l, val as isize);
            luajit::lua_setfield(l, -2, name.as_ptr().cast());
        }
    }
}

/// `uv.getrusage() -> table | (nil, err, name)`
pub(crate) unsafe extern "C-unwind" fn luv_getrusage(l: *mut State) -> i32 {
    let mut rusage = core::mem::MaybeUninit::<UvRusage>::zeroed();
    // SAFETY: `UvRusage` matches libuv's `uv_rusage_t` ABI.
    unsafe {
        let ret = crate::ffi::libuv::uv_getrusage(rusage.as_mut_ptr().cast());
        if ret < 0 {
            return push_uv_error(l, ret, None);
        }
        push_rusage_table(l, rusage.assume_init_ref());
        1
    }
}

/// `uv.getrusage_thread() -> table | (nil, err, name)`
pub(crate) unsafe extern "C-unwind" fn luv_getrusage_thread(l: *mut State) -> i32 {
    let mut rusage = core::mem::MaybeUninit::<UvRusage>::zeroed();
    // SAFETY: `UvRusage` matches libuv's `uv_rusage_t` ABI.
    unsafe {
        let ret = crate::ffi::libuv::uv_getrusage_thread(rusage.as_mut_ptr().cast());
        if ret < 0 {
            return push_uv_error(l, ret, None);
        }
        push_rusage_table(l, rusage.assume_init_ref());
        1
    }
}

/// `uv.gettimeofday() -> sec, usec | (nil, err, name)`
pub(crate) unsafe extern "C-unwind" fn luv_gettimeofday(l: *mut State) -> i32 {
    #[repr(C)]
    struct UvTimeval64 {
        tv_sec: i64,
        tv_usec: i32,
    }
    let mut tv = UvTimeval64 {
        tv_sec: 0,
        tv_usec: 0,
    };
    // SAFETY: `UvTimeval64` matches libuv's `uv_timeval64_t` ABI.
    unsafe {
        let ret = crate::ffi::libuv::uv_gettimeofday((&raw mut tv).cast());
        if ret < 0 {
            return push_uv_error(l, ret, None);
        }
        luajit::lua_pushinteger(l, tv.tv_sec as isize);
        luajit::lua_pushinteger(l, tv.tv_usec as isize);
        2
    }
}

/// Pure Safe Rust domain enum for `uv.clock_gettime` clock identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum UvClockId {
    Monotonic = 0,
    Realtime = 1,
}

impl UvClockId {
    /// Parses a `luv` clock identifier name (`"monotonic"` or `"realtime"`).
    pub fn parse(name: &[u8]) -> Option<Self> {
        match name {
            b"monotonic" => Some(Self::Monotonic),
            b"realtime" => Some(Self::Realtime),
            _ => None,
        }
    }
}

/// `uv.clock_gettime(clock_id) -> { sec, nsec } | (nil, err, name)`
pub(crate) unsafe extern "C-unwind" fn luv_clock_gettime(l: *mut State) -> i32 {
    #[repr(C)]
    struct UvTimespec64 {
        tv_sec: i64,
        tv_nsec: i32,
    }
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let mut len = 0usize;
        let ptr = luajit::luaL_checklstring(l, 1, &mut len);
        let Some(clock_id) = UvClockId::parse(core::slice::from_raw_parts(ptr, len)) else {
            luajit::luaL_argerror(l, 1, c"invalid clock_id".as_ptr().cast());
            return 0;
        };
        let mut ts = UvTimespec64 {
            tv_sec: 0,
            tv_nsec: 0,
        };
        let ret = crate::ffi::libuv::uv_clock_gettime(clock_id as i32, (&raw mut ts).cast());
        if ret < 0 {
            return push_uv_error(l, ret, None);
        }
        luajit::lua_createtable(l, 0, 2);
        luajit::lua_pushinteger(l, ts.tv_sec as isize);
        luajit::lua_setfield(l, -2, c"sec".as_ptr().cast());
        luajit::lua_pushinteger(l, ts.tv_nsec as isize);
        luajit::lua_setfield(l, -2, c"nsec".as_ptr().cast());
        1
    }
}

unsafe extern "C" fn random_cb(
    raw_req: *mut core::ffi::c_void,
    status: i32,
    buf: *mut core::ffi::c_void,
    buflen: usize,
) {
    // SAFETY: `raw_req` was created by `req::alloc` in `luv_random`.
    unsafe {
        let data = super::req::data(raw_req);
        if data.is_null() {
            return;
        }
        let l = (*(*data).ctx).state;
        let nargs = if status < 0 {
            super::push_status(l, status);
            1
        } else {
            luajit::lua_pushnil(l);
            luajit::lua_pushlstring(l, buf.cast(), buflen);
            2
        };
        super::req::fulfill(l, data, nargs);
        super::req::detach(raw_req);
        super::req::cleanup(l, data);
    }
}

/// `uv.random(buflen [, flags [, callback]]) -> string | integer | (nil, err, name)`
pub(crate) unsafe extern "C-unwind" fn luv_random(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let ctx = super::context(l);
        let buflen = luajit::luaL_checkinteger(l, 1);
        if buflen < 0 || (buflen as usize) > 0x7FFF_FFFF {
            return push_uv_error(l, -libc::E2BIG, None);
        }
        let buflen = buflen as usize;
        let flags = match luajit::lua_type(l, 2) {
            t if t <= 0 => 0u32,
            3 => luajit::lua_tointeger(l, 2) as u32,
            5 => 0u32,
            _ => {
                luajit::luaL_argerror(l, 2, c"expected nil, integer, or table".as_ptr().cast());
                return 0;
            }
        };
        let cb_ref = super::req::continuation(l, 3);
        let buf = luajit::lua_newuserdata(l, buflen.max(1));
        if cb_ref == super::NOREF {
            let ret = crate::runtime_rs::uv::native::helpers::uv_random_sync(buf, buflen, flags);
            if ret < 0 {
                return push_uv_error(l, ret, None);
            }
            luajit::lua_pushlstring(l, buf.cast(), buflen);
            return 1;
        }
        let buf_idx = luajit::lua_gettop(l);
        let raw_req = super::req::alloc(l, ctx, super::ReqKind::Random, cb_ref);
        super::req::root_data(l, super::req::data(raw_req), buf_idx);
        let ret = crate::ffi::libuv::uv_random(
            (*ctx).loop_,
            raw_req,
            buf,
            buflen,
            flags,
            random_cb as *mut core::ffi::c_void,
        );
        if ret < 0 {
            let data = super::req::detach(raw_req);
            super::req::cleanup(l, data);
            luajit::lua_settop(l, -2);
            return push_uv_error(l, ret, None);
        }
        super::result(l, ret)
    }
}

/// `uv.setuid(uid)`
#[cfg(unix)]
pub(crate) unsafe extern "C-unwind" fn luv_setuid(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let uid = luajit::luaL_checkinteger(l, 1) as libc::uid_t;
        if libc::setuid(uid) == -1 {
            luajit::luaL_error(l, c"Error setting UID".as_ptr().cast());
        }
        0
    }
}

#[cfg(test)]
mod misc_safe_tests {
    use super::UvClockId;

    #[test]
    fn uv_clock_id_parses_known_clocks() {
        assert_eq!(UvClockId::parse(b"monotonic"), Some(UvClockId::Monotonic));
        assert_eq!(UvClockId::parse(b"realtime"), Some(UvClockId::Realtime));
        assert_eq!(UvClockId::Monotonic as i32, 0);
        assert_eq!(UvClockId::Realtime as i32, 1);
        assert_eq!(UvClockId::parse(b"boottime"), None);
        assert_eq!(UvClockId::parse(b""), None);
    }
}
