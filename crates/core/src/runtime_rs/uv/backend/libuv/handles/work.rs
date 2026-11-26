use super::ffi;
use super::{
    Request, callback_boundary, can_dispatch, drop_panic_payload, fast_callback_boundary, status,
    with_loop,
};
use crate::runtime_rs::uv::error::{UvError, UvResult};
use core::ffi::c_void;
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Mutex,
};

const UV_WORK: i32 = 7;
const UV_UNKNOWN: UvError = UvError(-4094);

struct Worker<T> {
    task: Option<Box<dyn FnOnce() -> T + Send>>,
    result: Option<UvResult<T>>,
}

struct Work<T> {
    worker: Mutex<Worker<T>>,
    after: Box<dyn FnOnce(UvResult<T>)>,
}

unsafe extern "C" fn run_work<T: Send + 'static>(request: *mut c_void) {
    callback_boundary(|| {
        // SAFETY: the request is still live. The worker accesses only the Send fields behind
        // this mutex. The completion closure remains confined to the main thread and its box
        // can only be taken after libuv returns from this worker.
        let worker = unsafe {
            let context = ffi::uv_req_get_data(request).cast::<Request<Work<T>>>();
            &(*context).data.worker
        };
        let mut worker = worker.lock().unwrap_or_else(|error| error.into_inner());
        let Some(task) = worker.task.take() else {
            return;
        };
        worker.result = Some(match catch_unwind(AssertUnwindSafe(task)) {
            Ok(result) => Ok(result),
            Err(payload) => {
                drop_panic_payload(payload);
                Err(UV_UNKNOWN)
            }
        });
    });
}

unsafe extern "C" fn work_complete<T: Send + 'static>(request: *mut c_void, code: i32) {
    fast_callback_boundary(|| {
        // SAFETY: after-work runs on the main thread once, after the worker has returned.
        let request = unsafe { Request::<Work<T>>::take(request) };
        if can_dispatch() {
            let Work { worker, after } = request.data;
            let worker = worker
                .into_inner()
                .unwrap_or_else(|error| error.into_inner());
            let result = status(code).and_then(|()| worker.result.unwrap_or(Err(UV_UNKNOWN)));
            after(result);
        }
    });
}

pub(crate) fn queue_work<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
    after: impl FnOnce(UvResult<T>) + 'static,
) -> UvResult<()> {
    with_loop(|loop_| {
        let work = Work {
            worker: Mutex::new(Worker {
                task: Some(Box::new(work)),
                result: None,
            }),
            after: Box::new(after),
        };
        Request::submit(UV_WORK, work, |request| {
            // SAFETY: both callbacks match this live allocation. The worker only uses Send
            // data and libuv invokes completion on the originating loop thread.
            unsafe { ffi::uv_queue_work(loop_, request, run_work::<T>, work_complete::<T>) }
        })
    })
}
