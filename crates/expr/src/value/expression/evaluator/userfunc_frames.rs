//! The frames of the calls that run, of those that wait, and of those that are over but that a closure
//! still reads.
//!
//! A frame is counted. Its scopes `l:` and `a:` and the list `a:000` are counted containers of their
//! own: what a script keeps of them stays when the frame goes.
use super::{Call, CallRef, empty_value, fn_host, gc, number_value, safe_tv};
use crate::value::Value;
use crate::value::expr_types::{CALL_SLOTS, Function};
use crate::value::function::FunctionRef;
use crate::value::list_items::ListItems;
use crate::value::shared::{OwnedDict, OwnedList};
use crate::value::{Dict, List};
use core::cell::{Cell, RefCell};
use core::mem::ManuallyDrop;
use core::ptr;
use reovim_base::line_source::BodyState;
use std::rc::Rc;

/// The frames of calls that are over, for the next ones: a call makes nothing new. They hold no value of
/// a script; in `a:` is nothing but [`Call::fixed`].
struct SpareCalls {
    frames: [Option<CallRef>; 8],
    count: usize,
}

impl SpareCalls {
    const NONE: Self = Self {
        frames: [const { None }; 8],
        count: 0,
    };

    #[inline]
    fn take(&mut self) -> Option<CallRef> {
        self.count = self.count.checked_sub(1)?;
        self.frames[self.count].take()
    }

    /// Gives the frame back when there are enough.
    #[inline]
    fn keep(&mut self, frame: CallRef) -> Option<CallRef> {
        let Some(place) = self.frames.get_mut(self.count) else {
            return Some(frame);
        };
        self.count += 1;
        place.replace(frame)
    }
}

thread_local! {
    // They stay at the end of the thread: the end of a frame would ask for the others again.
    static CURRENT: ManuallyDrop<RefCell<Option<CallRef>>> =
        const { ManuallyDrop::new(RefCell::new(None)) };
    /// The calls that wait while a script or an autocommand runs, which is in no function.
    static WAITING: ManuallyDrop<RefCell<Vec<Option<CallRef>>>> =
        const { ManuallyDrop::new(RefCell::new(Vec::new())) };
    /// The calls that are over, but whose scopes or closures something still had when they ended. They
    /// and their functions stay until a garbage collection finds that nothing leads there any more.
    static KEPT: ManuallyDrop<RefCell<Vec<CallRef>>> =
        const { ManuallyDrop::new(RefCell::new(Vec::new())) };
    static SPARE: ManuallyDrop<RefCell<SpareCalls>> =
        const { ManuallyDrop::new(RefCell::new(SpareCalls::NONE)) };
}

/// The call that runs.
#[inline]
pub fn current_call() -> Option<CallRef> {
    CURRENT.with(|current| current.borrow().clone())
}

/// Runs `read`, which runs no script code, on the call that runs.
#[inline]
pub(super) fn with_current_call<R>(read: impl FnOnce(&Call) -> R) -> Option<R> {
    CURRENT.with(|current| current.borrow().as_deref().map(read))
}

#[inline]
pub(super) fn has_current_call() -> bool {
    CURRENT.with(|current| current.borrow().is_some())
}

/// Makes `call` the one that runs.
#[inline]
pub fn set_current_call(call: Option<CallRef>) {
    let last = CURRENT.with(|current| current.replace(call));
    // It can be the last reference: then values go, and other calls with them.
    drop(last);
}

/// `save_funccal()`: the calls wait, and what runs now is in no function.
pub fn reovim_user_save_funccal() {
    let call = CURRENT.with(|current| current.take());
    WAITING.with(|waiting| waiting.borrow_mut().push(call));
}

/// `restore_funccal()`: the calls that waited last go on.
pub fn reovim_user_restore_funccal() {
    let waited = WAITING.with(|waiting| waiting.borrow_mut().pop());
    match waited {
        Some(call) => set_current_call(call),
        None => safe_tv::emit_internal_error(c"INTERNAL: restore_funccal()"),
    }
}

pub(super) fn any_waiting() -> bool {
    WAITING.with(|waiting| !waiting.borrow().is_empty())
}

/// While it lives other calls take the place of the one that runs, which waits.
pub(super) struct InsteadOfCurrent(());

impl InsteadOfCurrent {
    #[inline]
    pub(super) fn begin() -> Self {
        reovim_user_save_funccal();
        Self(())
    }
}

impl Drop for InsteadOfCurrent {
    #[inline]
    fn drop(&mut self) {
        reovim_user_restore_funccal();
    }
}

