#![allow(unused_variables, clippy::only_used_in_recursion)]
//! Object conversion extends the existing Rust iterative typval walker.
use super::helpers;
use crate::decoration::{
    ApiArray as Array, ApiData, ApiError as Error, ApiObject as Object, ApiString as String,
};
use crate::{
    allocation::{self, Arena},
    value::{
        self, Payload, Value,
        expression::evaluator::{parser::encoding, userfunc},
    },
};
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
pub struct Encoded {
    pub stack: Array,
    pub initial: [Object; 2],
    pub arena: *mut Arena,
    pub reuse: bool,
}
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

unsafe fn cbuf(ctx: &Context, p: *const u8, n: usize) -> Object {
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
unsafe fn list_between(ctx: &mut Context) {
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
unsafe fn after_key(ctx: &mut Context) {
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
unsafe fn dict_between(ctx: &mut Context) {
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
unsafe fn primitive_object(tv: *const Value) -> Option<Object> {
    unsafe {
        match (*tv).kind {
            1 => Some(Object {
                kind: 2,
                data: ApiData {
                    integer: (*tv).data.number,
                },
            }),
            6 => Some(Object {
                kind: 3,
                data: ApiData {
                    floating: (*tv).data.float,
                },
            }),
            7 if matches!((*tv).data.small, 0 | 1) => Some(Object {
                kind: 1,
                data: ApiData {
                    boolean: (*tv).data.small != 0,
                },
            }),
            8 if (*tv).data.small == 0 => Some(helpers::nil()),
            _ => None,
        }
    }
}
#[inline]
pub(crate) unsafe fn direct_leaf(tv: *const Value) -> bool {
    unsafe { matches!((*tv).kind, 2 | 10) || primitive_object(tv).is_some() }
}
unsafe fn leaf_object(tv: *const Value, arena: *mut Arena, reuse: bool) -> Object {
    unsafe {
        if let Some(o) = primitive_object(tv) {
            return o;
        }
        let (p, n) = if (*tv).kind == 2 {
            let p = (*tv).data.string.cast_const();
            (
                p,
                if p.is_null() {
                    0
                } else {
                    crate::garray::string_len(p)
                },
            )
        } else {
            let blob = (*tv).data.blob;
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
        let o = leaf_object(tv, ctx.arena, ctx.reuse);
        ctx.stack.push(o);
    }
}
pub(crate) unsafe fn output_list_leaf(context: *mut c_void, tv: *const Value) {
    // SAFETY: `context` points to a live `Context` whose stack top is a `kind == 5` Array.
    unsafe {
        let ctx = &mut *context.cast::<Context>();
        let o = leaf_object(tv, ctx.arena, ctx.reuse);
        let parent = ctx.stack.last_mut();
        debug_assert_eq!(parent.kind, 5);
        let a = &mut parent.data.array;
        assert!(a.size < a.capacity);
        a.items.add(a.size).write(o);
        a.size += 1;
    }
}
pub unsafe fn vim_to_object(tv: *mut Value, arena: *mut Arena, reuse: bool) -> Object {
    unsafe {
        if direct_leaf(tv) {
            crate::value::expression::evaluator::reovim_get_copyID();
            return leaf_object(tv, arena, reuse);
        }
        container_to_object(tv, arena, reuse)
    }
}
// Do not charge the private container stack frame to primitive return values.
#[inline(never)]
unsafe fn container_to_object(tv: *mut Value, arena: *mut Arena, reuse: bool) -> Object {
    // SAFETY: `tv` is a valid `Value` and `arena` is valid when `!reuse`.
    unsafe {
        let mut context = Context {
            stack: SmallObjectStack::new(),
            arena,
            reuse,
        };
        let result = encoding::encode_api_objects(ptr::addr_of_mut!(context).cast(), tv);
        assert_eq!(result, 1);
        assert_eq!(context.stack.len(), 1);
        context.stack.pop()
    }
}
pub unsafe fn object_to_vim(obj: *mut Object, tv: *mut Value, take: bool, _err: *mut Error) {
    unsafe {
        (*tv).kind = 0;
        (*tv).lock = 0;
        match (*obj).kind {
            0 => {
                (*tv).kind = 8;
                (*tv).data = Payload { small: 0 };
            }
            1 => {
                (*tv).kind = 7;
                (*tv).data = Payload {
                    small: i32::from((*obj).data.boolean),
                };
            }
            2 | 8..=10 => {
                (*tv).kind = 1;
                (*tv).data = Payload {
                    number: (*obj).data.integer,
                };
            }
            3 => {
                (*tv).kind = 6;
                (*tv).data = Payload {
                    float: (*obj).data.floating,
                };
            }
            4 => {
                let s = (*obj).data.string;
                *tv = value::decode::reovim_decode_string(s.data, s.size, false, false);
            }
            5 => {
                let a = (*obj).data.array;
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
                    object_to_vim(elem, &mut item, take, _err);
                    value::reovim_tv_list_append_owned_tv(list, item);
                }
                (*list).refs += 1;
                (*tv).kind = 4;
                (*tv).data = Payload { list };
            }
            6 => {
                let d = (*obj).data.dict;
                let dict = value::reovim_tv_dict_alloc();
                for i in 0..d.size {
                    let p = d.items.add(i);
                    let key = (*p).key;
                    let item = value::reovim_tv_dict_item_alloc_len(
                        key.data,
                        helpers::bytes(key.data).len(),
                    );
                    object_to_vim(
                        ptr::addr_of_mut!((*p).value),
                        ptr::addr_of_mut!((*item).value),
                        take,
                        _err,
                    );
                    value::reovim_tv_dict_add(dict, item);
                }
                (*dict).refs += 1;
                (*tv).kind = 5;
                (*tv).data = Payload { dict };
            }
            7 => {
                let reference = if take {
                    let reference = (*obj).data.lua_ref;
                    (*obj).data.lua_ref = -2;
                    reference
                } else {
                    crate::upcalls::reovim_lua_copy_ref((*obj).data.lua_ref)
                };
                let name = userfunc::reovim_user_register_luafunc(reference);
                (*tv).kind = 3;
                (*tv).data = Payload {
                    string: allocation::reovim_xstrdup(name),
                };
            }
            crate::script::api_object::SCRIPT_REF => {
                // SAFETY: the object is live and its tag identifies a script handle.
                if let Some((engine, id)) = crate::script::api_object::script_ref_parts(&*obj) {
                    let reference = if take {
                        (*obj).kind = 0;
                        id
                    } else {
                        crate::script::copy_ref(engine, id)
                    };
                    let name = userfunc::register_script_ref(engine, reference);
                    (*tv).kind = 3;
                    (*tv).data = Payload {
                        string: allocation::reovim_xstrdup(name),
                    };
                }
            }
            _ => {}
        }
    }
}

/// # Safety
/// The value is a live editor typval on the main thread.
pub unsafe fn script_arg(tv: *mut Value) -> crate::script::Object {
    // SAFETY: the input is caller-owned and live throughout conversion.
    unsafe {
        script_arg_with_strings(tv, |bytes| {
            std::string::String::from_utf8_lossy(bytes).into_owned()
        })
    }
}

/// # Safety
/// The value is a live editor typval on the main thread.
pub unsafe fn script_arg_with_strings(
    tv: *mut Value,
    decode: fn(&[u8]) -> std::string::String,
) -> crate::script::Object {
    // SAFETY: no arena and no reuse means the converter returns an owned API
    // value. from_api copies the data and roots before it is freed.
    unsafe {
        let object = vim_to_object(tv, ptr::null_mut(), false);
        let argument = crate::script::api_object::from_api_with_strings(&object, decode);
        helpers::free_object(object);
        argument
    }
}

/// # Safety
/// The output must be a writable typval slot.
pub unsafe fn script_result(result: &crate::script::Object, tv: *mut Value) {
    // SAFETY: the output is a writable caller-owned typval.
    unsafe { script_result_with_strings(result, tv, |s| std::borrow::Cow::Borrowed(s.as_bytes())) };
}

/// # Safety
/// The output must be a writable typval slot.
pub unsafe fn script_result_with_strings(
    result: &crate::script::Object,
    tv: *mut Value,
    encode: fn(&str) -> std::borrow::Cow<'_, [u8]>,
) {
    let mut arena = crate::script::api_object::ApiArena::new();
    let mut object = arena.object_with_strings(result, encode);
    // SAFETY: borrowed API values keep their refs until conversion finishes.
    unsafe {
        object_to_vim(&mut object, tv, false, ptr::null_mut());
    }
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
            let args: Vec<_> = (0..count)
                .map(|i| script_arg(args.add(i as usize)))
                .collect();
            if let Some(value) = crate::script::call_reported(engine, id, &args) {
                script_result(&value, result);
            }
        }
    });
    if let Err(error) = call {
        crate::script::report_error(engine.callback_prefix(), &error);
    }
}

macro_rules! export{($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Host and arguments obey Native converter layouts and ownership.
 pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$kernel($($arg),*)}}
}}
export!(reovim_api_vim_to_object,vim_to_object,(tv:*mut Value,arena:*mut Arena,reuse:bool)->Object);
export!(reovim_api_object_to_vim_take_luaref,object_to_vim,(o:*mut Object,tv:*mut Value,take:bool,err:*mut Error)->());
/// # Safety
/// Input Object remains borrowed; tv is writable and uninitialized.
pub unsafe extern "C" fn reovim_api_object_to_vim(mut o: Object, tv: *mut Value, err: *mut Error) {
    unsafe { object_to_vim(&mut o, tv, false, err) }
}

