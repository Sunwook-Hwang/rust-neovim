//! The frames of the calls that run, of those that wait, and of those that are over but that a closure
//! still reads.
//!
//! A frame is counted. Its scopes `l:` and `a:` and the list `a:000` are counted containers of their
//! own: what a script keeps of them stays when the frame goes.
use super::{Call, CallRef, clone_value_in_place, empty_value, fn_host, gc, number_value, safe_tv};
use crate::value::Value;
use crate::value::expr_types::{CALL_SLOTS, Function};
use crate::value::function::FunctionRef;
use crate::value::list_items::ListItems;
use crate::value::owned::{OwnedDict, OwnedList};
use crate::value::{Dict, List};
use core::cell::{Cell, RefCell};
use core::mem::ManuallyDrop;
use core::ptr;
use reovim_base::line_source::BodyState;
use std::rc::{Rc, Weak};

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

/// A call that is over and that closures still had when it ended.
struct KeptCall {
    call: Weak<Call>,
    /// The garbage collector took what was in its scopes, which only led back to the call.
    emptied: bool,
}

/// The calls in the order in which they ended. Those that are gone leave the list when it is twice as
/// long as after the last time.
struct KeptCalls {
    calls: Vec<KeptCall>,
    limit: usize,
}

thread_local! {
    // They stay at the end of the thread: the end of a frame would ask for the others again.
    static CURRENT: ManuallyDrop<RefCell<Option<CallRef>>> =
        const { ManuallyDrop::new(RefCell::new(None)) };
    /// The calls that wait while a script or an autocommand runs, which is in no function.
    static WAITING: ManuallyDrop<RefCell<Vec<Option<CallRef>>>> =
        const { ManuallyDrop::new(RefCell::new(Vec::new())) };
    static KEPT: ManuallyDrop<RefCell<KeptCalls>> =
        const { ManuallyDrop::new(RefCell::new(KeptCalls { calls: Vec::new(), limit: 64 })) };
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
fn scope_in_view(scope: impl FnOnce(&Call) -> *mut Dict) -> *mut Dict {
    if reovim_base::editor_globals::debug_backtrace_level() > 0 {
        return call_in_view().map_or(ptr::null_mut(), |call| scope(&call));
    }
    with_current_call(scope).unwrap_or(ptr::null_mut())
}

/// `l:`, or null outside of a function.
pub fn reovim_user_get_funccal_local_dict() -> *mut Dict {
    scope_in_view(|call| call.locals.as_ptr())
}

/// `a:`, or null outside of a function.
pub fn reovim_user_get_funccal_args_dict() -> *mut Dict {
    scope_in_view(|call| call.args.as_ptr())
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
        frame.args.lock = 2;
        frame.varargs.lock = 2;
    }
    CURRENT.with(|current| {
        let caller = current.replace(Some(call.clone()));
        *call.caller.borrow_mut() = caller;
    });
    call
}

/// Gives the values of `a:`, which are the caller's, a reference of their own. That of `a:000` is one
/// to the list.
fn own_arguments(args: &mut Dict) {
    args.for_each_item_mut(|item| clone_value_in_place(&mut item.value));
}

fn own_items(list: &mut List) {
    for at in 0..list.items.len() {
        list.items
            .get_mut(at)
            .into_iter()
            .for_each(clone_value_in_place);
    }
}

