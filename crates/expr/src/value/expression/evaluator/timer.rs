//! Timer lifetime and callback control; platform watcher storage stays opaque.
use super::retired::hosts;
use super::*;
use crate::value::expression::safe_tv;
use core::ptr::NonNull;
use reovim_features::safe_facade::{TypvalKind, TypvalMut, TypvalRef};
use std::cell::RefCell;
use std::collections::BTreeMap;

pub type TimerHost = u8;

/// `#[repr(C)]` storage matching Neovim's `TimeWatcher` (192 bytes) with typed
/// `events` (offset 176) and `blockable` (offset 184) fields.
#[repr(C)]
struct TimeWatcherStorage {
    _opaque: [u64; 22],
    events: *mut c_void,
    blockable: bool,
    _pad: [u8; 7],
}

const _: () = {
    assert!(core::mem::size_of::<TimeWatcherStorage>() == 192);
    assert!(core::mem::offset_of!(TimeWatcherStorage, events) == 176);
    assert!(core::mem::offset_of!(TimeWatcherStorage, blockable) == 184);
};

impl TimeWatcherStorage {
    #[inline]
    const fn zeroed() -> Self {
        Self {
            _opaque: [0; 22],
            events: ptr::null_mut(),
            blockable: false,
            _pad: [0; 7],
        }
    }
}

/// `#[repr(C)]` layout matching Neovim's `timer_T` (240 bytes).
/// Compile-time assertions below verify every field offset against the pinned ABI.
#[repr(C)]
pub(crate) struct TimerRecord {
    watcher: TimeWatcherStorage,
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

thread_local! {
    static TIMERS: RefCell<BTreeMap<i64, NonNull<TimerRecord>>> =
        const { RefCell::new(BTreeMap::new()) };
}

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
    fn watcher_ptr(&mut self) -> *mut c_void {
        ptr::from_mut(&mut self.watcher).cast()
    }
}

unsafe fn timer_decref(t: *mut TimerRecord) {
    // SAFETY: `t` is a live `Box::into_raw`-allocated `TimerRecord` on the editor main thread; freed when `refs` reaches 0.
    unsafe {
        (*t).refs -= 1;
        if (*t).refs == 0 {
            drop(Box::from_raw(t));
        }
    }
}

fn find_timer<'a>(number: i64) -> Option<&'a mut TimerRecord> {
    let ptr = TIMERS.with(|timers| timers.borrow().get(&number).copied())?;
    // SAFETY: Every `TimerRecord` in `TIMERS` is live on the editor main thread.
    unsafe { ptr.as_ptr().as_mut() }
}

fn for_each_timer(mut visit: impl FnMut(&mut TimerRecord)) {
    let ids: Vec<i64> = TIMERS.with(|timers| timers.borrow().keys().copied().collect());
    for id in ids {
        if let Some(timer) = find_timer(id) {
            visit(timer);
        }
    }
}

pub(super) fn for_each_timer_callback(mut visit: impl FnMut(&mut Callback)) {
    for_each_timer(|timer| visit(&mut timer.callback));
}

pub fn reovim_timer_find(number: i64) -> *mut u8 {
    TIMERS.with(|timers| {
        timers
            .borrow()
            .get(&number)
            .map_or(ptr::null_mut(), |ptr| ptr.as_ptr().cast())
    })
}

pub(crate) fn reovim_timer_info(list: &mut ListMut<'_>, timer: &mut TimerRecord) {
    let Some(mut d) = DictMut::alloc() else {
        return;
    };
    for (key, number) in [
        (b"id".as_slice(), i64::from(timer.id)),
        (b"time".as_slice(), timer.timeout),
        (b"paused".as_slice(), i64::from(timer.paused)),
        (b"repeat".as_slice(), i64::from(timer.repeat.max(-1))),
    ] {
        d.add_number(key, number);
    }
    let d_ptr = d.as_ptr();
    list.append_dict(d);
    // SAFETY: `d_ptr` is a live `Dict` and `timer.callback` is a live `Callback` on the editor main thread.
    unsafe {
        let item = crate::value::reovim_tv_dict_item_alloc_len(c"callback".as_ptr().cast(), 8);
        if crate::value::reovim_tv_dict_add(d_ptr, item) == 0 {
            crate::allocation::xfree(item.cast());
            return;
        }
        crate::value::expression::reovim_callback_put(
            &raw mut timer.callback,
            ptr::addr_of_mut!((*item).value),
        );
    }
}

