//! Object conversion extends the existing Rust iterative typval walker.
use super::helpers;
use crate::decoration::{ApiData, ApiObject as Object, ApiString as String};
use crate::{
    allocation::{self, Arena},
    value::{
        self, Payload, Value,
        expression::evaluator::{parser::encoding, userfunc},
    },
};
use core::{ffi::CStr, ptr};
const INLINE_STACK_CAP: usize = 16;

/// Safe Rust small-buffer object stack for iterative `Value -> Object` conversion.
/// Avoids heap allocation for nesting depths <= 16 and spills to `Vec` beyond that.
struct SmallObjectStack {
    inline: [Object; INLINE_STACK_CAP],
    inline_len: usize,
    heap: Vec<Object>,
}

impl SmallObjectStack {
    fn new() -> Self {
        Self {
            inline: [helpers::nil(); INLINE_STACK_CAP],
            inline_len: 0,
            heap: Vec::new(),
        }
    }

    #[inline]
    fn is_heap(&self) -> bool {
        !self.heap.is_empty()
    }

    #[inline]
    fn len(&self) -> usize {
        if self.is_heap() {
            self.heap.len()
        } else {
            self.inline_len
        }
    }

    #[inline]
    fn push(&mut self, value: Object) {
        if self.is_heap() {
            self.heap.push(value);
        } else if self.inline_len < INLINE_STACK_CAP {
            self.inline[self.inline_len] = value;
            self.inline_len += 1;
        } else {
            self.heap.reserve(INLINE_STACK_CAP * 2);
            self.heap.extend_from_slice(&self.inline[..self.inline_len]);
            self.inline_len = 0;
            self.heap.push(value);
        }
    }

    #[inline]
    fn pop(&mut self) -> Object {
        if self.is_heap() {
            self.heap.pop().expect("SmallObjectStack underflow")
        } else {
            assert!(self.inline_len > 0);
            self.inline_len -= 1;
            self.inline[self.inline_len]
        }
    }

    #[inline]
    fn last_mut(&mut self) -> &mut Object {
        if self.is_heap() {
            self.heap.last_mut().expect("SmallObjectStack underflow")
        } else {
            assert!(self.inline_len > 0);
            &mut self.inline[self.inline_len - 1]
        }
    }
}

pub(crate) struct Context {
    stack: SmallObjectStack,
    arena: *mut Arena,
    reuse: bool,
}

