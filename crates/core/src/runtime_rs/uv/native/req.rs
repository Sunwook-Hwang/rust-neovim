//! Native `uv_req_t` header and shared threadpool (`uv_queue_work`, `uv_cancel`).

use core::ffi::{CStr, c_void};
use core::sync::atomic::{AtomicBool, Ordering};
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use super::loop_core::{Completion, NativeLoop, SharedLoopSync, post_completion_shared};

const EINVAL: i32 = 22;
const EBUSY: i32 = 16;
const ECANCELED: i32 = if cfg!(target_os = "macos") { 89 } else { 125 };

pub(crate) type WorkCb = unsafe extern "C" fn(*mut c_void);
pub(crate) type AfterWorkCb = unsafe extern "C" fn(*mut c_void, i32);

/// Common `#[repr(C)]` header at offset 0 of every native `uv_*_t` request.
#[repr(C)]
pub(crate) struct NativeReqHeader {
    pub(crate) data: *mut c_void,
    pub(crate) kind: i32,
    pub(crate) canceled: AtomicBool,
}

#[repr(C)]
pub(crate) struct NativeWorkReq {
    pub(crate) header: NativeReqHeader,
    pub(crate) loop_: *mut NativeLoop,
    pub(crate) work_cb: Option<WorkCb>,
    pub(crate) after_cb: Option<AfterWorkCb>,
    pub(crate) started: AtomicBool,
}

pub(crate) fn uv_req_size(kind: i32) -> usize {
    match kind {
        7 => core::mem::size_of::<NativeWorkReq>().max(128),
        8 => 160,  // UV_GETADDRINFO
        9 => 1320, // UV_GETNAMEINFO
        6 => 1024, // UV_FS
        _ => 128,
    }
}

pub(crate) fn uv_req_type_name(kind: i32) -> *const u8 {
    let name: &CStr = match kind {
        1 => c"req",
        2 => c"connect",
        3 => c"write",
        4 => c"shutdown",
        5 => c"udp_send",
        6 => c"fs",
        7 => c"work",
        8 => c"getaddrinfo",
        9 => c"getnameinfo",
        10 => c"random",
        _ => return core::ptr::null(),
    };
    name.as_ptr().cast()
}

/// # Safety
/// `r` must point to an initialized native request.
pub(crate) unsafe fn uv_req_get_type(r: *const c_void) -> i32 {
    // SAFETY: Caller supplies an initialized native request.
    unsafe { (*r.cast::<NativeReqHeader>()).kind }
}

/// # Safety
/// `r` must point to an initialized native request.
pub(crate) unsafe fn uv_req_get_data(r: *const c_void) -> *mut c_void {
    // SAFETY: Caller supplies an initialized native request.
    unsafe { (*r.cast::<NativeReqHeader>()).data }
}

/// # Safety
/// `r` must point to an initialized native request.
pub(crate) unsafe fn uv_req_set_data(r: *mut c_void, data: *mut c_void) {
    // SAFETY: Caller supplies an initialized native request.
    unsafe { (*r.cast::<NativeReqHeader>()).data = data };
}

struct WorkItem {
    req: usize,
    sync: Arc<Mutex<SharedLoopSync>>,
    work_cb: WorkCb,
    after_cb: Option<AfterWorkCb>,
}

struct ThreadPool {
    queue: Mutex<VecDeque<WorkItem>>,
    cv: Condvar,
}

fn pool() -> &'static ThreadPool {
    static POOL: OnceLock<ThreadPool> = OnceLock::new();
    POOL.get_or_init(|| {
        let tp = ThreadPool {
            queue: Mutex::new(VecDeque::new()),
            cv: Condvar::new(),
        };
        // Spawn 4 worker threads lazily on first pool() access via static ref below.
        tp
    })
}