/// `get_funccal()`: the call whose variables are seen, which is another one than the current one after
/// `up` in the debugger.
fn call_in_view() -> Option<CallRef> {
    let mut call = current_call()?;
    for level in 0..reovim_base::editor_globals::debug_backtrace_level() {
        let caller = call.caller.borrow().clone();
        let Some(caller) = caller else {
            reovim_base::editor_globals::set_debug_backtrace_level(level);
            break;
        };
        call = caller;
    }
    Some(call)
}

#[inline]
fn scope_in_view<R>(scope: impl FnOnce(&Call) -> R) -> Option<R> {
    if reovim_base::editor_globals::debug_backtrace_level() > 0 {
        return call_in_view().map(|call| scope(&call));
    }
    with_current_call(scope)
}

/// Runs `read`, which runs no script code and shows no message, on `l:`; `None` outside of a function.
#[inline]
pub fn read_locals<R>(read: impl FnOnce(&Dict) -> R) -> Option<R> {
    scope_in_view(|call| read(&call.locals))
}

/// `l:`, none outside of a function.
pub fn locals_in_view() -> Option<OwnedDict> {
    scope_in_view(|call| call.locals.clone())
}

/// `a:`, none outside of a function.
pub fn args_in_view() -> Option<OwnedDict> {
    scope_in_view(|call| call.args.clone())
}

/// The call in which the closure was made that `call` runs.
#[inline]
pub(super) fn scope_around(call: &Call) -> Option<CallRef> {
    call.function.as_ref()?.scoped.borrow().clone()
}

/// The frame for a call of `function`, which runs from now on. `result` is what it gives without a
/// `:return`.
#[inline]
pub(super) fn begin(function: FunctionRef, state: BodyState, result: Value) -> CallRef {
    let spare = SPARE.with(|spare| spare.borrow_mut().take());
    let mut call = spare.unwrap_or_else(|| {
        Rc::new(Call {
            function: None,
            locals: OwnedDict::new(),
            args: OwnedDict::new(),
            varargs: OwnedList::new(),
            slots: [const { Cell::new(empty_value()) }; CALL_SLOTS],
            result: RefCell::new(empty_value()),
            state: BodyState::default(),
            defer: RefCell::new(Vec::new()),
            profile_child: Cell::new(0),
            caller: RefCell::new(None),
            copy_id: Cell::new(0),
            fixed: Cell::new(None),
        })
    });
    // Nobody else has a frame that is new or was spare.
    if let Some(frame) = Rc::get_mut(&mut call) {
        frame.function = Some(function);
        frame.state = state;
        frame.result = RefCell::new(result);
        frame.profile_child.set(0);
        frame.copy_id.set(0);
        frame.locals.begin_scope(2);
        frame.args.begin_scope(1);
        frame.args.lock.set(2);
        frame.varargs.lock.set(2);
    }
    CURRENT.with(|current| {
        let caller = current.replace(Some(call.clone()));
        *call.caller.borrow_mut() = caller;
    });
    call
}

/// Takes the locks off the values of `a:` and `a:000`, as nvim does when it copies them for a script that
/// has one of the two after the call.
fn unlock_arguments(args: &Dict) {
    args.change().for_each_item_mut(|item| {
        if !item.is_named(b"000") {
            item.value.lock = 0;
        }
    });
}

fn unlock_items(list: &List) {
    let mut values = list.items.change();
    for at in 0..values.len() {
        if let Some(value) = values.get_mut(at) {
            value.lock = 0;
        }
    }
}

/// `cleanup_function_call()`: `call`, which runs, is over.
pub(super) fn finish(mut call: CallRef) {
    let caller = call.caller.take();
    set_current_call(caller);
    let emptied = if let Some(frame) = Rc::get_mut(&mut call) {
        empty_scopes(frame)
    } else {
        unlock_arguments(&call.args);
        unlock_items(&call.varargs);
        false
    };
    if !emptied {
        count_kept_frame();
        KEPT.with(|kept| kept.borrow_mut().push(call));
        return;
    }
    if let Some(frame) = Rc::get_mut(&mut call) {
        frame.function = None;
    }
    let surplus = SPARE.with(|spare| spare.borrow_mut().keep(call));
    drop(surplus);
}

