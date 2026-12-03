//! Owner A (3면): Steel callbacks behind editor slots (`Callback` kind 4, keymap and
//! user-command script refs, schedule, defer, on_key) and the `Object` boundary used
//! by `ScriptFn`.

use core::cell::{Cell, RefCell};
use std::collections::HashMap as StdHashMap;

use steel::gc::{Gc, ShareableMut};
use steel::rvals::{AsRefSteelVal, Custom, IntoSteelVal, SteelHashMap, SteelVector};
use steel::steel_vm::VmCore;
use steel::{HashMap, SteelErr, SteelVal};

use crate::decoration::ApiDict;
use crate::script::{Object, ScriptError, ScriptFn};

use super::runtime::generic;

type AutocmdMapTemplate = ([SteelVal; 7], HashMap<SteelVal, SteelVal>, SteelVal);

thread_local! {
    static FOREIGN_FACTORY: Cell<Option<i32>> = const { Cell::new(None) };
    static AUTOCMD_MAP_TEMPLATE: AutocmdMapTemplate = (
        ["id", "event", "file", "match", "buf", "data", "group"].map(|key| SteelVal::StringV(key.into())),
        HashMap::new(),
        SteelVal::StringV("".into()),
    );
    static EVENT_NAME_CACHE: RefCell<StdHashMap<usize, SteelVal>> = RefCell::new(StdHashMap::new());
    static CALLBACK_NAME_CACHE: RefCell<StdHashMap<usize, SteelVal>> =
        RefCell::new(StdHashMap::new());
}

const CALLBACK_STACK_CAP: usize = 12;

/// Intern static NUL-terminated callback names (`"lines"`, `"win"`, `"line"`, etc.) by pointer.
unsafe fn cached_callback_name(name: *const u8) -> SteelVal {
    let ptr = name as usize;
    CALLBACK_NAME_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache
            .entry(ptr)
            .or_insert_with(|| {
                // SAFETY: `name` is a static NUL-terminated C string from the dispatcher.
                let s = unsafe { core::ffi::CStr::from_ptr(name.cast()) }.to_string_lossy();
                SteelVal::StringV(s.as_ref().into())
            })
            .clone()
    })
}

/// Fast-path `ApiObject` -> `SteelVal` conversion for scalar callback args (`on_lines`/`on_win`).
#[inline]
unsafe fn api_object_to_steel_fast(item: &crate::decoration::ApiObject) -> SteelVal {
    // SAFETY: `item.kind` selects the active union field of `ApiObject`.
    unsafe {
        match item.kind {
            0 => SteelVal::Void,
            1 => SteelVal::BoolV(item.data.boolean),
            2 => SteelVal::IntV(item.data.integer as isize),
            _ => super::convert::object_to_steel(item),
        }
    }
}

/// Zero-allocation Steel callback dispatch directly from `(name, ApiArray)` into a stack slice.
unsafe fn call_ref_api_array(
    fast: bool,
    id: i32,
    name: *const u8,
    args: crate::decoration::ApiArray,
) -> Result<SteelVal, SteelErr> {
    let has_name = !name.is_null();
    let count = if args.items.is_null() { 0 } else { args.size };
    let total = count + usize::from(has_name);
    if total == 0 {
        return if fast {
            let _fast = crate::script::FastCallbackGuard::enter();
            super::call_ref_0(id)
        } else {
            super::call_ref_0(id)
        };
    }
    if total <= CALLBACK_STACK_CAP {
        let mut stack: [SteelVal; CALLBACK_STACK_CAP] = core::array::from_fn(|_| SteelVal::Void);
        let mut idx = 0;
        if has_name {
            // SAFETY: caller guarantees `name` is a static NUL-terminated C string.
            stack[idx] = unsafe { cached_callback_name(name) };
            idx += 1;
        }
        if count > 0 {
            // SAFETY: `args.items` holds `count` live `ApiObject` entries.
            let items = unsafe { core::slice::from_raw_parts(args.items, count) };
            for item in items {
                // SAFETY: each `item` is a live `ApiObject`.
                stack[idx] = unsafe { api_object_to_steel_fast(item) };
                idx += 1;
            }
        }
        return if fast {
            let _fast = crate::script::FastCallbackGuard::enter();
            super::call_ref_slice(id, &mut stack[..total])
        } else {
            super::call_ref_slice(id, &mut stack[..total])
        };
    }
    let mut steel_args = Vec::with_capacity(total);
    if has_name {
        // SAFETY: caller guarantees `name` is a static NUL-terminated C string.
        steel_args.push(unsafe { cached_callback_name(name) });
    }
    if count > 0 {
        // SAFETY: `args.items` holds `count` live `ApiObject` entries.
        let items = unsafe { core::slice::from_raw_parts(args.items, count) };
        for item in items {
            // SAFETY: each `item` is a live `ApiObject`.
            steel_args.push(unsafe { api_object_to_steel_fast(item) });
        }
    }
    if fast {
        let _fast = crate::script::FastCallbackGuard::enter();
        super::call_ref_vec(id, steel_args)
    } else {
        super::call_ref_vec(id, steel_args)
    }
}

