//! Loop/metrics, idle, prepare, check, and fs_poll bindings for `rvim/uv`.

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, c_void};
use std::ptr;
use std::rc::Rc;

use ::steel::{
    SteelVal,
    rvals::{Custom, FromSteelVal, IntoSteelVal},
    steel_vm::{
        VmCore,
        builtin::{Arity, BuiltInFunctionType, BuiltInModule, NativeFunctionDefinition},
    },
};

use super::{
    Result, RootedCallback, absent, bind, integer, invalid, lua_bytes, luv_result, path, record, uv,
};
use crate::ffi::libuv;
use crate::filesystem::Stat;
use crate::runtime_rs::uv::{
    self,
    error::{UvError, UvResult},
};

// Values from libuv `uv_handle_type` (`UV_HANDLE_TYPE_MAP` in `uv.h`):
// 1=ASYNC, 2=CHECK, 3=FS_EVENT, 4=FS_POLL, 5=HANDLE, 6=IDLE, 7=NAMED_PIPE, 8=POLL, 9=PREPARE.
const UV_HANDLE_CHECK: i32 = 2;
const UV_HANDLE_FS_POLL: i32 = 4;
const UV_HANDLE_IDLE: i32 = 6;
const UV_HANDLE_PREPARE: i32 = 9;

thread_local! {
    static CURRENT_LOOP_MODE: Cell<Option<&'static str>> = const { Cell::new(None) };
}

fn status_ok(code: i32) -> UvResult<()> {
    if code < 0 { Err(UvError(code)) } else { Ok(()) }
}

fn main_loop_ptr() -> Result<*mut c_void> {
    uv(uv::ensure_main_loop())?;
    Ok((&raw mut crate::startup::globals_retired::main_loop).cast())
}

#[repr(C)]
struct UvMetrics {
    loop_count: u64,
    events: u64,
    events_waiting: u64,
    reserved: [u64; 13],
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LoopHandleKind {
    Idle,
    Prepare,
    Check,
    FsPoll,
}

impl LoopHandleKind {
    fn uv_kind(self) -> i32 {
        match self {
            Self::Idle => UV_HANDLE_IDLE,
            Self::Prepare => UV_HANDLE_PREPARE,
            Self::Check => UV_HANDLE_CHECK,
            Self::FsPoll => UV_HANDLE_FS_POLL,
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Prepare => "prepare",
            Self::Check => "check",
            Self::FsPoll => "fs_poll",
        }
    }
}

struct HandleData {
    callback: Option<RootedCallback>,
    raw_storage: *mut [u64],
}

pub(super) struct LoopHandleInner {
    kind: LoopHandleKind,
    raw: *mut c_void,
    closing: bool,
    walk: Option<super::WalkToken>,
}

#[derive(Clone)]
pub(super) struct LoopHandle(Rc<RefCell<LoopHandleInner>>);

impl Custom for LoopHandle {}

impl LoopHandle {
    fn new(kind: LoopHandleKind) -> Result<Self> {
        let loop_ = main_loop_ptr()?;
        // SAFETY: `uv_handle_size` is a pure size query.
        let size = unsafe { libuv::uv_handle_size(kind.uv_kind()) };
        let words = size.div_ceil(std::mem::size_of::<u64>());
        let storage = vec![0u64; words].into_boxed_slice();
        let raw_storage = Box::into_raw(storage);
        let raw = raw_storage.cast::<c_void>();
        // SAFETY: `loop_` is the live main loop and `raw` is sized for this handle kind.
        let code = unsafe {
            match kind {
                LoopHandleKind::Idle => libuv::uv_idle_init(loop_, raw),
                LoopHandleKind::Prepare => libuv::uv_prepare_init(loop_, raw),
                LoopHandleKind::Check => libuv::uv_check_init(loop_, raw),
                LoopHandleKind::FsPoll => libuv::uv_fs_poll_init(loop_, raw),
            }
        };
        if code < 0 {
            // SAFETY: init failed so libuv never took ownership of `raw_storage`.
            unsafe { drop(Box::from_raw(raw_storage)) };
            return Err(invalid(super::error_text(UvError(code))));
        }
        let data = Box::into_raw(Box::new(HandleData {
            callback: None,
            raw_storage,
        }));
        // SAFETY: `raw` is a newly initialized libuv handle.
        unsafe { libuv::uv_handle_set_data(raw, data.cast()) };
        Ok(Self(Rc::new(RefCell::new(LoopHandleInner {
            kind,
            raw,
            closing: false,
            walk: Some(super::register_walk_handle(kind.name())),
        }))))
    }