/// Empties the scopes that nobody else has. False when somebody has one: it stays as it is, with values
/// of its own.
#[inline]
fn empty_scopes(frame: &mut Call) -> bool {
    let mut emptied = true;
    if frame.locals.references() == 1 {
        frame.locals.clear_variables();
    } else {
        emptied = false;
    }
    if frame.args.references() == 1 {
        let list = {
            let mut args = frame.args.change();
            let list = args.find_known_mut(b"000");
            list.map(|list| core::mem::replace(list, number_value(0)))
        };
        if let Some(mut list) = list {
            list.clear();
        }
        let places = frame.fixed.get();
        if !places.is_some_and(|places| frame.args.change().keep_first(&places)) {
            frame.args.clear_variables();
            frame.fixed.set(None);
        }
    } else {
        unlock_arguments(&frame.args);
        emptied = false;
    }
    if frame.varargs.references() == 1 {
        frame.varargs.items.release();
    } else {
        unlock_items(&frame.varargs);
        emptied = false;
    }
    emptied
}

/// Asks for a garbage collection when much was kept of calls that are over.
fn count_kept_frame() {
    const SIZE: usize = size_of::<Call>() + 2 * size_of::<Dict>() + size_of::<List>();
    if reovim_base::editor_globals::want_garbage_collect() {
        fn_host::set_made_copy_val(0);
        return;
    }
    let copies = fn_host::made_copy_val() + 1;
    if copies >= (4096 * 1024 / SIZE) as i32 {
        fn_host::set_made_copy_val(0);
        reovim_base::editor_globals::set_want_garbage_collect(true);
    } else {
        fn_host::set_made_copy_val(copies);
    }
}

/// The calls that run or wait, each before its caller.
pub(super) fn running_calls() -> Vec<CallRef> {
    let mut calls = Vec::new();
    let mut add = |mut next: Option<CallRef>| {
        while let Some(call) = next {
            next = call.caller.borrow().clone();
            calls.push(call);
        }
    };
    add(current_call());
    WAITING.with(|waiting| waiting.borrow().iter().rev().cloned().for_each(&mut add));
    calls
}

fn mark_scopes(call: &Call, id: i32) {
    gc::mark(&call.locals.as_value(), id);
    gc::mark(&call.args.as_value(), id);
    gc::mark(&call.varargs.as_value(), id);
}

fn mark_call(call: &Call, id: i32) {
    if call.copy_id.replace(id) == id {
        return;
    }
    mark_scopes(call, id);
    for slot in &call.slots {
        let value = slot.take();
        gc::mark(&value, id);
        slot.set(value);
    }
    if let Some(function) = call.function.as_deref() {
        set_ref_in_func_scoped(function, id);
    }
}

/// Marks the calls in which `function` and the functions around it were made.
pub fn set_ref_in_func_scoped(function: &Function, id: i32) {
    let mut next = function.scoped.borrow().clone();
    while let Some(call) = next {
        mark_call(&call, id);
        next = scope_around(&call);
    }
}

pub fn mark_running_calls(id: i32) {
    for call in running_calls() {
        mark_call(&call, id);
    }
}

/// The first step of a garbage collection. What is only in a call that is over is marked with an ID of
/// its own: it is not freed, and [`reovim_user_free_unref_funccal`] sees that nothing else led there.
pub fn mark_kept_calls(id: i32) {
    // Nothing marks the scopes of these.
    drop(SPARE.with(|spare| spare.replace(SpareCalls::NONE)));
    KEPT.with(|kept| {
        for call in kept.borrow().iter() {
            call.copy_id.set(id + 1);
            mark_scopes(call, id + 1);
        }
    });
}

/// `funccal_unref()`: a function that was made in `call` is gone. A call that is over and that nobody
/// else has is not kept for the collector. As in nvim one with an `a:000` stays: that holds the list.
pub(super) fn let_go(call: CallRef) {
    let is_last = Rc::strong_count(&call) == 2
        && call.locals.references() == 1
        && call.args.references() == 1
        && call.varargs.references() == 1;
    if !is_last {
        return;
    }
    let kept = KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        let at = kept.iter().rposition(|other| Rc::ptr_eq(other, &call))?;
        Some(kept.remove(at))
    });
    if kept.is_some() {
        empty_kept(&call);
    }
}

fn empty_kept(call: &Call) {
    call.locals.clear_variables();
    call.args.clear_variables();
    call.varargs.items.release();
}

/// Empties and lets go the calls that are over and that nothing but their own scopes led to.
pub fn reovim_user_free_unref_funccal(id: i32, testing: i32) -> bool {
    let unreached: Vec<CallRef> = KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        let unreached = kept.extract_if(.., |call| {
            let marked = [
                call.copy_id.get(),
                call.locals.copy_id.get(),
                call.args.copy_id.get(),
                call.varargs.copy_id.get(),
            ];
            !marked.contains(&id)
        });
        unreached.collect()
    });
    for call in &unreached {
        empty_kept(call);
    }
    let freed = !unreached.is_empty();
    drop(unreached);
    if freed {
        gc::collect(testing != 0);
    }
    freed
}
