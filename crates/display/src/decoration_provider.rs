//! `decoration_provider.c` is not compiled under REOVIM_RUST_CORE: its C entry points, the
//! `decor_providers` vector, the `reovim_decor_provider_host` and
//! `reovim_decoration_diagnostic_host` tables and their two static callbacks live here.
//!
//! Non-pointer Host values are the C expressions of the retired initializers, written as
//! numbers with the expression in a comment; `tests/deco_retired_extmark_provider_verify.py`
//! checks every field against the C headers.
use crate::decoration::Provider;
pub(crate) use crate::script::{Object, ScriptFn};
use core::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::sync::Mutex;

struct NativeOnWinEntry {
    callback: ScriptFn,
    error_count: u8,
    disabled: bool,
}

/// Native `on_range` decoration callback invoked per dirty line/segment during `win_line`:
/// `(win, buf, start_row, start_col, end_row, end_col)`.
pub(crate) type NativeOnRangeFn = fn(i32, i32, i32, i32, i32, i32);

/// Native `on_conceal_line` decoration callback `(win, buf, row) -> concealed`, asked by
/// `decor_conceal_line` for rows without a `conceal_lines` extmark (upstream's highlighter
/// adds such marks from its `_on_conceal_line` provider).
pub(crate) type NativeOnConcealLineFn = fn(i32, i32, i32) -> bool;

thread_local! {
    static NATIVE_ON_WIN: RefCell<BTreeMap<u32, NativeOnWinEntry>> =
        const { RefCell::new(BTreeMap::new()) };
    static ACTIVE_NATIVE_ON_WIN: Cell<usize> = const { Cell::new(0) };
    static ON_WIN_SNAPSHOT: RefCell<Vec<(u32, ScriptFn, bool)>> = const { RefCell::new(Vec::new()) };
    static NATIVE_ON_RANGE: RefCell<BTreeMap<u32, NativeOnRangeFn>> =
        const { RefCell::new(BTreeMap::new()) };
    static ACTIVE_NATIVE_ON_RANGE: Cell<usize> = const { Cell::new(0) };
    static ON_RANGE_SNAPSHOT: RefCell<Vec<NativeOnRangeFn>> = const { RefCell::new(Vec::new()) };
    static NATIVE_ON_CONCEAL_LINE: RefCell<BTreeMap<u32, NativeOnConcealLineFn>> =
        const { RefCell::new(BTreeMap::new()) };
}

/// Registers or clears a native/Lua `on_win` decoration provider callback for `ns` (E-18).
///
/// The callback receives 5 arguments matching `nvim_set_decoration_provider`'s `on_win`:
/// `[ns, win, buf, top, bot]` (0-based inclusive line numbers for `top` and `bot`).
/// Passing `None` unregisters `ns`.
#[allow(dead_code)] // Consumed by E-18 LSP semantic tokens follow-up.
pub fn set_on_win(ns: u32, callback: Option<ScriptFn>) -> Result<(), String> {
    if ns == 0 {
        return Err("Invalid namespace id: 0".to_string());
    }
    NATIVE_ON_WIN.with(|cell| {
        let mut map = cell.borrow_mut();
        match callback {
            Some(cb) => {
                let prev = map.insert(
                    ns,
                    NativeOnWinEntry {
                        callback: cb,
                        error_count: 0,
                        disabled: false,
                    },
                );
                if prev.is_none_or(|e| e.disabled) {
                    ACTIVE_NATIVE_ON_WIN.set(ACTIVE_NATIVE_ON_WIN.get().saturating_add(1));
                }
            }
            None => {
                if let Some(prev) = map.remove(&ns)
                    && !prev.disabled
                {
                    ACTIVE_NATIVE_ON_WIN.set(ACTIVE_NATIVE_ON_WIN.get().saturating_sub(1));
                }
            }
        }
    });
    Ok(())
}

/// Returns `true` if any active native `on_win` decoration provider is registered.
#[inline]
pub(crate) fn has_native_on_win() -> bool {
    ACTIVE_NATIVE_ON_WIN.get() > 0
}