    pub(super) fn kind_name(&self) -> &'static str {
        self.0.borrow().kind.name()
    }

    pub(super) fn is_closing(&self) -> bool {
        let state = self.0.borrow();
        if state.closing || state.raw.is_null() {
            return true;
        }
        // SAFETY: `state.raw` is a live initialized handle.
        unsafe { libuv::uv_is_closing(state.raw) != 0 }
    }

    pub(super) fn close(&self) {
        let mut state = self.0.borrow_mut();
        if state.closing || state.raw.is_null() {
            return;
        }
        state.closing = true;
        let _ = state.walk.take();
        let raw = state.raw;
        state.raw = ptr::null_mut();
        // SAFETY: `raw` is an initialized libuv handle; `on_handle_close` frees its `HandleData` and storage.
        unsafe {
            if libuv::uv_is_closing(raw) == 0 {
                libuv::uv_close(raw, Some(on_handle_close));
            }
        }
    }

    fn require_live(&self, expected: LoopHandleKind) -> Result<*mut c_void> {
        let state = self.0.borrow();
        if state.kind != expected {
            return Err(invalid(format!("expected {} handle", expected.name())));
        }
        if state.closing || state.raw.is_null() {
            return Err(invalid("handle is closing or closed"));
        }
        Ok(state.raw)
    }
}

unsafe extern "C" fn on_handle_close(handle: *mut c_void) {
    // SAFETY: `data` was installed by `LoopHandle::new` and libuv guarantees close_cb runs once.
    unsafe {
        let data_ptr = libuv::uv_handle_get_data(handle).cast::<HandleData>();
        if !data_ptr.is_null() {
            libuv::uv_handle_set_data(handle, ptr::null_mut());
            let data = Box::from_raw(data_ptr);
            let raw_storage = data.raw_storage;
            drop(data);
            drop(Box::from_raw(raw_storage));
        }
    }
}

unsafe extern "C" fn simple_handle_cb(handle: *mut c_void) {
    let _ = crate::script::catch_panic(|| {
        // SAFETY: `data` is live while the handle is open.
        let data_ptr = unsafe { libuv::uv_handle_get_data(handle).cast::<HandleData>() };
        if data_ptr.is_null() {
            return;
        }
        // SAFETY: main-thread callback; read rooted ref id without holding borrow across re-entry.
        let ref_id = unsafe { (*data_ptr).callback.as_ref().map(RootedCallback::ref_id) };
        if let Some(id) = ref_id {
            let _ = crate::steel::call_ref_fast(id, &[]);
        }
    });
}

fn stat_record(value: &Stat) -> Result<SteelVal> {
    let time = |i: usize| {
        #[allow(clippy::unnecessary_cast)]
        record([
            ("sec", (value.times[i][0] as i64).into_steelval()?),
            ("nsec", (value.times[i][1] as i64).into_steelval()?),
        ])
    };
    record([
        ("dev", value.device.into_steelval()?),
        ("mode", value.mode.into_steelval()?),
        ("nlink", value.links.into_steelval()?),
        ("uid", value.uid.into_steelval()?),
        ("gid", value.gid.into_steelval()?),
        ("rdev", value.special_device.into_steelval()?),
        ("ino", value.inode.into_steelval()?),
        ("size", value.size.into_steelval()?),
        ("blksize", value.block_size.into_steelval()?),
        ("blocks", value.blocks.into_steelval()?),
        ("flags", value.flags.into_steelval()?),
        ("gen", value.generation.into_steelval()?),
        ("atime", time(0)?),
        ("mtime", time(1)?),
        ("ctime", time(2)?),
        ("birthtime", time(3)?),
    ])
}

