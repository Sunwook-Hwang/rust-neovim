//! FLASH-facing Steel bindings for the Rust UV backend.

#[path = "steel/files.rs"]
mod files;
#[path = "steel/handles.rs"]
mod handles;
#[path = "steel/loop_ops.rs"]
mod loop_ops;
#[path = "steel/net.rs"]
mod net;
#[path = "steel/sys.rs"]
mod sys;
#[path = "steel/threads.rs"]
mod threads;
#[path = "steel/udp_tty.rs"]
mod udp_tty;

use crate::steel::{call_ref, call_ref_fast, free_ref, register_ref};
use ::steel::{
    SteelErr, SteelVal,
    gc::Gc,
    primitives::bytevectors::bytes_to_list,
    rerrs::ErrorKind,
    rvals::{FromSteelVal, IntoSteelVal, SteelByteVector, SteelHashMap, SteelVector},
    steel_vm::builtin::{Arity, BuiltInModule},
};
use std::collections::BTreeMap;
use std::ffi::{CStr, CString};
use std::sync::{
    LazyLock, Mutex,
    atomic::{AtomicU64, Ordering},
};

use super::{
    error::{UvError, UvResult},
    os, work,
};

pub(crate) type Result<T> = std::result::Result<T, SteelErr>;

static NEXT_WALK_ID: AtomicU64 = AtomicU64::new(1);
static STEEL_WALK_HANDLES: LazyLock<Mutex<BTreeMap<u64, &'static str>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));

/// Keeps a Steel handle or the native equivalent of a luv handle visible to `uv-walk`.
pub(crate) struct WalkToken(u64);

impl Drop for WalkToken {
    fn drop(&mut self) {
        STEEL_WALK_HANDLES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&self.0);
    }
}

pub(crate) fn register_walk_handle(kind: &'static str) -> WalkToken {
    let id = NEXT_WALK_ID.fetch_add(1, Ordering::Relaxed);
    STEEL_WALK_HANDLES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(id, kind);
    WalkToken(id)
}

pub(super) fn snapshot_walk_handles() -> Vec<&'static str> {
    STEEL_WALK_HANDLES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .values()
        .copied()
        .collect()
}

pub(crate) fn invalid(message: impl Into<String>) -> SteelErr {
    SteelErr::new(ErrorKind::Generic, message.into())
}

pub(crate) fn integer<T>(value: &SteelVal) -> Result<T>
where
    T: TryFrom<i64>,
{
    T::try_from(i64::from_steelval(value)?).map_err(|_| invalid("integer is out of range"))
}

fn lua_text_number(text: &str) -> Option<f64> {
    let text = text.trim_ascii();
    let unsigned = text.strip_prefix(['-', '+']).unwrap_or(text);
    if let Some(digits) = unsigned
        .strip_prefix("0b")
        .or_else(|| unsigned.strip_prefix("0B"))
    {
        let number = u64::from_str_radix(digits, 2).ok()? as f64;
        return Some(if text.starts_with('-') {
            -number
        } else {
            number
        });
    }
    let text = CString::new(text).ok()?;
    let mut end = std::ptr::null_mut();
    // SAFETY: text is a live NUL-terminated string and end is writable for strtod.
    let number = unsafe { crate::ffi::libc_ext::strtod(text.as_ptr().cast(), &mut end) };
    (end.cast_const() == text.as_bytes_with_nul().last()?
        && end.cast_const() != text.as_ptr().cast())
    .then_some(number)
}

pub(super) fn signal_number(value: Option<&SteelVal>) -> Result<i32> {
    match value {
        Some(SteelVal::IntV(number)) => Ok(*number as f64 as i32),
        Some(SteelVal::NumV(number)) => Ok(*number as i32),
        Some(SteelVal::StringV(text)) => lua_text_number(text)
            .map(|number| number as i32)
            .or_else(|| os::named_signal(text))
            .ok_or_else(|| invalid("bad argument #2 to '?' (Invalid Signal name)")),
        _ => Ok(15),
    }
}

pub(crate) fn bytes(value: &SteelVal) -> Result<Vec<u8>> {
    match value {
        SteelVal::StringV(value) => Ok(value.as_bytes().to_vec()),
        SteelVal::ByteVector(value) => Vec::<u8>::from_steelval(&bytes_to_list(value)?),
        _ => Vec::<u8>::from_steelval(value),
    }
}

