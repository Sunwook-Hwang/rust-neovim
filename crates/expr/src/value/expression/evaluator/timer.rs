//! Timer lifetime and callback control; platform watcher storage stays opaque.
use super::retired::hosts;
use super::*;
use reovim_features::safe_facade::{DictRef, TypvalRef};

pub type TimerHost = u8;

/// `offsetof(TimeWatcher, events)`, `blockable`
const WATCHER_OFF_EVENTS: usize = 176;
const WATCHER_OFF_BLOCKABLE: usize = 184;

/// `#[repr(C)]` layout matching Neovim's `timer_T` (240 bytes).
/// Compile-time assertions below verify every field offset against the pinned ABI.
#[repr(C)]
struct TimerRecord {
    watcher: [u8; 192],
    id: i32,
    repeat: i32,
    refs: i32,
    errors: i32,
    timeout: i64,
    stopped: bool,
    paused: bool,
    _pad: [u8; 6],
    callback: Callback,
}

const _: () = {
    assert!(core::mem::size_of::<TimerRecord>() == 240);
    assert!(core::mem::offset_of!(TimerRecord, watcher) == 0);
    assert!(core::mem::offset_of!(TimerRecord, id) == 192);
    assert!(core::mem::offset_of!(TimerRecord, repeat) == 196);
    assert!(core::mem::offset_of!(TimerRecord, refs) == 200);
    assert!(core::mem::offset_of!(TimerRecord, errors) == 204);
    assert!(core::mem::offset_of!(TimerRecord, timeout) == 208);
    assert!(core::mem::offset_of!(TimerRecord, stopped) == 216);
    assert!(core::mem::offset_of!(TimerRecord, paused) == 217);
    assert!(core::mem::offset_of!(TimerRecord, callback) == 224);
};

/// Pure Safe Rust normalization for `timer_start(..., {'repeat': n})`: 0 means 1.
#[inline]
const fn normalize_repeat(raw: i32) -> i32 {
    if raw == 0 { 1 } else { raw }
}

/// Pure Safe Rust visibility check for `timer_info()`: live or still-referenced timers appear.
#[inline]
const fn timer_is_visible(stopped: bool, refs: i32) -> bool {
    !stopped || refs > 1
}

/// Pure Safe Rust repeat-count decrement on timer firing; returns `true` when the timer should stop.
#[inline]
fn tick_repeat_should_stop(repeat: &mut i32) -> bool {
    if *repeat >= 0 {
        *repeat -= 1;
        *repeat == 0
    } else {
        false
    }
}

impl TimerRecord {
    #[inline]
    const fn is_visible(&self) -> bool {
        timer_is_visible(self.stopped, self.refs)
    }

    #[inline]
    fn watcher_ptr(&mut self) -> *mut u8 {
        self.watcher.as_mut_ptr()
    }
}

fn timer_map() -> *mut crate::maps::Map {
    hosts::timers.get().cast()
}

unsafe fn timer_decref(t: *mut TimerRecord) {
    // SAFETY: `t` is a live `TimerRecord` on the editor main thread; freed when `refs` reaches 0.
    unsafe {
        (*t).refs -= 1;
        if (*t).refs == 0 {
            crate::allocation::xfree(t.cast());
        }
    }
}

/// # Safety
/// Host layouts and callbacks obey native main-thread timer lifetime contracts.
pub unsafe extern "C" fn reovim_timer_find(_host: *const TimerHost, number: i64) -> *mut u8 {
    // SAFETY: Global `timers` map is live on the editor main thread.
    unsafe {
        let key = number as u64;
        let empty = ptr::null_mut::<u8>();
        let slot = crate::maps::reovim_map_get(
            timer_map(),
            ptr::addr_of!(key).cast(),
            8,
            1,
            core::mem::size_of::<*mut u8>(),
            ptr::addr_of!(empty).cast(),
        );
        *slot.cast::<*mut u8>()
    }
}

