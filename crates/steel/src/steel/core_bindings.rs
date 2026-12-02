//! Native Steel bindings for `vim` core functions (`rvim/core-native`):
//! `in-fast-event?`, `stricmp`, `str-utf-pos`, `str-utf-start`, `str-utf-end`,
//! `str-byteindex`, `str-utfindex`, `rpcnotify`, `rpcrequest`, `ui-attach`,
//! and `ui-detach` (zero Lua bridge).

#![allow(dead_code)]

use core::ffi::CStr;
use core::ptr;
use core::slice;

use steel::rerrs::ErrorKind;
use steel::steel_vm::VmCore;
use steel::steel_vm::builtin::{
    Arity, BuiltInFunctionType, BuiltInModule, NativeFunctionDefinition,
};
use steel::{SteelErr, SteelVal};

use crate::allocation;
use crate::api::helpers::entry_api_set_error as api_set_error;
use crate::decoration::{ApiArray, ApiData, ApiError, ApiObject};
use crate::steel::convert::{
    ArenaGuard, api_error_to_steel, object_to_steel, steel_str_to_bytes, steel_to_object,
};

const ERROR_NONE: i32 = -1;
pub(crate) use crate::script::steel_hooks::STEEL_UI_REF_OFFSET;

#[inline]
pub(crate) fn encode_steel_ui_ref(steel_ref: i32) -> i32 {
    -(steel_ref + STEEL_UI_REF_OFFSET)
}

// ---------------------------------------------------------------------------
// UI attach / detach (`vim.ui_attach`, `vim.ui_detach`)
// ---------------------------------------------------------------------------

/// Invoke a Steel `ui-attach` callback from `crate::ui::invoke_event`.
///
/// # Safety
/// Called on the main editor thread with valid `name`, `args`, and `error` pointers.
pub(crate) unsafe fn invoke_ui_event(
    fast: bool,
    steel_ref: i32,
    name: *const u8,
    args: ApiArray,
    error: *mut ApiError,
) -> ApiObject {
    // SAFETY: `name` is a valid NUL-terminated C string from the UI event dispatcher.
    let event_name = unsafe { CStr::from_ptr(name.cast()) }
        .to_string_lossy()
        .into_owned();
    let mut call_args = Vec::with_capacity(args.size + 1);
    call_args.push(SteelVal::StringV(event_name.into()));
    if !args.items.is_null() && args.size > 0 {
        // SAFETY: `args` contains `args.size` initialized `ApiObject` entries.
        let slice = unsafe { slice::from_raw_parts(args.items, args.size) };
        for item in slice {
            // SAFETY: Each item is a valid `ApiObject`.
            call_args.push(unsafe { object_to_steel(item) });
        }
    }

    let result = if fast {
        crate::steel::call_ref_fast(steel_ref, &call_args)
    } else {
        crate::steel::call_ref(steel_ref, &call_args)
    };

    match result {
        Ok(val) => {
            let truthy = !matches!(val, SteelVal::BoolV(false) | SteelVal::Void);
            ApiObject {
                kind: 1,
                data: ApiData { boolean: truthy },
            }
        }
        Err(err) => {
            let mut msg = crate::steel::error_text(&err);
            msg.push('\0');
            // SAFETY: `error` is caller-owned and `msg` is NUL-terminated.
            unsafe {
                api_set_error(error, 0, c"%s".as_ptr().cast(), msg.as_ptr());
            }
            ApiObject {
                kind: 0,
                data: ApiData { integer: 0 },
            }
        }
    }
}