#[derive(Clone, Debug)]
struct ForeignCallback {
    callback: ScriptFn,
    wrapper: Cell<Option<usize>>,
}
impl Custom for ForeignCallback {}

pub(super) fn clear_foreign_factory() {
    FOREIGN_FACTORY.set(None);
}

fn wrap_foreign_callback(callback: &ScriptFn) -> Result<SteelVal, SteelErr> {
    let factory = match FOREIGN_FACTORY.get() {
        Some(id) => id,
        None => {
            let compiled = match super::runtime::global(super::config_cache::BINDER_FOREIGN_GLOBAL)
            {
                Ok(compiled) => compiled,
                Err(_) => super::runtime::eval(
                    "(lambda (handle invoke) (lambda args (invoke handle args)))",
                    None,
                )?,
            };
            let id = super::register_ref(compiled)?;
            FOREIGN_FACTORY.set(Some(id));
            id
        }
    };
    let handle = ForeignCallback {
        callback: callback.clone(),
        wrapper: Cell::new(None),
    }
    .into_steelval()?;
    let wrapper = super::call_ref_vec(
        factory,
        vec![handle.clone(), SteelVal::BuiltIn(invoke_foreign_callback)],
    )?;
    ForeignCallback::as_ref(&handle)?
        .wrapper
        .set(wrapper.as_ptr_usize());
    Ok(wrapper)
}

fn invoke_foreign_callback(
    ctx: &mut VmCore<'_>,
    args: &[SteelVal],
) -> Option<Result<SteelVal, SteelErr>> {
    Some((|| {
        let [handle, SteelVal::ListV(values)] = args else {
            return Err(generic("invalid foreign callback invocation"));
        };
        let callback = ForeignCallback::as_ref(handle)?;
        let _vm = super::push_vm_core(ctx);
        let args = values
            .iter()
            .map(steel_to_object)
            .collect::<Result<Vec<_>, _>>()?;
        let result = callback
            .callback
            .call(&args)
            .map_err(|err| generic(err.message))?;
        object_to_steel(&result)
    })())
}

/// [`Object`] -> Steel. `Dict` becomes a hash map, `Array` a vector, `Nil` void.
pub fn object_to_steel(o: &Object) -> Result<SteelVal, SteelErr> {
    Ok(match o {
        Object::Nil => SteelVal::Void,
        Object::Bool(b) => SteelVal::BoolV(*b),
        Object::Int(i) => SteelVal::IntV(
            isize::try_from(*i).map_err(|_| generic("integer out of range for Steel"))?,
        ),
        Object::Float(f) => SteelVal::NumV(*f),
        Object::Str(s) => SteelVal::StringV(s.as_str().into()),
        Object::Array(items) => SteelVal::VectorV(SteelVector::from_iter(
            items
                .iter()
                .map(object_to_steel)
                .collect::<Result<Vec<_>, _>>()?,
        )),
        Object::Dict(pairs) => {
            let mut map = HashMap::with_capacity(pairs.len());
            for (k, v) in pairs {
                map.insert(SteelVal::StringV(k.as_str().into()), object_to_steel(v)?);
            }
            SteelVal::HashMapV(SteelHashMap::from(Gc::new(map)))
        }
        Object::Fn(f) => match f.engine() {
            crate::script::ScriptEngine::Steel => {
                super::refs::get(f.id()).ok_or_else(|| generic("stale Steel function reference"))?
            }
            _ => wrap_foreign_callback(f)?,
        },
    })
}

