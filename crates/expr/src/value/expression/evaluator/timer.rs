//! Timer lifetime and callback control; platform watcher storage stays opaque.
use super::retired::hosts;
use super::*;
use crate::value::expression::{ExpressionFrame, safe_tv};
use core::cell::{Cell, UnsafeCell};
use reovim_features::safe_facade::{TypvalKind, TypvalMut, TypvalRef};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

pub type TimerHost = u8;

/// `offsetof(TimeWatcher, events)`, `blockable`
const WATCHER_OFF_EVENTS: usize = 176;
const WATCHER_OFF_BLOCKABLE: usize = 184;

/// `#[repr(C)]` storage matching Neovim's `TimeWatcher` (192 bytes).
#[repr(C)]
struct TimeWatcherStorage {
    _opaque: [u64; 22],
    events: *mut c_void,
    blockable: bool,
    _tail: [u8; 7],
}

/// `#[repr(C)]` layout matching Neovim's `timer_T` (240 bytes).
/// Compile-time assertions below verify every field offset against the pinned ABI.
#[repr(C)]
pub(crate) struct TimerRecord {
    watcher: UnsafeCell<TimeWatcherStorage>,
    id: i32,
    repeat: Cell<i32>,
    refs: Cell<i32>,
    errors: Cell<i32>,
    timeout: i64,
    stopped: Cell<bool>,
    paused: Cell<bool>,
    _pad: [u8; 6],
    callback: Cell<Callback>,
}

const _: () = {
    assert!(core::mem::size_of::<TimeWatcherStorage>() == 192);
    assert!(core::mem::offset_of!(TimeWatcherStorage, events) == WATCHER_OFF_EVENTS);
    assert!(core::mem::offset_of!(TimeWatcherStorage, blockable) == WATCHER_OFF_BLOCKABLE);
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
    static TIMERS: RefCell<BTreeMap<u64, Rc<TimerRecord>>> = const { RefCell::new(BTreeMap::new()) };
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
    fn new(id: i32, timeout: i64, repeat: i32, callback: Callback) -> Self {
        Self {
            watcher: UnsafeCell::new(TimeWatcherStorage {
                _opaque: [0; 22],
                events: ptr::null_mut(),
                blockable: false,
                _tail: [0; 7],
            }),
            id,
            repeat: Cell::new(repeat),
            refs: Cell::new(1),
            errors: Cell::new(0),
            timeout,
            stopped: Cell::new(false),
            paused: Cell::new(false),
            _pad: [0; 6],
            callback: Cell::new(callback),
        }
    }

    #[inline]
    fn is_visible(&self) -> bool {
        timer_is_visible(self.stopped.get(), self.refs.get())
    }

    #[inline]
    fn watcher_ptr(&self) -> *mut c_void {
        self.watcher.get().cast()
    }

    #[inline]
    fn start_watcher(&self, timeout: u64) {
        // SAFETY: `self.watcher` is an initialized `TimeWatcher` on the editor main thread.
        unsafe {
            crate::event::watchers::entry_time_watcher_start(
                self.watcher_ptr(),
                hosts::reovim_timer_due_cb,
                timeout,
                timeout,
            );
        }
    }

    #[inline]
    fn stop_watcher(&self) {
        // SAFETY: `self.watcher` is an initialized `TimeWatcher` on the editor main thread.
        unsafe {
            crate::event::watchers::entry_time_watcher_stop(self.watcher_ptr());
        }
    }
}

fn find_timer(number: i64) -> Option<Rc<TimerRecord>> {
    let key = number as u64;
    TIMERS.with(|timers| timers.borrow().get(&key).cloned())
}

fn for_each_timer(mut visit: impl FnMut(&TimerRecord)) {
    let snapshot: Vec<Rc<TimerRecord>> =
        TIMERS.with(|timers| timers.borrow().values().cloned().collect());
    for timer in &snapshot {
        visit(timer);
    }
}

pub(super) fn for_each_timer_callback(mut visit: impl FnMut(&mut Callback)) {
    for_each_timer(|timer| {
        let mut cb = timer.callback.get();
        visit(&mut cb);
        timer.callback.set(cb);
    });
}

