//! Rust-native editor callbacks: closures behind `i32` handles.
//!
//! The table owns each closure; editor slots (autocmd `Callback` kind 5, buffer update
//! listeners, [`super::ScriptFn`]) hold only a [`NativeRef`]. Every call goes through
//! [`call`], which catches panics so no unwind reaches an `extern "C"` frame. A
//! closure that panicked is reported once and never called again; its slot stays
//! reserved until its owner frees it, so a stale handle can never reach a new closure.

use core::cell::RefCell;
use std::rc::Rc;

use super::{Object, ScriptError};

/// Handle to a native closure. Ids are `>= 1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct NativeRef(pub(crate) i32);

/// What the editor passes to a native callback.
#[derive(Debug)]
pub(crate) enum NativeEvent<'a> {
    Autocmd(&'a AutocmdEvent),
    Buf(&'a BufUpdateEvent),
    Call(&'a [Object]),
}

/// The arguments a Lua autocmd callback receives as its table.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AutocmdEvent {
    pub(crate) id: i64,
    pub(crate) event: String,
    pub(crate) group: Option<i64>,
    pub(crate) file: String,
    pub(crate) r#match: String,
    pub(crate) buf: i32,
    pub(crate) data: Object,
}

/// `nvim_buf_attach` events; fields match the Lua `on_*` arguments in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BufUpdateEvent {
    Lines {
        buf: i32,
        /// `None` while previewing (`'inccommand'`), as Lua's `nil` tick.
        changedtick: Option<i64>,
        first: i64,
        last_old: i64,
        last_new: i64,
        byte_count: i64,
        /// Present only with `NativeAttach::utf_sizes`.
        deleted_codepoints: Option<i64>,
        deleted_codeunits: Option<i64>,
    },
    Bytes {
        buf: i32,
        changedtick: i64,
        start_row: i64,
        start_col: i64,
        start_byte: i64,
        old_end_row: i64,
        old_end_col: i64,
        old_end_byte: i64,
        new_end_row: i64,
        new_end_col: i64,
        new_end_byte: i64,
    },
    ChangedTick {
        buf: i32,
        changedtick: i64,
    },
    Reload {
        buf: i32,
    },
    Detach {
        buf: i32,
    },
}

/// Which buffer events a native listener wants (`nvim_buf_attach` options).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct NativeAttach {
    pub(crate) lines: bool,
    pub(crate) bytes: bool,
    pub(crate) changedtick: bool,
    pub(crate) reload: bool,
    pub(crate) detach: bool,
    pub(crate) utf_sizes: bool,
    pub(crate) preview: bool,
}

/// What a native callback returns.
#[derive(Debug, PartialEq)]
pub(crate) enum NativeResult {
    /// Stay registered (Lua: return nothing).
    Keep,
    /// Unregister: delete the autocmd / detach the buffer listener (Lua: `return true`).
    Detach,
    /// Return value of a [`NativeEvent::Call`].
    Value(Object),
    /// Error of a [`NativeEvent::Call`], reported by the caller.
    Error(ScriptError),
    /// The closure panicked; [`call`] already reported it. Treated as `Detach`.
    Panicked(String),
}

impl NativeResult {
    /// Whether the editor should unregister the callback (autocmd `return true`).
    pub(crate) fn detaches(&self) -> bool {
        matches!(self, Self::Detach | Self::Panicked(_))
    }
}