fn steel_ui_attach(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let [ns_val, opts_val, cb_val] = args else {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "ui-attach: expected 3 arguments (ns-id opts callback)".into(),
        ));
    };
    let SteelVal::IntV(ns_int) = ns_val else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "ui-attach: ns-id must be an integer".into(),
        ));
    };
    let namespace = *ns_int as u32;
    // SAFETY: Main editor thread; checks whether `namespace` is initialized.
    if !unsafe { crate::api::incoming::reovim_api_direct_ns_initialized(namespace) } {
        return Err(SteelErr::new(ErrorKind::Generic, "invalid ns_id".into()));
    }
    let SteelVal::HashMapV(opts_map) = opts_val else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "ui-attach: opts must be a hash".into(),
        ));
    };
    if !cb_val.is_function() {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "ui-attach: callback must be a procedure".into(),
        ));
    }

    let mut widgets = [false; 5];
    let mut any = false;
    for (k, v) in opts_map.iter() {
        let key_bytes = match k {
            SteelVal::StringV(s) => s.as_bytes(),
            SteelVal::SymbolV(s) => s.as_bytes(),
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "ui-attach: option keys must be strings".into(),
                ));
            }
        };
        let enabled = !matches!(v, SteelVal::BoolV(false) | SteelVal::Void);
        if key_bytes == b"set_cmdheight" {
            // SAFETY: Main editor thread; `ui_refresh_cmdheight` is a bool global.
            unsafe {
                *(&raw mut crate::startup::globals_retired::ui_refresh_cmdheight).cast::<bool>() =
                    enabled;
            }
            continue;
        }
        let mut found = false;
        for (index, widget) in widgets.iter_mut().enumerate() {
            // SAFETY: `ui_ext_names` holds at least 5 valid NUL-terminated C strings.
            let ext_name = unsafe {
                let ptr = *(&raw const crate::startup::globals_retired::ui_ext_names)
                    .cast::<*const u8>()
                    .add(index);
                CStr::from_ptr(ptr.cast()).to_bytes()
            };
            if key_bytes == ext_name {
                if enabled {
                    any = true;
                }
                *widget = enabled;
                found = true;
                break;
            }
        }
        if !found {
            let key_str = String::from_utf8_lossy(key_bytes);
            return Err(SteelErr::new(
                ErrorKind::Generic,
                format!("Unexpected key: {key_str}"),
            ));
        }
    }
    if !any {
        return Err(SteelErr::new(
            ErrorKind::Generic,
            "opts table must contain at least one 'true' ext_widget".into(),
        ));
    }

    let steel_ref = crate::steel::register_ref(cb_val.clone())?;
    let encoded = encode_steel_ui_ref(steel_ref);
    // SAFETY: Main editor thread; `widgets` has 5 booleans and ownership of `encoded` transfers.
    unsafe {
        crate::ui::retired::ui_add_cb(namespace, encoded, widgets.as_ptr());
        *(&raw mut crate::startup::globals_retired::ui_refresh_cmdheight).cast::<bool>() = true;
    }
    Ok(SteelVal::Void)
}

fn steel_ui_detach(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let [ns_val] = args else {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "ui-detach: expected 1 argument (ns-id)".into(),
        ));
    };
    let SteelVal::IntV(ns_int) = ns_val else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "ui-detach: ns-id must be an integer".into(),
        ));
    };
    let namespace = *ns_int as u32;
    // SAFETY: Main editor thread; checks namespace validity and detaches if present.
    if !unsafe { crate::api::incoming::reovim_api_direct_ns_initialized(namespace) } {
        return Err(SteelErr::new(ErrorKind::Generic, "invalid ns_id".into()));
    }
    // SAFETY: Main editor thread; `ui_remove_cb` frees the callback ref and updates extensions.
    unsafe {
        crate::ui::retired::ui_remove_cb(namespace, false);
    }
    Ok(SteelVal::Void)
}

// ---------------------------------------------------------------------------
// Fast event & string/UTF-8 helpers
// ---------------------------------------------------------------------------

fn steel_in_fast_event(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if !args.is_empty() {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "in-fast-event?: expected 0 arguments".into(),
        ));
    }
    Ok(SteelVal::BoolV(!crate::steel::is_deferred_safe()))
}

fn steel_stricmp(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let [a_val, b_val] = args else {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "stricmp: expected 2 arguments (a b)".into(),
        ));
    };
    let (SteelVal::StringV(a), SteelVal::StringV(b)) = (a_val, b_val) else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "stricmp: arguments must be strings".into(),
        ));
    };
    // Match `reovim_lua_std_stricmp`: compare NUL-delimited segments with `mb_stricmp`.
    let a = steel_str_to_bytes(a.as_str());
    let b = steel_str_to_bytes(b.as_str());
    let mut left_buf = Vec::with_capacity(a.len() + 1);
    left_buf.extend_from_slice(&a);
    left_buf.push(0);
    let mut right_buf = Vec::with_capacity(b.len() + 1);
    right_buf.extend_from_slice(&b);
    right_buf.push(0);

    let mut left = &left_buf[..a.len()];
    let mut right = &right_buf[..b.len()];
    let result: i32;
    loop {
        let nul_left = left.iter().position(|&ch| ch == 0);
        let nul_right = right.iter().position(|&ch| ch == 0);
        // SAFETY: Both `left` and `right` are slices into NUL-terminated buffers.
        let compared =
            unsafe { crate::value::mbyte::retired::mb_stricmp(left.as_ptr(), right.as_ptr()) };
        if compared != 0 {
            result = compared;
            break;
        }
        if nul_left.is_some() != nul_right.is_some() {
            result = i32::from(nul_left.is_some()) - i32::from(nul_right.is_some());
            break;
        }
        if let (Some(na), Some(nb)) = (nul_left, nul_right) {
            left = &left[na + 1..];
            right = &right[nb + 1..];
        } else {
            result = 0;
            break;
        }
    }
    Ok(SteelVal::IntV(result.signum() as isize))
}