pub fn reovim_timer_find(number: i64) -> *mut u8 {
    find_timer(number).map_or(ptr::null_mut(), |t| Rc::as_ptr(&t).cast_mut().cast())
}

fn append_timer_info(list: &mut ListMut<'_>, timer: &TimerRecord) {
    let Some(mut d) = DictMut::alloc() else {
        return;
    };
    for (key, number) in [
        (b"id".as_slice(), i64::from(timer.id)),
        (b"time".as_slice(), timer.timeout),
        (b"paused".as_slice(), i64::from(timer.paused.get())),
        (b"repeat".as_slice(), i64::from(timer.repeat.get().max(-1))),
    ] {
        d.add_number(key, number);
    }
    let d_ptr = d.as_ptr();
    list.append_dict(d);
    let mut cb = timer.callback.get();
    // SAFETY: `d_ptr` is a live `Dict` owned by `list` and `cb` is a valid `Callback` on the editor main thread.
    unsafe {
        let item = crate::value::reovim_tv_dict_item_alloc_len(c"callback".as_ptr().cast(), 8);
        if crate::value::reovim_tv_dict_add(d_ptr, item) == 0 {
            crate::allocation::xfree(item.cast());
            return;
        }
        crate::value::expression::reovim_callback_put(
            &mut cb,
            ptr::addr_of_mut!((*item).value),
        );
    }
}

pub(crate) fn reovim_timer_info_all(ret: &mut Value) {
    let Some(mut list) = ret.alloc_list(-1) else {
        return;
    };
    for_each_timer(|timer| {
        if timer.is_visible() {
            append_timer_info(&mut list, timer);
        }
    });
}

pub(crate) fn reovim_timer_stop(timer: &TimerRecord) {
    if timer.stopped.get() {
        return;
    }
    timer.stopped.set(true);
    timer.stop_watcher();
    // SAFETY: `timer.watcher` is a live `TimeWatcher` on the editor main thread.
    unsafe {
        crate::event::watchers::entry_time_watcher_close(
            timer.watcher_ptr(),
            Some(super::retired::timer_close_cb),
        );
    }
}

pub(crate) unsafe fn reovim_timer_closed(_watcher: *mut c_void, data: *mut c_void) {
    let Some(raw) = ptr::NonNull::new(data.cast::<TimerRecord>()) else {
        return;
    };
    // SAFETY: `data` is the `Rc::into_raw` `TimerRecord*` associated with the closed watcher;
    // `events` is its owned `MultiQueue` and `cb` is its owned `Callback`.
    let timer = unsafe {
        let timer = Rc::from_raw(raw.as_ptr());
        let events = (*timer.watcher.get()).events;
        crate::event::multiqueue::entry_multiqueue_free(events.cast());
        let mut cb = timer.callback.get();
        crate::value::expression::reovim_callback_free(&mut cb);
        timer.callback.set(cb);
        timer
    };
    timer.refs.set(timer.refs.get() - 1);
    let id = timer.id as u64;
    TIMERS.with(|timers| {
        timers.borrow_mut().remove(&id);
    });
}

pub(crate) fn reovim_timer_start(timeout: i64, repeat: i32, callback: &Callback) -> u64 {
    let id = hosts::next_timer_id();
    let queue = hosts::reovim_timer_new_queue();
    let timer = Rc::new(TimerRecord::new(id, timeout, repeat, *callback));
    let key = id as u64;
    TIMERS.with(|timers| {
        timers.borrow_mut().insert(key, Rc::clone(&timer));
    });
    let w = timer.watcher_ptr();
    let data = Rc::into_raw(Rc::clone(&timer)).cast_mut().cast::<c_void>();
    // SAFETY: `w` points to `timer.watcher` and `queue` is a live `MultiQueue` child on the editor main thread.
    unsafe {
        hosts::reovim_timer_initialize(w, data);
        let storage = &mut *timer.watcher.get();
        storage.events = queue;
        storage.blockable = true;
    }
    timer.start_watcher(timeout as u64);
    key
}