pub(crate) fn reovim_timer_info_all(ret: &mut Value) {
    let mut ret_val = ValueMut::from_value(ret);
    let Some(mut list) = ret_val.alloc_list(-1) else {
        return;
    };
    for_each_timer(|timer| {
        if timer.is_visible() {
            reovim_timer_info(&mut list, timer);
        }
    });
}

pub(crate) fn reovim_timer_stop(timer: &mut TimerRecord) {
    if timer.stopped {
        return;
    }
    timer.stopped = true;
    let w = timer.watcher_ptr();
    // SAFETY: `timer.watcher` is a live `TimeWatcher` on the editor main thread.
    unsafe {
        crate::event::watchers::entry_time_watcher_stop(w);
        crate::event::watchers::entry_time_watcher_close(w, Some(super::retired::timer_close_cb));
    }
}

pub(crate) unsafe fn reovim_timer_closed(_watcher: *mut c_void, data: *mut c_void) {
    if data.is_null() {
        return;
    }
    let t = data.cast::<TimerRecord>();
    // SAFETY: `data` is the live `TimerRecord*` associated with the closed watcher.
    unsafe {
        crate::event::multiqueue::entry_multiqueue_free((*t).watcher.events.cast());
        crate::value::expression::reovim_callback_free(&raw mut (*t).callback);
        let id = i64::from((*t).id);
        TIMERS.with(|timers| {
            timers.borrow_mut().remove(&id);
        });
        timer_decref(t);
    }
}

pub(crate) fn reovim_timer_start(timeout: i64, repeat: i32, callback: &Callback) -> u64 {
    let id = hosts::next_timer_id();
    let queue = hosts::reovim_timer_new_queue();
    let t = Box::into_raw(Box::new(TimerRecord {
        watcher: TimeWatcherStorage::zeroed(),
        id,
        repeat,
        refs: 1,
        errors: 0,
        timeout,
        stopped: false,
        paused: false,
        _pad: [0; 6],
        callback: *callback,
    }));
    // SAFETY: `t` is a newly allocated live `TimerRecord` on the editor main thread;
    // `reovim_timer_initialize` initializes `watcher` before starting it.
    unsafe {
        let w = (*t).watcher_ptr();
        hosts::reovim_timer_initialize(w, t.cast());
        (*t).watcher.events = queue;
        (*t).watcher.blockable = true;
        crate::event::watchers::entry_time_watcher_start(
            w,
            hosts::reovim_timer_due_cb,
            timeout as u64,
            timeout as u64,
        );
    }
    if let Some(nn) = NonNull::new(t) {
        TIMERS.with(|timers| {
            timers.borrow_mut().insert(i64::from(id), nn);
        });
    }
    id as u64
}

pub(crate) unsafe fn reovim_timer_due(_watcher: *mut c_void, data: *mut c_void) {
    if data.is_null() {
        return;
    }
    let mut argv = [Value::unknown(); 2];
    let mut ret = Value::unknown();
    let t = data.cast::<TimerRecord>();
    // SAFETY: `data` is the live `TimerRecord*` firing on the editor main thread.
    unsafe {
        if (*t).stopped || (*t).paused {
            return;
        }
        let saved = *hosts::did_emsg_ptr();
        let before = hosts::called_emsg();
        let pressed = hosts::get_pressedreturn();
        (*t).refs += 1;
        if tick_repeat_should_stop(&mut (*t).repeat) {
            reovim_timer_stop(&mut *t);
        }
        ValueMut::from_value(&mut argv[0]).set_number(i64::from((*t).id));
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
            reovim_timer_stop(&mut *t);
        }
        TypvalMut::from_mut(&mut ret).clear();
        if !(*t).stopped && (*t).timeout == 0 {
            crate::event::watchers::entry_time_watcher_start(
                (*t).watcher_ptr(),
                hosts::reovim_timer_due_cb,
                0,
                0,
            );
        }
        timer_decref(t);
    }
}