fn original_callback(value: &SteelVal) -> Option<ScriptFn> {
    let SteelVal::Closure(closure) = value else {
        return None;
    };
    let wrapper = value.as_ptr_usize()?;
    closure.captures().iter().find_map(|value| {
        let SteelVal::Custom(handle) = value else {
            return None;
        };
        let handle = handle.read();
        let foreign = handle.as_any_ref().downcast_ref::<ForeignCallback>()?;
        (foreign.wrapper.get() == Some(wrapper)).then(|| foreign.callback.clone())
    })
}

/// Steel -> [`Object`]. Procedures become [`ScriptFn`]s holding a new root.
pub fn steel_to_object(v: &SteelVal) -> Result<Object, SteelErr> {
    steel_to_object_with_literals(v, str::to_owned)
}

pub(crate) fn steel_to_object_with_literals(
    v: &SteelVal,
    literal: fn(&str) -> String,
) -> Result<Object, SteelErr> {
    convert_value(v, &mut Vec::new(), literal)
}

fn convert_value(
    v: &SteelVal,
    vectors: &mut Vec<usize>,
    literal: fn(&str) -> String,
) -> Result<Object, SteelErr> {
    Ok(match v {
        SteelVal::Void => Object::Nil,
        SteelVal::BoolV(b) => Object::Bool(*b),
        SteelVal::IntV(i) => Object::Int(*i as i64),
        SteelVal::NumV(f) => Object::Float(*f),
        SteelVal::CharV(c) => Object::Str(literal(c.encode_utf8(&mut [0; 4]))),
        SteelVal::StringV(s) => Object::Str(s.as_str().to_owned()),
        SteelVal::SymbolV(s) => Object::Str(literal(s.as_str())),
        SteelVal::VectorV(items) => Object::Array(
            items
                .iter()
                .map(|item| convert_value(item, vectors, literal))
                .collect::<Result<_, _>>()?,
        ),
        SteelVal::MutableVector(items) => {
            let identity = items.as_ptr_usize();
            if vectors.contains(&identity) {
                return Err(generic("cannot convert a cyclic Steel vector"));
            }
            vectors.push(identity);
            let result = items.borrow(|items| {
                items
                    .iter()
                    .map(|item| convert_value(item, vectors, literal))
                    .collect::<Result<_, _>>()
            });
            vectors.pop();
            Object::Array(result?)
        }
        SteelVal::ListV(items) => Object::Array(
            items
                .iter()
                .map(|item| convert_value(item, vectors, literal))
                .collect::<Result<_, _>>()?,
        ),
        SteelVal::HashMapV(map) => Object::Dict(
            map.iter()
                .map(|(k, v)| {
                    let key = match k {
                        SteelVal::StringV(s) => s.as_str().to_owned(),
                        SteelVal::SymbolV(s) => literal(s.as_str()),
                        SteelVal::IntV(i) => i.to_string(),
                        _ => return Err(generic("dictionary keys must be strings or symbols")),
                    };
                    Ok((key, convert_value(v, vectors, literal)?))
                })
                .collect::<Result<_, _>>()?,
        ),
        f if f.is_function() => Object::Fn(match original_callback(f) {
            Some(callback) => callback,
            None => ScriptFn::from_steel_ref(super::register_ref(f.clone())?),
        }),
        other => {
            return Err(generic(format!(
                "cannot convert {} to an editor value",
                type_name(other)
            )));
        }
    })
}

fn type_name(v: &SteelVal) -> &'static str {
    match v {
        SteelVal::CustomStruct(_) => "struct",
        SteelVal::Custom(_) => "custom value",
        SteelVal::PortV(_) => "port",
        _ => "value",
    }
}