pub(crate) unsafe fn reovim_timer_due(_watcher: *mut c_void, data: *mut c_void) {
    let Some(raw) = ptr::NonNull::new(data.cast::<TimerRecord>()) else {
        return;
    };
    // SAFETY: `data` is a live `TimerRecord*` firing on the editor main thread;
    // retain a keep-alive `Rc` across callback execution.
    let timer = unsafe {
        Rc::increment_strong_count(raw.as_ptr());
        Rc::from_raw(raw.as_ptr())
    };
    if timer.stopped.get() || timer.paused.get() {
        return;
    }
    timer.refs.set(timer.refs.get() + 1);
    let mut repeat = timer.repeat.get();
    let should_stop = tick_repeat_should_stop(&mut repeat);
    timer.repeat.set(repeat);
    if should_stop {
        reovim_timer_stop(&timer);
    }
    let mut argv = [Value::unknown(); 2];
    let mut ret = Value::unknown();
    ValueMut::from_value(&mut argv[0]).set_number(i64::from(timer.id));
    let saved = ExpressionFrame::new().with_did_emsg(|d| *d);
    let before = hosts::called_emsg();
    let mut cb = timer.callback.get();
    // SAFETY: `cb`, `argv`, and `ret` are live on the editor main thread; restores `pressedreturn` after callback.
    unsafe {
        let pressed = hosts::get_pressedreturn();
        reovim_callback_call(&mut cb, 1, argv.as_mut_ptr(), &mut ret);
        if hosts::called_emsg() > before && ExpressionFrame::new().with_did_emsg(|d| *d != 0) {
            timer.errors.set(timer.errors.get() + 1);
            if *crate::startup::globals_retired::did_throw
                .get()
                .cast_const()
                .cast::<bool>()
            {
                crate::upcalls_features::reovim_upcall_feat_ex_discard_current_exception();
            }
        }
        hosts::set_pressedreturn(pressed);
    }
    ExpressionFrame::new().with_did_emsg(|d| *d = saved);
    if timer.errors.get() >= 3 {
        reovim_timer_stop(&timer);
    }
    TypvalMut::from_mut(&mut ret).clear();
    if !timer.stopped.get() && timer.timeout == 0 {
        timer.start_watcher(0);
    }
    timer.refs.set(timer.refs.get() - 1);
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
    let Some(mut list) = ret.alloc_list(-1) else {
        return;
    };
    if !safe_tv::check_number_arg(args, 0) {
        return;
    }
    let id = TypvalRef::from_ref(&args[0]).get_number_or_minus_one();
    if let Some(timer) = find_timer(id)
        && timer.is_visible()
    {
        append_timer_info(&mut list, &timer);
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
    if timer.paused.get() != paused {
        if paused {
            timer.stop_watcher();
        } else {
            timer.start_watcher(timer.timeout as u64);
        }
        timer.paused.set(paused);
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
        reovim_timer_stop(&timer);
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

    #[test]
    fn timer_registry_lookup_iteration_and_visibility_are_pure_safe() {
        let timer = Rc::new(TimerRecord::new(77, 25, 3, empty_callback()));
        assert!(timer.is_visible());
        TIMERS.with(|timers| {
            timers.borrow_mut().insert(77, Rc::clone(&timer));
        });

        let found = find_timer(77).expect("timer 77 registered");
        assert_eq!(found.id, 77);
        assert_eq!(found.timeout, 25);
        assert_eq!(found.repeat.get(), 3);

        let mut seen_ids = Vec::new();
        for_each_timer(|t| seen_ids.push(t.id));
        assert!(seen_ids.contains(&77));

        let mut callback_visits = 0usize;
        for_each_timer_callback(|cb| {
            callback_visits += 1;
            assert_eq!(cb.kind, empty_callback().kind);
        });
        assert!(callback_visits >= 1);

        found.stopped.set(true);
        assert!(!found.is_visible());
        found.refs.set(2);
        assert!(found.is_visible());

        TIMERS.with(|timers| {
            timers.borrow_mut().remove(&77);
        });
        assert!(find_timer(77).is_none());
    }
}