fn ensure_workers_started() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let threads = std::env::var("UV_THREADPOOL_SIZE")
            .ok()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(4)
            .clamp(1, 128);
        for _ in 0..threads {
            let _ = std::thread::Builder::new()
                .name("rvi-uv-worker".into())
                .spawn(|| {
                    let tp = pool();
                    loop {
                        let (item, canceled) = {
                            let mut q = tp
                                .queue
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                            while q.is_empty() {
                                q = tp
                                    .cv
                                    .wait(q)
                                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                            }
                            let Some(item) = q.pop_front() else {
                                continue;
                            };
                            // SAFETY: `item.req` remains live until `after_cb` runs on the loop
                            // thread. Checking `canceled` and marking `started` while holding
                            // `tp.queue` linearizes `uv_cancel` against worker pickup.
                            let canceled = unsafe {
                                let req = item.req as *const NativeWorkReq;
                                if (*req).header.canceled.load(Ordering::Acquire) {
                                    true
                                } else {
                                    (*req).started.store(true, Ordering::Release);
                                    false
                                }
                            };
                            (item, canceled)
                        };
                        // SAFETY: `item.req` remains live until `after_cb` runs on the loop thread.
                        // `item.sync` is an `Arc<Mutex<SharedLoopSync>>`, so posting and waking
                        // under its lock cannot race with `uv_loop_close` freeing `LoopInner`.
                        let status = unsafe {
                            let req = item.req as *mut NativeWorkReq;
                            if canceled {
                                -ECANCELED
                            } else {
                                (item.work_cb)(req.cast());
                                0
                            }
                        };
                        post_completion_shared(
                            &item.sync,
                            Completion {
                                req: item.req,
                                status,
                                after_cb: item.after_cb,
                            },
                        );
                    }
                });
        }
    });
}

/// # Safety
/// `loop_` must be an initialized `NativeLoop`; `req` must point to writable `NativeWorkReq`
/// storage that stays alive until `after_work_cb` finishes.
pub(crate) unsafe fn uv_queue_work(
    loop_: *mut c_void,
    req: *mut c_void,
    work_cb: WorkCb,
    after_cb: Option<AfterWorkCb>,
) -> i32 {
    if loop_.is_null() || req.is_null() {
        return -EINVAL;
    }
    ensure_workers_started();
    // SAFETY: Caller provides valid `NativeLoop` and writable `NativeWorkReq` storage.
    // Write each initialized field directly without reading `(*w).header.data` so callers
    // passing uninitialized `MaybeUninit<NativeWorkReq>` do not trigger UB while callers
    // who pre-set `req.data` keep their value intact.
    unsafe {
        let lp = loop_.cast::<NativeLoop>();
        let w = req.cast::<NativeWorkReq>();
        (&raw mut (*w).header.kind).write(7); // UV_WORK
        (&raw mut (*w).header.canceled).write(AtomicBool::new(false));
        (&raw mut (*w).loop_).write(lp);
        (&raw mut (*w).work_cb).write(Some(work_cb));
        (&raw mut (*w).after_cb).write(after_cb);
        (&raw mut (*w).started).write(AtomicBool::new(false));
        let sync = (*lp).shared_sync();
        (*lp).inc_active_reqs();
        let tp = pool();
        let mut q = tp
            .queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        q.push_back(WorkItem {
            req: req.addr(),
            sync,
            work_cb,
            after_cb,
        });
        tp.cv.notify_one();
    }
    0
}

/// # Safety
/// `req` must point to an initialized native request.
pub(crate) unsafe fn uv_cancel(req: *mut c_void) -> i32 {
    if req.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller supplies an initialized native request. Holding `pool().queue`
    // linearizes cancellation with worker dequeue in `ensure_workers_started`.
    unsafe {
        let hdr = &*req.cast::<NativeReqHeader>();
        if hdr.kind == 7 {
            let _guard = pool()
                .queue
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let w = &*req.cast::<NativeWorkReq>();
            if w.started.load(Ordering::Acquire) || hdr.canceled.load(Ordering::Acquire) {
                return -EBUSY;
            }
            hdr.canceled.store(true, Ordering::Release);
            return 0;
        }
        -EINVAL
    }
}