/// # Safety
/// Host layouts and callbacks obey native main-thread timer lifetime contracts.
pub unsafe extern "C" fn reovim_timer_info(_host: *const TimerHost, ret: *mut Value, t: *mut u8) {
    // SAFETY: `ret` holds an initialized `LIST` and `t` is a live `TimerRecord*`.
    unsafe {
        let timer = &mut *t.cast::<TimerRecord>();
        let d = crate::value::reovim_tv_dict_alloc();
        crate::value::reovim_tv_list_append_dict((*ret).data.list, d);
        for (key, number) in [
            (c"id", i64::from(timer.id)),
            (c"time", timer.timeout),
            (c"paused", i64::from(timer.paused)),
            (c"repeat", i64::from(timer.repeat.max(-1))),
        ] {
            crate::value::reovim_tv_dict_add_nr(
                d,
                key.as_ptr().cast(),
                key.to_bytes().len(),
                number,
            );
        }
        let item = crate::value::reovim_tv_dict_item_alloc_len(c"callback".as_ptr().cast(), 8);
        if crate::value::reovim_tv_dict_add(d, item) == 0 {
            crate::allocation::xfree(item.cast());
            return;
        }
        crate::value::expression::reovim_callback_put(
            &raw mut timer.callback,
            ptr::addr_of_mut!((*item).value),
        );
    }
}

/// # Safety
/// Host layouts and callbacks obey native main-thread timer lifetime contracts.
pub unsafe extern "C" fn reovim_timer_info_all(host: *const TimerHost, ret: *mut Value) {
    // SAFETY: Global `timers` map is live and `ret` is writable on the editor main thread.
    unsafe {
        let map = timer_map();
        let count = (*map).set.hash.keys as usize;
        crate::value::reovim_tv_list_alloc_ret(ret, count as isize);
        let values = if count == 0 {
            &[]
        } else {
            core::slice::from_raw_parts((*map).values.cast::<*mut TimerRecord>(), count)
        };
        for &raw in values {
            if !raw.is_null() && (*raw).is_visible() {
                reovim_timer_info(host, ret, raw.cast());
            }
        }
    }
}

/// # Safety
/// Host layouts and callbacks obey native main-thread timer lifetime contracts.
pub unsafe extern "C" fn reovim_timer_stop(_host: *const TimerHost, t: *mut u8) {
    // SAFETY: `t` is a live `TimerRecord*` on the editor main thread.
    unsafe {
        let timer = &mut *t.cast::<TimerRecord>();
        if timer.stopped {
            return;
        }
        timer.stopped = true;
        let w = timer.watcher_ptr().cast::<c_void>();
        crate::event::watchers::entry_time_watcher_stop(w);
        crate::event::watchers::entry_time_watcher_close(w, Some(super::retired::timer_close_cb));
    }
}

/// # Safety
/// Host layouts and callbacks obey native main-thread timer lifetime contracts.
pub unsafe extern "C" fn reovim_timer_closed(
    _host: *const TimerHost,
    _watcher: *mut c_void,
    data: *mut c_void,
) {
    // SAFETY: `data` is the `TimerRecord*` associated with the closed watcher.
    unsafe {
        let t = data.cast::<TimerRecord>();
        let w = (*t).watcher_ptr();
        crate::event::multiqueue::entry_multiqueue_free(
            (*w.add(WATCHER_OFF_EVENTS).cast::<*mut c_void>()).cast(),
        );
        crate::value::expression::reovim_callback_free(&raw mut (*t).callback);
        let mut key = (*t).id as u64;
        let mut removed = core::mem::MaybeUninit::<*mut u8>::uninit();
        crate::maps::reovim_map_del(
            timer_map(),
            ptr::addr_of_mut!(key).cast(),
            8,
            1,
            core::mem::size_of::<*mut u8>(),
            removed.as_mut_ptr().cast(),
            ptr::null_mut(),
        );
        timer_decref(t);
    }
}

/// # Safety
/// Host layouts and callbacks obey native main-thread timer lifetime contracts.
pub unsafe extern "C" fn reovim_timer_start(
    _host: *const TimerHost,
    timeout: i64,
    repeat: i32,
    callback: *const Callback,
) -> u64 {
    // SAFETY: `callback` points to a valid initialized `Callback` on the editor main thread.
    unsafe {
        let t =
            crate::allocation::xmalloc(core::mem::size_of::<TimerRecord>()).cast::<TimerRecord>();
        (*t).refs = 1;
        (*t).stopped = false;
        (*t).paused = false;
        (*t).errors = 0;
        (*t).repeat = repeat;
        (*t).timeout = timeout;
        let id = hosts::next_timer_id();
        (*t).id = id;
        (*t).callback = *callback;
        let w = (*t).watcher_ptr();
        hosts::reovim_timer_initialize(w.cast(), t.cast());
        *w.add(WATCHER_OFF_EVENTS).cast::<*mut c_void>() = hosts::reovim_timer_new_queue();
        *w.add(WATCHER_OFF_BLOCKABLE).cast::<bool>() = true;
        crate::event::watchers::entry_time_watcher_start(
            w.cast(),
            hosts::reovim_timer_due_cb,
            timeout as u64,
            timeout as u64,
        );
        let key = id as u64;
        let raw = t.cast::<u8>();
        let slot = crate::maps::reovim_map_put_ref(
            timer_map(),
            ptr::addr_of!(key).cast(),
            8,
            1,
            core::mem::size_of::<*mut u8>(),
            ptr::addr_of!(raw).cast(),
            ptr::null_mut(),
            ptr::null_mut(),
        );
        *slot.cast::<*mut u8>() = raw;
        key
    }
}

