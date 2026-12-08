//! Timer lifetime and callback control; platform watcher storage stays opaque.
use super::retired::hosts;
use super::*;
use crate::value::expression::safe_tv;
use reovim_features::safe_facade::{TypvalKind, TypvalMut, TypvalRef};

pub type TimerHost = u8;

/// `offsetof(TimeWatcher, events)`, `blockable`
const WATCHER_OFF_EVENTS: usize = 176;
const WATCHER_OFF_BLOCKABLE: usize = 184;

/// `#[repr(C)]` layout matching Neovim's `timer_T` (240 bytes).
/// Compile-time assertions below verify every field offset against the pinned ABI.
#[repr(C)]
pub(crate) struct TimerRecord {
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
    hosts::timers_ptr().cast()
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

fn find_timer<'a>(number: i64) -> Option<&'a mut TimerRecord> {
    let key = number as u64;
    let empty = ptr::null_mut::<u8>();
    // SAFETY: Global `timers` map is live on the editor main thread and stores valid `TimerRecord*` entries.
    unsafe {
        let slot = crate::maps::reovim_map_get(
            timer_map(),
            ptr::addr_of!(key).cast(),
            8,
            1,
            core::mem::size_of::<*mut u8>(),
            ptr::addr_of!(empty).cast(),
        );
        let raw = *slot.cast::<*mut u8>();
        raw.cast::<TimerRecord>().as_mut()
    }
}

fn for_each_timer(mut visit: impl FnMut(&mut TimerRecord)) {
    let map = timer_map();
    // SAFETY: Global `timers` map is live on the editor main thread and holds `keys` timer slots.
    unsafe {
        let count = (*map).set.hash.keys as usize;
        let values = if count == 0 {
            &[]
        } else {
            core::slice::from_raw_parts((*map).values.cast::<*mut TimerRecord>(), count)
        };
        for &raw in values {
            if let Some(timer) = raw.as_mut() {
                visit(timer);
            }
        }
    }
}

pub fn reovim_timer_find(number: i64) -> *mut u8 {
    find_timer(number).map_or(ptr::null_mut(), |t| ptr::from_mut(t).cast())
}

pub(crate) fn reovim_timer_info(ret: &mut Value, timer: &mut TimerRecord) {
    let Some(list_ptr) = TypvalRef::from_ref(ret).as_list_ptr() else {
        return;
    };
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
    // SAFETY: `list_ptr` is a live `List`, `d_ptr` is a live `Dict`, and `timer` is live on the editor main thread.
    unsafe {
        if let Some(mut list) = ListMut::from_raw(list_ptr) {
            list.append_dict(d);
        }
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
    if ValueMut::from_value(ret).alloc_list(-1).is_none() {
        return;
    }
    for_each_timer(|timer| {
        if timer.is_visible() {
            reovim_timer_info(ret, timer);
        }
    });
}

pub(crate) fn reovim_timer_stop(timer: &mut TimerRecord) {
    if timer.stopped {
        return;
    }
    timer.stopped = true;
    let w = timer.watcher_ptr().cast::<c_void>();
    // SAFETY: `timer.watcher` is a live `TimeWatcher` on the editor main thread.
    unsafe {
        crate::event::watchers::entry_time_watcher_stop(w);
        crate::event::watchers::entry_time_watcher_close(w, Some(super::retired::timer_close_cb));
    }
}

pub(crate) unsafe fn reovim_timer_closed(_watcher: *mut c_void, data: *mut c_void) {
    // SAFETY: `data` is the `TimerRecord*` associated with the closed watcher.
    unsafe {
        let t = data.cast::<TimerRecord>();
        let w = (*t).watcher_ptr();
        crate::event::multiqueue::entry_multiqueue_free(
            (*w.add(WATCHER_OFF_EVENTS).cast::<*mut c_void>()).cast(),
        );
        crate::value::expression::reovim_callback_free(&raw mut (*t).callback);
        let mut key = (*t).id as u64;
        let mut removed: *mut u8 = ptr::null_mut();
        crate::maps::reovim_map_del(
            timer_map(),
            ptr::addr_of_mut!(key).cast(),
            8,
            1,
            core::mem::size_of::<*mut u8>(),
            ptr::addr_of_mut!(removed).cast(),
            ptr::null_mut(),
        );
        timer_decref(t);
    }
}

pub(crate) fn reovim_timer_start(timeout: i64, repeat: i32, callback: &Callback) -> u64 {
    let id = hosts::next_timer_id();
    let queue = hosts::reovim_timer_new_queue();
    // SAFETY: Global `timers` map and watcher subsystem are live on the editor main thread.
    unsafe {
        let t =
            crate::allocation::xmalloc(core::mem::size_of::<TimerRecord>()).cast::<TimerRecord>();
        (*t).refs = 1;
        (*t).stopped = false;
        (*t).paused = false;
        (*t).errors = 0;
        (*t).repeat = repeat;
        (*t).timeout = timeout;
        (*t).id = id;
        (*t).callback = *callback;
        let w = (*t).watcher_ptr();
        hosts::reovim_timer_initialize(w.cast(), t.cast());
        *w.add(WATCHER_OFF_EVENTS).cast::<*mut c_void>() = queue;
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

pub(crate) unsafe fn reovim_timer_due(_watcher: *mut c_void, data: *mut c_void) {
    let mut argv = [Value {
        kind: UNKNOWN,
        lock: 0,
        data: Payload { number: 0 },
    }; 2];
    let mut ret = Value {
        kind: UNKNOWN,
        lock: 0,
        data: Payload { number: 0 },
    };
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
                (*t).watcher_ptr().cast(),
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
    if ValueMut::from_value(ret).alloc_list(-1).is_none() {
        return;
    }
    if !safe_tv::check_number_arg(args, 0) {
        return;
    }
    let id = TypvalRef::from_ref(&args[0]).get_number_or_minus_one();
    if let Some(timer) = find_timer(id)
        && timer.is_visible()
    {
        reovim_timer_info(ret, timer);
    }
}

pub(crate) fn reovim_f_timer_pause(args: &mut [Value], _ret: &mut Value) {
    if TypvalRef::from_ref(&args[0]).kind() != TypvalKind::Number {
        safe_tv::emit_error(c"E39: Number expected");
        return;
    }
    let paused = TypvalRef::from_ref(&args[1]).get_number_or_minus_one() != 0;
    let id = TypvalRef::from_ref(&args[0]).get_number_or_minus_one();
    let Some(timer) = find_timer(id) else {
        return;
    };
    let old = timer.paused;
    if old != paused {
        let timeout = timer.timeout as u64;
        let watcher = timer.watcher_ptr().cast();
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
    // SAFETY: Queries main-thread sandbox state.
    if unsafe { crate::value::expression::evaluator::eval_host::secure() } {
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
    let mut cb = empty_callback();
    // SAFETY: `cb` is stack-allocated and `args[1]` is a live `Value` on the editor main thread.
    if !unsafe { reovim_callback_from_typval(&mut cb, &args[1]) } {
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