/// # Safety
/// `args` is the live argument dictionary built by the autocmd dispatcher.
pub unsafe fn call_autocmd_ref(id: i32, args: ApiDict) -> bool {
    let result: Result<bool, SteelErr> = (|| {
        let (func, ignores_arg0) = super::refs::get_autocmd(id)
            .ok_or_else(|| generic(format!("invalid Steel ref {id}")))?;
        if ignores_arg0 {
            return Ok(matches!(
                super::runtime::call_value_1(func, SteelVal::Void)?,
                SteelVal::BoolV(true)
            ));
        }
        let args = AUTOCMD_MAP_TEMPLATE.with(
            |(keys, template, empty_str)| -> Result<SteelVal, SteelErr> {
                let mut map = template.new_from();
                // SAFETY: entries and keys are readable until we invoke the callback.
                for field in unsafe { core::slice::from_raw_parts(args.items, args.size) } {
                    // SAFETY: the dispatcher uses static NUL-terminated field names.
                    let index = match unsafe { crate::options::bytes(field.key.data) } {
                        b"id" => 0,
                        b"event" => 1,
                        b"file" => 2,
                        b"match" => 3,
                        b"buf" => 4,
                        b"data" => 5,
                        b"group" => 6,
                        _ => unreachable!("unexpected autocmd argument field"),
                    };
                    // SAFETY: the object is still live. Only data can contain arbitrary
                    // editor values, including callbacks owned by another engine.
                    let value = unsafe {
                        if index == 5 {
                            object_to_steel(&crate::script::api_object::from_api(&field.value))?
                        } else if index == 1 && field.value.kind == 4 {
                            let ptr = field.value.data.string.data as usize;
                            EVENT_NAME_CACHE.with(|cache| {
                                let mut cache = cache.borrow_mut();
                                cache
                                    .entry(ptr)
                                    .or_insert_with(|| {
                                        super::convert::object_to_steel(&field.value)
                                    })
                                    .clone()
                            })
                        } else if (index == 2 || index == 3)
                            && field.value.kind == 4
                            && field.value.data.string.size == 0
                        {
                            empty_str.clone()
                        } else {
                            super::convert::object_to_steel(&field.value)
                        }
                    };
                    map.insert(keys[index].clone(), value);
                }
                Ok(SteelVal::HashMapV(SteelHashMap::from(Gc::new(map))))
            },
        )?;
        Ok(matches!(
            super::runtime::call_value_1(func, args)?,
            SteelVal::BoolV(true)
        ))
    })();
    match result {
        Ok(detach) => detach,
        Err(error) => {
            crate::script::report_error("Steel callback", &super::error_text(&error));
            false
        }
    }
}

/// Call a user-command `complete(ArgLead CmdLine CursorPos)` function. Strings cross
/// byte-for-byte both ways; non-string items of the returned list are skipped.
pub fn call_user_complete(
    id: i32,
    pattern: &[u8],
    line: &[u8],
    column: i64,
) -> Result<Vec<Vec<u8>>, SteelErr> {
    use super::convert::{bytes_to_steel_string, steel_str_to_bytes};

    let args = vec![
        SteelVal::StringV(bytes_to_steel_string(pattern)),
        SteelVal::StringV(bytes_to_steel_string(line)),
        SteelVal::IntV(column as isize),
    ];
    let Object::Array(items) = steel_to_object(&super::call_ref_vec(id, args)?)? else {
        return Ok(Vec::new());
    };
    Ok(items
        .iter()
        .filter_map(|item| match item {
            Object::Str(word) => Some(steel_str_to_bytes(word).into_owned()),
            _ => None,
        })
        .collect())
}