/// Registers or clears a native `on_range` decoration provider callback for `ns`.
pub fn set_on_range(ns: u32, callback: Option<NativeOnRangeFn>) -> Result<(), String> {
    if ns == 0 {
        return Err("Invalid namespace id: 0".to_string());
    }
    NATIVE_ON_RANGE.with(|cell| {
        let mut map = cell.borrow_mut();
        match callback {
            Some(cb) => {
                if map.insert(ns, cb).is_none() {
                    ACTIVE_NATIVE_ON_RANGE.set(ACTIVE_NATIVE_ON_RANGE.get().saturating_add(1));
                }
            }
            None => {
                if map.remove(&ns).is_some() {
                    ACTIVE_NATIVE_ON_RANGE.set(ACTIVE_NATIVE_ON_RANGE.get().saturating_sub(1));
                }
            }
        }
    });
    Ok(())
}

/// Returns `true` if any native `on_range` decoration provider is registered.
#[inline]
pub(crate) fn has_native_on_range() -> bool {
    ACTIVE_NATIVE_ON_RANGE.get() > 0
}

/// Registers or clears a native `on_conceal_line` decoration provider callback for `ns`.
pub fn set_on_conceal_line(ns: u32, callback: Option<NativeOnConcealLineFn>) -> Result<(), String> {
    if ns == 0 {
        return Err("Invalid namespace id: 0".to_string());
    }
    NATIVE_ON_CONCEAL_LINE.with(|cell| {
        let mut map = cell.borrow_mut();
        match callback {
            Some(cb) => map.insert(ns, cb),
            None => map.remove(&ns),
        };
    });
    Ok(())
}

/// Returns `true` if any native `on_conceal_line` provider is registered.
pub fn has_native_on_conceal_line() -> bool {
    NATIVE_ON_CONCEAL_LINE.with(|cell| !cell.borrow().is_empty())
}

/// Returns `true` if any registered native `on_conceal_line` provider conceals `row` of `buf`
/// in `win`. The registry is not borrowed while a callback runs.
pub(crate) fn invoke_native_on_conceal_line(win: i32, buf: i32, row: i32) -> bool {
    let mut concealed = false;
    let mut i = 0;
    while let Some(cb) = NATIVE_ON_CONCEAL_LINE.with(|cell| cell.borrow().values().nth(i).copied())
    {
        concealed |= cb(win, buf, row);
        i += 1;
    }
    concealed
}

/// Invokes all registered native `on_range` providers for `(win, buf, start_row, start_col, end_row, end_col)`.
pub(crate) fn invoke_native_on_range(
    win: i32,
    buf: i32,
    start_row: i32,
    start_col: i32,
    end_row: i32,
    end_col: i32,
) {
    if ACTIVE_NATIVE_ON_RANGE.get() == 0 {
        return;
    }
    let mut snapshot = ON_RANGE_SNAPSHOT.with(|cell| {
        cell.try_borrow_mut()
            .map(|mut v| core::mem::take(&mut *v))
            .unwrap_or_default()
    });
    snapshot.clear();
    NATIVE_ON_RANGE.with(|cell| {
        snapshot.extend(cell.borrow().values().copied());
    });
    for cb in snapshot.drain(..) {
        cb(win, buf, start_row, start_col, end_row, end_col);
    }
    ON_RANGE_SNAPSHOT.with(|cell| {
        if let Ok(mut buf_vec) = cell.try_borrow_mut()
            && buf_vec.capacity() < snapshot.capacity()
        {
            *buf_vec = snapshot;
        }
    });
}