pub(crate) fn bytevector(bytes: Vec<u8>) -> SteelVal {
    SteelVal::ByteVector(SteelByteVector::new(bytes))
}

pub(crate) fn lua_bytes(bytes: Vec<u8>) -> SteelVal {
    match String::from_utf8(bytes) {
        Ok(text) => text.into(),
        Err(error) => bytevector(error.into_bytes()),
    }
}

pub(crate) fn path(value: &SteelVal) -> Result<CString> {
    CString::new(bytes(value)?).map_err(|_| invalid("path or name contains NUL"))
}

pub(crate) fn absent(value: &SteelVal) -> bool {
    matches!(value, SteelVal::Void | SteelVal::BoolV(false))
}

pub(crate) fn field<'a>(value: &'a SteelVal, key: &str) -> Result<Option<&'a SteelVal>> {
    if let SteelVal::HashMapV(map) = value {
        let key = key.to_owned().into_steelval()?;
        Ok(map.get(&key))
    } else if absent(value) {
        Ok(None)
    } else {
        Err(invalid("expected a hash table"))
    }
}

pub(crate) fn record(
    fields: impl IntoIterator<Item = (&'static str, SteelVal)>,
) -> Result<SteelVal> {
    let pairs = fields
        .into_iter()
        .map(|(key, value)| Ok((key.to_owned().into_steelval()?, value)))
        .collect::<Result<_>>()?;
    Ok(SteelVal::HashMapV(SteelHashMap::from(Gc::new(pairs))))
}

// SAFETY: both pointers are libuv-owned error strings. Copy the bytes before returning.
pub(crate) fn error_text(error: UvError) -> String {
    let name = unsafe { CStr::from_ptr(error.name_ptr().cast()) }.to_string_lossy();
    let message = unsafe { CStr::from_ptr(error.message_ptr().cast()) }.to_string_lossy();
    format!("{name}: {message}")
}

fn luv_message(error: UvError, paths: &[&CStr]) -> SteelVal {
    let mut text = error_text(error).into_bytes();
    for (index, path) in paths.iter().enumerate() {
        text.extend_from_slice(if index == 0 { b": " } else { b" -> " });
        text.extend_from_slice(path.to_bytes());
    }
    lua_bytes(text)
}

fn luv_result<T>(
    result: UvResult<T>,
    paths: &[&CStr],
    convert: impl FnOnce(T) -> Result<SteelVal>,
) -> Result<SteelVal> {
    match result {
        Ok(value) => convert(value),
        Err(error) => {
            // SAFETY: name_ptr points to a libuv-owned NUL-terminated name.
            let name = unsafe { CStr::from_ptr(error.name_ptr().cast()) };
            vec![SteelVal::Void, luv_message(error, paths), string(name)].into_steelval()
        }
    }
}

/// Falsy-on-error variant of [`luv_result`] for `uv-fs-*` operations: returns `#f`
/// on failure so idiomatic Scheme `(if (uv-fs-stat path) ...)` matches Lua's `nil`.
/// Callers needing `(values void err-msg err-code)` use the `*-result` variant.
fn luv_result_or_false<T>(
    result: UvResult<T>,
    convert: impl FnOnce(T) -> Result<SteelVal>,
) -> Result<SteelVal> {
    match result {
        Ok(value) => convert(value),
        Err(_) => Ok(SteelVal::BoolV(false)),
    }
}

pub(crate) fn uv<T>(result: UvResult<T>) -> Result<T> {
    result.map_err(|error| invalid(error_text(error)))
}

pub(crate) struct RootedCallback(i32);

impl RootedCallback {
    pub(crate) fn new(value: &SteelVal) -> Result<Self> {
        if !value.is_function() {
            return Err(invalid("expected a callback"));
        }
        register_ref(value.clone()).map(Self)
    }

    pub(crate) fn fast(&self, args: &[SteelVal]) {
        let _ = call_ref_fast(self.0, args);
    }

    pub(crate) fn deferred(&self, args: &[SteelVal]) -> Result<SteelVal> {
        call_ref(self.0, args)
    }

    pub(crate) fn ref_id(&self) -> i32 {
        self.0
    }

    fn luv_result<T>(
        &self,
        result: UvResult<T>,
        paths: &[&CStr],
        convert: impl FnOnce(T) -> Result<SteelVal>,
    ) {
        match result {
            Ok(value) => match convert(value) {
                Ok(value) => self.fast(&[SteelVal::Void, value]),
                Err(error) => self.fast(&[error.to_string().into()]),
            },
            Err(error) => self.fast(&[luv_message(error, paths)]),
        }
    }

    pub(crate) fn result<T>(
        &self,
        result: UvResult<T>,
        convert: impl FnOnce(T) -> Result<SteelVal>,
    ) {
        let args = match uv(result).and_then(convert) {
            Ok(value) => [SteelVal::Void, value],
            Err(error) => [error.to_string().into(), SteelVal::Void],
        };
        self.fast(&args);
    }
}

impl Drop for RootedCallback {
    fn drop(&mut self) {
        free_ref(self.0);
    }
}

macro_rules! bind {
    ($module:expr, $name:expr, $min:literal, $max:literal, |$args:ident| $body:block) => {
        $module.register_native_fn(
            $name,
            |$args| {
                if !($min..=$max).contains(&$args.len()) {
                    return Err($crate::runtime_rs::uv::steel::invalid(format!(
                        "{}: incorrect argument count",
                        $name
                    )));
                }
                $body
            },
            ::steel::steel_vm::builtin::Arity::Range($min, $max),
        );
    };
}

pub(crate) use bind;

fn dns_address(info: os::AddrInfo) -> Result<SteelVal> {
    let address = info.address;
    let mut fields = vec![
        ("addr", address.ip().to_string().into()),
        (
            "family",
            if address.is_ipv4() { "inet" } else { "inet6" }
                .to_owned()
                .into(),
        ),
        (
            "socktype",
            match info.socket_type {
                1 => "stream".to_owned().into(),
                2 => "dgram".to_owned().into(),
                3 => "raw".to_owned().into(),
                4 => "rdm".to_owned().into(),
                5 => "seqpacket".to_owned().into(),
                number => i64::from(number).into_steelval()?,
            },
        ),
        (
            "protocol",
            match info.protocol {
                0 => "ip".to_owned().into(),
                1 => "icmp".to_owned().into(),
                6 => "tcp".to_owned().into(),
                17 => "udp".to_owned().into(),
                number => i64::from(number).into_steelval()?,
            },
        ),
    ];
    if address.port() != 0 {
        fields.push(("port", i64::from(address.port()).into_steelval()?));
    }
    if let Some(name) = info.canonname {
        fields.push(("canonname", string(&name)));
    }
    record(fields)
}

fn dns_addresses(addrs: Vec<os::AddrInfo>) -> Result<SteelVal> {
    addrs
        .into_iter()
        .map(dns_address)
        .collect::<Result<Vec<_>>>()
        .and_then(IntoSteelVal::into_steelval)
}

#[allow(dead_code)]
struct SteelDnsRequest(os::DnsRequest);
impl ::steel::rvals::Custom for SteelDnsRequest {}

fn string(value: &CStr) -> SteelVal {
    match value.to_str() {
        Ok(text) => text.to_owned().into(),
        Err(_) => bytevector(value.to_bytes().to_vec()),
    }
}

fn lua_number(number: f64) -> Result<SteelVal> {
    let integer = number as i64;
    if integer as f64 == number {
        integer.into_steelval()
    } else {
        number.into_steelval()
    }
}

pub(crate) fn build_uv_module() -> BuiltInModule {
    let mut module = BuiltInModule::new("rvim/uv");
    files::register(&mut module);
    handles::register(&mut module);
    net::register(&mut module);
    udp_tty::register(&mut module);

    // These luv calls ignore extra arguments.
    let arity = Arity::AtLeast(0);
    module.register_native_fn(
        "uv-hrtime",
        |_| lua_number((os::hrtime_ns() as i64) as f64),
        arity,
    );
    module.register_native_fn(
        "uv-cwd",
        |_| luv_result(os::cwd(), &[], |path| Ok(lua_bytes(path))),
        arity,
    );
    module.register_native_fn(
        "uv-os-homedir",
        |_| luv_result(os::homedir(), &[], |path| Ok(lua_bytes(path))),
        arity,
    );
    module.register_native_fn(
        "uv-os-tmpdir",
        |_| luv_result(os::tmpdir(), &[], |path| Ok(lua_bytes(path))),
        arity,
    );
    module.register_native_fn(
        "uv-os-uname",
        |_| {
            luv_result(os::uname(), &[], |name| {
                record([
                    ("sysname", string(&name.sysname)),
                    ("release", string(&name.release)),
                    ("version", string(&name.version)),
                    ("machine", string(&name.machine)),
                ])
            })
        },
        arity,
    );
    module.register_native_fn(
        "uv-cpu-info",
        |_| {
            luv_result(os::cpu_info(), &[], |cpus| {
                let cpus = cpus
                    .into_iter()
                    .map(|cpu| {
                        let times = record([
                            ("user", lua_number(cpu.times.user as f64)?),
                            ("nice", lua_number(cpu.times.nice as f64)?),
                            ("sys", lua_number(cpu.times.sys as f64)?),
                            ("idle", lua_number(cpu.times.idle as f64)?),
                            ("irq", lua_number(cpu.times.irq as f64)?),
                        ])?;
                        let mut fields = vec![
                            ("speed", lua_number(f64::from(cpu.speed))?),
                            ("times", times),
                        ];
                        if let Some(model) = cpu.model {
                            fields.push(("model", string(&model)));
                        }
                        record(fields)
                    })
                    .collect::<Result<Vec<_>>>()?;
                Ok(SteelVal::VectorV(SteelVector::from_iter(cpus)))
            })
        },
        arity,
    );

    bind!(module, "uv-now", 0, 0, |args| {
        {
            uv(super::ensure_main_loop())?;
            // SAFETY: ensure_main_loop checked that this is the live editor loop's thread.
            unsafe { os::now_ms() }.into_steelval()
        }
    });
    module.register_native_fn(
        "uv-kill",
        |args| {
            let pid = match args.first() {
                Some(SteelVal::IntV(pid)) => Ok(*pid as i32),
                Some(SteelVal::NumV(pid)) => Ok(*pid as i64 as i32),
                Some(SteelVal::StringV(pid)) => lua_text_number(pid)
                    .map(|pid| pid as i64 as i32)
                    .ok_or("string"),
                None => Err("no value"),
                Some(SteelVal::Void) => Err("nil"),
                Some(SteelVal::BoolV(_)) => Err("boolean"),
                Some(SteelVal::HashMapV(_) | SteelVal::ListV(_) | SteelVal::VectorV(_)) => {
                    Err("table")
                }
                _ => Err("userdata"),
            }
            .map_err(|kind| {
                invalid(format!(
                    "bad argument #1 to '?' (number expected, got {kind})"
                ))
            })?;
            luv_result(os::kill(pid, signal_number(args.get(1))?), &[], |()| {
                Ok(SteelVal::IntV(0))
            })
        },
        arity,
    );
    bind!(module, "uv-os-gethostname", 0, 0, |args| {
        Ok(string(&uv(os::gethostname())?))
    });
    bind!(module, "uv-os-getpid", 0, 0, |args| {
        i64::from(os::getpid()).into_steelval()
    });
    #[cfg(unix)]
    {
        bind!(module, "uv-getuid", 0, 0, |args| {
            i64::from(os::getuid()).into_steelval()
        });
        bind!(module, "uv-getgid", 0, 0, |args| {
            i64::from(os::getgid()).into_steelval()
        });
    }
    bind!(module, "uv-os-get-passwd", 0, 0, |args| {
        let info = uv(os::get_passwd())?;
        record([
            ("username", string(&info.username)),
            (
                "uid",
                info.uid
                    .map_or(Ok(SteelVal::Void), IntoSteelVal::into_steelval)?,
            ),
            (
                "gid",
                info.gid
                    .map_or(Ok(SteelVal::Void), IntoSteelVal::into_steelval)?,
            ),
            (
                "shell",
                info.shell.as_deref().map_or(SteelVal::Void, string),
            ),
            (
                "homedir",
                info.homedir.as_deref().map_or(SteelVal::Void, string),
            ),
        ])
    });
    bind!(module, "uv-random", 1, 1, |args| {
        Ok(lua_bytes(uv(os::random(integer(&args[0])?))?))
    });
    bind!(module, "uv-getaddrinfo", 0, 4, |args| {
        let node = args
            .first()
            .filter(|arg| !absent(arg))
            .map(path)
            .transpose()?;
        let service = args
            .get(1)
            .filter(|arg| !absent(arg))
            .map(path)
            .transpose()?;
        let hints = args
            .get(2)
            .filter(|arg| !absent(arg))
            .map(|arg| -> Result<os::AddrHints> {
                let socktype = field(arg, "socktype")?
                    .map(String::from_steelval)
                    .transpose()?;
                Ok(os::AddrHints {
                    stream: socktype.as_deref() == Some("stream"),
                })
            })
            .transpose()?;
        let Some(callback) = args.get(3).filter(|arg| !absent(arg)) else {
            return luv_result(
                os::getaddrinfo_sync(node.as_deref(), service.as_deref(), hints),
                &[],
                dns_addresses,
            );
        };
        let callback = RootedCallback::new(callback)?;
        luv_result(
            os::getaddrinfo_details(
                node.as_deref(),
                service.as_deref(),
                hints.unwrap_or_default(),
                move |result| match result {
                    Ok(addrs) => match dns_addresses(addrs) {
                        Ok(addrs) => callback.fast(&[SteelVal::BoolV(false), addrs]),
                        Err(error) => {
                            callback.fast(&[error.to_string().into(), SteelVal::BoolV(false)])
                        }
                    },
                    Err(error) => {
                        // SAFETY: libuv returns a live NUL-terminated name for its error.
                        let name = unsafe { CStr::from_ptr(error.name_ptr().cast()) };
                        callback.fast(&[string(name), SteelVal::BoolV(false)]);
                    }
                },
            ),
            &[],
            |req| SteelDnsRequest(req).into_steelval(),
        )
    });
    bind!(module, "uv-interface-addresses", 0, 0, |args| {
        let mut by_name = std::collections::BTreeMap::<String, Vec<SteelVal>>::new();
        for entry in uv(os::interface_addresses())? {
            let ip = entry.address.to_string();
            let mac = entry.mac.map(|octet| format!("{octet:02x}")).join(":");
            by_name
                .entry(entry.name.to_string_lossy().into_owned())
                .or_default()
                .push(record([
                    ("ip", ip.into()),
                    ("netmask", entry.netmask.to_string().into()),
                    ("internal", SteelVal::BoolV(entry.internal)),
                    ("mac", mac.into()),
                    ("scope_id", i64::from(entry.scope_id).into_steelval()?),
                    (
                        "family",
                        if entry.address.is_ipv4() {
                            "inet"
                        } else {
                            "inet6"
                        }
                        .to_owned()
                        .into(),
                    ),
                ])?);
        }
        let pairs = by_name
            .into_iter()
            .map(|(name, items)| Ok((name.into_steelval()?, items.into_steelval()?)))
            .collect::<Result<_>>()?;
        Ok(SteelVal::HashMapV(SteelHashMap::from(Gc::new(pairs))))
    });
    threads::register(&mut module);
    sys::register(&mut module);
    loop_ops::register(&mut module);
    module
}

pub(super) fn filesystem_path(value: &SteelVal) -> Result<std::path::PathBuf> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        Ok(std::ffi::OsString::from_vec(bytes(value)?).into())
    }
    #[cfg(not(unix))]
    {
        String::from_utf8(bytes(value)?)
            .map(Into::into)
            .map_err(|_| invalid("invalid path"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walk_registry_tracks_live_steel_handles() {
        let base = snapshot_walk_handles().len();
        let t1 = register_walk_handle("timer");
        let t2 = register_walk_handle("idle");
        let snap = snapshot_walk_handles();
        assert_eq!(snap.len(), base + 2);
        assert_eq!(&snap[base..], &["timer", "idle"]);
        drop(t1);
        let snap = snapshot_walk_handles();
        assert_eq!(snap.len(), base + 1);
        assert_eq!(&snap[base..], &["idle"]);
        drop(t2);
        assert_eq!(snapshot_walk_handles().len(), base);
    }
}