/// Call a Steel ref and return its raw result; errors are reported, never raised.
fn call_ref_reported(id: i32, args: &[Object]) -> Option<SteelVal> {
    let result = if args.is_empty() {
        super::call_ref_0(id)
    } else if args.len() <= CALLBACK_STACK_CAP {
        let mut stack: [SteelVal; CALLBACK_STACK_CAP] = core::array::from_fn(|_| SteelVal::Void);
        let mut conv = Ok(());
        for (slot, arg) in stack.iter_mut().zip(args.iter()) {
            match object_to_steel(arg) {
                Ok(val) => *slot = val,
                Err(err) => {
                    conv = Err(err);
                    break;
                }
            }
        }
        conv.and_then(|()| super::call_ref_slice(id, &mut stack[..args.len()]))
    } else {
        args.iter()
            .map(object_to_steel)
            .collect::<Result<Vec<_>, _>>()
            .and_then(|args| super::call_ref_vec(id, args))
    };
    result
        .map_err(|error| {
            crate::script::report_error("Steel callback", &super::error_text(&error));
        })
        .ok()
}

/// Call a Steel ref whose result the host reads only as a flag or a scalar, or ignores.
/// Only nil, booleans, numbers and strings are converted; any other value (a pair, box,
/// struct, hash, closure) comes back as `Bool(true)`, an opaque truthy value, instead of
/// failing to convert and raising into the caller.
pub fn call_ref_scalar(id: i32, args: &[Object]) -> Result<Object, ScriptError> {
    let to_script = |e: SteelErr| ScriptError::new(super::runtime::error_text(&e));
    let args = args
        .iter()
        .map(object_to_steel)
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_script)?;
    Ok(match super::call_ref_vec(id, args).map_err(to_script)? {
        value @ (SteelVal::Void
        | SteelVal::BoolV(_)
        | SteelVal::IntV(_)
        | SteelVal::NumV(_)
        | SteelVal::StringV(_)) => steel_to_object(&value).map_err(to_script)?,
        _ => Object::Bool(true),
    })
}

pub fn call_ref_discard(id: i32, args: &[Object]) {
    call_ref_reported(id, args);
}

/// Call a detach-style callback (`nvim_buf_attach` on_lines/on_bytes/on_changedtick).
/// The return value is never converted: Scheme returns its last expression, so only an
/// explicit `#t` detaches and any other value is ignored.
pub fn call_ref_detaches(id: i32, args: &[Object]) -> bool {
    matches!(call_ref_reported(id, args), Some(SteelVal::BoolV(true)))
}

/// Zero-allocation `buf_updates` Steel dispatch (`on_lines`/`on_bytes`/`on_changedtick`/etc.).
///
/// # Safety
/// `name` is a static NUL-terminated C string; `args.items` holds `args.size` live `ApiObject`s.
pub unsafe fn call_buf_update_ref(
    id: i32,
    name: *const u8,
    args: crate::decoration::ApiArray,
    mode: i32,
) -> bool {
    // SAFETY: caller upholds `name` and `args` validity.
    match unsafe { call_ref_api_array(false, id, name, args) } {
        Ok(val) => mode != 0 && matches!(val, SteelVal::BoolV(true)),
        Err(error) => {
            crate::script::report_error("Steel callback", &super::error_text(&error));
            false
        }
    }
}

/// `ScriptFn::call` for the Steel engine.
pub fn call_ref_object(id: i32, args: &[Object]) -> Result<Object, ScriptError> {
    let to_script = |e: SteelErr| ScriptError::new(super::runtime::error_text(&e));
    let args = args
        .iter()
        .map(object_to_steel)
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_script)?;
    let result = super::call_ref_vec(id, args).map_err(to_script)?;
    steel_to_object(&result).map_err(to_script)
}