fn steel_str_utf_pos(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let [s_val] = args else {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "str-utf-pos: expected 1 argument (str)".into(),
        ));
    };
    let SteelVal::StringV(s) = s_val else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "str-utf-pos: argument must be a string".into(),
        ));
    };
    let bytes = steel_str_to_bytes(s.as_str());
    let len = bytes.len();
    let mut positions = Vec::new();
    let mut index = 0usize;
    while index < len && bytes[index] != 0 {
        // SAFETY: `bytes.as_ptr().add(index)` is valid for `len - index` bytes.
        let size = unsafe {
            crate::utf8::reovim_utf_ptr2len_len(bytes.as_ptr().add(index), (len - index) as i32)
        };
        positions.push(SteelVal::IntV((index + 1) as isize));
        index += size.max(1) as usize;
    }
    Ok(SteelVal::ListV(positions.into()))
}

fn steel_str_utf_bound(args: &[SteelVal], is_end: bool) -> Result<SteelVal, SteelErr> {
    let [s_val, idx_val] = args else {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "str-utf-start/end: expected 2 arguments (str index)".into(),
        ));
    };
    let SteelVal::StringV(s) = s_val else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "str-utf-start/end: first argument must be a string".into(),
        ));
    };
    let SteelVal::IntV(offset) = idx_val else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "str-utf-start/end: second argument must be an integer".into(),
        ));
    };
    let bytes = steel_str_to_bytes(s.as_str());
    let len = bytes.len();
    if *offset <= 0 || (*offset as usize) > len {
        return Err(SteelErr::new(
            ErrorKind::Generic,
            "index out of range".into(),
        ));
    }
    let index = (*offset - 1) as usize;
    // SAFETY: `index < len`, so `bytes.as_ptr()` and `bytes.as_ptr().add(index)` are in bounds.
    let b = unsafe {
        crate::text_unicode::reovim_text_cp_bounds(
            bytes.as_ptr(),
            bytes.as_ptr().add(index),
            (len - index) as i32,
        )
    };
    let val = if is_end {
        isize::from(b.end_off) - 1
    } else {
        -isize::from(b.begin_off)
    };
    Ok(SteelVal::IntV(val))
}

fn steel_str_utf_start(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    steel_str_utf_bound(args, false)
}

fn steel_str_utf_end(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    steel_str_utf_bound(args, true)
}

fn steel_str_byteindex(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() < 3 || args.len() > 4 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "str-byteindex: expected 3 or 4 arguments (s encoding index [strict-indexing])".into(),
        ));
    }
    let SteelVal::StringV(s) = &args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "str-byteindex: s must be a string".into(),
        ));
    };
    let SteelVal::StringV(enc) = &args[1] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "str-byteindex: encoding must be a string".into(),
        ));
    };
    let SteelVal::IntV(index) = args[2] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "str-byteindex: index must be an integer".into(),
        ));
    };
    let strict = match args.get(3) {
        None | Some(SteelVal::Void) => true,
        Some(SteelVal::BoolV(b)) => *b,
        Some(_) => {
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                "str-byteindex: strict-indexing must be a boolean".into(),
            ));
        }
    };
    let bytes = steel_str_to_bytes(s.as_str());
    let len = bytes.len();
    if index == 0 || len == 0 {
        return Ok(SteelVal::IntV(0));
    }
    if index < 0 {
        return if strict {
            Err(SteelErr::new(
                ErrorKind::Generic,
                "index out of range".into(),
            ))
        } else {
            Ok(SteelVal::IntV(len as isize))
        };
    }
    match enc.as_str() {
        "utf-8" => {
            if (index as usize) > len {
                if strict {
                    Err(SteelErr::new(
                        ErrorKind::Generic,
                        "index out of range".into(),
                    ))
                } else {
                    Ok(SteelVal::IntV(len as isize))
                }
            } else {
                Ok(SteelVal::IntV(index))
            }
        }
        "utf-16" | "utf-32" => {
            let utf16 = enc.as_str() == "utf-16";
            // SAFETY: `bytes` is valid for `len` bytes.
            let res = unsafe {
                crate::text_unicode::reovim_text_utf_index(
                    bytes.as_ptr(),
                    len,
                    index as usize,
                    utf16,
                )
            };
            if res == -1 {
                if strict {
                    Err(SteelErr::new(
                        ErrorKind::Generic,
                        "index out of range".into(),
                    ))
                } else {
                    Ok(SteelVal::IntV(len as isize))
                }
            } else {
                Ok(SteelVal::IntV(res))
            }
        }
        _ => Err(SteelErr::new(
            ErrorKind::Generic,
            format!("invalid encoding: {enc}"),
        )),
    }
}

