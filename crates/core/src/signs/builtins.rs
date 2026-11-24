//! Sign Vimscript controllers connect Native argument ownership to Rust sign state.
use super::*;
use crate::value::{Value, expression};
const UNKNOWN: i32 = 0;
const LIST: i32 = 4;
const DICT: i32 = 5;
unsafe fn get_string(tv: *const Value, h: &Host) -> *const u8 {
    unsafe { value::reovim_tv_get_string_buf_chk(h.values(), tv, h.number_scratch()) }
}
unsafe fn unchecked_string(tv: *const Value, h: &Host) -> *const u8 {
    unsafe {
        let text = get_string(tv, h);
        if text.is_null() {
            (*h.values()).empty()
        } else {
            text
        }
    }
}
unsafe fn find(dict: *const Dict, key: &CStr, h: &Host) -> *mut Value {
    unsafe {
        let item = value::reovim_tv_dict_find(h.values(), dict, key.as_ptr().cast(), -1);
        if item.is_null() {
            ptr::null_mut()
        } else {
            ptr::addr_of_mut!((*item).value)
        }
    }
}
unsafe fn buffer(tv: *mut Value, h: &Host) -> *mut c_void {
    unsafe { expression::evaluator::buffer_builtins::reovim_get_buf_arg(h.builtin_buffers(), tv) }
}
unsafe fn optional_dict(args: *const Value, index: usize, h: &Host) -> bool {
    unsafe {
        (*args.add(index)).kind == UNKNOWN
            || expression::reovim_tv_check_for_dict_arg(h.expression(), args, index as i32) != 0
    }
}
unsafe fn return_list(ret: *mut Value, len: i32, h: &Host) -> *mut List {
    unsafe {
        value::reovim_tv_list_alloc_ret(h.values(), ret, len as isize);
        (*ret).data.list
    }
}
pub(super) unsafe fn f_sign_define(args: *mut Value, ret: *mut Value, h: &Host) {
    unsafe {
        if (*args).kind == LIST && (*args.add(1)).kind == UNKNOWN {
            let out = return_list(ret, -3, h);
            sign_define_multiple((*args).data.list, out, h);
            return;
        }
        (*ret).data.number = -1;
        let name = get_string(args, h);
        if name.is_null() || !optional_dict(args, 1, h) {
            return;
        }
        let dict = if (*args.add(1)).kind == DICT {
            (*args.add(1)).data.dict
        } else {
            ptr::null_mut()
        };
        (*ret).data.number = sign_define_from_dict(name.cast_mut(), dict, h) as i64;
    }
}
pub(super) unsafe fn f_sign_getdefined(args: *mut Value, ret: *mut Value, h: &Host) {
    unsafe {
        let out = return_list(ret, 0, h);
        if (*args).kind == UNKNOWN {
            let mut i = 0;
            while i < (*h.names()).set.hash.keys {
                let sp = *(*h.names())
                    .values
                    .cast::<*mut Definition>()
                    .add(i as usize);
                value::reovim_tv_list_append_dict(h.values(), out, sign_get_info_dict(sp, h));
                i += 1;
            }
        } else {
            let sp = lookup(unchecked_string(args, h), h);
            if !sp.is_null() {
                value::reovim_tv_list_append_dict(h.values(), out, sign_get_info_dict(sp, h));
            }
        }
    }
}
pub(super) unsafe fn f_sign_getplaced(args: *mut Value, ret: *mut Value, h: &Host) {
    unsafe {
        let out = return_list(ret, 0, h);
        let mut buf = ptr::null_mut();
        let mut line = 0;
        let mut id = 0;
        let mut group = ptr::null();
        let mut error = false;
        if (*args).kind != UNKNOWN {
            buf = buffer(args, h);
            if buf.is_null() {
                return;
            }
            if (*args.add(1)).kind != UNKNOWN {
                if expression::reovim_tv_check_for_nonnull_dict_arg(h.expression(), args, 1) == 0 {
                    return;
                }
                let dict = (*args.add(1)).data.dict;
                let v = find(dict, c"lnum", h);
                if !v.is_null() {
                    line = expression::reovim_tv_get_lnum(h.expression(), v);
                    if line <= 0 {
                        return;
                    }
                }
                let v = find(dict, c"id", h);
                if !v.is_null() {
                    id = value::reovim_tv_get_number_chk(h.values(), v, &mut error) as i32;
                    if error {
                        return;
                    }
                }
                let v = find(dict, c"group", h);
                if !v.is_null() {
                    group = get_string(v, h);
                    if group.is_null() {
                        return;
                    }
                    if *group == 0 {
                        group = ptr::null();
                    }
                }
            }
        }
        sign_get_placed(buf, line, id, group, out, h);
    }
}
pub(super) unsafe fn f_sign_jump(args: *mut Value, ret: *mut Value, h: &Host) {
    unsafe {
        (*ret).data.number = -1;
        let mut error = false;
        let id = value::reovim_tv_get_number_chk(h.values(), args, &mut error) as i32;
        if error {
            return;
        }
        if id <= 0 {
            report_sign_error(4, ptr::null(), h);
            return;
        }
        let mut group = get_string(args.add(1), h);
        if group.is_null() {
            return;
        }
        if *group == 0 {
            group = ptr::null();
        }
        let buf = buffer(args.add(2), h);
        if buf.is_null() {
            return;
        }
        (*ret).data.number = sign_jump(id, group, buf, h) as i64;
    }
}
pub(super) unsafe fn sign_place_from_dict(
    mut id_tv: *mut Value,
    mut group_tv: *mut Value,
    mut name_tv: *mut Value,
    mut buf_tv: *mut Value,
    dict: *const Dict,
    h: &Host,
) -> i32 {
    unsafe {
        let mut id = 0;
        let mut error = false;
        if id_tv.is_null() {
            id_tv = find(dict, c"id", h);
        }
        if !id_tv.is_null() {
            id = value::reovim_tv_get_number_chk(h.values(), id_tv, &mut error) as i32;
            if error {
                return -1;
            }
            if id < 0 {
                report_sign_error(4, ptr::null(), h);
                return -1;
            }
        }
        let mut group = ptr::null();
        if group_tv.is_null() {
            group_tv = find(dict, c"group", h);
        }
        if !group_tv.is_null() {
            group = get_string(group_tv, h);
            if group.is_null() {
                return -1;
            }
            if *group == 0 {
                group = ptr::null();
            }
        }
        if name_tv.is_null() {
            name_tv = find(dict, c"name", h);
        }
        if name_tv.is_null() {
            return -1;
        }
        let name = get_string(name_tv, h);
        if name.is_null() {
            return -1;
        }
        if buf_tv.is_null() {
            buf_tv = find(dict, c"buffer", h);
        }
        if buf_tv.is_null() {
            return -1;
        }
        let buf = buffer(buf_tv, h);
        if buf.is_null() {
            return -1;
        }
        let mut line = 0;
        let tv = find(dict, c"lnum", h);
        if !tv.is_null() {
            line = expression::reovim_tv_get_lnum(h.expression(), tv);
            if line <= 0 {
                report_sign_error(4, ptr::null(), h);
                return -1;
            }
        }
        let mut priority = -1;
        let tv = find(dict, c"priority", h);
        if !tv.is_null() {
            priority = value::reovim_tv_get_number_chk(h.values(), tv, &mut error) as i32;
            if error {
                return -1;
            }
        }
        let mut uid = id as u32;
        if sign_place(&mut uid, group, name, buf, line, priority, h) == 1 {
            uid as i32
        } else {
            -1
        }
    }
}
pub(super) unsafe fn f_sign_place(args: *mut Value, ret: *mut Value, h: &Host) {
    unsafe {
        (*ret).data.number = -1;
        let mut dict = ptr::null_mut();
        if (*args.add(4)).kind != UNKNOWN {
            if expression::reovim_tv_check_for_nonnull_dict_arg(h.expression(), args, 4) == 0 {
                return;
            }
            dict = (*args.add(4)).data.dict;
        }
        (*ret).data.number =
            sign_place_from_dict(args, args.add(1), args.add(2), args.add(3), dict, h) as i64;
    }
}
pub(super) unsafe fn f_sign_placelist(args: *mut Value, ret: *mut Value, h: &Host) {
    unsafe {
        let out = return_list(ret, -3, h);
        if (*args).kind != LIST {
            report_sign_error(5, ptr::null(), h);
            return;
        }
        let list = (*args).data.list;
        let mut node = if list.is_null() {
            ptr::null_mut()
        } else {
            (*list).first
        };
        while !node.is_null() {
            let tv = ptr::addr_of!((*node).value);
            let result = if (*tv).kind == DICT {
                sign_place_from_dict(
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    (*tv).data.dict,
                    h,
                )
            } else {
                report_sign_error(2, ptr::null(), h);
                -1
            };
            value::reovim_tv_list_append_number(h.values(), out, result as i64);
            node = (*node).next;
        }
    }
}
pub(super) unsafe fn f_sign_undefine(args: *mut Value, ret: *mut Value, h: &Host) {
    unsafe {
        if (*args).kind == LIST && (*args.add(1)).kind == UNKNOWN {
            let out = return_list(ret, -3, h);
            sign_undefine_multiple((*args).data.list, out, h);
            return;
        }
        (*ret).data.number = -1;
        if (*args).kind == UNKNOWN {
            free_signs(h);
            (*ret).data.number = 0;
        } else {
            let name = get_string(args, h);
            if !name.is_null() && sign_undefine_by_name(name, h) == 1 {
                (*ret).data.number = 0;
            }
        }
    }
}
pub(super) unsafe fn sign_unplace_from_dict(
    group_tv: *const Value,
    dict: *const Dict,
    h: &Host,
) -> i32 {
    unsafe {
        let mut group = if group_tv.is_null() {
            value::reovim_tv_dict_get_string(
                h.values(),
                dict,
                c"group".as_ptr().cast(),
                false,
                h.number_scratch(),
            )
            .cast_const()
        } else {
            unchecked_string(group_tv, h)
        };
        if !group.is_null() && *group == 0 {
            group = ptr::null();
        }
        let mut buf = ptr::null_mut();
        let mut id = 0;
        if !dict.is_null() {
            let v = find(dict, c"buffer", h);
            if !v.is_null() {
                buf = buffer(v, h);
                if buf.is_null() {
                    return -1;
                }
            }
            if !find(dict, c"id", h).is_null() {
                id = value::reovim_tv_dict_get_number_def(
                    h.values(),
                    dict,
                    c"id".as_ptr().cast(),
                    0,
                ) as i32;
                if id <= 0 {
                    report_sign_error(4, ptr::null(), h);
                    return -1;
                }
            }
        }
        sign_unplace(buf, id, group, 0, h) - 1
    }
}
pub(super) unsafe fn f_sign_unplace(args: *mut Value, ret: *mut Value, h: &Host) {
    unsafe {
        (*ret).data.number = -1;
        if expression::reovim_tv_check_for_string_arg(h.expression(), args, 0) == 0
            || !optional_dict(args, 1, h)
        {
            return;
        }
        let dict = if (*args.add(1)).kind != UNKNOWN {
            (*args.add(1)).data.dict
        } else {
            ptr::null_mut()
        };
        (*ret).data.number = sign_unplace_from_dict(args, dict, h) as i64;
    }
}
pub(super) unsafe fn f_sign_unplacelist(args: *mut Value, ret: *mut Value, h: &Host) {
    unsafe {
        let out = return_list(ret, -3, h);
        if (*args).kind != LIST {
            report_sign_error(5, ptr::null(), h);
            return;
        }
        let list = (*args).data.list;
        let mut node = if list.is_null() {
            ptr::null_mut()
        } else {
            (*list).first
        };
        while !node.is_null() {
            let tv = ptr::addr_of!((*node).value);
            let result = if (*tv).kind == DICT {
                sign_unplace_from_dict(ptr::null(), (*tv).data.dict, h)
            } else {
                report_sign_error(2, ptr::null(), h);
                -1
            };
            value::reovim_tv_list_append_number(h.values(), out, result as i64);
            node = (*node).next;
        }
    }
}