type NativeFn = Rc<dyn Fn(&NativeEvent<'_>) -> NativeResult>;

enum Slot {
    Free,
    Live(NativeFn),
    Poisoned,
}

#[derive(Default)]
struct Table {
    slots: Vec<Slot>,
    free: Vec<usize>,
}

impl Table {
    fn insert(&mut self, slot: Slot) -> NativeRef {
        let index = match self.free.pop() {
            Some(index) => {
                self.slots[index] = slot;
                index
            }
            None => {
                self.slots.push(slot);
                self.slots.len() - 1
            }
        };
        NativeRef(i32::try_from(index + 1).expect("native callback table overflow"))
    }

    fn get(&mut self, r: NativeRef) -> Option<&mut Slot> {
        let index = usize::try_from(r.0).ok()?.checked_sub(1)?;
        self.slots.get_mut(index)
    }
}

thread_local! {
    static TABLE: RefCell<Table> = RefCell::default();
}

/// Store `f` and return its handle. The caller owns the handle and must [`free`] it.
pub(crate) fn register(f: impl Fn(&NativeEvent<'_>) -> NativeResult + 'static) -> NativeRef {
    TABLE.with_borrow_mut(|t| t.insert(Slot::Live(Rc::new(f))))
}

/// Release a handle. Unknown or already freed handles are ignored.
pub(crate) fn free(r: NativeRef) {
    // Drop the closure after releasing the borrow: its captures may free other refs.
    let old = TABLE.with_borrow_mut(|t| {
        let slot = t.get(r)?;
        if matches!(slot, Slot::Free) {
            return None;
        }
        let old = core::mem::replace(slot, Slot::Free);
        t.free.push(r.0 as usize - 1);
        Some(old)
    });
    drop(old);
}

/// A second handle to the same closure (what `Callback` copies and `ScriptFn::clone` use).
pub(crate) fn copy(r: NativeRef) -> NativeRef {
    TABLE.with_borrow_mut(|t| {
        let slot = match t.get(r) {
            Some(Slot::Live(f)) => Slot::Live(Rc::clone(f)),
            _ => Slot::Poisoned,
        };
        t.insert(slot)
    })
}

/// Whether `r` names a closure that can still be called.
pub(crate) fn is_live(r: NativeRef) -> bool {
    TABLE.with_borrow_mut(|t| matches!(t.get(r), Some(Slot::Live(_))))
}

/// Call the closure behind `r`. Never unwinds.
///
/// Re-entrant: the closure may register, free or call native refs (itself included).
/// A panic is reported as `Native callback: panic: <msg>`, the slot is poisoned and
/// `Panicked` returned; poisoned or freed handles return `Detach` without a call.
pub(crate) fn call(r: NativeRef, event: &NativeEvent<'_>) -> NativeResult {
    let Some(f) = TABLE.with_borrow_mut(|t| match t.get(r) {
        Some(Slot::Live(f)) => Some(Rc::clone(f)),
        _ => None,
    }) else {
        return NativeResult::Detach;
    };
    match super::catch_panic(|| f(event)) {
        Ok(result) => result,
        Err(message) => {
            TABLE.with_borrow_mut(|t| {
                if let Some(slot @ Slot::Live(_)) = t.get(r) {
                    *slot = Slot::Poisoned;
                }
            });
            // Poisoning only this handle: copies sharing the closure are poisoned on their
            // own first call, so each owner sees exactly one report.
            drop(f);
            if super::is_deferred_safe() {
                super::report_error("Native callback", &format!("panic: {message}"));
            } else {
                super::queue_error("Native callback", &format!("panic: {message}"));
            }
            NativeResult::Panicked(message)
        }
    }
}

pub(crate) fn panic_message(payload: &(dyn core::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".to_owned())
}

/// Live handle count (leak checks in tests).
pub(crate) fn live_count() -> usize {
    TABLE.with_borrow(|t| t.slots.iter().filter(|s| !matches!(s, Slot::Free)).count())
}

/// Attach a native listener to buffer handle `buf` for the events selected in `opts`
/// (`nvim_buf_attach` semantics: `Detach` from a lines/bytes/changedtick event, or a
/// panic, detaches; `on_reload` keeps it; `on_detach` runs when the buffer unloads).
/// Takes ownership of `f`; returns `false` (and frees `f`) for an invalid or unloaded
/// buffer.
pub(crate) fn buf_attach_native(buf: i32, opts: NativeAttach, f: NativeRef) -> bool {
    let slot = |wanted: bool| if wanted { copy(f).0 } else { -2 };
    let cb = crate::storage::updates::Callbacks {
        lines: slot(opts.lines),
        bytes: slot(opts.bytes),
        tick: slot(opts.changedtick),
        detach: slot(opts.detach),
        reload: slot(opts.reload),
        utf_sizes: opts.utf_sizes,
        preview: opts.preview,
        engine: super::ScriptEngine::Native,
    };
    free(f);
    crate::storage::updates::attach_listener(buf, cb)
}