fn steel_str_utfindex(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() < 2 || args.len() > 4 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "str-utfindex: expected 2 to 4 arguments (s encoding [index [strict-indexing]])".into(),
        ));
    }
    let SteelVal::StringV(s) = &args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "str-utfindex: s must be a string".into(),
        ));
    };
    let SteelVal::StringV(enc) = &args[1] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "str-utfindex: encoding must be a string".into(),
        ));
    };
    let bytes = steel_str_to_bytes(s.as_str());
    let len = bytes.len();
    let (index_opt, default_strict) = match args.get(2) {
        None | Some(SteelVal::Void) | Some(SteelVal::BoolV(false)) => (None, false),
        Some(SteelVal::IntV(n)) => (Some(*n), true),
        Some(_) => {
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                "str-utfindex: index must be an integer".into(),
            ));
        }
    };
    let strict = match args.get(3) {
        None | Some(SteelVal::Void) => default_strict,
        Some(SteelVal::BoolV(b)) => *b,
        Some(_) => {
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                "str-utfindex: strict-indexing must be a boolean".into(),
            ));
        }
    };
    let index = match index_opt {
        None => len,
        Some(0) => return Ok(SteelVal::IntV(0)),
        Some(n) if n < 0 => {
            return Err(SteelErr::new(
                ErrorKind::Generic,
                "index out of range".into(),
            ));
        }
        Some(n) if (n as usize) > len => {
            if strict {
                return Err(SteelErr::new(
                    ErrorKind::Generic,
                    "index out of range".into(),
                ));
            }
            len
        }
        Some(n) => n as usize,
    };

    match enc.as_str() {
        "utf-8" => Ok(SteelVal::IntV(index as isize)),
        "utf-16" | "utf-32" => {
            let mut points = 0usize;
            let mut units = 0usize;
            // SAFETY: `index <= len`, so `bytes.as_ptr()` is valid for `index` bytes.
            unsafe {
                crate::text_unicode::reovim_text_utflen(
                    bytes.as_ptr(),
                    index,
                    &mut points,
                    &mut units,
                );
            }
            Ok(SteelVal::IntV(if enc.as_str() == "utf-16" {
                units as isize
            } else {
                points as isize
            }))
        }
        _ => Err(SteelErr::new(
            ErrorKind::Generic,
            format!("invalid encoding: {enc}"),
        )),
    }
}

// ---------------------------------------------------------------------------
// RPC (`vim.rpcnotify`, `vim.rpcrequest`)
// ---------------------------------------------------------------------------

