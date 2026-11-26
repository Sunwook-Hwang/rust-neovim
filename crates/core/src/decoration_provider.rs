//! `decoration_provider.c` is not compiled under REOVIM_RUST_CORE: its C entry points, the
//! `decor_providers` vector, the `reovim_decor_provider_host` and
//! `reovim_decoration_diagnostic_host` tables and their two static callbacks live here.
//!
//! Non-pointer Host values are the C expressions of the retired initializers, written as
//! numbers with the expression in a comment; `tests/deco_retired_extmark_provider_verify.py`
//! checks every field against the C headers.
use crate::decoration::{self, Provider, ProviderHost, ProviderVec};
pub(crate) use crate::decoration_retired::reovim_decoration_host;
pub(crate) use crate::marktree::retired::REOVIM_MARKTREE_HOST as reovim_marktree_host;
pub(crate) use crate::script::{Object, ScriptFn};
pub(crate) use crate::startup::globals_retired::curbuf_splice_pending;
use core::cell::RefCell;
use core::ffi::c_void;
use std::collections::BTreeMap;

struct NativeOnWinEntry {
    callback: ScriptFn,
    error_count: u8,
    disabled: bool,
}

thread_local! {
    static NATIVE_ON_WIN: RefCell<BTreeMap<u32, NativeOnWinEntry>> =
        const { RefCell::new(BTreeMap::new()) };
}

/// Registers or clears a native/Steel/Lua `on_win` decoration provider callback for `ns` (E-18).
///
/// The callback receives 5 arguments matching `nvim_set_decoration_provider`'s `on_win`:
/// `[ns, win, buf, top, bot]` (0-based inclusive line numbers for `top` and `bot`).
/// Passing `None` unregisters `ns`.
#[allow(dead_code)] // Consumed by E-18 LSP semantic tokens follow-up.
pub(crate) fn set_on_win(ns: u32, callback: Option<ScriptFn>) -> Result<(), String> {
    if ns == 0 {
        return Err("Invalid namespace id: 0".to_string());
    }
    NATIVE_ON_WIN.with(|cell| {
        let mut map = cell.borrow_mut();
        match callback {
            Some(cb) => {
                map.insert(
                    ns,
                    NativeOnWinEntry {
                        callback: cb,
                        error_count: 0,
                        disabled: false,
                    },
                );
            }
            None => {
                map.remove(&ns);
            }
        }
    });
    Ok(())
}

/// Returns `true` if any active native `on_win` decoration provider is registered.
pub(crate) fn has_native_on_win() -> bool {
    NATIVE_ON_WIN.with(|cell| cell.borrow().values().any(|e| !e.disabled))
}