/// Invokes all active native `on_win` providers with `[ns, win, buf, top, bot]`.
///
/// Snapshots cloned `ScriptFn` handles before invoking so callbacks may re-entrantly
/// register/unregister providers, set persistent extmarks, or fire `LspTokenUpdate`.
pub(crate) fn invoke_native_on_win(win: i32, buf: i32, top: i32, bot: i32) {
    if ACTIVE_NATIVE_ON_WIN.get() == 0 {
        return;
    }
    let mut snapshot = ON_WIN_SNAPSHOT.with(|cell| {
        cell.try_borrow_mut()
            .map(|mut v| core::mem::take(&mut *v))
            .unwrap_or_default()
    });
    snapshot.clear();
    NATIVE_ON_WIN.with(|cell| {
        for (&ns, e) in cell.borrow().iter() {
            if !e.disabled {
                snapshot.push((ns, e.callback.clone(), e.error_count != 0));
            }
        }
    });
    for (ns, cb, had_error) in snapshot.drain(..) {
        let args = [
            Object::Int(i64::from(ns)),
            Object::Int(i64::from(win)),
            Object::Int(i64::from(buf)),
            Object::Int(i64::from(top)),
            Object::Int(i64::from(bot)),
        ];
        match cb.call(&args) {
            Ok(_) => {
                if had_error {
                    NATIVE_ON_WIN.with(|cell| {
                        if let Some(entry) = cell.borrow_mut().get_mut(&ns) {
                            entry.error_count = 0;
                        }
                    });
                }
            }
            Err(err) => {
                let should_report = NATIVE_ON_WIN.with(|cell| {
                    if let Some(entry) = cell.borrow_mut().get_mut(&ns) {
                        let report = entry.error_count < 3;
                        entry.error_count = entry.error_count.saturating_add(1);
                        if entry.error_count >= 3 && !entry.disabled {
                            entry.disabled = true;
                            ACTIVE_NATIVE_ON_WIN.set(ACTIVE_NATIVE_ON_WIN.get().saturating_sub(1));
                        }
                        report
                    } else {
                        false
                    }
                });
                if should_report {
                    crate::script::queue_error(
                        &format!("Error in decoration provider on_win (ns={ns})"),
                        &err.to_string(),
                    );
                }
            }
        }
    }
    ON_WIN_SNAPSHOT.with(|cell| {
        if let Ok(mut buf) = cell.try_borrow_mut()
            && buf.capacity() < snapshot.capacity()
        {
            *buf = snapshot;
        }
    });
}

pub use crate::value::abi_types::SyncWrap;

// `reovim_message_core_host` is defined in `message::retired`; this is the one
// re-export the rest of the crate names it through.
pub use crate::startup::globals_retired::curbuf;

/// Heap-pinned `Provider` slot so `*mut Provider` handles returned by `get_decor_provider`
/// stay at a stable address even if Lua callbacks reentrantly grow the outer `Vec`.
pub(crate) struct OwnedProvider(Box<Provider>);

impl OwnedProvider {
    fn new(namespace: i32) -> Self {
        Self(Box::new(Provider::new(namespace)))
    }

    #[inline]
    pub(crate) fn as_ref(&self) -> &Provider {
        &self.0
    }

    #[inline]
    pub(crate) fn as_mut(&mut self) -> &mut Provider {
        &mut self.0
    }

    #[inline]
    fn as_mut_ptr(&mut self) -> *mut Provider {
        self.0.as_mut() as *mut Provider
    }
}

/// Safe Rust registry of Lua decoration providers.
pub(crate) struct ProviderRegistry {
    items: Vec<OwnedProvider>,
}

impl ProviderRegistry {
    const fn new() -> Self {
        Self { items: Vec::new() }
    }

    pub(crate) fn len(&self) -> usize {
        self.items.len()
    }

    pub(crate) fn get(&self, index: usize) -> Option<&Provider> {
        self.items.get(index).map(OwnedProvider::as_ref)
    }

    pub(crate) fn get_mut(&mut self, index: usize) -> Option<&mut Provider> {
        self.items.get_mut(index).map(OwnedProvider::as_mut)
    }

    pub(crate) fn get_or_insert_mut(&mut self, namespace: i32) -> &mut Provider {
        if let Some(pos) = self
            .items
            .iter()
            .position(|item| item.as_ref().namespace == namespace)
        {
            return self.items[pos].as_mut();
        }
        self.items.push(OwnedProvider::new(namespace));
        self.items.last_mut().expect("just pushed").as_mut()
    }