fn steel_rpc_common(args: &[SteelVal], request: bool) -> Result<SteelVal, SteelErr> {
    if args.len() < 2 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "rpc: expected at least 2 arguments (channel method ...)".into(),
        ));
    }
    if request && !crate::steel::is_deferred_safe() {
        return Err(SteelErr::new(
            ErrorKind::Generic,
            "E5560: rpcrequest must not be called in a fast event context".into(),
        ));
    }
    let SteelVal::IntV(chan_i) = args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "rpc: channel must be an integer".into(),
        ));
    };
    let channel = chan_i as u64;
    let SteelVal::StringV(method) = &args[1] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "rpc: method must be a string".into(),
        ));
    };
    let mut method_c = Vec::with_capacity(method.len() + 1);
    method_c.extend_from_slice(method.as_bytes());
    method_c.push(0);

    let extra = &args[2..];
    let mut error = ApiError {
        kind: ERROR_NONE,
        message: ptr::null_mut(),
    };
    let mut arena = ArenaGuard::new();
    let count = extra.len();
    let mut items_vec: Vec<ApiObject> = Vec::with_capacity(count);
    for val in extra {
        // SAFETY: `arena` and `error` are stack-owned and live for the call.
        let obj = unsafe { steel_to_object(val, arena.as_mut_ptr(), &mut error) };
        if error.kind != ERROR_NONE {
            // SAFETY: `error` is stack-owned.
            return Err(unsafe { api_error_to_steel(&mut error, ptr::null()) });
        }
        items_vec.push(obj);
    }
    let api_args = ApiArray {
        size: items_vec.len(),
        capacity: items_vec.capacity(),
        items: if items_vec.is_empty() {
            ptr::null_mut()
        } else {
            items_vec.as_mut_ptr()
        },
    };

    if request {
        let mut memory: *mut allocation::Block = ptr::null_mut();
        // SAFETY: Main editor thread; `method_c`, `api_args`, `memory`, `error` are valid.
        let result = unsafe {
            crate::event::rpc_channel::retired::rpc_send_call(
                channel,
                method_c.as_ptr(),
                api_args,
                &mut memory,
                &mut error,
            )
        };
        if error.kind != ERROR_NONE {
            // SAFETY: `error` is stack-owned.
            return Err(unsafe { api_error_to_steel(&mut error, ptr::null()) });
        }
        // SAFETY: `result` is a well-formed `ApiObject` allocated in `memory`.
        let out = unsafe { object_to_steel(&result) };
        if !memory.is_null() {
            // SAFETY: `memory` was returned by `rpc_send_call` from the global allocator host.
            unsafe {
                allocation::reovim_arena_mem_free(
                    memory,
                    crate::api::helpers::helpers_hf::allocation(),
                );
            }
        }
        Ok(out)
    } else {
        // SAFETY: Main editor thread; `method_c` and `api_args` remain live for the call.
        let sent = unsafe {
            crate::event::rpc_channel::retired::rpc_send_event(channel, method_c.as_ptr(), api_args)
        };
        if !sent {
            return Err(SteelErr::new(
                ErrorKind::Generic,
                format!("Invalid channel: {channel}"),
            ));
        }
        Ok(SteelVal::Void)
    }
}

fn steel_rpcnotify(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    steel_rpc_common(args, false)
}

fn steel_rpcrequest(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal, SteelErr>> {
    let _guard = crate::steel::push_vm_core(ctx);
    Some(steel_rpc_common(args, true))
}

// ---------------------------------------------------------------------------
// Module builder
// ---------------------------------------------------------------------------

fn steel_loader_enable(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let [SteelVal::BoolV(enable), SteelVal::StringV(path)] = args else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "loader-enable! expects a boolean and cache directory".into(),
        ));
    };
    #[cfg(not(test))]
    {
        // SAFETY: Steel calls this on the editor thread that owns the main Lua state.
        let ok = unsafe { reovim_lua::lua::set_loader_enabled(*enable, path.as_str()) };
        if !ok {
            return Err(SteelErr::new(
                ErrorKind::Generic,
                "could not configure the native Lua loader".into(),
            ));
        }
    }
    #[cfg(test)]
    let _ = (enable, path);
    Ok(SteelVal::Void)
}

fn steel_loader_enabled(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    #[cfg(not(test))]
    let enabled = reovim_lua::lua::loader_enabled();
    #[cfg(test)]
    let enabled = false;
    Ok(SteelVal::BoolV(enabled))
}

pub(crate) fn build_core_native_module() -> BuiltInModule {
    let mut module = BuiltInModule::new("rvim/core-native");
    crate::steel::api::register_reference_fns(
        &mut module,
        &[
            (
                "in-fast-event?",
                steel_in_fast_event as fn(&[SteelVal]) -> Result<SteelVal, SteelErr>,
                Arity::Exact(0),
            ),
            ("stricmp", steel_stricmp, Arity::Exact(2)),
            ("str-utf-pos", steel_str_utf_pos, Arity::Exact(1)),
            ("str-utf-start", steel_str_utf_start, Arity::Exact(2)),
            ("str-utf-end", steel_str_utf_end, Arity::Exact(2)),
            ("str-byteindex", steel_str_byteindex, Arity::Range(3, 4)),
            ("str-utfindex", steel_str_utfindex, Arity::Range(2, 4)),
            ("loader-enable!", steel_loader_enable, Arity::Exact(2)),
            ("loader-enabled?", steel_loader_enabled, Arity::Exact(0)),
            ("rpcnotify", steel_rpcnotify, Arity::AtLeast(2)),
            ("ui-attach", steel_ui_attach, Arity::Exact(3)),
            ("ui-detach", steel_ui_detach, Arity::Exact(1)),
        ],
    );
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "rpcrequest",
        aliases: &[],
        func: BuiltInFunctionType::Context(steel_rpcrequest),
        arity: Arity::AtLeast(2),
        doc: None,
        is_const: false,
        signature: None,
    });
    module
}