/// Invokes all active native `on_win` providers with `[ns, win, buf, top, bot]`.
///
/// Snapshots cloned `ScriptFn` handles before invoking so callbacks may re-entrantly
/// register/unregister providers, set persistent extmarks, or fire `LspTokenUpdate`.
pub(crate) fn invoke_native_on_win(win: i32, buf: i32, top: i32, bot: i32) {
    let snapshot: Vec<(u32, ScriptFn)> = NATIVE_ON_WIN.with(|cell| {
        cell.borrow()
            .iter()
            .filter(|(_, e)| !e.disabled)
            .map(|(&ns, e)| (ns, e.callback.clone()))
            .collect()
    });
    for (ns, cb) in snapshot {
        let args = [
            Object::Int(i64::from(ns)),
            Object::Int(i64::from(win)),
            Object::Int(i64::from(buf)),
            Object::Int(i64::from(top)),
            Object::Int(i64::from(bot)),
        ];
        match cb.call(&args) {
            Ok(_) => {
                NATIVE_ON_WIN.with(|cell| {
                    if let Some(entry) = cell.borrow_mut().get_mut(&ns) {
                        entry.error_count = 0;
                    }
                });
            }
            Err(err) => {
                let should_report = NATIVE_ON_WIN.with(|cell| {
                    if let Some(entry) = cell.borrow_mut().get_mut(&ns) {
                        let report = entry.error_count < 3;
                        entry.error_count = entry.error_count.saturating_add(1);
                        if entry.error_count >= 3 {
                            entry.disabled = true;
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
}

#[repr(transparent)]
pub struct SyncWrap<T>(pub T);
// SAFETY: the tables are immutable; their pointers name process-lifetime Native objects that
// are only used from the editor thread.
unsafe impl<T> Sync for SyncWrap<T> {}

// `reovim_message_core_host` is defined in `message::retired`; this is the one
// re-export the rest of the crate names it through.
pub(crate) use crate::message::retired::reovim_message_core_host;
pub(crate) use crate::startup::globals_retired::curbuf;

/// `static kvec_t(DecorProvider) decor_providers = KV_INITIAL_VALUE;`
pub(crate) static mut DECOR_PROVIDERS: ProviderVec = ProviderVec {
    size: 0,
    capacity: 0,
    items: core::ptr::null_mut(),
};

/// `&kv_a(decor_providers, index)` of the retired `reovim_provider_reserve`.
pub(crate) unsafe extern "C" fn reovim_provider_reserve(index: usize) -> *mut Provider {
    unsafe {
        let v = &raw mut DECOR_PROVIDERS;
        if (*v).capacity <= index {
            (*v).size = index + 1;
            // kv_roundup32
            let mut capacity = index;
            capacity |= capacity >> 1;
            capacity |= capacity >> 2;
            capacity |= capacity >> 4;
            capacity |= capacity >> 8;
            capacity |= capacity >> 16;
            capacity += 1;
            (*v).capacity = capacity;
            (*v).items =
                crate::allocation::xrealloc((*v).items.cast(), size_of::<Provider>() * capacity)
                    .cast();
        } else if (*v).size <= index {
            (*v).size = index + 1;
        }
        (*v).items.add(index)
    }
}

#[unsafe(export_name = "reovim_decor_provider_host")]
pub static REOVIM_DECOR_PROVIDER_HOST: SyncWrap<ProviderHost> = SyncWrap(ProviderHost(0));
const H: *const ProviderHost = &raw const REOVIM_DECOR_PROVIDER_HOST.0;

/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
pub unsafe extern "C" fn decor_providers_invoke_spell(
    wp: *mut c_void,
    start_row: i32,
    start_col: i32,
    end_row: i32,
    end_col: i32,
) {
    unsafe {
        decoration::reovim_decor_providers_invoke_spell(
            wp, start_row, start_col, end_row, end_col, H,
        )
    }
}
/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
pub unsafe extern "C" fn decor_providers_invoke_conceal_line(wp: *mut c_void, row: i32) -> bool {
    unsafe { decoration::reovim_decor_providers_invoke_conceal_line(wp, row, H) }
}
/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
pub unsafe extern "C" fn decor_providers_start() {
    unsafe { decoration::reovim_decor_providers_start(H) }
}
/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
pub unsafe extern "C" fn decor_providers_invoke_win(wp: *mut c_void) {
    unsafe { decoration::reovim_decor_providers_invoke_win(wp, H) }
}
/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
pub unsafe extern "C" fn decor_providers_invoke_line(wp: *mut c_void, row: i32) {
    unsafe { decoration::reovim_decor_providers_invoke_line(wp, row, H) }
}
/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
pub unsafe extern "C" fn decor_providers_invoke_range(
    wp: *mut c_void,
    start_row: i32,
    start_col: i32,
    end_row: i32,
    end_col: i32,
) {
    unsafe {
        decoration::reovim_decor_providers_invoke_range(
            wp, start_row, start_col, end_row, end_col, H,
        )
    }
}
/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
pub unsafe extern "C" fn decor_providers_invoke_buf(buf: *mut c_void) {
    unsafe { decoration::reovim_decor_providers_invoke_buf(buf, H) }
}
/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
pub unsafe extern "C" fn decor_providers_invoke_end() {
    unsafe { decoration::reovim_decor_providers_invoke_end(H) }
}
/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
pub unsafe extern "C" fn decor_provider_invalidate_hl() {
    unsafe { decoration::reovim_decor_provider_invalidate_hl(H) }
}
/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
pub unsafe extern "C" fn get_decor_provider(ns_id: i32, force: bool) -> *mut Provider {
    unsafe { decoration::reovim_get_decor_provider(ns_id, force, H) }
}

/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
pub unsafe extern "C" fn decor_provider_clear(p: *mut Provider) {
    unsafe { decoration::reovim_decor_provider_clear(p, H) }
}
/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
pub unsafe extern "C" fn decor_free_all_mem() {
    unsafe { decoration::reovim_decor_free_all_mem(H) }
}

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
}