    pub(crate) fn get_or_insert_ptr(&mut self, namespace: i32, force: bool) -> *mut Provider {
        for item in &mut self.items {
            if item.as_ref().namespace == namespace {
                return item.as_mut_ptr();
            }
        }
        if !force {
            return core::ptr::null_mut();
        }
        self.items.push(OwnedProvider::new(namespace));
        self.items.last_mut().expect("just pushed").as_mut_ptr()
    }

    pub(crate) fn invalidate_hl_caches(&mut self) {
        for item in &mut self.items {
            item.as_mut().hl_cached = false;
        }
    }

    pub(crate) fn has_active_line_or_range(&self) -> bool {
        self.items
            .iter()
            .any(|p| p.as_ref().is_active_line_or_range())
    }

    pub(crate) fn has_active_conceal_line(&self) -> bool {
        self.items
            .iter()
            .any(|p| p.as_ref().is_active_conceal_line())
    }

    pub(crate) fn drain_all(&mut self) -> Vec<OwnedProvider> {
        core::mem::take(&mut self.items)
    }
}

static DECOR_PROVIDERS: Mutex<ProviderRegistry> = Mutex::new(ProviderRegistry::new());

fn lock_providers() -> std::sync::MutexGuard<'static, ProviderRegistry> {
    DECOR_PROVIDERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(crate) fn provider_count() -> usize {
    lock_providers().len()
}

pub(crate) fn with_provider<R>(index: usize, f: impl FnOnce(&Provider) -> R) -> Option<R> {
    lock_providers().get(index).map(f)
}

pub(crate) fn with_provider_mut<R>(index: usize, f: impl FnOnce(&mut Provider) -> R) -> Option<R> {
    lock_providers().get_mut(index).map(f)
}

pub(crate) fn with_or_insert_provider_mut<R>(
    namespace: i32,
    f: impl FnOnce(&mut Provider) -> R,
) -> R {
    f(lock_providers().get_or_insert_mut(namespace))
}

pub(crate) fn get_or_insert_provider_ptr(namespace: i32, force: bool) -> *mut Provider {
    lock_providers().get_or_insert_ptr(namespace, force)
}

pub(crate) fn invalidate_all_provider_hl_caches() {
    lock_providers().invalidate_hl_caches();
}

pub(crate) fn has_active_lua_line_or_range() -> bool {
    lock_providers().has_active_line_or_range()
}

pub(crate) fn has_active_lua_conceal_line() -> bool {
    lock_providers().has_active_conceal_line()
}

pub(crate) fn drain_all_providers() -> Vec<OwnedProvider> {
    lock_providers().drain_all()
}

