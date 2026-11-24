//! Iterative value release uses the original inline conversion frames and allocator.
use super::*;
use crate::value::expression::evaluator::{self, parser::*};
use crate::viml::{self, Host, Vector};
use core::mem::MaybeUninit;
type Stack = Vector<ConversionValue, 8>;
unsafe extern "C" fn unused_check(_: bool) {}

unsafe fn push(
    stack: *mut Stack,
    frame: ConversionValue,
    allocation: &Host,
) -> *mut ConversionValue {
    unsafe {
        viml::push(stack, frame, allocation);
        (*stack).items.add((*stack).size - 1)
    }
}
unsafe fn dict_frame(
    stack: *mut Stack,
    value: *mut Value,
    location: *mut *mut Dict,
    copy_id: i32,
    allocation: &Host,
) {
    unsafe {
        let dict = *location;
        let saved = (*dict).copy_id;
        (*dict).copy_id = copy_id;
        let frame = push(
            stack,
            ConversionValue {
                kind: 0,
                value,
                copy_id: saved,
                data: ConversionPayload {
                    dict: ConversionDict {
                        dict,
                        location,
                        slot: (*dict).table.array,
                        todo: (*dict).table.used,
                    },
                },
            },
            allocation,
        );
        reovim_value_clear_dict_start(value, location, ptr::null(), frame);
    }
}
// A shared container is detached without constructing a frame that would be
// immediately popped. Empty containers skip copy-ID checking in Native too.
#[inline]
unsafe fn detach_shared(value: *mut Value, copy_id: i32) -> bool {
    unsafe {
        let detached = match (*value).kind {
            LIST => {
                let list = (*value).data.list;
                if !list.is_null()
                    && (*list).refs > 1
                    && ((*list).len == 0 || (*list).copy_id != copy_id)
                {
                    (*list).refs -= 1;
                    (*value).data.list = ptr::null_mut();
                    true
                } else {
                    false
                }
            }
            DICT => {
                let dict = (*value).data.dict;
                if !dict.is_null()
                    && (*dict).refs > 1
                    && ((*dict).table.used == 0 || (*dict).copy_id != copy_id)
                {
                    (*dict).refs -= 1;
                    (*value).data.dict = ptr::null_mut();
                    true
                } else {
                    false
                }
            }
            _ => false,
        };
        if detached {
            (*value).lock = 0;
        }
        detached
    }
}
unsafe fn one(
    h: &ControlHost,
    stack: *mut Stack,
    value: *mut Value,
    copy_id: i32,
    allocation: &Host,
) -> bool {
    unsafe {
        // UNKNOWN is an error inside containers; only top-level clear accepts it.
        if (*value).kind != UNKNOWN && clear_scalar(value) {
            return true;
        }
        if detach_shared(value, copy_id) {
            return true;
        }
        let v = &*h.values();
        match (*value).kind {
            STRING => {
                (v.free)((*value).data.string.cast());
                (*value).data.string = ptr::null_mut();
                (*value).lock = 0;
            }
            BLOB => {
                reovim_tv_blob_unref(h.values(), (*value).data.blob);
                (*value).data.blob = ptr::null_mut();
                (*value).lock = 0;
            }
            FUNC | PARTIAL => {
                let partial = (*value).data.pointer.cast::<Partial>();
                let name = if (*value).kind == PARTIAL {
                    if partial.is_null() {
                        ptr::null_mut()
                    } else {
                        evaluator::reovim_partial_name(h.evaluator(), partial)
                    }
                } else {
                    (*value).data.string
                };
                if reovim_value_clear_func_start(h, value, name) == 1 {
                    return true;
                }
                if (*value).kind == FUNC {
                    reovim_value_clear_func_end(h, value, copy_id);
                } else {
                    push(
                        stack,
                        ConversionValue {
                            kind: 3,
                            value,
                            copy_id: copy_id.wrapping_sub(1),
                            data: ConversionPayload {
                                partial: ConversionPartial { stage: 0, partial },
                            },
                        },
                        allocation,
                    );
                }
            }
            LIST => {
                let list = (*value).data.list;
                if list_len(list) == 0 {
                    reovim_tv_list_unref(h.values(), list);
                    (*value).data.list = ptr::null_mut();
                    (*value).lock = 0;
                } else if (*list).copy_id != copy_id {
                    let saved = (*list).copy_id;
                    (*list).copy_id = copy_id;
                    let frame = push(
                        stack,
                        ConversionValue {
                            kind: 1,
                            value,
                            copy_id: saved,
                            data: ConversionPayload {
                                list: ConversionList {
                                    list,
                                    item: (*list).first,
                                },
                            },
                        },
                        allocation,
                    );
                    reovim_value_clear_list_start(value, frame);
                }
            }
            DICT => {
                let location = ptr::addr_of_mut!((*value).data.dict);
                if dict_len(*location) == 0 {
                    reovim_value_clear_empty_dict(h, value, location);
                } else if (**location).copy_id != copy_id {
                    dict_frame(stack, value, location, copy_id, allocation);
                }
            }
            UNKNOWN => {
                crate::value::expression::evaluator::retired::hosts::internal_error(
                    c"_typval_encode_nothing_convert_one_value()"
                        .as_ptr()
                        .cast(),
                );
                return false;
            }
            _ => unreachable!(),
        }
        true
    }
}
/// # Safety
/// Value owns its Native references, and host callbacks/allocator remain live
/// throughout release. Container graph may contain shared or cyclic references.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_value_clear_full(
    host: *const ControlHost,
    value: *mut Value,
) -> i32 {
    unsafe {
        if clear_scalar(value) {
            return 1;
        }
        let h = &*host;
        let copy_id = evaluator::reovim_get_copyID(h.evaluator());
        if detach_shared(value, copy_id) {
            return 1;
        }
        if (*value).kind == PARTIAL {
            let partial = (*value).data.pointer.cast::<Partial>();
            // A stored name is a pure borrow. A function-name callback may
            // reenter, so that case retains the complete dispatch below.
            if !partial.is_null() && (*partial).refs > 1 && !(*partial).name.is_null() {
                return reovim_value_clear_func_start(h, value, (*partial).name);
            }
        }
        // A function name has no child frames. Keep copy-ID and callbacks in
        // Native order, including the end dispatch after possible reentry.
        if (*value).kind == FUNC {
            let name = (*value).data.string;
            if reovim_value_clear_func_start(h, value, name) != 1 {
                reovim_value_clear_func_end(h, value, copy_id);
            }
            return 1;
        }
        let array = &*(*h.values()).array;
        let allocation = Host {
            mbyte: ptr::null(),
            malloc: array.alloc,
            realloc: array.realloc,
            free: array.free,
            check: unused_check,
        };
        let mut storage = MaybeUninit::<Stack>::uninit();
        let stack = storage.as_mut_ptr();
        viml::initialize(stack);
        let mut ok = one(h, stack, value, copy_id, &allocation);
        while ok && (*stack).size != 0 {
            let frame = (*stack).items.add((*stack).size - 1);
            let leaf = match (*frame).kind {
                0 => {
                    let data = (*frame).data.dict;
                    if data.todo == 0 {
                        (*stack).size -= 1;
                        (*data.dict).copy_id = (*frame).copy_id;
                        reovim_value_clear_dict_end(h, (*frame).value, data.location, ptr::null());
                        continue;
                    }
                    let mut slot = data.slot;
                    while (*slot).key.is_null() || (*slot).key == (*h.values()).removed {
                        slot = slot.add(1);
                    }
                    let item = dict_slot_item(slot);
                    (*frame).data.dict.slot = slot.add(1);
                    (*frame).data.dict.todo -= 1;
                    ptr::addr_of_mut!((*item).value)
                }
                1 => {
                    let data = (*frame).data.list;
                    if data.item.is_null() {
                        (*stack).size -= 1;
                        (*data.list).copy_id = (*frame).copy_id;
                        reovim_value_clear_list_end(h, (*frame).value);
                        continue;
                    }
                    (*frame).data.list.item = (*data.item).next;
                    ptr::addr_of_mut!((*data.item).value)
                }
                3 => {
                    let data = (*frame).data.partial;
                    match data.stage {
                        0 => {
                            (*frame).data.partial.stage = 1;
                            if !data.partial.is_null() && (*data.partial).argc > 0 {
                                let argv = (*data.partial).argv;
                                push(
                                    stack,
                                    ConversionValue {
                                        kind: 4,
                                        value: ptr::null_mut(),
                                        copy_id: copy_id.wrapping_sub(1),
                                        data: ConversionPayload {
                                            arguments: ConversionArguments {
                                                argument: argv,
                                                argv,
                                                todo: (*data.partial).argc as usize,
                                            },
                                        },
                                    },
                                    &allocation,
                                );
                            }
                        }
                        1 => {
                            (*frame).data.partial.stage = 2;
                            if !data.partial.is_null() {
                                let location = ptr::addr_of_mut!((*data.partial).dict);
                                if !(*location).is_null() {
                                    if dict_len(*location) == 0 {
                                        reovim_value_clear_empty_dict(h, ptr::null_mut(), location);
                                    } else if (**location).copy_id != copy_id {
                                        dict_frame(
                                            stack,
                                            ptr::null_mut(),
                                            location,
                                            copy_id,
                                            &allocation,
                                        );
                                    }
                                }
                            }
                        }
                        2 => {
                            reovim_value_clear_func_end(h, (*frame).value, copy_id);
                            (*stack).size -= 1;
                        }
                        _ => unreachable!(),
                    }
                    continue;
                }
                4 => {
                    let data = (*frame).data.arguments;
                    if data.todo == 0 {
                        (*stack).size -= 1;
                        continue;
                    }
                    (*frame).data.arguments.argument = data.argument.add(1);
                    (*frame).data.arguments.todo -= 1;
                    data.argument
                }
                _ => unreachable!(),
            };
            // Never retain a frame reference across allocator/callback execution.
            ok = one(h, stack, leaf, copy_id, &allocation);
        }
        viml::destroy(stack, &allocation);
        i32::from(ok)
    }
}

pub(crate) unsafe fn tv_clear(value: *mut Value) {
    let result = unsafe { reovim_value_clear_full(crate::host_tables::value_control(), value) };
    debug_assert_eq!(result, 1);
}