/// Dispatch a Steel callback stored behind a negative `LuaRef` slot (`< -2`),
/// matching `reovim_lua_call_ref_ctx` semantics for decoration providers,
/// `nvim_open_term` `on_input`, and any other `KeyDict_*` `LuaRef` callback.
///
/// # Safety
/// `name` (when non-null) is a valid NUL-terminated C string; `args.items`
/// holds `args.size` live `ApiObject` values; `arena` and `error` obey the
/// `reovim_lua_call_ref_ctx` contract.
pub unsafe fn call_lua_ref_compat(
    fast: bool,
    id: i32,
    name: *const u8,
    args: crate::decoration::ApiArray,
    mode: i32,
    arena: *mut crate::allocation::Arena,
    error: *mut crate::decoration::ApiError,
) -> crate::decoration::ApiObject {
    use core::ptr;

    use crate::api::helpers::{
        self, entry_api_set_error as api_set_error, reovim_api_helpers_host,
    };
    use crate::decoration::{ApiArray, ApiData, ApiError, ApiObject};

    let nil = ApiObject {
        kind: 0,
        data: ApiData { integer: 0 },
    };

    // SAFETY: caller guarantees `name` and `args` obey the `reovim_lua_call_ref_ctx` contract.
    let result = unsafe { call_ref_api_array(fast, id, name, args) };

    let val = match result {
        Ok(val) => val,
        Err(err) => {
            let text = super::error_text(&err);
            if !error.is_null() {
                let mut msg = text;
                msg.push('\0');
                // SAFETY: `error` is caller-owned and `msg` is NUL-terminated.
                unsafe {
                    api_set_error(error, 0, c"%s".as_ptr().cast(), msg.as_ptr());
                }
            } else if fast {
                crate::script::queue_error("Steel callback", &text);
            } else {
                crate::script::report_error("Steel callback", &text);
            }
            return nil;
        }
    };

    // Match `pop_result` in `lua/executor.rs`: `nil`/`void` returns `kObjectTypeNil`
    // for all modes except `mode == 3` (multi-return array).
    if mode != 3 && matches!(val, SteelVal::Void) {
        return nil;
    }

    let mut dummy = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    let err_out = if error.is_null() {
        &raw mut dummy
    } else {
        error
    };

    match mode {
        0 => {
            // SAFETY: `arena` and `err_out` are live for this call.
            let obj = unsafe { super::convert::steel_to_object(&val, arena, err_out) };
            if dummy.kind != -1 {
                // SAFETY: `dummy` is local and was populated by `steel_to_object`.
                unsafe { helpers::api_clear_error(&raw mut dummy) };
                return nil;
            }
            obj
        }
        1 => ApiObject {
            kind: 1,
            data: ApiData {
                boolean: !matches!(val, SteelVal::Void | SteelVal::BoolV(false)),
            },
        },
        2 => {
            // SAFETY: `err_out` is live.
            let slot = unsafe { super::convert::steel_to_keymap_ref(&val, err_out) };
            if dummy.kind != -1 {
                // SAFETY: `dummy` is local.
                unsafe { helpers::api_clear_error(&raw mut dummy) };
                return nil;
            }
            ApiObject {
                kind: 7,
                data: ApiData { lua_ref: slot },
            }
        }
        3 => {
            if matches!(val, SteelVal::Void) {
                return ApiObject {
                    kind: 5,
                    data: ApiData {
                        array: ApiArray {
                            size: 0,
                            capacity: 0,
                            items: ptr::null_mut(),
                        },
                    },
                };
            }
            // SAFETY: `arena` and `err_out` are live.
            unsafe {
                let mut arr = helpers::arena_array(&reovim_api_helpers_host, arena, 1);
                let item = super::convert::steel_to_object(&val, arena, err_out);
                if (*err_out).kind != -1 {
                    if dummy.kind != -1 {
                        helpers::api_clear_error(&raw mut dummy);
                    }
                    return nil;
                }
                arr.items.write(item);
                arr.size = 1;
                ApiObject {
                    kind: 5,
                    data: ApiData { array: arr },
                }
            }
        }
        _ => nil,
    }
}

#[cfg(test)]
mod tests {
    use crate::script::{Object, ScriptError, ScriptFn};

    use super::*;

