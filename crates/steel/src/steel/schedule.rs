//! Native Steel callbacks on the editor's deferred queue and `vim.on_key` hook.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::CStr;

use steel::steel_vm::builtin::{Arity, BuiltInModule, get_function_name};

use super::{SteelErr, SteelVal, error_text};
use crate::runtime_rs::uv::{self, steel::RootedCallback};

thread_local! {
    static ON_KEY_CALLBACKS: RefCell<BTreeMap<i64, (RootedCallback, usize)>> =
        const { RefCell::new(BTreeMap::new()) };
    static ON_KEY_RECURSIVE: Cell<bool> = const { Cell::new(false) };
}

fn schedule(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let [callback] = args else {
        return Err(super::runtime::generic("schedule: expected one argument"));
    };
    let callback = RootedCallback::new(callback)?;
    uv::steel::uv(uv::schedule(move || {
        if let Err(error) = callback.deferred(&[]) {
            crate::script::report_error("Steel schedule callback", &error_text(&error));
        }
    }))?;
    Ok(SteelVal::Void)
}

fn on_key(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let callback_arg = args
        .first()
        .ok_or_else(|| super::runtime::generic("on-key: expected at least one argument"))?;
    let removing = matches!(callback_arg, SteelVal::Void | SteelVal::BoolV(false));

    let requested_ns = match args.get(1) {
        None | Some(SteelVal::Void) | Some(SteelVal::BoolV(false)) => 0i64,
        Some(SteelVal::IntV(n)) => *n as i64,
        Some(_) => {
            return Err(super::runtime::generic(
                "on-key: namespace id must be an integer",
            ));
        }
    };

    if removing {
        if requested_ns > 0 {
            ON_KEY_CALLBACKS.with(|map| {
                map.borrow_mut().remove(&requested_ns);
            });
        }
        return Ok(SteelVal::Void);
    }

    let argument_count = match callback_arg {
        SteelVal::Closure(f) if !f.is_multi_arity() => f.arity().min(2),
        SteelVal::BoxedFunction(f) => f.get_arity().unwrap_or(2).min(2) as usize,
        SteelVal::FuncV(f) => match get_function_name(*f).map(|meta| meta.arity) {
            Some(Arity::Exact(n) | Arity::Range(_, n) | Arity::AtMost(n)) => n.min(2),
            _ => 2,
        },
        _ => 2,
    };
    let callback = RootedCallback::new(callback_arg)?;
    let ns_id = if requested_ns > 0 {
        requested_ns
    } else {
        let empty = crate::decoration::ApiString {
            data: c"".as_ptr().cast::<u8>().cast_mut(),
            size: 0,
        };
        // SAFETY: `empty` is a valid empty NUL-terminated string.
        unsafe { crate::api::extmark::entry_nvim_create_namespace(empty) }
    };

    ON_KEY_CALLBACKS.with(|map| {
        map.borrow_mut().insert(ns_id, (callback, argument_count));
    });
    Ok(SteelVal::IntV(ns_id as isize))
}

/// Runs registered Steel `on-key` callbacks for a single key event.
///
/// Passes the key and typed strings up to the callback’s accepted arity.
/// Returning `""` discards the key (returns `true`).
///
/// # Safety
/// `typed` must be null or point to a live NUL-terminated C string (already
/// unescaped by `reovim_lua_execute_on_key`).
pub(crate) unsafe fn execute_on_key(key: i32, typed: *mut u8) -> bool {
    let has_any = ON_KEY_CALLBACKS.with(|map| !map.borrow().is_empty());
    if !has_any || ON_KEY_RECURSIVE.get() {
        return false;
    }
    ON_KEY_RECURSIVE.set(true);

    let mut buffer = [0u8; 67];
    let length = unsafe {
        crate::keycodes::retired::entry_special_to_buf(
            key,
            *(&raw const crate::startup::globals_retired::mod_mask).cast::<i32>(),
            false,
            buffer.as_mut_ptr(),
        ) as usize
    };
    let key_str = String::from_utf8_lossy(&buffer[..length]).into_owned();
    let typed_str = if typed.is_null() {
        String::new()
    } else {
        // SAFETY: caller guarantees `typed` is a valid NUL-terminated C string.
        unsafe { CStr::from_ptr(typed.cast()) }
            .to_string_lossy()
            .into_owned()
    };

    let ns_ids: Vec<i64> = ON_KEY_CALLBACKS.with(|map| map.borrow().keys().copied().collect());
    let mut discard = false;

    for ns_id in ns_ids {
        let callback = ON_KEY_CALLBACKS.with(|map| {
            map.borrow()
                .get(&ns_id)
                .map(|(callback, argument_count)| (callback.ref_id(), *argument_count))
        });
        let Some((ref_id, argument_count)) = callback else {
            continue;
        };
        let call_args = [
            SteelVal::StringV(key_str.clone().into()),
            SteelVal::StringV(typed_str.clone().into()),
        ];
        match super::call_ref(ref_id, &call_args[..argument_count]) {
            Ok(SteelVal::StringV(s)) if s.is_empty() => {
                discard = true;
            }
            Ok(_) => {}
            Err(error) => {
                crate::script::report_error("Steel on_key callback", &error_text(&error));
                ON_KEY_CALLBACKS.with(|map| {
                    map.borrow_mut().remove(&ns_id);
                });
            }
        }
    }

    ON_KEY_RECURSIVE.set(false);
    discard
}

pub(super) fn module() -> BuiltInModule {
    let mut module = BuiltInModule::new("rvim/schedule-native");
    crate::steel::api::register_reference_fns(
        &mut module,
        &[
            ("schedule", schedule, Arity::Exact(1)),
            ("on-key", on_key, Arity::Range(1, 3)),
        ],
    );
    module
}
