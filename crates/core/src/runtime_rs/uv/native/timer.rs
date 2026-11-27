//! Native `uv_timer_t` handle (`uv_timer_{init,start,stop,again,set_repeat,get_repeat,get_due_in}`).

use core::ffi::c_void;

use super::handle::NativeHandleHeader;
use super::loop_core::NativeLoop;

const EINVAL: i32 = 22;
const UV_TIMER: i32 = 13;

pub(crate) type TimerCb = unsafe extern "C" fn(*mut c_void);

#[repr(C)]
pub(crate) struct NativeTimer {
    pub(crate) header: NativeHandleHeader,
    pub(crate) cb: Option<TimerCb>,
    pub(crate) expiry_ms: u64,
    pub(crate) repeat_ms: u64,
    pub(crate) start_id: u64,
    pub(crate) generation: u64,
}

const _: () = assert!(core::mem::size_of::<NativeTimer>() <= 152);

/// # Safety
/// `loop_` must be an initialized `NativeLoop`; `handle` must point to writable `NativeTimer`.
pub(crate) unsafe fn uv_timer_init(loop_: *mut c_void, handle: *mut c_void) -> i32 {
    if loop_.is_null() || handle.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller provides valid `NativeLoop` and `NativeTimer` storage.
    unsafe {
        let t = handle.cast::<NativeTimer>();
        NativeHandleHeader::init(&raw mut (*t).header, loop_.cast::<NativeLoop>(), UV_TIMER);
        (*t).cb = None;
        (*t).expiry_ms = 0;
        (*t).repeat_ms = 0;
        (*t).start_id = 0;
        (*t).generation = 0;
    }
    0
}

/// # Safety
/// `handle` must point to an initialized `NativeTimer`.
pub(crate) unsafe fn uv_timer_start(
    handle: *mut c_void,
    cb: TimerCb,
    timeout: u64,
    repeat: u64,
) -> i32 {
    if handle.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller supplies an initialized `NativeTimer`.
    unsafe {
        let t = &mut *handle.cast::<NativeTimer>();
        if t.header.is_closing() {
            return -EINVAL;
        }
        let lp = &mut *t.header.loop_;
        let was_active = t.header.is_active();
        t.cb = Some(cb);
        t.repeat_ms = repeat;
        t.expiry_ms = lp.now_ms().saturating_add(timeout);
        t.generation = t.generation.wrapping_add(1);
        t.start_id = lp.next_timer_id();
        t.header.set_active(true);
        if was_active {
            lp.note_stale_timer();
        }
        lp.push_timer(t.expiry_ms, t.start_id, t.generation, handle);
    }
    0
}

/// # Safety
/// `handle` must point to an initialized `NativeTimer`.
pub(crate) unsafe fn uv_timer_stop(handle: *mut c_void) -> i32 {
    if handle.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller supplies an initialized `NativeTimer`.
    unsafe {
        let t = &mut *handle.cast::<NativeTimer>();
        if !t.header.is_active() {
            return 0;
        }
        t.generation = t.generation.wrapping_add(1);
        t.header.set_active(false);
        if !t.header.loop_.is_null() {
            (*t.header.loop_).note_stale_timer();
        }
    }
    0
}

/// # Safety
/// `handle` must point to an initialized `NativeTimer`.
pub(crate) unsafe fn uv_timer_again(handle: *mut c_void) -> i32 {
    if handle.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller supplies an initialized `NativeTimer`.
    unsafe {
        let t = &mut *handle.cast::<NativeTimer>();
        if t.header.is_closing() {
            return -EINVAL;
        }
        let Some(cb) = t.cb else {
            return -EINVAL;
        };
        if t.repeat_ms > 0 {
            let rc = uv_timer_stop(handle);
            if rc != 0 {
                return rc;
            }
            return uv_timer_start(handle, cb, t.repeat_ms, t.repeat_ms);
        }
    }
    0
}

/// # Safety
/// `handle` must point to an initialized `NativeTimer`.
pub(crate) unsafe fn uv_timer_set_repeat(handle: *mut c_void, repeat: u64) {
    if handle.is_null() {
        return;
    }
    // SAFETY: Caller supplies an initialized `NativeTimer`.
    unsafe {
        (*handle.cast::<NativeTimer>()).repeat_ms = repeat;
    }
}

/// # Safety
/// `handle` must point to an initialized `NativeTimer`.
pub(crate) unsafe fn uv_timer_get_repeat(handle: *const c_void) -> u64 {
    if handle.is_null() {
        return 0;
    }
    // SAFETY: Caller supplies an initialized `NativeTimer`.
    unsafe { (*handle.cast::<NativeTimer>()).repeat_ms }
}

/// # Safety
/// `handle` must point to an initialized `NativeTimer`.
pub(crate) unsafe fn uv_timer_get_due_in(handle: *const c_void) -> u64 {
    if handle.is_null() {
        return 0;
    }
    // SAFETY: Caller supplies an initialized `NativeTimer`.
    unsafe {
        let t = &*handle.cast::<NativeTimer>();
        if !t.header.is_active() || t.header.loop_.is_null() {
            return 0;
        }
        let now = (*t.header.loop_).now_ms();
        t.expiry_ms.saturating_sub(now)
    }
}