/// # Safety
/// Arguments obey the original Native API layout and ownership.
pub unsafe extern "C" fn reovim_api_vim_to_object_native(
    tv: *mut Value,
    arena: *mut Arena,
    reuse: bool,
) -> Object {
    unsafe { vim_to_object(tv, arena, reuse) }
}

/// # Safety
/// Arguments obey the original Native API layout and ownership.
pub unsafe extern "C" fn reovim_api_object_to_vim_take_luaref_native(
    o: *mut Object,
    tv: *mut Value,
    take: bool,
    err: *mut Error,
) {
    unsafe { object_to_vim(o, tv, take, err) }
}

/// # Safety
/// Input is borrowed and tv/error obey Native converter ownership.
pub unsafe extern "C" fn reovim_api_object_to_vim_native(
    mut o: Object,
    tv: *mut Value,
    err: *mut Error,
) {
    unsafe { object_to_vim(&mut o, tv, false, err) }
}

// `api/private/converter.c` is not compiled under REOVIM_RUST_CORE.
/// # Safety
/// Retains Neovim's `vim_to_object` C entry point contract.
pub unsafe extern "C" fn entry_vim_to_object(
    tv: *mut Value,
    arena: *mut Arena,
    reuse: bool,
) -> Object {
    unsafe { vim_to_object(tv, arena, reuse) }
}

/// # Safety
/// Retains Neovim's `object_to_vim` C entry point contract.
pub unsafe extern "C" fn entry_object_to_vim(mut o: Object, tv: *mut Value, err: *mut Error) {
    unsafe { object_to_vim(&mut o, tv, false, err) }
}

/// # Safety
/// Retains Neovim's `object_to_vim_take_luaref` C entry point contract.
pub unsafe extern "C" fn entry_object_to_vim_take_luaref(
    o: *mut Object,
    tv: *mut Value,
    take: bool,
    err: *mut Error,
) {
    unsafe { object_to_vim(o, tv, take, err) }
}

pub(crate) mod direct {
    use super::{Arena, Object, Value, reovim_api_vim_to_object};

    pub(crate) unsafe fn vim_to_object(
        tv: *mut Value,
        arena: *mut Arena,
        reuse_strdata: bool,
    ) -> Object {
        unsafe { reovim_api_vim_to_object(tv, arena, reuse_strdata) }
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
}