    #[test]
    fn foreign_callback_retains_its_reference_and_can_reenter_steel() {
        super::super::register_script_hooks();
        let inner = super::super::eval_str("(lambda (value) (+ value 2))").unwrap();
        let inner = ScriptFn::from_steel_ref(super::super::register_ref(inner).unwrap());
        let native = ScriptFn::from_closure(move |args| inner.call(args));
        let callable = object_to_steel(&Object::Fn(native)).unwrap();
        assert!(matches!(
            steel_to_object(&callable),
            Ok(Object::Fn(f)) if f.engine() == crate::script::ScriptEngine::Native
        ));

        let result = super::super::runtime::call_value(callable.clone(), vec![SteelVal::IntV(40)]);
        assert_eq!(result.unwrap(), SteelVal::IntV(42));
        drop(callable);
        super::super::shutdown();
    }

    #[test]
    fn dropping_a_foreign_callback_releases_its_nested_steel_root() {
        super::super::register_script_hooks();
        // The first foreign callback registers the factory ref (`FOREIGN_FACTORY`), which
        // lives until shutdown. Create it before taking the baseline.
        drop(object_to_steel(&Object::Fn(ScriptFn::from_closure(|_| Ok(Object::Nil)))).unwrap());
        let inner = super::super::eval_str("(lambda () 42)").unwrap();
        let baseline = super::super::live_ref_count();
        let inner = ScriptFn::from_steel_ref(super::super::register_ref(inner).unwrap());
        let native = ScriptFn::from_closure(move |args| inner.call(args));
        let callable = object_to_steel(&Object::Fn(native)).unwrap();
        let reference = super::super::register_ref(callable).unwrap();

        super::super::free_ref(reference);

        assert_eq!(super::super::live_ref_count(), baseline);
        super::super::shutdown();
    }

    #[test]
    fn foreign_callback_errors_return_to_steel() {
        let err = ScriptFn::from_closure(|_| Err(ScriptError::new("failed native callback")));
        let callable = object_to_steel(&Object::Fn(err)).unwrap();
        let result = super::super::runtime::call_value(callable.clone(), vec![]).unwrap_err();
        assert!(result.to_string().contains("failed native callback"));
        assert_eq!(
            super::super::eval_str("(+ 40 2)").unwrap(),
            SteelVal::IntV(42)
        );
        drop(callable);
        super::super::shutdown();
    }

    #[test]
    fn autocmd_ignores_arg0_detection_is_sound() {
        let unused = super::super::eval_str("(lambda (_) 42)").unwrap();
        let used = super::super::eval_str("(lambda (ev) ev)").unwrap();
        let captured = super::super::eval_str("(lambda (ev) (lambda () ev))").unwrap();
        let zero_arg = super::super::eval_str("(lambda () 42)").unwrap();
        let sub_imm = super::super::eval_str("(lambda (n) (- n 1))").unwrap();
        let add_imm = super::super::eval_str("(lambda (n) (+ n 1))").unwrap();
        let lte_imm = super::super::eval_str("(lambda (n) (if (<= n 1) 0 1))").unwrap();

        let id_unused = super::super::register_ref(unused).unwrap();
        let id_used = super::super::register_ref(used).unwrap();
        let id_captured = super::super::register_ref(captured).unwrap();
        let id_zero = super::super::register_ref(zero_arg).unwrap();
        let id_sub = super::super::register_ref(sub_imm).unwrap();
        let id_add = super::super::register_ref(add_imm).unwrap();
        let id_lte = super::super::register_ref(lte_imm).unwrap();

        assert!(super::super::refs::get_autocmd(id_unused).unwrap().1);
        assert!(!super::super::refs::get_autocmd(id_used).unwrap().1);
        assert!(!super::super::refs::get_autocmd(id_captured).unwrap().1);
        assert!(!super::super::refs::get_autocmd(id_zero).unwrap().1);
        assert!(!super::super::refs::get_autocmd(id_sub).unwrap().1);
        assert!(!super::super::refs::get_autocmd(id_add).unwrap().1);
        assert!(!super::super::refs::get_autocmd(id_lte).unwrap().1);

        super::super::free_ref(id_unused);
        super::super::free_ref(id_used);
        super::super::free_ref(id_captured);
        super::super::free_ref(id_zero);
        super::super::free_ref(id_sub);
        super::super::free_ref(id_add);
        super::super::free_ref(id_lte);
        super::super::shutdown();
    }
}
