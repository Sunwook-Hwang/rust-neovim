//! Object conversion extends the existing Rust iterative typval walker.
use super::{
    builder::{Node, NodeStack, Slots},
    helpers,
};
use crate::decoration::{ApiData, ApiObject as Object, ApiString as String};
use crate::{
    allocation::{self, Arena},
    event_args::{self, ApiValue, ContentMut},
    value::{
        self, Payload, Value,
        expression::evaluator::{parser::encoding, userfunc},
    },
};
use core::{ffi::CStr, ptr};

pub(crate) struct Context<'a> {
    stack: NodeStack,
    arena: Option<&'a mut Arena>,
    reuse: bool,
}

impl Context<'_> {
    fn push(&mut self, object: Object) {
        self.stack.push(Node::Value(object));
    }

    fn push_text(&mut self, bytes: &[u8]) {
        let object = bytes_to_object(self.arena.as_deref_mut(), self.reuse, bytes);
        self.push(object);
    }
}

/// A string object: with `reuse` it borrows `bytes`, which must then outlive the object.
fn bytes_to_object(arena: Option<&mut Arena>, reuse: bool, bytes: &[u8]) -> Object {
    let string = if !reuse {
        helpers::arena_bytes(arena, bytes)
    } else if bytes.is_empty() {
        api_string(c"")
    } else {
        String {
            data: bytes.as_ptr().cast_mut(),
            size: bytes.len(),
        }
    };
    Object {
        kind: 4,
        data: ApiData { string },
    }
}
const fn api_string(literal: &'static CStr) -> String {
    String {
        data: literal.as_ptr().cast_mut().cast(),
        size: literal.count_bytes(),
    }
}
fn list_between(ctx: &mut Context, expect_full: bool) {
    let child = ctx.stack.pop();
    ctx.stack
        .last_mut()
        .push_element(child.finish(), expect_full);
}
fn after_key(ctx: &mut Context) {
    let key = match ApiValue::decode(&ctx.stack.pop().finish()) {
        Some(ApiValue::String(key)) => *key,
        _ => api_string(c"__INVALID_KEY__"),
    };
    ctx.stack.last_mut().push_key(key);
}
fn dict_between(ctx: &mut Context, expect_full: bool) {
    let child = ctx.stack.pop();
    ctx.stack.last_mut().set_value(child.finish(), expect_full);
}
// Container control events carry no value payload or ownership callback.
#[inline]
pub(crate) fn output_control(ctx: &mut Context, kind: i32) -> bool {
    match kind {
        16 => list_between(ctx, false),
        17 => list_between(ctx, true),
        20 => dict_between(ctx, false),
        21 => after_key(ctx),
        22 => dict_between(ctx, true),
        _ => std::process::abort(),
    }
    true
}
#[inline]
pub(crate) fn output_numeric(ctx: &mut Context, kind: i32, number: i64) -> bool {
    let object = if kind == 2 {
        Object {
            kind: 1,
            data: ApiData {
                boolean: number != 0,
            },
        }
    } else {
        Object {
            kind: 2,
            data: ApiData { integer: number },
        }
    };
    ctx.push(object);
    true
}
#[inline]
pub(crate) fn output_text(ctx: &mut Context, bytes: &[u8]) -> bool {
    ctx.push_text(bytes);
    true
}
/// The bytes of a string or blob event.
fn event_bytes(event: &encoding::Event) -> &[u8] {
    if event.length == 0 {
        return &[];
    }
    // SAFETY: a string event names `length` readable bytes, a blob event the live blob of that length.
    unsafe {
        let data = if event.kind == 9 {
            (*event.container.cast::<value::Blob>()).array.data
        } else {
            event.bytes
        };
        core::slice::from_raw_parts(data, event.length)
    }
}
/// A new reference to the Lua or script function that a funcref event names; nil for any other.
fn funcref_object(event: &encoding::Event) -> Object {
    if event.bytes.is_null() {
        return helpers::nil();
    }
    // SAFETY: the event names a function by its NUL-terminated name, and a function that is found
    // stays live while its reference is copied on the main thread.
    unsafe {
        let Some(function) = userfunc::reovim_user_find_func(event.bytes).as_ref() else {
            return helpers::nil();
        };
        if function.flags & 0x800 != 0 {
            Object {
                kind: 7,
                data: ApiData {
                    lua_ref: crate::upcalls::reovim_lua_copy_ref(function.lua_ref),
                },
            }
        } else if let Some((engine, id)) = function.script_ref() {
            crate::script::api_object::script_ref_object(
                engine,
                crate::script::copy_ref(engine, id),
            )
        } else {
            helpers::nil()
        }
    }
}
pub(crate) fn output(ctx: &mut Context, event: &encoding::Event) -> bool {
    match event.kind {
        0 => return true,
        1 | 8 | 23 => ctx.push(helpers::nil()),
        2..=4 => return output_numeric(ctx, event.kind, event.number),
        5 => ctx.push(Object {
            kind: 3,
            data: ApiData {
                floating: event.floating,
            },
        }),
        6 | 7 | 9 => ctx.push_text(event_bytes(event)),
        10 => ctx.push(funcref_object(event)),
        14 => ctx.stack.push(Node::EMPTY_ARRAY),
        15 => {
            let elements = Slots::objects(ctx.arena.as_deref_mut(), event.length);
            ctx.stack.push(Node::Array(elements));
        }
        16 | 17 | 20..=22 => return output_control(ctx, event.kind),
        18 => ctx.stack.push(Node::EMPTY_DICT),
        19 => {
            let pairs = Slots::pairs(ctx.arena.as_deref_mut(), event.length);
            ctx.stack.push(Node::Dict(pairs));
        }
        _ => std::process::abort(),
    }
    true
}
#[inline]
fn primitive_object(tv: &Value) -> Option<Object> {
    match tv.scalar_snapshot()? {
        value::ScalarSnapshot::Number(integer) => Some(Object {
            kind: 2,
            data: ApiData { integer },
        }),
        value::ScalarSnapshot::Float(floating) => Some(Object {
            kind: 3,
            data: ApiData { floating },
        }),
        value::ScalarSnapshot::Bool(small) if matches!(small, 0 | 1) => Some(Object {
            kind: 1,
            data: ApiData {
                boolean: small != 0,
            },
        }),
        value::ScalarSnapshot::Special(0) => Some(helpers::nil()),
        _ => None,
    }
}
#[inline]
pub(crate) fn direct_leaf(tv: &Value) -> bool {
    matches!(tv.kind, 2 | 10) || primitive_object(tv).is_some()
}
fn leaf_object(tv: &Value, arena: Option<&mut Arena>, reuse: bool) -> Object {
    if let Some(o) = primitive_object(tv) {
        return o;
    }
    // SAFETY: a leaf that is not a scalar is a string (`kind == 2`) or a blob (`kind == 10`): each
    // is null or live, and it outlives this borrow of `tv`.
    let bytes = unsafe {
        if tv.kind == 2 {
            let text = tv.data.string.cast_const();
            if text.is_null() {
                &[]
            } else {
                helpers::bytes(text)
            }
        } else {
            match tv.data.blob.as_ref() {
                Some(blob) if !blob.is_empty() => {
                    core::slice::from_raw_parts(blob.array.data.cast_const(), blob.len() as usize)
                }
                _ => &[],
            }
        }
    };
    bytes_to_object(arena, reuse, bytes)
}
pub(crate) fn output_leaf(ctx: &mut Context, tv: &Value) {
    let o = leaf_object(tv, ctx.arena.as_deref_mut(), ctx.reuse);
    ctx.push(o);
}
pub(crate) fn output_list_leaf(ctx: &mut Context, tv: &Value) {
    let o = leaf_object(tv, ctx.arena.as_deref_mut(), ctx.reuse);
    ctx.stack.last_mut().push_element(o, false);
}
pub fn vim_to_object(tv: &mut Value, arena: Option<&mut Arena>, reuse: bool) -> Object {
    if direct_leaf(tv) {
        // SAFETY: Advancing the global copyID runs on the main thread.
        unsafe { crate::value::expression::evaluator::reovim_get_copyID() };
        return leaf_object(tv, arena, reuse);
    }
    container_to_object(tv, arena, reuse)
}
// Do not charge the private container stack frame to primitive return values.
#[inline(never)]
fn container_to_object(tv: &mut Value, arena: Option<&mut Arena>, reuse: bool) -> Object {
    let mut context = Context {
        stack: NodeStack::new(),
        arena,
        reuse,
    };
    // SAFETY: `tv` is a valid `Value` and `context` lives for the entire synchronous encode call.
    let result = unsafe { encoding::encode_api_objects(ptr::addr_of_mut!(context).cast(), tv) };
    assert_eq!(result, 1);
    assert_eq!(context.stack.len(), 1);
    context.stack.pop().finish()
}
/// Converts `obj` into `tv`. With `take`, the function references in `obj` move into `tv`.
pub fn object_to_vim(obj: &mut Object, tv: &mut Value, take: bool) {
    use value::ScalarSnapshot::{Bool, Float, Number, Special};
    let scalar = match ApiValue::decode(obj) {
        Some(ApiValue::Array(_) | ApiValue::Dict(_)) => return container_to_vim(obj, tv, take),
        Some(ApiValue::Nil) => Special(0),
        Some(ApiValue::Boolean(b)) => Bool(i32::from(b)),
        Some(
            ApiValue::Integer(n) | ApiValue::Buffer(n) | ApiValue::Window(n) | ApiValue::Tabpage(n),
        ) => Number(n),
        Some(ApiValue::Float(f)) => Float(f),
        Some(ApiValue::String(text)) => {
            let bytes = (!text.data.is_null()).then(|| helpers::string_bytes(text));
            *tv = value::decode::decode_bytes(bytes, false);
            return;
        }
        Some(ApiValue::LuaRef(held)) => {
            let taken = if take {
                event_args::take_lua_ref(obj)
            } else {
                None
            };
            // SAFETY: `held` is a live registry reference; the new function owns the one it is given.
            *tv = unsafe {
                let reference = taken.unwrap_or_else(|| crate::upcalls::reovim_lua_copy_ref(held));
                funcref(userfunc::reovim_user_register_luafunc(reference))
            };
            return;
        }
        Some(ApiValue::ScriptRef(Some((engine, held)))) => {
            let reference = if take {
                obj.kind = 0;
                held
            } else {
                crate::script::copy_ref(engine, held)
            };
            *tv = funcref(userfunc::register_script_ref(engine, reference));
            return;
        }
        Some(ApiValue::ScriptRef(None)) | None => {
            *tv = Value::unknown();
            return;
        }
    };
    *tv = Value::from_scalar(scalar, 0);
}
fn container_to_vim(obj: &mut Object, tv: &mut Value, take: bool) {
    *tv = Value::unknown();
    match event_args::content_mut(obj) {
        ContentMut::Elements(elements) => {
            let Some(mut list) = tv.alloc_list(elements.len() as isize) else {
                return;
            };
            for element in elements {
                let mut item = Value::unknown();
                object_to_vim(element, &mut item, take);
                list.append_value(item);
            }
        }
        ContentMut::Pairs(pairs) => {
            let Some(mut dict) = tv.alloc_dict() else {
                return;
            };
            for pair in pairs {
                let mut item = Value::unknown();
                object_to_vim(&mut pair.value, &mut item, take);
                dict.insert_value(helpers::text_bytes(&pair.key), item);
            }
        }
        ContentMut::Scalar(_) => {}
    }
}