pub use crate::decoration::{
    reovim_decor_free_all_mem as decor_free_all_mem,
    reovim_decor_provider_invalidate_hl as decor_provider_invalidate_hl,
    reovim_decor_providers_invoke_buf as decor_providers_invoke_buf,
    reovim_decor_providers_invoke_end as decor_providers_invoke_end,
    reovim_decor_providers_invoke_line as decor_providers_invoke_line,
    reovim_decor_providers_invoke_range as decor_providers_invoke_range,
    reovim_decor_providers_invoke_spell as decor_providers_invoke_spell,
    reovim_decor_providers_invoke_win as decor_providers_invoke_win,
    reovim_decor_providers_start as decor_providers_start,
    reovim_get_decor_provider as get_decor_provider, reset_decor_provider,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::native::{NativeEvent, NativeResult, register};
    use std::cell::RefCell as StdRefCell;
    use std::rc::Rc;

    #[test]
    fn set_on_win_registers_invokes_five_args_and_clears() {
        assert!(set_on_win(0, None).is_err());

        let seen: Rc<StdRefCell<Vec<Vec<i64>>>> = Rc::new(StdRefCell::new(Vec::new()));
        let seen_cb = Rc::clone(&seen);
        let nref = register(move |ev: &NativeEvent| {
            if let NativeEvent::Call(args) = ev {
                let ints: Vec<i64> = args
                    .iter()
                    .map(|o| match o {
                        Object::Int(v) => *v,
                        _ => -999,
                    })
                    .collect();
                seen_cb.borrow_mut().push(ints);
            }
            NativeResult::Value(Object::Nil)
        });
        set_on_win(77, Some(ScriptFn::native(nref))).unwrap();
        assert!(has_native_on_win());

        invoke_native_on_win(1000, 1, 0, 40);
        assert_eq!(*seen.borrow(), vec![vec![77, 1000, 1, 0, 40]]);

        set_on_win(77, None).unwrap();
        invoke_native_on_win(1000, 1, 5, 50);
        assert_eq!(seen.borrow().len(), 1);
    }

    #[test]
    fn set_on_win_disables_after_three_errors() {
        let calls = Rc::new(StdRefCell::new(0u32));
        let calls_cb = Rc::clone(&calls);
        let nref = register(move |_ev: &NativeEvent| {
            *calls_cb.borrow_mut() += 1;
            NativeResult::Error(crate::script::ScriptError::new("boom"))
        });
        set_on_win(78, Some(ScriptFn::native(nref))).unwrap();
        for _ in 0..5 {
            invoke_native_on_win(1000, 1, 0, 10);
        }
        assert_eq!(*calls.borrow(), 3);
        set_on_win(78, None).unwrap();
    }

    #[test]
    fn set_on_range_registers_invokes_and_clears() {
        type OnRangeCall = (i32, i32, i32, i32, i32, i32);
        thread_local! {
            static SEEN: StdRefCell<Vec<OnRangeCall>> =
                const { StdRefCell::new(Vec::new()) };
        }
        fn cb(w: i32, b: i32, sr: i32, sc: i32, er: i32, ec: i32) {
            SEEN.with(|s| s.borrow_mut().push((w, b, sr, sc, er, ec)));
        }

        assert!(set_on_range(0, None).is_err());
        SEEN.with(|s| s.borrow_mut().clear());
        set_on_range(79, Some(cb)).unwrap();
        assert!(has_native_on_range());

        invoke_native_on_range(1000, 1, 5, 0, 6, 0);
        SEEN.with(|s| assert_eq!(*s.borrow(), vec![(1000, 1, 5, 0, 6, 0)]));

        set_on_range(79, None).unwrap();
        invoke_native_on_range(1000, 1, 6, 0, 7, 0);
        SEEN.with(|s| assert_eq!(s.borrow().len(), 1));
    }

    #[test]
    fn provider_registry_keeps_addresses_stable_and_tracks_active_flags() {
        let mut reg = ProviderRegistry::new();
        assert_eq!(reg.len(), 0);
        assert!(reg.get_or_insert_ptr(10, false).is_null());

        let p1 = reg.get_or_insert_ptr(10, true);
        assert!(!p1.is_null());
        assert_eq!(reg.len(), 1);
        assert_eq!(reg.get_or_insert_ptr(10, false), p1);

        // Grow well past initial Vec capacity; Box<Provider> address must not move.
        for ns in 11..40 {
            let _ = reg.get_or_insert_ptr(ns, true);
        }
        assert_eq!(reg.get_or_insert_ptr(10, false), p1);

        assert!(!reg.has_active_line_or_range());
        assert!(!reg.has_active_conceal_line());

        let p0 = reg.get_mut(0).expect("provider 0");
        p0.state = 1; // ACTIVE
        p0.line = 42;
        p0.hl_cached = true;
        assert!(reg.has_active_line_or_range());
        assert!(reg.has_active_conceal_line()); // conceal defaults to -1 (!= LUA_NOREF)

        reg.invalidate_hl_caches();
        assert!(!reg.get(0).expect("provider 0").hl_cached);

        let mut freed = Vec::new();
        reg.get_mut(0)
            .expect("provider 0")
            .clear_lua_refs(|r| freed.push(r));
        assert!(freed.contains(&42));
        assert!(!reg.has_active_line_or_range());

        let drained = reg.drain_all();
        assert_eq!(drained.len(), 30);
        assert_eq!(reg.len(), 0);
    }
}