fn bytes_to_object(arena: *mut Arena, reuse: bool, p: *const u8, n: usize) -> Object {
    let string = if reuse {
        String {
            data: if n == 0 {
                c"".as_ptr().cast_mut().cast()
            } else {
                p.cast_mut()
            },
            size: n,
        }
    } else {
        // SAFETY: Caller supplies a readable `p` of `n` bytes (when `n > 0`) and a valid or null `arena`.
        unsafe {
            helpers::arena_string(
                arena,
                String {
                    data: p.cast_mut(),
                    size: n,
                },
            )
        }
    };
    Object {
        kind: 4,
        data: ApiData { string },
    }
}
fn push_array_item(parent: &mut Object, item: Object, expect_full: bool) {
    debug_assert_eq!(parent.kind, 5);
    // SAFETY: `parent` is a `kind == 5` Array whose `items` buffer has `capacity` initialized slots.
    unsafe {
        let a = &mut parent.data.array;
        assert!(!a.items.is_null() && a.size < a.capacity);
        let slots = core::slice::from_raw_parts_mut(a.items, a.capacity);
        slots[a.size] = item;
        a.size += 1;
        if expect_full {
            debug_assert_eq!(a.size, a.capacity);
        }
    }
}
fn list_between(ctx: &mut Context, expect_full: bool) {
    let child = ctx.stack.pop();
    push_array_item(ctx.stack.last_mut(), child, expect_full);
}
fn after_key(ctx: &mut Context) {
    let key = ctx.stack.pop();
    let parent = ctx.stack.last_mut();
    debug_assert_eq!(parent.kind, 6);
    // SAFETY: `parent` is a `kind == 6` Dict with `capacity` initialized slots, and `key.kind == 4` selects `key.data.string`.
    unsafe {
        let d = &mut parent.data.dict;
        assert!(!d.items.is_null() && d.size < d.capacity);
        let slots = core::slice::from_raw_parts_mut(d.items, d.capacity);
        slots[d.size].key = if key.kind == 4 {
            key.data.string
        } else {
            const INVALID_KEY: &CStr = c"__INVALID_KEY__";
            String {
                data: INVALID_KEY.as_ptr().cast_mut().cast(),
                size: INVALID_KEY.count_bytes(),
            }
        };
    }
}
fn dict_between(ctx: &mut Context, expect_full: bool) {
    let child = ctx.stack.pop();
    let parent = ctx.stack.last_mut();
    debug_assert_eq!(parent.kind, 6);
    // SAFETY: `parent` is a `kind == 6` Dict whose `items` buffer has `capacity` initialized slots.
    unsafe {
        let d = &mut parent.data.dict;
        assert!(!d.items.is_null() && d.size < d.capacity);
        let slots = core::slice::from_raw_parts_mut(d.items, d.capacity);
        slots[d.size].value = child;
        d.size += 1;
        if expect_full {
            debug_assert_eq!(d.size, d.capacity);
        }
    }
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
    ctx.stack.push(object);
    true
}
#[inline]
pub(crate) fn output_text(ctx: &mut Context, bytes: &[u8]) -> bool {
    let object = bytes_to_object(ctx.arena, ctx.reuse, bytes.as_ptr(), bytes.len());
    ctx.stack.push(object);
    true
}
pub(crate) fn output(ctx: &mut Context, event: &encoding::Event) -> bool {
    match event.kind {
        0 => return true,
        1 | 8 | 23 => ctx.stack.push(helpers::nil()),
        2..=4 => return output_numeric(ctx, event.kind, event.number),
        5 => ctx.stack.push(Object {
            kind: 3,
            data: ApiData {
                floating: event.floating,
            },
        }),
        6 | 7 => ctx.stack.push(bytes_to_object(
            ctx.arena,
            ctx.reuse,
            event.bytes,
            event.length,
        )),
        14 => ctx.stack.push(Object {
            kind: 5,
            data: ApiData {
                array: helpers::empty_array(),
            },
        }),
        16 | 17 | 20..=22 => return output_control(ctx, event.kind),
        18 => ctx.stack.push(Object {
            kind: 6,
            data: ApiData {
                dict: helpers::empty_dict(),
            },
        }),
        9 | 10 | 15 | 19 => {
            // SAFETY: `ctx` is a live `Context` and `event` satisfies the encoder ABI.
            unsafe {
                match event.kind {
                    9 => {
                        let blob = event.container.cast::<value::Blob>();
                        let p = if event.length == 0 {
                            c"".as_ptr().cast()
                        } else {
                            (*blob).array.data
                        };
                        ctx.stack
                            .push(bytes_to_object(ctx.arena, ctx.reuse, p, event.length));
                    }
                    10 => {
                        let function = if event.bytes.is_null() {
                            ptr::null_mut()
                        } else {
                            userfunc::reovim_user_find_func(event.bytes)
                        };
                        if !function.is_null() && (*function).flags & 0x800 != 0 {
                            ctx.stack.push(Object {
                                kind: 7,
                                data: ApiData {
                                    lua_ref: crate::upcalls::reovim_lua_copy_ref(
                                        (*function).lua_ref,
                                    ),
                                },
                            });
                        } else if let Some((engine, id)) =
                            function.as_ref().and_then(|f| f.script_ref())
                        {
                            ctx.stack.push(crate::script::api_object::script_ref_object(
                                engine,
                                crate::script::copy_ref(engine, id),
                            ));
                        } else {
                            ctx.stack.push(helpers::nil());
                        }
                    }
                    15 => {
                        let array = helpers::arena_array(ctx.arena, event.length);
                        ctx.stack.push(Object {
                            kind: 5,
                            data: ApiData { array },
                        });
                    }
                    19 => {
                        let dict = helpers::arena_dict(ctx.arena, event.length);
                        ctx.stack.push(Object {
                            kind: 6,
                            data: ApiData { dict },
                        });
                    }
                    _ => unreachable!(),
                }
            }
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
fn leaf_object(tv: &Value, arena: *mut Arena, reuse: bool) -> Object {
    if let Some(o) = primitive_object(tv) {
        return o;
    }
    // SAFETY: `tv` is a string (`kind == 2`) or blob (`kind == 10`) leaf with valid payload pointers.
    let (p, n) = unsafe {
        if tv.kind == 2 {
            let p = tv.data.string.cast_const();
            let n = if p.is_null() {
                0
            } else {
                crate::garray::string_len(p)
            };
            (p, n)
        } else {
            let blob = tv.data.blob;
            if blob.is_null() || (*blob).array.len == 0 {
                (ptr::null(), 0)
            } else {
                ((*blob).array.data.cast_const(), (*blob).array.len as usize)
            }
        }
    };
    bytes_to_object(arena, reuse, p, n)
}
pub(crate) fn output_leaf(ctx: &mut Context, tv: &Value) {
    let o = leaf_object(tv, ctx.arena, ctx.reuse);
    ctx.stack.push(o);
}
pub(crate) fn output_list_leaf(ctx: &mut Context, tv: &Value) {
    let o = leaf_object(tv, ctx.arena, ctx.reuse);
    push_array_item(ctx.stack.last_mut(), o, false);
}
pub fn vim_to_object(tv: &mut Value, arena: *mut Arena, reuse: bool) -> Object {
    if direct_leaf(tv) {
        // SAFETY: Advancing the global copyID runs on the main thread.
        unsafe { crate::value::expression::evaluator::reovim_get_copyID() };
        return leaf_object(tv, arena, reuse);
    }
    container_to_object(tv, arena, reuse)
}
// Do not charge the private container stack frame to primitive return values.
#[inline(never)]
fn container_to_object(tv: &mut Value, arena: *mut Arena, reuse: bool) -> Object {
    let mut context = Context {
        stack: SmallObjectStack::new(),
        arena,
        reuse,
    };
    // SAFETY: `tv` is a valid `Value` and `context` lives for the entire synchronous encode call.
    let result = unsafe { encoding::encode_api_objects(ptr::addr_of_mut!(context).cast(), tv) };
    assert_eq!(result, 1);
    assert_eq!(context.stack.len(), 1);
    context.stack.pop()
}
pub fn object_to_vim(obj: &mut Object, tv: &mut Value, take: bool) {
    *tv = Value::unknown();
    if obj.kind == 0 {
        *tv = Value::from_scalar(value::ScalarSnapshot::Special(0), 0);
        return;
    }
    if !matches!(obj.kind, 1..=10 | crate::script::api_object::SCRIPT_REF) {
        return;
    }
    // SAFETY: `obj.kind` selects the active `obj.data` union field and container allocations run on the main thread.
    unsafe {
        match obj.kind {
            1 => {
                *tv =
                    Value::from_scalar(value::ScalarSnapshot::Bool(i32::from(obj.data.boolean)), 0);
            }
            2 | 8..=10 => {
                *tv = Value::from_scalar(value::ScalarSnapshot::Number(obj.data.integer), 0);
            }
            3 => {
                *tv = Value::from_scalar(value::ScalarSnapshot::Float(obj.data.floating), 0);
            }
            4 => {
                let s = obj.data.string;
                *tv = value::decode::reovim_decode_string(s.data, s.size, false, false);
            }
            5 => {
                let a = obj.data.array;
                let list = value::reovim_tv_list_alloc(a.size as isize);
                let items = if a.items.is_null() || a.size == 0 {
                    &mut []
                } else {
                    core::slice::from_raw_parts_mut(a.items, a.size)
                };
                for elem in items {
                    let mut item = Value::unknown();
                    object_to_vim(elem, &mut item, take);
                    value::reovim_tv_list_append_owned_tv(list, item);
                }
                (*list).refs += 1;
                tv.kind = 4;
                tv.data = Payload { list };
            }
            6 => {
                let d = obj.data.dict;
                let dict = value::reovim_tv_dict_alloc();
                let pairs = if d.items.is_null() || d.size == 0 {
                    &mut []
                } else {
                    core::slice::from_raw_parts_mut(d.items, d.size)
                };
                for pair in pairs {
                    let key = pair.key;
                    let key_len = if key.data.is_null() || key.size == 0 {
                        0
                    } else {
                        let key_bytes = core::slice::from_raw_parts(key.data, key.size);
                        helpers::truncate_at_nul(key_bytes).len()
                    };
                    let item = value::reovim_tv_dict_item_alloc_len(key.data, key_len);
                    object_to_vim(&mut pair.value, &mut (*item).value, take);
                    value::reovim_tv_dict_add(dict, item);
                }
                (*dict).refs += 1;
                tv.kind = 5;
                tv.data = Payload { dict };
            }
            7 => {
                let reference = if take {
                    let reference = obj.data.lua_ref;
                    obj.data.lua_ref = -2;
                    reference
                } else {
                    crate::upcalls::reovim_lua_copy_ref(obj.data.lua_ref)
                };
                let name = userfunc::reovim_user_register_luafunc(reference);
                tv.kind = 3;
                tv.data = Payload {
                    string: allocation::reovim_xstrdup(name),
                };
            }
            crate::script::api_object::SCRIPT_REF => {
                if let Some((engine, id)) = crate::script::api_object::script_ref_parts(obj) {
                    let reference = if take {
                        obj.kind = 0;
                        id
                    } else {
                        crate::script::copy_ref(engine, id)
                    };
                    let name = userfunc::register_script_ref(engine, reference);
                    tv.kind = 3;
                    tv.data = Payload {
                        string: allocation::reovim_xstrdup(name),
                    };
                }
            }
            _ => {}
        }
    }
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
    let object = vim_to_object(tv, ptr::null_mut(), false);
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

/// # Safety
/// The evaluator owns count initialized argument slots and a writable result.
pub(crate) unsafe fn call_script_ref(
    engine: crate::script::ScriptEngine,
    id: i32,
    count: i32,
    args: *mut Value,
    result: *mut Value,
) {
    let call = crate::script::catch_panic(|| {
        if crate::command::ex_cmds_retired::retired_check_secure() {
            return;
        }
        // SAFETY: `args` holds `count` live initialized `Value`s and `result` is writable for this synchronous call.
        let (arg_slice, result_slot) = unsafe {
            let arg_slice = if count > 0 && !args.is_null() {
                core::slice::from_raw_parts_mut(args, count as usize)
            } else {
                &mut []
            };
            (arg_slice, result.as_mut())
        };
        let args: Vec<_> = arg_slice.iter_mut().map(script_arg).collect();
        if let Some(value) = crate::script::call_reported(engine, id, &args)
            && let Some(slot) = result_slot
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

    fn int_obj(n: i64) -> Object {
        Object {
            kind: 2,
            data: ApiData { integer: n },
        }
    }

    #[test]
    fn small_object_stack_inline_push_pop_and_last_mut() {
        let mut stack = SmallObjectStack::new();
        assert_eq!(stack.len(), 0);
        for i in 0..INLINE_STACK_CAP as i64 {
            stack.push(int_obj(i));
        }
        assert_eq!(stack.len(), INLINE_STACK_CAP);
        assert!(!stack.is_heap());
        stack.last_mut().kind = 99;
        assert_eq!(stack.pop().kind, 99);
        assert_eq!(stack.len(), INLINE_STACK_CAP - 1);
    }

    #[test]
    fn small_object_stack_spills_to_heap_preserving_lifo_order() {
        let mut stack = SmallObjectStack::new();
        let total = INLINE_STACK_CAP + 8;
        for i in 0..total as i64 {
            stack.push(Object {
                kind: i as i32,
                data: ApiData { integer: i },
            });
        }
        assert_eq!(stack.len(), total);
        assert!(stack.is_heap());
        for i in (0..total as i32).rev() {
            assert_eq!(stack.last_mut().kind, i);
            assert_eq!(stack.pop().kind, i);
        }
        assert_eq!(stack.len(), 0);
    }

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
            stack: SmallObjectStack::new(),
            arena: ptr::null_mut(),
            reuse: true,
        };
        assert!(output_numeric(&mut ctx, 2, 1));
        assert_eq!(ctx.stack.pop().kind, 1);
        assert!(output_numeric(&mut ctx, 3, -7));
        assert_eq!(ctx.stack.pop().kind, 2);
        assert!(output_text(&mut ctx, b"abc"));
        assert_eq!(ctx.stack.pop().kind, 4);
        assert!(output_text(&mut ctx, b""));
        assert_eq!(ctx.stack.pop().kind, 4);
    }
}
