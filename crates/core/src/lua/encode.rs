#![allow(unused_variables)]
//! Lua specialization of the iterative Vimscript encoder, including native copy IDs.
use super::*;
use crate::hashtab::HashItem;
use crate::value::expression::evaluator::{self, parser};
use crate::value::{Dict, DictItem, List, ListItem};
use core::mem::offset_of;

#[derive(Clone, Copy)]
struct Frame {
    kind: u8, // dictionary, list, msgpack pairs
    container: *mut c_void,
    saved_id: i32,
    item: *mut ListItem,
    hash: *mut HashItem,
    remaining: usize,
}
unsafe fn nil(state: *mut State, h: &ConverterHost) {
    unsafe {
        if super::converter_retired::typval_conv_special {
            lua_pushnil(state);
        } else {
            super::executor::retired::nlua_pushref(
                state,
                super::converter_retired::reovim_lua_nil_reference(),
            );
        }
    }
}
unsafe fn empty_dict(state: *mut State, h: &ConverterHost) {
    unsafe {
        if super::converter_retired::typval_conv_special {
            reovim_lua_create_typed_table(state, 0, 0, DICT_OBJECT, h);
        } else {
            lua_createtable(state, 0, 0);
            super::executor::retired::nlua_pushref(
                state,
                super::converter_retired::reovim_lua_empty_dictionary(),
            );
            lua_setmetatable(state, -2);
        }
    }
}
unsafe fn start(
    state: *mut State,
    h: &ConverterHost,
    frames: &mut Stack<Frame>,
    mut frame: Frame,
    copy_id: i32,
    length: usize,
) -> bool {
    unsafe {
        let id = if frame.kind == 0 {
            ptr::addr_of_mut!((*frame.container.cast::<Dict>()).copy_id)
        } else {
            ptr::addr_of_mut!((*frame.container.cast::<List>()).copy_id)
        };
        frame.saved_id = *id;
        if *id == copy_id {
            for backref in (0..frames.len()).rev() {
                let previous = frames.item(backref);
                if previous.kind == frame.kind && previous.container == frame.container {
                    // Native encoder keeps a table and pending key per ancestor.
                    lua_pushvalue(state, -((frames.len() - backref) as i32 * 2));
                    break;
                }
            }
            return true;
        }
        *id = copy_id;
        let top = lua_gettop(state);
        if lua_checkstack(state, top + 3) == 0 {
            super::converter_retired::reovim_lua_container_stack_error(top + 3);
            return false;
        }
        if frame.kind == 1 {
            lua_createtable(state, length as i32, 0);
            lua_pushnumber(state, 1.0);
        } else {
            lua_createtable(state, 0, length as i32);
        }
        frames.push(frame, super::allocator_host());
        true
    }
}
unsafe fn list(
    state: *mut State,
    h: &ConverterHost,
    frames: &mut Stack<Frame>,
    input: *mut List,
    copy_id: i32,
    pairs: bool,
) -> bool {
    unsafe {
        if input.is_null() || (*input).len == 0 {
            if pairs {
                empty_dict(state, h);
            } else {
                lua_createtable(state, 0, 0);
            }
            return true;
        }
        start(
            state,
            h,
            frames,
            Frame {
                kind: if pairs { 2 } else { 1 },
                container: input.cast(),
                saved_id: 0,
                item: (*input).first,
                hash: ptr::null_mut(),
                remaining: 0,
            },
            copy_id,
            (*input).len as usize,
        )
    }
}
unsafe fn regular_dict(
    state: *mut State,
    h: &ConverterHost,
    frames: &mut Stack<Frame>,
    input: *mut Dict,
    copy_id: i32,
) -> bool {
    unsafe {
        start(
            state,
            h,
            frames,
            Frame {
                kind: 0,
                container: input.cast(),
                saved_id: 0,
                item: ptr::null_mut(),
                hash: (*input).table.array,
                remaining: (*input).table.used,
            },
            copy_id,
            (*input).table.used,
        )
    }
}
unsafe fn length(input: *const List) -> i32 {
    unsafe { if input.is_null() { 0 } else { (*input).len } }
}
// None means a malformed special value: Native falls back to an ordinary dictionary.
unsafe fn special_dict(
    state: *mut State,
    h: &ConverterHost,
    frames: &mut Stack<Frame>,
    input: *mut Dict,
    copy_id: i32,
) -> Option<bool> {
    unsafe {
        let values = value::decode::value_host();
        let type_item = value::reovim_tv_dict_find(values, input, c"_TYPE".as_ptr().cast(), 5);
        if type_item.is_null() || (*type_item).value.kind != 4 {
            return None;
        }
        let value_item = value::reovim_tv_dict_find(values, input, c"_VAL".as_ptr().cast(), 4);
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
        match kind {
            0 => nil(state, h),
            1 if tv.kind == 1 => lua_pushboolean(state, i32::from(tv.data.number != 0)),
            2 if tv.kind == 4 && length(tv.data.list) == 4 => {
                let mut item = (*tv.data.list).first;
                let mut parts = [0i64; 4];
                for (index, part) in parts.iter_mut().enumerate() {
                    if (*item).value.kind != 1 {
                        return None;
                    }
                    *part = (*item).value.data.number;
                    if (index == 0 && *part == 0) || (index > 0 && *part < 0) {
                        return None;
                    }
                    item = (*item).next;
                }
                let number =
                    ((parts[1] as u64) << 62) | ((parts[2] as u64) << 31) | parts[3] as u64;
                lua_pushnumber(
                    state,
                    if parts[0] > 0 {
                        number as f64
                    } else {
                        number.wrapping_neg() as i64 as f64
                    },
                );
            }
            3 if tv.kind == 6 => lua_pushnumber(state, tv.data.float),
            4 if tv.kind == 4 => {
                let mut length = 0;
                let mut buffer = ptr::null_mut();
                if !parser::reovim_encode_vim_list_to_buf(
                    super::evaluator_host(),
                    tv.data.list,
                    &mut length,
                    &mut buffer,
                ) {
                    return None;
                }
                lua_pushlstring(state, buffer, length);
                ((*super::allocator_host()).free)(buffer.cast());
            }
            5 if tv.kind == 4 => return Some(list(state, h, frames, tv.data.list, copy_id, false)),
            6 if tv.kind == 4 => {
                let input = tv.data.list;
                if !input.is_null() {
                    let mut item = (*input).first;
                    while !item.is_null() {
                        if (*item).value.kind != 4 || length((*item).value.data.list) != 2 {
                            return None;
                        }
                        item = (*item).next;
                    }
                }
                return Some(list(state, h, frames, input, copy_id, true));
            }
            7 if tv.kind == 4 && length(tv.data.list) == 2 => {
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
                    super::evaluator_host(),
                    (*last).value.data.list,
                    &mut length,
                    &mut buffer,
                ) {
                    return None;
                }
                nil(state, h);
                ((*super::allocator_host()).free)(buffer.cast());
            }
            _ => return None,
        }
        Some(true)
    }
}
unsafe fn one(
    state: *mut State,
    h: &ConverterHost,
    frames: &mut Stack<Frame>,
    tv: Value,
    copy_id: i32,
) -> bool {
    unsafe {
        match tv.kind {
            1 => lua_pushnumber(state, tv.data.number as f64),
            2 => {
                let text = tv.data.string;
                lua_pushlstring(
                    state,
                    text,
                    if text.is_null() {
                        0
                    } else {
                        crate::garray::string_len(text)
                    },
                );
            }
            3 | 9 => {
                let name = if tv.kind == 3 {
                    tv.data.string
                } else {
                    evaluator::reovim_partial_name(super::evaluator_host(), tv.data.pointer.cast())
                };
                let function = if name.is_null() {
                    ptr::null_mut()
                } else {
                    userfunc::reovim_user_find_func(super::user_host(), name)
                };
                if !function.is_null() && (*function).flags & 0x800 != 0 {
                    super::executor::retired::nlua_pushref(state, (*function).lua_ref);
                } else {
                    nil(state, h);
                }
            }
            4 => return list(state, h, frames, tv.data.list, copy_id, false),
            5 => {
                let input = tv.data.dict;
                if input.is_null() || (*input).table.used == 0 {
                    empty_dict(state, h);
                } else {
                    if (*input).table.used == 2
                        && let Some(result) = special_dict(state, h, frames, input, copy_id)
                    {
                        return result;
                    }
                    return regular_dict(state, h, frames, input, copy_id);
                }
            }
            6 => lua_pushnumber(state, tv.data.float),
            7 => {
                if tv.data.small == 0 || tv.data.small == 1 {
                    lua_pushboolean(state, i32::from(tv.data.small == 1));
                }
            }
            8 => {
                if tv.data.small == super::SPECIAL_NULL {
                    nil(state, h);
                }
            }
            10 => {
                let blob = tv.data.blob;
                let (text, length) = if blob.is_null() {
                    (c"".as_ptr().cast::<u8>(), 0)
                } else {
                    ((*blob).array.data.cast_const(), (*blob).array.len as usize)
                };
                lua_pushlstring(state, text, length);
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
unsafe fn encode(state: *mut State, h: &ConverterHost, input: Value) -> bool {
    unsafe {
        let copy_id = evaluator::reovim_get_copyID(super::evaluator_host());
        let mut frames = Stack::<Frame>::new();
        let mut okay = one(state, h, &mut frames, input, copy_id);
        let values = value::decode::value_host();
        while okay && frames.len() != 0 {
            let index = frames.len() - 1;
            let mut frame = frames.item(index);
            let child;
            if frame.kind == 0 {
                let dict = frame.container.cast::<Dict>();
                if frame.remaining == 0 {
                    frames.pop();
                    (*dict).copy_id = frame.saved_id;
                    lua_rawset(state, -3);
                    continue;
                }
                if frame.remaining != (*dict).table.used {
                    lua_rawset(state, -3);
                }
                while (*frame.hash).key.is_null() || (*frame.hash).key == values.removed {
                    frame.hash = frame.hash.add(1);
                }
                let key = (*frame.hash).key;
                let item = key.byte_sub(offset_of!(DictItem, key)).cast::<DictItem>();
                frame.hash = frame.hash.add(1);
                frame.remaining -= 1;
                frames.set(index, frame);
                lua_pushlstring(state, key, crate::garray::string_len(key));
                child = (*item).value;
            } else {
                let list = frame.container.cast::<List>();
                if frame.item.is_null() {
                    frames.pop();
                    (*list).copy_id = frame.saved_id;
                    lua_rawset(state, -3);
                    continue;
                }
                if frame.item != (*list).first {
                    if frame.kind == 1 {
                        let key = lua_tonumber(state, -2);
                        lua_rawset(state, -3);
                        lua_pushnumber(state, key + 1.0);
                    } else {
                        lua_rawset(state, -3);
                    }
                }
                let item = frame.item;
                frame.item = (*item).next;
                frames.set(index, frame);
                if frame.kind == 1 {
                    child = (*item).value;
                } else {
                    let pair = (*item).value.data.list;
                    okay = one(state, h, &mut frames, (*(*pair).first).value, copy_id);
                    if !okay {
                        break;
                    }
                    child = (*(*pair).last).value;
                }
            }
            okay = one(state, h, &mut frames, child, copy_id);
        }
        // As in Native, failed conversion retains the active containers' copy IDs.
        frames.destroy(super::allocator_host());
        okay
    }
}
/// # Safety
/// State and value belong to Native; callbacks and shared layouts must remain live.
pub unsafe extern "C-unwind" fn reovim_lua_push_value(
    state: *mut State,
    value: *mut Value,
    flags: i32,
    host: *const ConverterHost,
) -> bool {
    unsafe {
        let h = &*host;
        super::converter_retired::typval_conv_special = flags & 1 != 0;
        let initial = lua_gettop(state);
        if lua_checkstack(state, initial + 2) == 0 {
            super::converter_retired::reovim_lua_stack_error(initial + 4);
            return false;
        }
        if !encode(state, h, *value) {
            return false;
        }
        debug_assert_eq!(lua_gettop(state), initial + 1);
        true
    }
}
