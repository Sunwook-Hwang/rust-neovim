//! Lua specialization of the iterative Vimscript encoder, including native copy IDs.
use super::*;
use crate::hashtab::HashItem;
use crate::value::expression::evaluator::{self, parser};
use crate::value::{Dict, DictItem, List, ListItem};
use core::mem::offset_of;

#[derive(Clone, Copy)]
enum FrameState {
    Dict {
        dict: *mut Dict,
        hash: *mut HashItem,
        remaining: usize,
    },
    List {
        list: *mut List,
        item: *mut ListItem,
        pairs: bool,
    },
}

impl FrameState {
    fn same_container(self, other: Self) -> bool {
        match (self, other) {
            (Self::Dict { dict: a, .. }, Self::Dict { dict: b, .. }) => a == b,
            (
                Self::List {
                    list: a, pairs: pa, ..
                },
                Self::List {
                    list: b, pairs: pb, ..
                },
            ) => pa == pb && a == b,
            _ => false,
        }
    }
}

#[derive(Clone, Copy)]
struct Frame {
    saved_id: i32,
    state: FrameState,
}

/// Pure Safe Rust decoder for Vimscript msgpack 4-part integer tuples `[sign, hi2, mid31, lo31]`.
pub(crate) fn decode_msgpack_int64(parts: [i64; 4]) -> Option<f64> {
    if parts[0] == 0 || parts[1] < 0 || parts[2] < 0 || parts[3] < 0 {
        return None;
    }
    let number = ((parts[1] as u64) << 62) | ((parts[2] as u64) << 31) | (parts[3] as u64);
    Some(if parts[0] > 0 {
        number as f64
    } else {
        number.wrapping_neg() as i64 as f64
    })
}

fn push_nil(lua: LuaStack, special: bool) {
    if special {
        lua.push_nil();
    } else {
        lua.push_nil_ref();
    }
}

fn push_empty_dict(lua: LuaStack, special: bool) {
    if special {
        super::push_typed_table(lua, 0, 0, DICT_OBJECT);
    } else {
        lua.create_table(0, 0);
        lua.push_empty_dict_ref();
        lua.set_metatable(-2);
    }
}

/// # Safety
/// Container pointers inside `frame_state` must be valid live Vim `Dict`/`List` pointers.
unsafe fn start_container(
    lua: LuaStack,
    frames: &mut Stack<Frame>,
    frame_state: FrameState,
    copy_id: i32,
    length: usize,
) -> bool {
    // SAFETY: Caller guarantees `dict`/`list` in `frame_state` is non-null and live.
    let (id_ptr, saved_id, is_array) = unsafe {
        let (id_ptr, is_array) = match frame_state {
            FrameState::Dict { dict, .. } => (ptr::addr_of_mut!((*dict).copy_id), false),
            FrameState::List { list, pairs, .. } => (ptr::addr_of_mut!((*list).copy_id), !pairs),
        };
        (id_ptr, *id_ptr, is_array)
    };
    if saved_id == copy_id {
        for backref in (0..frames.len()).rev() {
            if frames.item(backref).state.same_container(frame_state) {
                // Native encoder keeps a table and pending key per ancestor.
                lua.push_value(-((frames.len() - backref) as i32 * 2));
                break;
            }
        }
        return true;
    }
    // SAFETY: `id_ptr` points to the live container's `copy_id` field; restored on frame pop.
    unsafe { *id_ptr = copy_id };
    let top = lua.get_top();
    if !lua.check_stack(top + 3) {
        super::converter_retired::reovim_lua_container_stack_error(top + 3);
        return false;
    }
    if is_array {
        lua.create_table(length as i32, 0);
        lua.push_number(1.0);
    } else {
        lua.create_table(0, length as i32);
    }
    frames.push(Frame {
        saved_id,
        state: frame_state,
    });
    true
}