/// `cleanup_function_call()`: `call`, which runs, is over.
pub(super) fn finish(mut call: CallRef) {
    let caller = call.caller.take();
    set_current_call(caller);
    let Some(frame) = Rc::get_mut(&mut call) else {
        own_arguments(&mut call.args.clone());
        own_items(&mut call.varargs.clone());
        count_kept_frame();
        KEPT.with(|kept| kept.borrow_mut().add(&call));
        return;
    };
    let mut shared = false;
    if frame.locals.refs == 1 {
        frame.locals.clear_variables(true);
    } else {
        frame.locals = OwnedDict::new();
        shared = true;
    }
    if frame.args.refs == 1 {
        let places = frame.fixed.get();
        match places.filter(|places| frame.args.keep_first(places)) {
            Some([_, list, ..]) => {
                // It counts no reference to the list.
                if let Some(item) = frame.args.item_at_mut(list) {
                    item.value = number_value(0);
                }
            }
            None => {
                frame.args.clear_variables(false);
                frame.fixed.set(None);
            }
        }
    } else {
        own_arguments(&mut frame.args);
        frame.args = OwnedDict::new();
        frame.fixed.set(None);
        shared = true;
    }
    if frame.varargs.refs == 1 {
        // They belong to the caller of the function.
        frame.varargs.items = ListItems::default();
    } else {
        own_items(&mut frame.varargs);
        frame.varargs = OwnedList::new();
        shared = true;
    }
    frame.function = None;
    if shared {
        count_kept_frame();
    }
    let surplus = SPARE.with(|spare| spare.borrow_mut().keep(call));
    drop(surplus);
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

impl KeptCalls {
    fn add(&mut self, call: &CallRef) {
        if self.calls.len() >= self.limit {
            self.calls.retain(|kept| kept.call.strong_count() > 0);
            self.limit = (2 * self.calls.len()).max(64);
        }
        self.calls.push(KeptCall {
            call: Rc::downgrade(call),
            emptied: false,
        });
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

fn mark_scopes(call: &Call, id: i32) -> bool {
    [
        call.locals.as_value(),
        call.args.as_value(),
        call.varargs.as_value(),
    ]
    .iter()
    .any(|scope| gc::reovim_gc_item(scope, id, None, None))
}

fn mark_call(call: &Call, id: i32) -> bool {
    if call.copy_id.replace(id) == id {
        return false;
    }
    mark_scopes(call, id)
        || call
            .slots
            .iter()
            .any(|slot| gc::reovim_gc_item(&slot.get(), id, None, None))
        || call
            .function
            .as_deref()
            .is_some_and(|function| set_ref_in_func_scoped(function, id))
}

/// Marks the calls in which `function` and the functions around it were made.
pub fn set_ref_in_func_scoped(function: &Function, id: i32) -> bool {
    let mut abort = false;
    let mut next = function.scoped.borrow().clone();
    while let Some(call) = next {
        abort = abort || mark_call(&call, id);
        next = scope_around(&call);
    }
    abort
}

pub fn reovim_user_set_ref_in_call_stack(id: i32) -> bool {
    running_calls().iter().any(|call| mark_call(call, id))
}

/// The first step of a garbage collection. What is only in a call that is over is marked with an ID of
/// its own: it is not freed, and [`reovim_user_free_unref_funccal`] sees that nothing else led there.
pub fn reovim_user_set_ref_in_previous_funccal(id: i32) -> bool {
    // Nothing marks the scopes of these.
    drop(SPARE.with(|spare| spare.replace(SpareCalls::NONE)));
    kept_calls(|_| true).iter().any(|call| {
        call.copy_id.set(id + 1);
        mark_scopes(call, id + 1)
    })
}

/// The kept calls that are not gone and for which `choose` says so.
fn kept_calls(mut choose: impl FnMut((&Call, &mut bool)) -> bool) -> Vec<CallRef> {
    KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        let live = kept.calls.iter_mut().filter_map(|kept| {
            let call = kept.call.upgrade()?;
            choose((&call, &mut kept.emptied)).then_some(call)
        });
        live.collect()
    })
}

/// Empties the calls that are over and that nothing but their own scopes led to, which frees them.
pub fn reovim_user_free_unref_funccal(id: i32, testing: i32) -> bool {
    let unreached = kept_calls(|(call, emptied)| {
        let marked = [
            call.copy_id.get(),
            call.locals.copy_id.get(),
            call.args.copy_id.get(),
            call.varargs.copy_id.get(),
        ];
        !marked.contains(&id) && !core::mem::replace(emptied, true)
    });
    for call in &unreached {
        call.locals.clone().clear_variables(true);
        call.args.clone().clear_variables(true);
        call.varargs.clone().items.release();
    }
    let freed = !unreached.is_empty();
    drop(unreached);
    if freed {
        gc::collect(testing != 0);
    }
    freed
}
