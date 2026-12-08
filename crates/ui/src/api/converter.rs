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
use core::{ffi::c_void, ptr};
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

struct Context {
    stack: SmallObjectStack,
    arena: *mut Arena,
    reuse: bool,
}

fn cbuf(ctx: &Context, p: *const u8, n: usize) -> Object {
    // SAFETY: Caller supplies a readable `p` of `n` bytes and a valid `ctx.arena` when `!ctx.reuse`.
    unsafe {
        Object {
            kind: 4,
            data: ApiData {
                string: if ctx.reuse {
                    String {
                        data: if n == 0 {
                            c"".as_ptr().cast_mut().cast()
                        } else {
                            p.cast_mut()
                        },
                        size: n,
                    }
                } else {
                    helpers::arena_string(
                        ctx.arena,
                        String {
                            data: p.cast_mut(),
                            size: n,
                        },
                    )
                },
            },
        }
    }
}
fn list_between(ctx: &mut Context) {
    // SAFETY: Top of `ctx.stack` is a `kind == 5` Array whose `items` has `capacity` slots.
    unsafe {
        let child = ctx.stack.pop();
        let parent = ctx.stack.last_mut();
        debug_assert_eq!(parent.kind, 5);
        let a = &mut parent.data.array;
        assert!(a.size < a.capacity);
        a.items.add(a.size).write(child);
        a.size += 1;
    }
}
fn after_key(ctx: &mut Context) {
    // SAFETY: Top of `ctx.stack` is a `kind == 6` Dict whose `items` has `capacity` slots.
    unsafe {
        let key = ctx.stack.pop();
        let parent = ctx.stack.last_mut();
        debug_assert_eq!(parent.kind, 6);
        let d = &mut parent.data.dict;
        assert!(d.size < d.capacity);
        (*d.items.add(d.size)).key = if key.kind == 4 {
            key.data.string
        } else {
            helpers::borrowed(c"__INVALID_KEY__".as_ptr().cast())
        };
    }
}
fn dict_between(ctx: &mut Context) {
    // SAFETY: Top of `ctx.stack` is a `kind == 6` Dict whose `items` has `capacity` slots.
    unsafe {
        let child = ctx.stack.pop();
        let parent = ctx.stack.last_mut();
        debug_assert_eq!(parent.kind, 6);
        let d = &mut parent.data.dict;
        assert!(d.size < d.capacity);
        (*d.items.add(d.size)).value = child;
        d.size += 1;
    }
}
// Container control events carry no value payload or ownership callback.
#[inline]
pub(crate) unsafe fn output_control(context: *mut c_void, kind: i32) -> bool {
    // SAFETY: `context` points to a live `Context` created by `container_to_object`.
    unsafe {
        let ctx = &mut *context.cast::<Context>();
        match kind {
            16 => list_between(ctx),
            17 => {
                list_between(ctx);
                let arr = ctx.stack.last_mut().data.array;
                debug_assert_eq!(arr.size, arr.capacity);
            }
            20 => dict_between(ctx),
            21 => after_key(ctx),
            22 => {
                dict_between(ctx);
                let dict = ctx.stack.last_mut().data.dict;
                debug_assert_eq!(dict.size, dict.capacity);
            }
            _ => std::process::abort(),
        }
        true
    }
}
#[inline]
pub(crate) unsafe fn output_numeric(context: *mut c_void, kind: i32, number: i64) -> bool {
    // SAFETY: `context` points to a live `Context` created by `container_to_object`.
    unsafe {
        let ctx = &mut *context.cast::<Context>();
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
}
#[inline]
pub(crate) unsafe fn output_text(context: *mut c_void, bytes: *const u8, length: usize) -> bool {
    // SAFETY: `context` points to a live `Context` and `bytes` is readable for `length`.
    unsafe {
        let ctx = &mut *context.cast::<Context>();
        let object = cbuf(ctx, bytes, length);
        ctx.stack.push(object);
        true
    }
}
pub(crate) unsafe fn output(context: *mut c_void, event: &encoding::Event) -> bool {
    // SAFETY: `context` points to a live `Context` and `event` satisfies the encoder ABI.
    unsafe {
        let ctx = &mut *context.cast::<Context>();
        match event.kind {
            0 => {}
            1 | 8 | 23 => ctx.stack.push(helpers::nil()),
            2 => ctx.stack.push(Object {
                kind: 1,
                data: ApiData {
                    boolean: event.number != 0,
                },
            }),
            3 | 4 => ctx.stack.push(Object {
                kind: 2,
                data: ApiData {
                    integer: event.number,
                },
            }),
            5 => ctx.stack.push(Object {
                kind: 3,
                data: ApiData {
                    floating: event.floating,
                },
            }),
            6 | 7 => {
                let o = cbuf(ctx, event.bytes, event.length);
                ctx.stack.push(o);
            }
            9 => {
                let blob = event.container.cast::<value::Blob>();
                let p = if event.length == 0 {
                    c"".as_ptr().cast()
                } else {
                    (*blob).array.data
                };
                let o = cbuf(ctx, p, event.length);
                ctx.stack.push(o);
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
                            lua_ref: crate::upcalls::reovim_lua_copy_ref((*function).lua_ref),
                        },
                    });
                } else if let Some((engine, id)) = function.as_ref().and_then(|f| f.script_ref()) {
                    ctx.stack.push(crate::script::api_object::script_ref_object(
                        engine,
                        crate::script::copy_ref(engine, id),
                    ));
                } else {
                    ctx.stack.push(helpers::nil());
                }
            }
            14 => ctx.stack.push(Object {
                kind: 5,
                data: ApiData {
                    array: helpers::empty_array(),
                },
            }),
            15 => {
                let array = helpers::arena_array(ctx.arena, event.length);
                ctx.stack.push(Object {
                    kind: 5,
                    data: ApiData { array },
                });
            }
            16 => list_between(ctx),
            17 => {
                list_between(ctx);
                let arr = ctx.stack.last_mut().data.array;
                debug_assert_eq!(arr.size, arr.capacity);
            }
            18 => ctx.stack.push(Object {
                kind: 6,
                data: ApiData {
                    dict: helpers::empty_dict(),
                },
            }),
            19 => {
                let dict = helpers::arena_dict(ctx.arena, event.length);
                ctx.stack.push(Object {
                    kind: 6,
                    data: ApiData { dict },
                });
            }
            20 => dict_between(ctx),
            21 => after_key(ctx),
            22 => {
                dict_between(ctx);
                let dict = ctx.stack.last_mut().data.dict;
                debug_assert_eq!(dict.size, dict.capacity);
            }
            _ => std::process::abort(),
        }
        true
    }
}
#[inline]
fn primitive_object(tv: &Value) -> Option<Object> {
    // SAFETY: Each `tv.kind` tag guarantees the matching `tv.data` union field is initialized.
    unsafe {
        match tv.kind {
            1 => Some(Object {
                kind: 2,
                data: ApiData {
                    integer: tv.data.number,
                },
            }),
            6 => Some(Object {
                kind: 3,
                data: ApiData {
                    floating: tv.data.float,
                },
            }),
            7 if matches!(tv.data.small, 0 | 1) => Some(Object {
                kind: 1,
                data: ApiData {
                    boolean: tv.data.small != 0,
                },
            }),
            8 if tv.data.small == 0 => Some(helpers::nil()),
            _ => None,
        }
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
    // SAFETY: `tv` is a string (`kind == 2`) or blob (`kind == 10`) leaf with a valid/null `arena`.
    unsafe {
        let (p, n) = if tv.kind == 2 {
            let p = tv.data.string.cast_const();
            (
                p,
                if p.is_null() {
                    0
                } else {
                    crate::garray::string_len(p)
                },
            )
        } else {
            let blob = tv.data.blob;
            if blob.is_null() || (*blob).array.len == 0 {
                (ptr::null(), 0)
            } else {
                ((*blob).array.data.cast_const(), (*blob).array.len as usize)
            }
        };
        Object {
            kind: 4,
            data: ApiData {
                string: if reuse {
                    String {
                        data: if n == 0 {
                            c"".as_ptr().cast_mut().cast()
                        } else {
                            p.cast_mut()
                        },
                        size: n,
                    }
                } else {
                    helpers::arena_string(
                        arena,
                        String {
                            data: p.cast_mut(),
                            size: n,
                        },
                    )
                },
            },
        }
    }
}
pub(crate) unsafe fn output_leaf(context: *mut c_void, tv: *const Value) {
    // SAFETY: `context` points to a live `Context` and `tv` is a valid `Value`.
    unsafe {
        let ctx = &mut *context.cast::<Context>();
        let o = leaf_object(&*tv, ctx.arena, ctx.reuse);
        ctx.stack.push(o);
    }
}
pub(crate) unsafe fn output_list_leaf(context: *mut c_void, tv: *const Value) {
    // SAFETY: `context` points to a live `Context` whose stack top is a `kind == 5` Array.
    unsafe {
        let ctx = &mut *context.cast::<Context>();
        let o = leaf_object(&*tv, ctx.arena, ctx.reuse);
        let parent = ctx.stack.last_mut();
        debug_assert_eq!(parent.kind, 5);
        let a = &mut parent.data.array;
        assert!(a.size < a.capacity);
        a.items.add(a.size).write(o);
        a.size += 1;
    }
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
    tv.kind = 0;
    tv.lock = 0;
    // SAFETY: `obj.kind` selects the active `obj.data` union field and container allocations run on the main thread.
    unsafe {
        match obj.kind {
            0 => {
                tv.kind = 8;
                tv.data = Payload { small: 0 };
            }
            1 => {
                tv.kind = 7;
                tv.data = Payload {
                    small: i32::from(obj.data.boolean),
                };
            }
            2 | 8..=10 => {
                tv.kind = 1;
                tv.data = Payload {
                    number: obj.data.integer,
                };
            }
            3 => {
                tv.kind = 6;
                tv.data = Payload {
                    float: obj.data.floating,
                };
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
                    let mut item = Value {
                        kind: 0,
                        lock: 0,
                        data: Payload { number: 0 },
                    };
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
                    let item = value::reovim_tv_dict_item_alloc_len(
                        key.data,
                        helpers::bytes(key.data).len(),
                    );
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
        // SAFETY: arguments remain live across the synchronous call.
        unsafe {
            if crate::command::ex_cmds_retired::retired_check_secure() {
                return;
            }
            let arg_slice = if count > 0 && !args.is_null() {
                core::slice::from_raw_parts_mut(args, count as usize)
            } else {
                &mut []
            };
            let args: Vec<_> = arg_slice.iter_mut().map(script_arg).collect();
            if let Some(value) = crate::script::call_reported(engine, id, &args) {
                script_result(&value, &mut *result);
            }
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
}