// None means a malformed special value: Native falls back to an ordinary dictionary.
unsafe fn special_dict(
    lua: LuaStack,
    frames: &mut Stack<Frame>,
    input: *mut Dict,
    copy_id: i32,
    special: bool,
) -> Option<bool> {
    // SAFETY: `input` is a live non-null `Dict` with 2 entries owned by Native.
    unsafe {
        let type_item = value::reovim_tv_dict_find(input, c"_TYPE".as_ptr().cast(), 5);
        if type_item.is_null() || (*type_item).value.kind != 4 {
            return None;
        }
        let value_item = value::reovim_tv_dict_find(input, c"_VAL".as_ptr().cast(), 4);
        if value_item.is_null() {
            return None;
        }
        let mut kind = 0;
        while kind < 8
            && (*type_item).value.data.list.cast_const() != value::decode::msgpack_type_list(kind)
        {
            kind += 1;
        }
        let tv = (*value_item).value;
        let list_len = |list: *const List| if list.is_null() { 0 } else { (*list).len };
        match kind {
            0 => push_nil(lua, special),
            1 if tv.kind == 1 => lua.push_bool(tv.data.number != 0),
            2 if tv.kind == 4 && list_len(tv.data.list) == 4 => {
                let mut item = (*tv.data.list).first;
                let mut parts = [0i64; 4];
                for part in &mut parts {
                    if (*item).value.kind != 1 {
                        return None;
                    }
                    *part = (*item).value.data.number;
                    item = (*item).next;
                }
                let decoded = decode_msgpack_int64(parts)?;
                lua.push_number(decoded);
            }
            3 if tv.kind == 6 => lua.push_number(tv.data.float),
            4 if tv.kind == 4 => {
                let mut length = 0;
                let mut buffer = ptr::null_mut();
                if !parser::reovim_encode_vim_list_to_buf(tv.data.list, &mut length, &mut buffer) {
                    return None;
                }
                let slice = if length == 0 || buffer.is_null() {
                    &[]
                } else {
                    core::slice::from_raw_parts(buffer, length)
                };
                lua.push_bytes(slice);
                reovim_base::allocation::ops::free(buffer.cast());
            }
            5 if tv.kind == 4 => {
                let list_ptr = tv.data.list;
                if list_ptr.is_null() || (*list_ptr).len == 0 {
                    lua.create_table(0, 0);
                    return Some(true);
                }
                return Some(start_container(
                    lua,
                    frames,
                    FrameState::List {
                        list: list_ptr,
                        item: (*list_ptr).first,
                        pairs: false,
                    },
                    copy_id,
                    (*list_ptr).len as usize,
                ));
            }
            6 if tv.kind == 4 => {
                let list_ptr = tv.data.list;
                if !list_ptr.is_null() {
                    let mut item = (*list_ptr).first;
                    while !item.is_null() {
                        if (*item).value.kind != 4 || list_len((*item).value.data.list) != 2 {
                            return None;
                        }
                        item = (*item).next;
                    }
                }
                if list_ptr.is_null() || (*list_ptr).len == 0 {
                    push_empty_dict(lua, special);
                    return Some(true);
                }
                return Some(start_container(
                    lua,
                    frames,
                    FrameState::List {
                        list: list_ptr,
                        item: (*list_ptr).first,
                        pairs: true,
                    },
                    copy_id,
                    (*list_ptr).len as usize,
                ));
            }
            7 if tv.kind == 4 && list_len(tv.data.list) == 2 => {
                let first = (*tv.data.list).first;
                let last = (*tv.data.list).last;
                if (*first).value.kind != 1
                    || !(-128..=127).contains(&(*first).value.data.number)
                    || (*last).value.kind != 4
                {
                    return None;
                }
                let mut length = 0;
                let mut buffer = ptr::null_mut();
                if !parser::reovim_encode_vim_list_to_buf(
                    (*last).value.data.list,
                    &mut length,
                    &mut buffer,
                ) {
                    return None;
                }
                push_nil(lua, special);
                reovim_base::allocation::ops::free(buffer.cast());
            }
            _ => return None,
        }
        Some(true)
    }
}

unsafe fn encode_one(
    lua: LuaStack,
    frames: &mut Stack<Frame>,
    tv: Value,
    copy_id: i32,
    special: bool,
) -> bool {
    // SAFETY: `tv` is a live Vimscript `typval_T` whose tagged union payload matches `tv.kind`.
    unsafe {
        match tv.kind {
            1 => lua.push_number(tv.data.number as f64),
            2 => {
                let text = tv.data.string;
                let bytes = if text.is_null() {
                    &[]
                } else {
                    core::slice::from_raw_parts(text, crate::garray::string_len(text))
                };
                lua.push_bytes(bytes);
            }
            3 | 9 => {
                let name = if tv.kind == 3 {
                    tv.data.string
                } else {
                    evaluator::reovim_partial_name(tv.data.pointer.cast())
                };
                let function = if name.is_null() {
                    ptr::null_mut()
                } else {
                    userfunc::reovim_user_find_func(name)
                };
                if !function.is_null() && (*function).flags & 0x800 != 0 {
                    super::executor::retired::nlua_pushref(lua.as_ptr(), (*function).lua_ref);
                } else {
                    push_nil(lua, special);
                }
            }
            4 => {
                let list_ptr = tv.data.list;
                if list_ptr.is_null() || (*list_ptr).len == 0 {
                    lua.create_table(0, 0);
                    return true;
                }
                return start_container(
                    lua,
                    frames,
                    FrameState::List {
                        list: list_ptr,
                        item: (*list_ptr).first,
                        pairs: false,
                    },
                    copy_id,
                    (*list_ptr).len as usize,
                );
            }
            5 => {
                let input = tv.data.dict;
                if input.is_null() || (*input).table.used == 0 {
                    push_empty_dict(lua, special);
                } else {
                    if (*input).table.used == 2
                        && let Some(result) = special_dict(lua, frames, input, copy_id, special)
                    {
                        return result;
                    }
                    return start_container(
                        lua,
                        frames,
                        FrameState::Dict {
                            dict: input,
                            hash: (*input).table.array,
                            remaining: (*input).table.used,
                        },
                        copy_id,
                        (*input).table.used,
                    );
                }
            }
            6 => lua.push_number(tv.data.float),
            7 => {
                if tv.data.small == 0 || tv.data.small == 1 {
                    lua.push_bool(tv.data.small == 1);
                }
            }
            8 => {
                if tv.data.small == super::SPECIAL_NULL {
                    push_nil(lua, special);
                }
            }
            10 => {
                let blob = tv.data.blob;
                let bytes =
                    if blob.is_null() || (*blob).array.data.is_null() || (*blob).array.len == 0 {
                        &[]
                    } else {
                        core::slice::from_raw_parts(
                            (*blob).array.data.cast_const(),
                            (*blob).array.len as usize,
                        )
                    };
                lua.push_bytes(bytes);
            }
            _ => {
                super::converter_retired::internal_error(
                    c"convert_one_value_to_lua()".as_ptr().cast(),
                );
                return false;
            }
        }
        true
    }
}

