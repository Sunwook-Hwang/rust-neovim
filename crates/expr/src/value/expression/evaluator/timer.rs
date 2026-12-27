//! Timers of Vimscript: a record in a table by its number, on a timer of the loop.
use super::retired::hosts;
use super::*;
use crate::event::multiqueue::{Queue, put_or_run};
use crate::runtime_rs::uv::timer::{self as uv, TimerId};
use crate::value::expression::{ExpressionFrame, safe_tv};
use core::cell::Cell;
use reovim_features::safe_facade::{TypvalKind, TypvalMut, TypvalRef};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

pub type TimerHost = u8;

/// One timer. The table holds it from its start until its handle is closed; a call of its callback holds it too.
pub(crate) struct TimerRecord {
    /// The timer of the loop; `None` when the loop refused one.
    uv: Option<TimerId>,
    /// The child of the main queue with the calls of this timer that are due.
    events: Option<Queue>,
    id: i32,
    repeat: Cell<i32>,
    refs: Cell<i32>,
    errors: Cell<i32>,
    timeout: i64,
    stopped: Cell<bool>,
    paused: Cell<bool>,
    callback: RefCell<Callback>,
}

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
            uv: None,
            events: None,
            id,
            repeat: Cell::new(repeat),
            refs: Cell::new(1),
            errors: Cell::new(0),
            timeout,
            stopped: Cell::new(false),
            paused: Cell::new(false),
            callback: RefCell::new(callback),
        }
    }

    #[inline]
    fn is_visible(&self) -> bool {
        timer_is_visible(self.stopped.get(), self.refs.get())
    }

    fn start_watcher(self: &Rc<Self>, timeout: u64) {
        let Some(uv) = self.uv else {
            return;
        };
        let timer = Rc::clone(self);
        // Fails only for a timer that is closing, which calls nothing any more.
        let _ = uv::timer_start(uv, timeout, timeout, move || {
            // A call that waits stands for the ones that would follow it.
            if timer.events.is_none_or(Queue::is_empty) {
                let due = Rc::clone(&timer);
                put_or_run(timer.events, move || timer_due(&due));
            }
        });
    }

    fn stop_watcher(&self) {
        if let Some(uv) = self.uv {
            let _ = uv::timer_stop(uv);
        }
    }
}

fn find_timer(number: i64) -> Option<Rc<TimerRecord>> {
    let key = number as u64;
    TIMERS.with(|timers| timers.borrow().get(&key).cloned())
}

fn for_each_timer(mut visit: impl FnMut(&Rc<TimerRecord>)) {
    let snapshot: Vec<Rc<TimerRecord>> =
        TIMERS.with(|timers| timers.borrow().values().cloned().collect());
    for timer in &snapshot {
        visit(timer);
    }
}

pub(super) fn for_each_timer_callback(mut visit: impl FnMut(&Callback)) {
    for_each_timer(|timer| {
        visit(&timer.callback.borrow());
    });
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
    let mut callback = empty_value();
    super::super::callback_store(&timer.callback.borrow(), &mut callback);
    d.insert_value(b"callback", callback);
    list.append_dict(d);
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

pub(crate) fn reovim_timer_stop(timer: &Rc<TimerRecord>) {
    if timer.stopped.get() {
        return;
    }
    timer.stopped.set(true);
    timer.stop_watcher();
    let closed = Rc::clone(timer);
    match timer.uv {
        // The close waits behind the calls of the timer that are due already.
        Some(uv) => uv::timer_close_then(uv, move || {
            put_or_run(closed.events, move || timer_closed(&closed));
        }),
        None => timer_closed(&closed),
    }
}

/// Takes a timer whose handle is closed out of the table.
fn timer_closed(timer: &TimerRecord) {
    if let Some(events) = timer.events {
        events.free();
    }
    super::super::callback_release(&mut timer.callback.borrow_mut());
    timer.refs.set(timer.refs.get() - 1);
    let id = timer.id as u64;
    TIMERS.with(|timers| {
        timers.borrow_mut().remove(&id);
    });
}

pub(crate) fn reovim_timer_start(timeout: i64, repeat: i32, callback: Callback) -> u64 {
    let id = hosts::next_timer_id();
    let timer = Rc::new(TimerRecord {
        uv: uv::timer_new().ok(),
        events: crate::event::loop_state::main_events().map(Queue::child),
        ..TimerRecord::new(id, timeout, repeat, callback)
    });
    let key = id as u64;
    TIMERS.with(|timers| {
        timers.borrow_mut().insert(key, Rc::clone(&timer));
    });
    timer.start_watcher(timeout as u64);
    key
}

/// The due time of a timer.
fn timer_due(timer: &Rc<TimerRecord>) {
    if timer.stopped.get() || timer.paused.get() {
        return;
    }
    timer.refs.set(timer.refs.get() + 1);
    let mut repeat = timer.repeat.get();
    let should_stop = tick_repeat_should_stop(&mut repeat);
    timer.repeat.set(repeat);
    if should_stop {
        reovim_timer_stop(timer);
    }
    let mut argv = [Value::unknown(); 2];
    let mut ret = Value::unknown();
    ValueMut::from_value(&mut argv[0]).set_number(i64::from(timer.id));
    let saved = reovim_base::editor_globals::did_emsg();
    let before = hosts::called_emsg();
    // The timer can be stopped and closed while its callback runs.
    let mut cb = super::super::callback_duplicate(&timer.callback.borrow());
    let pressed = hosts::get_pressedreturn();
    callback_call(&cb, &mut argv, &mut ret);
    if hosts::called_emsg() > before && reovim_base::editor_globals::did_emsg() != 0 {
        timer.errors.set(timer.errors.get() + 1);
        if reovim_base::editor_globals::did_throw() {
            crate::upcalls_features::reovim_upcall_feat_ex_discard_current_exception();
        }
    }
    hosts::set_pressedreturn(pressed);
    super::super::callback_release(&mut cb);
    reovim_base::editor_globals::set_did_emsg(saved);
    if timer.errors.get() >= 3 {
        reovim_timer_stop(timer);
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

pub fn reovim_f_timer_info(args: &mut [Value], ret: &mut Value) {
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
    let id = TypvalRef::from_ref(&args[0]).get_number_or_zero();
    if let Some(timer) = find_timer(id)
        && timer.is_visible()
    {
        append_timer_info(&mut list, &timer);
    }
}

pub fn reovim_f_timer_pause(args: &mut [Value], _ret: &mut Value) {
    if TypvalRef::from_ref(&args[0]).kind() != TypvalKind::Number {
        safe_tv::emit_error(c"E39: Number expected");
        return;
    }
    let paused = TypvalRef::from_ref(&args[1]).get_number_or_zero() != 0;
    let id = TypvalRef::from_ref(&args[0]).get_number_or_zero();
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

pub fn reovim_f_timer_start(args: &mut [Value], ret: &mut Value) {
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
            repeat = normalize_repeat(val.number_or_zero() as i32);
        }
    }
    let Some(cb) = callback_of_value(&args[1]) else {
        return;
    };
    let timeout = TypvalRef::from_ref(&args[0]).get_number_or_zero();
    safe_tv::set_number(ret, reovim_timer_start(timeout, repeat, cb) as i64);
}

pub fn reovim_f_timer_stop(args: &mut [Value], _ret: &mut Value) {
    if !safe_tv::check_number_arg(args, 0) {
        return;
    }
    let id = TypvalRef::from_ref(&args[0]).get_number_or_zero();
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
            assert!(cb.is_none());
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