/// # Safety
/// Host layouts and callbacks obey native main-thread timer lifetime contracts.
pub unsafe extern "C" fn reovim_timer_due(
    host: *const TimerHost,
    _watcher: *mut c_void,
    data: *mut c_void,
) {
    // SAFETY: `data` is the `TimerRecord*` firing on the editor main thread.
    unsafe {
        let t = data.cast::<TimerRecord>();
        let saved = *hosts::did_emsg_ptr();
        let before = hosts::called_emsg();
        let pressed = hosts::get_pressedreturn();
        if (*t).stopped || (*t).paused {
            return;
        }
        (*t).refs += 1;
        if tick_repeat_should_stop(&mut (*t).repeat) {
            reovim_timer_stop(host, t.cast());
        }
        let mut argv = [Value {
            kind: UNKNOWN,
            lock: 0,
            data: Payload { number: 0 },
        }; 2];
        argv[0].kind = NUMBER;
        argv[0].data.number = i64::from((*t).id);
        let mut ret = Value {
            kind: UNKNOWN,
            lock: 0,
            data: Payload { number: 0 },
        };
        reovim_callback_call(&raw mut (*t).callback, 1, argv.as_mut_ptr(), &mut ret);
        if hosts::called_emsg() > before && *hosts::did_emsg_ptr() != 0 {
            (*t).errors += 1;
            if *crate::startup::globals_retired::did_throw
                .get()
                .cast_const()
                .cast::<bool>()
            {
                crate::upcalls_features::reovim_upcall_feat_ex_discard_current_exception();
            }
        }
        *hosts::did_emsg_ptr() = saved;
        hosts::set_pressedreturn(pressed);
        if (*t).errors >= 3 {
            reovim_timer_stop(host, t.cast());
        }
        crate::value::typval_retired::entry_tv_clear(&mut ret);
        if !(*t).stopped && (*t).timeout == 0 {
            crate::event::watchers::entry_time_watcher_start(
                (*t).watcher_ptr().cast(),
                hosts::reovim_timer_due_cb,
                0,
                0,
            );
        }
        timer_decref(t);
    }
}

/// # Safety
/// Host layouts and callbacks obey native main-thread timer lifetime contracts.
pub unsafe extern "C" fn reovim_timer_stop_all(host: *const TimerHost) {
    // SAFETY: Global `timers` map is live on the editor main thread.
    unsafe {
        let map = timer_map();
        let count = (*map).set.hash.keys as usize;
        let values = if count == 0 {
            &[]
        } else {
            core::slice::from_raw_parts((*map).values.cast::<*mut u8>(), count)
        };
        for &raw in values {
            reovim_timer_stop(host, raw);
        }
    }
}

/// # Safety
/// Host layouts and callbacks obey native main-thread timer lifetime contracts.
pub unsafe extern "C" fn reovim_timer_teardown(host: *const TimerHost) {
    // SAFETY: Stops all active timers during shutdown on the editor main thread.
    unsafe { reovim_timer_stop_all(host) }
}

/// # Safety
/// Host layouts and callbacks obey native main-thread timer lifetime contracts.
pub unsafe extern "C" fn reovim_f_timer_info(
    host: *const TimerHost,
    args: *mut Value,
    ret: *mut Value,
) {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the editor thread.
    unsafe {
        if (*args).kind == UNKNOWN {
            reovim_timer_info_all(host, ret);
            return;
        }
        crate::value::reovim_tv_list_alloc_ret(ret, -1);
        if crate::value::expression::reovim_tv_check_for_number_arg(args, 0) == 0 {
            return;
        }
        let id = TypvalRef::from_ref(&*args).get_number_or_minus_one();
        let raw = reovim_timer_find(host, id).cast::<TimerRecord>();
        if !raw.is_null() && (*raw).is_visible() {
            reovim_timer_info(host, ret, raw.cast());
        }
    }
}