/// A funcref to the function called `name`.
fn funcref(name: *const u8) -> Value {
    let mut value = Value::unknown();
    // SAFETY: `name` is the NUL-terminated name of a function that was just registered.
    value.set_owned_string(unsafe { allocation::reovim_xstrdup(name) });
    value.kind = 3;
    value
}

pub fn script_arg(tv: &mut Value) -> crate::script::Object {
    script_arg_with_strings(tv, |bytes| {
        std::string::String::from_utf8_lossy(bytes).into_owned()
    })
}

pub fn script_arg_with_strings(
    tv: &mut Value,
    decode: fn(&[u8]) -> std::string::String,
) -> crate::script::Object {
    let object = vim_to_object(tv, None, false);
    // SAFETY: `object` is an owned API value returned by `vim_to_object` with null arena and `!reuse`.
    let argument = unsafe { crate::script::api_object::from_api_with_strings(&object, decode) };
    // SAFETY: `object` is uniquely owned here and `from_api_with_strings` copied all needed data.
    unsafe { helpers::free_object(object) };
    argument
}

pub fn script_result(result: &crate::script::Object, tv: &mut Value) {
    script_result_with_strings(result, tv, |s| std::borrow::Cow::Borrowed(s.as_bytes()));
}

pub fn script_result_with_strings(
    result: &crate::script::Object,
    tv: &mut Value,
    encode: fn(&str) -> std::borrow::Cow<'_, [u8]>,
) {
    let mut arena = crate::script::api_object::ApiArena::new();
    let mut object = arena.object_with_strings(result, encode);
    object_to_vim(&mut object, tv, false);
}