unsafe extern "C-unwind" fn fs_poll_cb(
    handle: *mut c_void,
    status: i32,
    prev: *const Stat,
    curr: *const Stat,
) {
    let _ = crate::script::catch_panic(|| {
        // SAFETY: `data` is live while the handle is open.
        let data_ptr = unsafe { libuv::uv_handle_get_data(handle).cast::<HandleData>() };
        if data_ptr.is_null() {
            return;
        }
        // SAFETY: main-thread callback.
        let ref_id = unsafe { (*data_ptr).callback.as_ref().map(RootedCallback::ref_id) };
        let Some(id) = ref_id else {
            return;
        };
        let args = if status < 0 {
            let err = UvError(status);
            // SAFETY: `name_ptr` returns a static NUL-terminated error name string.
            let name = unsafe { CStr::from_ptr(err.name_ptr().cast()) }
                .to_string_lossy()
                .into_owned();
            vec![SteelVal::StringV(name.into())]
        } else {
            let prev_val = if prev.is_null() {
                SteelVal::BoolV(false)
            } else {
                // SAFETY: libuv provides a valid `Stat` pointer on success.
                stat_record(unsafe { &*prev }).unwrap_or(SteelVal::BoolV(false))
            };
            let curr_val = if curr.is_null() {
                SteelVal::BoolV(false)
            } else {
                // SAFETY: libuv provides a valid `Stat` pointer on success.
                stat_record(unsafe { &*curr }).unwrap_or(SteelVal::BoolV(false))
            };
            vec![SteelVal::BoolV(false), prev_val, curr_val]
        };
        let _ = crate::steel::call_ref_fast(id, &args);
    });
}