pub fn reovim_timer_stop_all() {
    for_each_timer(reovim_timer_stop);
}

pub(crate) fn reovim_timer_teardown() {
    reovim_timer_stop_all();
}

pub(crate) fn reovim_f_timer_info(args: &mut [Value], ret: &mut Value) {
    if args.is_empty() {
        reovim_timer_info_all(ret);
        return;
    }
    let mut ret_val = ValueMut::from_value(ret);
    let Some(mut list) = ret_val.alloc_list(-1) else {
        return;
    };
    if !safe_tv::check_number_arg(args, 0) {
        return;
    }
    let id = TypvalRef::from_ref(&args[0]).get_number_or_minus_one();
    if let Some(timer) = find_timer(id)
        && timer.is_visible()
    {
        reovim_timer_info(&mut list, timer);
    }
}

pub(crate) fn reovim_f_timer_pause(args: &mut [Value], _ret: &mut Value) {
    let (Some(arg0), Some(arg1)) = (args.first(), args.get(1)) else {
        return;
    };
    if TypvalRef::from_ref(arg0).kind() != TypvalKind::Number {
        safe_tv::emit_error(c"E39: Number expected");
        return;
    }
    let paused = TypvalRef::from_ref(arg1).get_number_or_minus_one() != 0;
    let id = TypvalRef::from_ref(arg0).get_number_or_minus_one();
    let Some(timer) = find_timer(id) else {
        return;
    };
    let old = timer.paused;
    if old != paused {
        let timeout = timer.timeout as u64;
        let watcher = timer.watcher_ptr();
        // SAFETY: `timer.watcher` is a live `TimeWatcher` on the editor main thread.
        unsafe {
            if paused {
                crate::event::watchers::entry_time_watcher_stop(watcher);
            } else {
                crate::event::watchers::entry_time_watcher_start(
                    watcher,
                    hosts::reovim_timer_due_cb,
                    timeout,
                    timeout,
                );
            }
        }
        timer.paused = paused;
    }
}

pub(crate) fn reovim_f_timer_start(args: &mut [Value], ret: &mut Value) {
    let mut repeat = 1;
    safe_tv::set_number(ret, -1);
    if safe_tv::is_secure() {
        return;
    }
    if args.len() > 2 {
        let Some(dict) = EvalArgs::from_slice(args).check_dict(2) else {
            return;
        };
        if let Some(val) = dict.find_value(b"repeat") {
            repeat = normalize_repeat(val.number_strict() as i32);
        }
    }
    let Some(cb_arg) = args.get(1) else {
        return;
    };
    let mut cb = empty_callback();
    // SAFETY: `cb` is stack-allocated and `cb_arg` is a live `Value` on the editor main thread.
    if !unsafe { reovim_callback_from_typval(&mut cb, cb_arg) } {
        return;
    }
    let timeout = TypvalRef::from_ref(&args[0]).get_number_or_minus_one();
    safe_tv::set_number(ret, reovim_timer_start(timeout, repeat, &cb) as i64);
}

pub(crate) fn reovim_f_timer_stop(args: &mut [Value], _ret: &mut Value) {
    if !safe_tv::check_number_arg(args, 0) {
        return;
    }
    let id = TypvalRef::from_ref(&args[0]).get_number_or_minus_one();
    if let Some(timer) = find_timer(id) {
        reovim_timer_stop(timer);
    }
}

pub(crate) fn reovim_f_timer_stopall(_args: *mut Value, _ret: *mut Value) {
    reovim_timer_stop_all();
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