/// Calls the script function `id` of `engine` for the evaluator.
pub(crate) fn call_script_ref(
    engine: crate::script::ScriptEngine,
    id: i32,
    args: &mut [Value],
    result: Option<&mut Value>,
) {
    let call = crate::script::catch_panic(|| {
        if crate::command::ex_cmds_retired::retired_check_secure() {
            return;
        }
        let args: Vec<_> = args.iter_mut().map(script_arg).collect();
        if let Some(value) = crate::script::call_reported(engine, id, &args)
            && let Some(slot) = result
        {
            script_result(&value, slot);
        }
    });
    if let Err(error) = call {
        crate::script::report_error(engine.callback_prefix(), &error);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primitive_object_and_direct_leaf_classify_typvals_without_unsafe() {
        let num = Value {
            kind: 1,
            lock: 0,
            data: Payload { number: 42 },
        };
        assert!(direct_leaf(&num));
        assert_eq!(primitive_object(&num).map(|o| o.kind), Some(2));

        let flt = Value {
            kind: 6,
            lock: 0,
            data: Payload { float: 3.5 },
        };
        assert!(direct_leaf(&flt));
        assert_eq!(primitive_object(&flt).map(|o| o.kind), Some(3));

        let boolean = Value {
            kind: 7,
            lock: 0,
            data: Payload { small: 1 },
        };
        assert!(direct_leaf(&boolean));
        assert_eq!(primitive_object(&boolean).map(|o| o.kind), Some(1));

        let nil_val = Value {
            kind: 8,
            lock: 0,
            data: Payload { small: 0 },
        };
        assert!(direct_leaf(&nil_val));
        assert_eq!(primitive_object(&nil_val).map(|o| o.kind), Some(0));

        let string_val = Value {
            kind: 2,
            lock: 0,
            data: Payload { number: 0 },
        };
        assert!(direct_leaf(&string_val));
        assert!(primitive_object(&string_val).is_none());

        let list_val = Value {
            kind: 4,
            lock: 0,
            data: Payload { number: 0 },
        };
        assert!(!direct_leaf(&list_val));
        assert!(primitive_object(&list_val).is_none());
    }

    #[test]
    fn primitive_object_rejects_invalid_and_object_to_vim_handles_nil_and_unknown_safely() {
        let invalid_bool = Value::from_scalar(value::ScalarSnapshot::Bool(2), 0);
        assert!(primitive_object(&invalid_bool).is_none());

        let non_nil_special = Value::from_scalar(value::ScalarSnapshot::Special(1), 0);
        assert!(primitive_object(&non_nil_special).is_none());

        let mut nil_obj = helpers::nil();
        let mut out = Value::unknown();
        object_to_vim(&mut nil_obj, &mut out, false);
        assert_eq!(
            out.scalar_snapshot(),
            Some(value::ScalarSnapshot::Special(0))
        );

        let mut unknown_obj = Object {
            kind: 99,
            data: ApiData { integer: 0 },
        };
        object_to_vim(&mut unknown_obj, &mut out, false);
        assert_eq!(out.scalar_snapshot(), Some(value::ScalarSnapshot::Unknown));
    }

    #[test]
    fn output_numeric_and_bytes_to_object_reuse_build_objects_safely() {
        let mut ctx = Context {
            stack: NodeStack::new(),
            arena: None,
            reuse: true,
        };
        assert!(output_numeric(&mut ctx, 2, 1));
        assert_eq!(ctx.stack.pop().finish().kind, 1);
        assert!(output_numeric(&mut ctx, 3, -7));
        assert_eq!(ctx.stack.pop().finish().kind, 2);
        assert!(output_text(&mut ctx, b"abc"));
        assert_eq!(ctx.stack.pop().finish().kind, 4);
        assert!(output_text(&mut ctx, b""));
        assert_eq!(ctx.stack.pop().finish().kind, 4);
    }
}