/// `uv-walk` runs its callback synchronously for each live Steel-owned `rvim/uv`
/// handle (matching luv's `vim.uv.walk`, excluding internal editor handles),
/// pushing its `VmCore` so the callback can re-enter Steel.
fn uv_walk(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal>> {
    let _vm = crate::steel::push_vm_core(ctx);
    Some((|| {
        let cb = RootedCallback::new(&args[0])?;
        let ref_id = cb.ref_id();
        for kind in super::snapshot_walk_handles() {
            let _ = crate::steel::call_ref(ref_id, &[SteelVal::StringV(kind.into())]);
        }
        Ok(SteelVal::Void)
    })())
}

pub(super) fn register(module: &mut BuiltInModule) {
    // Loop & metrics (14)
    bind!(module, "uv-backend-fd", 0, 0, |_args| {
        let loop_ = main_loop_ptr()?;
        // SAFETY: `loop_` is the live main loop.
        i64::from(unsafe { libuv::uv_backend_fd(loop_) }).into_steelval()
    });
    bind!(module, "uv-backend-timeout", 0, 0, |_args| {
        let loop_ = main_loop_ptr()?;
        // SAFETY: `loop_` is the live main loop.
        i64::from(unsafe { libuv::uv_backend_timeout(loop_) }).into_steelval()
    });
    bind!(module, "uv-loop-alive", 0, 0, |_args| {
        let loop_ = main_loop_ptr()?;
        // SAFETY: `loop_` is the live main loop.
        Ok(SteelVal::BoolV(unsafe { libuv::uv_loop_alive(loop_) } != 0))
    });
    bind!(module, "uv-loop-close", 0, 0, |_args| {
        let loop_ = main_loop_ptr()?;
        // SAFETY: `loop_` is the live main loop (returns EBUSY while editor handles are active).
        let code = unsafe { libuv::uv_loop_close(loop_) };
        luv_result(status_ok(code), &[], |()| Ok(SteelVal::BoolV(true)))
    });
    bind!(module, "uv-loop-configure", 1, 2, |args| {
        let loop_ = main_loop_ptr()?;
        let opt = match &args[0] {
            SteelVal::StringV(s) => match s.as_str() {
                "block_signal" => 0,
                "metrics_idle_time" => 1,
                other => return Err(invalid(format!("invalid loop_configure option: {other}"))),
            },
            v => integer(v)?,
        };
        // SAFETY: `loop_` is live; `uv_loop_configure` accepts 0 or 1 variadic int arg.
        let code = unsafe {
            if let Some(v) = args.get(1).filter(|v| !absent(v)) {
                let extra: i32 = integer(v)?;
                libuv::uv_loop_configure(loop_, opt, extra)
            } else {
                libuv::uv_loop_configure(loop_, opt)
            }
        };
        luv_result(status_ok(code), &[], |()| Ok(SteelVal::BoolV(true)))
    });
    bind!(module, "uv-loop-mode", 0, 0, |_args| {
        Ok(match CURRENT_LOOP_MODE.get() {
            Some(mode) => SteelVal::StringV(mode.into()),
            None => SteelVal::BoolV(false),
        })
    });
    bind!(module, "uv-metrics-idle-time", 0, 0, |_args| {
        let loop_ = main_loop_ptr()?;
        // SAFETY: `loop_` is the live main loop.
        (unsafe { libuv::uv_metrics_idle_time(loop_) } as i64).into_steelval()
    });
    bind!(module, "uv-metrics-info", 0, 0, |_args| {
        let loop_ = main_loop_ptr()?;
        let mut metrics = std::mem::MaybeUninit::<UvMetrics>::zeroed();
        // SAFETY: `loop_` is live and `metrics` matches `uv_metrics_t` layout.
        let code = unsafe { libuv::uv_metrics_info(loop_, metrics.as_mut_ptr().cast()) };
        luv_result(status_ok(code), &[], |()| {
            // SAFETY: initialized on success.
            let m = unsafe { metrics.assume_init() };
            record([
                ("loop_count", (m.loop_count as i64).into_steelval()?),
                ("events", (m.events as i64).into_steelval()?),
                ("events_waiting", (m.events_waiting as i64).into_steelval()?),
            ])
        })
    });
    bind!(module, "uv-print-active-handles", 0, 0, |_args| {
        let _ = main_loop_ptr()?;
        Ok(SteelVal::Void)
    });
    bind!(module, "uv-print-all-handles", 0, 0, |_args| {
        let _ = main_loop_ptr()?;
        Ok(SteelVal::Void)
    });
    bind!(module, "uv-run", 0, 1, |args| {
        let loop_ = main_loop_ptr()?;
        let (mode_num, mode_name) = match args.first() {
            None => (0, "default"),
            Some(v) if absent(v) => (0, "default"),
            Some(SteelVal::StringV(s)) => match s.as_str() {
                "default" => (0, "default"),
                "once" => (1, "once"),
                "nowait" => (2, "nowait"),
                other => return Err(invalid(format!("invalid uv-run mode: {other}"))),
            },
            Some(v) => match integer::<i32>(v)? {
                0 => (0, "default"),
                1 => (1, "once"),
                2 => (2, "nowait"),
                other => return Err(invalid(format!("invalid uv-run mode: {other}"))),
            },
        };
        let prev = CURRENT_LOOP_MODE.replace(Some(mode_name));
        // SAFETY: `loop_` is the live main loop.
        let active = unsafe { libuv::uv_run(loop_, mode_num) };
        CURRENT_LOOP_MODE.set(prev);
        Ok(SteelVal::BoolV(active != 0))
    });
    bind!(module, "uv-stop", 0, 0, |_args| {
        let loop_ = main_loop_ptr()?;
        // SAFETY: `loop_` is the live main loop.
        unsafe { libuv::uv_stop(loop_) };
        Ok(SteelVal::Void)
    });
    bind!(module, "uv-update-time", 0, 0, |_args| {
        let loop_ = main_loop_ptr()?;
        // SAFETY: `loop_` is the live main loop.
        unsafe { libuv::uv_update_time(loop_) };
        Ok(SteelVal::Void)
    });
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "uv-walk",
        aliases: &[],
        func: BuiltInFunctionType::Context(uv_walk),
        arity: Arity::Exact(1),
        doc: None,
        is_const: false,
        signature: None,
    });

    // Idle / Prepare / Check handles (9)
    bind!(module, "uv-new-idle", 0, 0, |_args| {
        LoopHandle::new(LoopHandleKind::Idle)?.into_steelval()
    });
    bind!(module, "uv-idle-start", 2, 2, |args| {
        let h = LoopHandle::from_steelval(&args[0])?;
        let raw = h.require_live(LoopHandleKind::Idle)?;
        let cb = RootedCallback::new(&args[1])?;
        // SAFETY: `raw` is live and `data` was allocated in `LoopHandle::new`.
        unsafe {
            let data = &mut *libuv::uv_handle_get_data(raw).cast::<HandleData>();
            data.callback = Some(cb);
        }
        // SAFETY: `raw` is an initialized `uv_idle_t`.
        let code = unsafe { libuv::uv_idle_start(raw, simple_handle_cb) };
        luv_result(status_ok(code), &[], |()| Ok(SteelVal::IntV(0)))
    });
    bind!(module, "uv-idle-stop", 1, 1, |args| {
        let h = LoopHandle::from_steelval(&args[0])?;
        let raw = h.require_live(LoopHandleKind::Idle)?;
        // SAFETY: `raw` is an initialized `uv_idle_t`.
        let code = unsafe { libuv::uv_idle_stop(raw) };
        luv_result(status_ok(code), &[], |()| Ok(SteelVal::IntV(0)))
    });

    bind!(module, "uv-new-prepare", 0, 0, |_args| {
        LoopHandle::new(LoopHandleKind::Prepare)?.into_steelval()
    });
    bind!(module, "uv-prepare-start", 2, 2, |args| {
        let h = LoopHandle::from_steelval(&args[0])?;
        let raw = h.require_live(LoopHandleKind::Prepare)?;
        let cb = RootedCallback::new(&args[1])?;
        // SAFETY: `raw` is live and `data` was allocated in `LoopHandle::new`.
        unsafe {
            let data = &mut *libuv::uv_handle_get_data(raw).cast::<HandleData>();
            data.callback = Some(cb);
        }
        // SAFETY: `raw` is an initialized `uv_prepare_t`.
        let code = unsafe { libuv::uv_prepare_start(raw, simple_handle_cb) };
        luv_result(status_ok(code), &[], |()| Ok(SteelVal::IntV(0)))
    });
    bind!(module, "uv-prepare-stop", 1, 1, |args| {
        let h = LoopHandle::from_steelval(&args[0])?;
        let raw = h.require_live(LoopHandleKind::Prepare)?;
        // SAFETY: `raw` is an initialized `uv_prepare_t`.
        let code = unsafe { libuv::uv_prepare_stop(raw) };
        luv_result(status_ok(code), &[], |()| Ok(SteelVal::IntV(0)))
    });

    bind!(module, "uv-new-check", 0, 0, |_args| {
        LoopHandle::new(LoopHandleKind::Check)?.into_steelval()
    });
    bind!(module, "uv-check-start", 2, 2, |args| {
        let h = LoopHandle::from_steelval(&args[0])?;
        let raw = h.require_live(LoopHandleKind::Check)?;
        let cb = RootedCallback::new(&args[1])?;
        // SAFETY: `raw` is live and `data` was allocated in `LoopHandle::new`.
        unsafe {
            let data = &mut *libuv::uv_handle_get_data(raw).cast::<HandleData>();
            data.callback = Some(cb);
        }
        // SAFETY: `raw` is an initialized `uv_check_t`.
        let code = unsafe { libuv::uv_check_start(raw, simple_handle_cb) };
        luv_result(status_ok(code), &[], |()| Ok(SteelVal::IntV(0)))
    });
    bind!(module, "uv-check-stop", 1, 1, |args| {
        let h = LoopHandle::from_steelval(&args[0])?;
        let raw = h.require_live(LoopHandleKind::Check)?;
        // SAFETY: `raw` is an initialized `uv_check_t`.
        let code = unsafe { libuv::uv_check_stop(raw) };
        luv_result(status_ok(code), &[], |()| Ok(SteelVal::IntV(0)))
    });

    // FsPoll handle (4)
    bind!(module, "uv-new-fs-poll", 0, 0, |_args| {
        LoopHandle::new(LoopHandleKind::FsPoll)?.into_steelval()
    });
    bind!(module, "uv-fs-poll-start", 4, 4, |args| {
        let h = LoopHandle::from_steelval(&args[0])?;
        let raw = h.require_live(LoopHandleKind::FsPoll)?;
        let target = path(&args[1])?;
        let interval: u32 = integer(&args[2])?;
        let cb = RootedCallback::new(&args[3])?;
        // SAFETY: `raw` is live and `data` was allocated in `LoopHandle::new`.
        unsafe {
            let data = &mut *libuv::uv_handle_get_data(raw).cast::<HandleData>();
            data.callback = Some(cb);
        }
        // SAFETY: `raw` is an initialized `uv_fs_poll_t` and `target` is NUL-terminated.
        let code = unsafe { libuv::uv_fs_poll_start(raw, fs_poll_cb, target.as_ptr(), interval) };
        luv_result(status_ok(code), &[&target], |()| Ok(SteelVal::IntV(0)))
    });
    bind!(module, "uv-fs-poll-stop", 1, 1, |args| {
        let h = LoopHandle::from_steelval(&args[0])?;
        let raw = h.require_live(LoopHandleKind::FsPoll)?;
        // SAFETY: `raw` is an initialized `uv_fs_poll_t`.
        let code = unsafe { libuv::uv_fs_poll_stop(raw) };
        luv_result(status_ok(code), &[], |()| Ok(SteelVal::IntV(0)))
    });
    bind!(module, "uv-fs-poll-getpath", 1, 1, |args| {
        let h = LoopHandle::from_steelval(&args[0])?;
        let raw = h.require_live(LoopHandleKind::FsPoll)?;
        let mut size = 4096usize;
        let mut buf = vec![0u8; size];
        // SAFETY: `raw` is an initialized `uv_fs_poll_t` and `buf` has `size` writable bytes.
        let code = unsafe { libuv::uv_fs_poll_getpath(raw, buf.as_mut_ptr().cast(), &mut size) };
        luv_result(status_ok(code), &[], |()| {
            buf.truncate(size);
            Ok(lua_bytes(buf))
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime_rs::uv::native::{handle, req};

    #[test]
    fn uv_handle_and_req_constants_match_libuv_names_and_sizes() {
        let handle_cases = [
            (super::super::threads::UV_ASYNC_HANDLE_KIND, "async"),
            (UV_HANDLE_CHECK, "check"),
            (UV_HANDLE_FS_POLL, "fs_poll"),
            (UV_HANDLE_IDLE, "idle"),
            (UV_HANDLE_PREPARE, "prepare"),
        ];
        for (kind, expected_name) in handle_cases {
            let ptr = handle::uv_handle_type_name(kind);
            assert!(!ptr.is_null(), "null type name for handle kind {kind}");
            // SAFETY: non-null return from `uv_handle_type_name` is a static NUL-terminated string.
            let actual = unsafe { CStr::from_ptr(ptr.cast()) }.to_str().unwrap();
            assert_eq!(actual, expected_name, "handle kind {kind} name mismatch");
            assert!(
                handle::uv_handle_size(kind) >= 96,
                "handle kind {kind} ({expected_name}) size too small"
            );
        }

        let req_ptr = req::uv_req_type_name(super::super::sys::UV_FS_REQ);
        assert!(!req_ptr.is_null(), "null type name for UV_FS_REQ");
        // SAFETY: non-null return from `uv_req_type_name` is a static NUL-terminated string.
        let req_name = unsafe { CStr::from_ptr(req_ptr.cast()) }.to_str().unwrap();
        assert_eq!(req_name, "fs");
        assert!(req::uv_req_size(super::super::sys::UV_FS_REQ) >= 1024);
    }
}