/// # Safety
/// Host layouts and callbacks obey native main-thread timer lifetime contracts.
pub unsafe extern "C" fn reovim_f_timer_pause(
    host: *const TimerHost,
    args: *mut Value,
    _ret: *mut Value,
) {
    // SAFETY: Caller supplies valid Vimscript `args` (2 slots) on the editor thread.
    unsafe {
        if (*args).kind != NUMBER {
            (crate::value::typval_retired::reovim_value_message)(
                c"E39: Number expected".as_ptr().cast(),
            );
            return;
        }
        let paused = TypvalRef::from_ref(&*args.add(1)).get_number_or_minus_one() != 0;
        let id = TypvalRef::from_ref(&*args).get_number_or_minus_one();
        let raw = reovim_timer_find(host, id).cast::<TimerRecord>();
        if !raw.is_null() {
            let timer = &mut *raw;
            let old = timer.paused;
            if !old && paused {
                crate::event::watchers::entry_time_watcher_stop(timer.watcher_ptr().cast());
            } else if old && !paused {
                let timeout = timer.timeout as u64;
                crate::event::watchers::entry_time_watcher_start(
                    timer.watcher_ptr().cast(),
                    hosts::reovim_timer_due_cb,
                    timeout,
                    timeout,
                );
            }
            timer.paused = paused;
        }
    }
}

/// # Safety
/// Host layouts and callbacks obey native main-thread timer lifetime contracts.
pub unsafe extern "C" fn reovim_f_timer_start(
    host: *const TimerHost,
    args: *mut Value,
    ret: *mut Value,
) {
    // SAFETY: Caller supplies valid Vimscript `args` (3 slots) and `ret` on the editor thread.
    unsafe {
        let mut repeat = 1;
        (*ret).data.number = -1;
        if crate::value::expression::evaluator::eval_host::secure() {
            return;
        }
        if (*args.add(2)).kind != UNKNOWN {
            if crate::value::expression::reovim_tv_check_for_nonnull_dict_arg(args, 2) == 0 {
                return;
            }
            if let Some(dref) = DictRef::from_ptr((*args.add(2)).data.dict)
                && let Some(val) = dref.find("repeat")
            {
                repeat = normalize_repeat(val.get_number_or_minus_one() as i32);
            }
        }
        let mut cb = core::mem::MaybeUninit::<Callback>::uninit();
        if !reovim_callback_from_typval(cb.as_mut_ptr(), args.add(1)) {
            return;
        }
        let timeout = TypvalRef::from_ref(&*args).get_number_or_minus_one();
        (*ret).data.number = reovim_timer_start(host, timeout, repeat, cb.as_ptr()) as i64;
    }
}

/// # Safety
/// Host layouts and callbacks obey native main-thread timer lifetime contracts.
pub unsafe extern "C" fn reovim_f_timer_stop(
    host: *const TimerHost,
    args: *mut Value,
    _ret: *mut Value,
) {
    // SAFETY: Caller supplies valid Vimscript `args` on the editor thread.
    unsafe {
        if crate::value::expression::reovim_tv_check_for_number_arg(args, 0) == 0 {
            return;
        }
        let id = TypvalRef::from_ref(&*args).get_number_or_minus_one();
        let t = reovim_timer_find(host, id);
        if !t.is_null() {
            reovim_timer_stop(host, t);
        }
    }
}

/// # Safety
/// Host layouts and callbacks obey native main-thread timer lifetime contracts.
pub unsafe extern "C" fn reovim_f_timer_stopall(
    host: *const TimerHost,
    _args: *mut Value,
    _ret: *mut Value,
) {
    // SAFETY: Stops all active timers on the editor thread.
    unsafe { reovim_timer_stop_all(host) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_repeat_maps_zero_to_one_and_preserves_other_values() {
        assert_eq!(normalize_repeat(0), 1);
        assert_eq!(normalize_repeat(1), 1);
        assert_eq!(normalize_repeat(5), 5);
        assert_eq!(normalize_repeat(-1), -1);
    }

    #[test]
    fn timer_visibility_and_repeat_tick_follow_neovim_rules() {
        assert!(timer_is_visible(false, 1));
        assert!(timer_is_visible(true, 2));
        assert!(!timer_is_visible(true, 1));

        let mut infinite = -1;
        assert!(!tick_repeat_should_stop(&mut infinite));
        assert_eq!(infinite, -1);

        let mut once = 1;
        assert!(tick_repeat_should_stop(&mut once));
        assert_eq!(once, 0);

        let mut twice = 2;
        assert!(!tick_repeat_should_stop(&mut twice));
        assert_eq!(twice, 1);
        assert!(tick_repeat_should_stop(&mut twice));
        assert_eq!(twice, 0);
    }
}
