#![allow(unused_variables, clippy::only_used_in_recursion)]
//! Object conversion extends the existing Rust iterative typval walker.
use super::helpers::{self, Host};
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
struct Context {
    encoded: *mut Encoded,
    host: *const Host,
    inline: *mut Object,
}
unsafe fn push(h: &Host, e: *mut Encoded, inline: *mut Object, o: Object) {
    unsafe {
        let a = ptr::addr_of_mut!((*e).stack);
        if (*a).size == (*a).capacity {
            grow(h, a, inline);
        }
        (*a).items.add((*a).size).write(o);
        (*a).size += 1;
    }
}
// Object-stack growth is rare with the private inline storage.
#[cold]
#[inline(never)]
unsafe fn grow(h: &Host, a: *mut Array, inline: *mut Object) {
    unsafe {
        let capacity = if (*a).capacity == 0 {
            2
        } else {
            (*a).capacity * 2
        };
        if (*a).items == inline {
            let p = allocation::reovim_xmalloc(
                capacity * mem::size_of::<Object>(),
                crate::api::helpers::helpers_hf::allocation(),
            )
            .cast::<Object>();
            ptr::copy_nonoverlapping((*a).items, p, (*a).size);
            (*a).items = p;
        } else {
            (*a).items = allocation::reovim_xrealloc(
                (*a).items.cast(),
                capacity * mem::size_of::<Object>(),
                crate::api::helpers::helpers_hf::allocation(),
            )
            .cast();
        }
        (*a).capacity = capacity;
    }
}
unsafe fn pop(e: *mut Encoded) -> Object {
    unsafe {
        assert!((*e).stack.size > 0);
        (*e).stack.size -= 1;
        (*e).stack.items.add((*e).stack.size).read()
    }
}
unsafe fn last(e: *mut Encoded) -> *mut Object {
    unsafe {
        assert!((*e).stack.size > 0);
        (*e).stack.items.add((*e).stack.size - 1)
    }
}
unsafe fn cbuf(h: &Host, e: *mut Encoded, p: *const u8, n: usize) -> Object {
    unsafe {
        Object {
            kind: 4,
            data: ApiData {
                string: if (*e).reuse {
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
                        h,
                        (*e).arena,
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
unsafe fn list_start_inline(h: &Host, e: *mut Encoded, n: usize, inline: *mut Object) {
    unsafe {
        push(
            h,
            e,
            inline,
            Object {
                kind: 5,
                data: ApiData {
                    array: helpers::arena_array(h, (*e).arena, n),
                },
            },
        );
    }
}
unsafe fn list_between(e: *mut Encoded) {
    unsafe {
        let child = pop(e);
        let parent = last(e);
        debug_assert_eq!((*parent).kind, 5);
        let a = ptr::addr_of_mut!((*parent).data.array);
        assert!((*a).size < (*a).capacity);
        (*a).items.add((*a).size).write(child);
        (*a).size += 1;
    }
}
unsafe fn list_end(e: *mut Encoded) {
    unsafe {
        list_between(e);
        let parent = last(e);
        debug_assert_eq!((*parent).data.array.size, (*parent).data.array.capacity);
    }
}
unsafe fn dict_start_inline(h: &Host, e: *mut Encoded, n: usize, inline: *mut Object) {
    unsafe {
        push(
            h,
            e,
            inline,
            Object {
                kind: 6,
                data: ApiData {
                    dict: helpers::arena_dict(h, (*e).arena, n),
                },
            },
        );
    }
}
unsafe fn after_key(e: *mut Encoded) {
    unsafe {
        let key = pop(e);
        let parent = last(e);
        debug_assert_eq!((*parent).kind, 6);
        let d = ptr::addr_of_mut!((*parent).data.dict);
        assert!((*d).size < (*d).capacity);
        (*(*d).items.add((*d).size)).key = if key.kind == 4 {
            key.data.string
        } else {
            helpers::borrowed(c"__INVALID_KEY__".as_ptr().cast())
        };
    }
}
unsafe fn dict_between(e: *mut Encoded) {
    unsafe {
        let child = pop(e);
        let parent = last(e);
        debug_assert_eq!((*parent).kind, 6);
        let d = ptr::addr_of_mut!((*parent).data.dict);
        assert!((*d).size < (*d).capacity);
        (*(*d).items.add((*d).size)).value = child;
        (*d).size += 1;
    }
}
unsafe fn dict_end(e: *mut Encoded) {
    unsafe {
        dict_between(e);
        let parent = last(e);
        debug_assert_eq!((*parent).data.dict.size, (*parent).data.dict.capacity);
    }
}
// Container control events carry no value payload or ownership callback.
#[inline]
pub(crate) unsafe fn output_control(context: *mut c_void, kind: i32) -> bool {
    unsafe {
        let ctx = context.cast::<Context>();
        let e = (*ctx).encoded;
        match kind {
            16 => list_between(e),
            17 => list_end(e),
            20 => dict_between(e),
            21 => after_key(e),
            22 => dict_end(e),
            _ => std::process::abort(),
        }
        true
    }
}
#[inline]
pub(crate) unsafe fn output_numeric(context: *mut c_void, kind: i32, number: i64) -> bool {
    unsafe {
        let ctx = context.cast::<Context>();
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
        push(&*(*ctx).host, (*ctx).encoded, (*ctx).inline, object);
        true
    }
}
#[inline]
pub(crate) unsafe fn output_text(context: *mut c_void, bytes: *const u8, length: usize) -> bool {
    unsafe {
        let ctx = context.cast::<Context>();
        let h = &*(*ctx).host;
        let object = cbuf(h, (*ctx).encoded, bytes, length);
        push(h, (*ctx).encoded, (*ctx).inline, object);
        true
    }
}
pub(crate) unsafe fn output(context: *mut c_void, event: &encoding::Event) -> bool {
    unsafe {
        let ctx = context.cast::<Context>();
        let h = &*(*ctx).host;
        let e = (*ctx).encoded;
        let inline = (*ctx).inline;
        match event.kind {
            0 => {}
            1 | 8 | 23 => push(h, e, inline, helpers::nil()),
            2 => push(
                h,
                e,
                inline,
                Object {
                    kind: 1,
                    data: ApiData {
                        boolean: event.number != 0,
                    },
                },
            ),
            3 | 4 => push(
                h,
                e,
                inline,
                Object {
                    kind: 2,
                    data: ApiData {
                        integer: event.number,
                    },
                },
            ),
            5 => push(
                h,
                e,
                inline,
                Object {
                    kind: 3,
                    data: ApiData {
                        floating: event.floating,
                    },
                },
            ),
            6 | 7 => {
                let o = cbuf(h, e, event.bytes, event.length);
                push(h, e, inline, o);
            }
            9 => {
                let blob = event.container.cast::<value::Blob>();
                let p = if event.length == 0 {
                    c"".as_ptr().cast()
                } else {
                    (*blob).array.data
                };
                let o = cbuf(h, e, p, event.length);
                push(h, e, inline, o);
            }
            10 => {
                let function = if event.bytes.is_null() {
                    ptr::null_mut()
                } else {
                    userfunc::reovim_user_find_func(
                        crate::api::helpers::helpers_hf::user(),
                        event.bytes,
                    )
                };
                if !function.is_null() && (*function).flags & 0x800 != 0 {
                    push(
                        h,
                        e,
                        inline,
                        Object {
                            kind: 7,
                            data: ApiData {
                                lua_ref: crate::upcalls::reovim_lua_copy_ref(
                                    (*function).lua_ref,
                                    crate::api::helpers::helpers_hf::lua(),
                                ),
                            },
                        },
                    );
                } else if let Some((engine, id)) = function.as_ref().and_then(|f| f.script_ref()) {
                    push(
                        h,
                        e,
                        inline,
                        crate::script::api_object::script_ref_object(
                            engine,
                            crate::script::copy_ref(engine, id),
                        ),
                    );
                } else {
                    push(h, e, inline, helpers::nil());
                }
            }
            14 => push(
                h,
                e,
                inline,
                Object {
                    kind: 5,
                    data: ApiData {
                        array: helpers::empty_array(),
                    },
                },
            ),
            15 => list_start_inline(h, e, event.length, inline),
            16 => list_between(e),
            17 => list_end(e),
            18 => push(
                h,
                e,
                inline,
                Object {
                    kind: 6,
                    data: ApiData {
                        dict: helpers::empty_dict(),
                    },
                },
            ),
            19 => dict_start_inline(h, e, event.length, inline),
            20 => dict_between(e),
            21 => after_key(e),
            22 => dict_end(e),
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
unsafe fn leaf_object(h: &Host, tv: *const Value, arena: *mut Arena, reuse: bool) -> Object {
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
                        h,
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
    unsafe {
        let ctx = &*context.cast::<Context>();
        let h = &*ctx.host;
        let e = ctx.encoded;
        let o = leaf_object(h, tv, (*e).arena, (*e).reuse);
        push(h, e, ctx.inline, o);
    }
}
pub(crate) unsafe fn output_list_leaf(context: *mut c_void, tv: *const Value) {
    unsafe {
        let ctx = &*context.cast::<Context>();
        let e = ctx.encoded;
        let o = leaf_object(&*ctx.host, tv, (*e).arena, (*e).reuse);
        let parent = last(e);
        debug_assert_eq!((*parent).kind, 5);
        let a = ptr::addr_of_mut!((*parent).data.array);
        assert!((*a).size < (*a).capacity);
        (*a).items.add((*a).size).write(o);
        (*a).size += 1;
    }
}
pub unsafe fn vim_to_object(h: &Host, tv: *mut Value, arena: *mut Arena, reuse: bool) -> Object {
    unsafe {
        if direct_leaf(tv) {
            crate::value::expression::evaluator::reovim_get_copyID(
                crate::api::helpers::helpers_hf::evaluator(),
            );
            return leaf_object(h, tv, arena, reuse);
        }
        container_to_object(h, tv, arena, reuse)
    }
}
// Do not charge the private container stack frame to primitive return values.
#[inline(never)]
unsafe fn container_to_object(h: &Host, tv: *mut Value, arena: *mut Arena, reuse: bool) -> Object {
    unsafe {
        let mut edata = mem::MaybeUninit::<Encoded>::uninit();
        let e = edata.as_mut_ptr();
        // Private storage avoids changing the public Encoded layout used by C helpers.
        let mut storage = mem::MaybeUninit::<[Object; 16]>::uninit();
        let inline = storage.as_mut_ptr().cast::<Object>();
        ptr::addr_of_mut!((*e).stack).write(Array {
            size: 0,
            capacity: 16,
            items: inline,
        });
        ptr::addr_of_mut!((*e).arena).write(arena);
        ptr::addr_of_mut!((*e).reuse).write(reuse);
        let mut context = Context {
            encoded: e,
            host: h,
            inline,
        };
        let result = encoding::encode_api_objects(
            crate::api::helpers::helpers_hf::evaluator(),
            ptr::addr_of_mut!(context).cast(),
            tv,
        );
        assert_eq!(result, 1);
        assert_eq!((*e).stack.size, 1);
        let o = *(*e).stack.items;
        if (*e).stack.items != inline {
            allocation::reovim_xfree(
                (*e).stack.items.cast(),
                crate::api::helpers::helpers_hf::allocation(),
            );
        }
        o
    }
}
pub unsafe fn object_to_vim(
    h: &Host,
    obj: *mut Object,
    tv: *mut Value,
    take: bool,
    _err: *mut Error,
) {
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
                *tv = value::decode::reovim_decode_string(
                    crate::api::helpers::helpers_hf::decode(),
                    s.data,
                    s.size,
                    false,
                    false,
                );
            }
            5 => {
                let a = (*obj).data.array;
                let list = value::reovim_tv_list_alloc(
                    crate::api::helpers::helpers_hf::values(),
                    a.size as isize,
                );
                for i in 0..a.size {
                    let mut item = mem::MaybeUninit::<Value>::uninit();
                    object_to_vim(h, a.items.add(i), item.as_mut_ptr(), take, _err);
                    value::reovim_tv_list_append_owned_tv(
                        crate::api::helpers::helpers_hf::values(),
                        list,
                        item.assume_init(),
                    );
                }
                (*list).refs += 1;
                (*tv).kind = 4;
                (*tv).data = Payload { list };
            }
            6 => {
                let d = (*obj).data.dict;
                let dict = value::reovim_tv_dict_alloc(crate::api::helpers::helpers_hf::values());
                for i in 0..d.size {
                    let p = d.items.add(i);
                    let key = (*p).key;
                    let item = value::reovim_tv_dict_item_alloc_len(
                        crate::api::helpers::helpers_hf::values(),
                        key.data,
                        helpers::bytes(key.data).len(),
                    );
                    object_to_vim(
                        h,
                        ptr::addr_of_mut!((*p).value),
                        ptr::addr_of_mut!((*item).value),
                        take,
                        _err,
                    );
                    value::reovim_tv_dict_add(
                        crate::api::helpers::helpers_hf::values(),
                        dict,
                        item,
                    );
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
                    crate::upcalls::reovim_lua_copy_ref(
                        (*obj).data.lua_ref,
                        crate::api::helpers::helpers_hf::lua(),
                    )
                };
                let name = userfunc::reovim_user_register_luafunc(
                    crate::api::helpers::helpers_hf::user(),
                    reference,
                );
                (*tv).kind = 3;
                (*tv).data = Payload {
                    string: allocation::reovim_xstrdup(
                        name,
                        crate::api::helpers::helpers_hf::allocation(),
                    ),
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
                    let name = userfunc::register_script_ref(
                        &*crate::api::helpers::helpers_hf::user(),
                        engine,
                        reference,
                    );
                    (*tv).kind = 3;
                    (*tv).data = Payload {
                        string: allocation::reovim_xstrdup(
                            name,
                            crate::api::helpers::helpers_hf::allocation(),
                        ),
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
        let host = &helpers::reovim_api_helpers_host;
        let object = vim_to_object(host, tv, ptr::null_mut(), false);
        let argument = crate::script::api_object::from_api_with_strings(&object, decode);
        helpers::free_object(host, object);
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
        object_to_vim(
            &helpers::reovim_api_helpers_host,
            &mut object,
            tv,
            false,
            ptr::null_mut(),
        );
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
 pub unsafe extern "C" fn $name(h:*const Host,$($arg:$ty),*)->$ret{unsafe{$kernel(&*h,$($arg),*)}}
}}
export!(reovim_api_vim_to_object,vim_to_object,(tv:*mut Value,arena:*mut Arena,reuse:bool)->Object);
export!(reovim_api_object_to_vim_take_luaref,object_to_vim,(o:*mut Object,tv:*mut Value,take:bool,err:*mut Error)->());
/// # Safety
/// Input Object remains borrowed; tv is writable and uninitialized.
pub unsafe extern "C" fn reovim_api_object_to_vim(
    h: *const Host,
    mut o: Object,
    tv: *mut Value,
    err: *mut Error,
) {
    unsafe { object_to_vim(&*h, &mut o, tv, false, err) }
}

/// # Safety
/// Arguments obey the original Native API layout and ownership.
pub unsafe extern "C" fn reovim_api_vim_to_object_native(
    tv: *mut Value,
    arena: *mut Arena,
    reuse: bool,
) -> Object {
    unsafe { vim_to_object(&helpers::reovim_api_helpers_host, tv, arena, reuse) }
}

/// # Safety
/// Arguments obey the original Native API layout and ownership.
pub unsafe extern "C" fn reovim_api_object_to_vim_take_luaref_native(
    o: *mut Object,
    tv: *mut Value,
    take: bool,
    err: *mut Error,
) {
    unsafe { object_to_vim(&helpers::reovim_api_helpers_host, o, tv, take, err) }
}

/// # Safety
/// Input is borrowed and tv/error obey Native converter ownership.
pub unsafe extern "C" fn reovim_api_object_to_vim_native(
    mut o: Object,
    tv: *mut Value,
    err: *mut Error,
) {
    unsafe { object_to_vim(&helpers::reovim_api_helpers_host, &mut o, tv, false, err) }
}

// `api/private/converter.c` is not compiled under REOVIM_RUST_CORE.
/// # Safety
/// Retains Neovim's `vim_to_object` C entry point contract.
pub unsafe extern "C" fn entry_vim_to_object(
    tv: *mut Value,
    arena: *mut Arena,
    reuse: bool,
) -> Object {
    unsafe { vim_to_object(&helpers::reovim_api_helpers_host, tv, arena, reuse) }
}

/// # Safety
/// Retains Neovim's `object_to_vim` C entry point contract.
pub unsafe extern "C" fn entry_object_to_vim(mut o: Object, tv: *mut Value, err: *mut Error) {
    unsafe { object_to_vim(&helpers::reovim_api_helpers_host, &mut o, tv, false, err) }
}

/// # Safety
/// Retains Neovim's `object_to_vim_take_luaref` C entry point contract.
pub unsafe extern "C" fn entry_object_to_vim_take_luaref(
    o: *mut Object,
    tv: *mut Value,
    take: bool,
    err: *mut Error,
) {
    unsafe { object_to_vim(&helpers::reovim_api_helpers_host, o, tv, take, err) }
}

pub(crate) mod direct {
    use super::{Arena, Object, Value, reovim_api_vim_to_object};

    pub(crate) unsafe fn vim_to_object(
        tv: *mut Value,
        arena: *mut Arena,
        reuse_strdata: bool,
    ) -> Object {
        unsafe {
            reovim_api_vim_to_object(crate::host_tables::api_helpers(), tv, arena, reuse_strdata)
        }
    }
}