unsafe fn encode(lua: LuaStack, input: Value, special: bool) -> bool {
    // SAFETY: `input` and all transitively reachable `Dict`/`List` containers belong to Native
    // and remain live for the duration of this synchronous encoding pass.
    unsafe {
        let copy_id = evaluator::reovim_get_copyID();
        let mut frames = Stack::<Frame>::new();
        let mut okay = encode_one(lua, &mut frames, input, copy_id, special);
        while okay && frames.len() != 0 {
            let index = frames.len() - 1;
            let mut frame = frames.item(index);
            let child;
            match &mut frame.state {
                FrameState::Dict {
                    dict,
                    hash,
                    remaining,
                } => {
                    let dict_ptr = *dict;
                    if *remaining == 0 {
                        frames.pop();
                        (*dict_ptr).copy_id = frame.saved_id;
                        lua.raw_set(-3);
                        continue;
                    }
                    if *remaining != (*dict_ptr).table.used {
                        lua.raw_set(-3);
                    }
                    while (**hash).key.is_null() || (**hash).key == crate::value::host::removed() {
                        *hash = hash.add(1);
                    }
                    let key = (**hash).key;
                    let item = key.byte_sub(offset_of!(DictItem, key)).cast::<DictItem>();
                    *hash = hash.add(1);
                    *remaining -= 1;
                    frames.set(index, frame);
                    let key_bytes =
                        core::slice::from_raw_parts(key, crate::garray::string_len(key));
                    lua.push_bytes(key_bytes);
                    child = (*item).value;
                }
                FrameState::List { list, item, pairs } => {
                    let list_ptr = *list;
                    if item.is_null() {
                        frames.pop();
                        (*list_ptr).copy_id = frame.saved_id;
                        lua.raw_set(-3);
                        continue;
                    }
                    if *item != (*list_ptr).first {
                        if !*pairs {
                            let key = lua.to_number(-2);
                            lua.raw_set(-3);
                            lua.push_number(key + 1.0);
                        } else {
                            lua.raw_set(-3);
                        }
                    }
                    let current = *item;
                    *item = (*current).next;
                    let is_pairs = *pairs;
                    frames.set(index, frame);
                    if !is_pairs {
                        child = (*current).value;
                    } else {
                        let pair = (*current).value.data.list;
                        okay =
                            encode_one(lua, &mut frames, (*(*pair).first).value, copy_id, special);
                        if !okay {
                            break;
                        }
                        child = (*(*pair).last).value;
                    }
                }
            }
            okay = encode_one(lua, &mut frames, child, copy_id, special);
        }
        // As in Native, failed conversion retains the active containers' copy IDs.
        okay
    }
}

/// # Safety
/// State and value belong to Native; callbacks and shared layouts must remain live.
pub unsafe extern "C-unwind" fn reovim_lua_push_value(
    state: *mut State,
    value: *mut Value,
    flags: i32,
) -> bool {
    let special = flags & 1 != 0;
    // SAFETY: Caller provides a live `lua_State*` and valid `*mut Value`.
    let (lua, input) = unsafe { (LuaStack::from_raw(state), *value) };
    let initial = lua.get_top();
    if !lua.check_stack(initial + 2) {
        super::converter_retired::reovim_lua_stack_error(initial + 4);
        return false;
    }
    // SAFETY: `input` and its reachable Vim containers are live on the main thread.
    if !unsafe { encode(lua, input, special) } {
        return false;
    }
    debug_assert_eq!(lua.get_top(), initial + 1);
    true
}

#[cfg(test)]
mod encode_safe_tests {
    use super::decode_msgpack_int64;

    #[test]
    fn decode_msgpack_int64_handles_positive_negative_and_invalid_parts() {
        assert_eq!(decode_msgpack_int64([1, 0, 0, 42]), Some(42.0));
        assert_eq!(decode_msgpack_int64([-1, 0, 0, 42]), Some(-42.0));
        assert_eq!(
            decode_msgpack_int64([1, 0, 1, 0]),
            Some((1u64 << 31) as f64)
        );
        assert_eq!(decode_msgpack_int64([0, 0, 0, 1]), None);
        assert_eq!(decode_msgpack_int64([1, -1, 0, 0]), None);
        assert_eq!(decode_msgpack_int64([1, 0, -1, 0]), None);
        assert_eq!(decode_msgpack_int64([1, 0, 0, -1]), None);
    }
}
