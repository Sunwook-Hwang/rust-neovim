//! Sign Vimscript controllers connect Native argument ownership to Rust sign state.
use super::*;
use crate::value::Value;
const UNKNOWN: i32 = 0;
const LIST: i32 = 4;
const DICT: i32 = 5;
unsafe fn get_string(tv: *const Value, buf: &mut [u8; 65]) -> *const u8 {
    // SAFETY: Caller passes a valid `Value` and a 65-byte scratch buffer (`NUMBUFLEN`).
    unsafe { value::reovim_tv_get_string_buf_chk(tv, buf.as_mut_ptr()) }
}
unsafe fn unchecked_string(tv: *const Value, buf: &mut [u8; 65]) -> *const u8 {
    // SAFETY: Caller passes a valid `Value` and a 65-byte scratch buffer (`NUMBUFLEN`).
    unsafe {
        let text = get_string(tv, buf);
        if text.is_null() {
            crate::value::host::empty()
        } else {
            text
        }
    }
}
unsafe fn find(dict: *const Dict, key: &CStr) -> *mut Value {
    unsafe {
        let item = value::reovim_tv_dict_find(dict, key.as_ptr().cast(), -1);
        if item.is_null() {
            ptr::null_mut()
        } else {
            ptr::addr_of_mut!((*item).value)
        }
    }
}
use crate::upcalls_l4_eval::reovim_upcall_l4e_e_get_buf_arg as buffer;
unsafe fn optional_dict(args: *const Value, index: usize) -> bool {
    unsafe {
        (*args.add(index)).kind == UNKNOWN
            || crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_dict(args, index as i32) != 0
    }
}
unsafe fn return_list(ret: *mut Value, len: i32) -> *mut List {
    unsafe {
        value::reovim_tv_list_alloc_ret(ret, len as isize);
        (*ret).data.list
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn f_sign_define(args: *mut Value, ret: *mut Value) {
    unsafe {
        if (*args).kind == LIST && (*args.add(1)).kind == UNKNOWN {
            let out = return_list(ret, -3);
            sign_define_multiple((*args).data.list, out);
            return;
        }
        (*ret).data.number = -1;
        let mut name_buf = [0u8; 65];
        let name = get_string(args, &mut name_buf);
        if name.is_null() || !optional_dict(args, 1) {
            return;
        }
        let dict = if (*args.add(1)).kind == DICT {
            (*args.add(1)).data.dict
        } else {
            ptr::null_mut()
        };
        (*ret).data.number = sign_define_from_dict(name.cast_mut(), dict) as i64;
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn f_sign_getdefined(args: *mut Value, ret: *mut Value) {
    unsafe {
        let out = return_list(ret, 0);
        if (*args).kind == UNKNOWN {
            for sp in all_sign_definitions() {
                value::reovim_tv_list_append_dict(out, sign_get_info_dict(sp));
            }
        } else {
            let mut name_buf = [0u8; 65];
            let sp = lookup(unchecked_string(args, &mut name_buf));
            if !sp.is_null() {
                value::reovim_tv_list_append_dict(out, sign_get_info_dict(sp));
            }
        }
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn f_sign_getplaced(args: *mut Value, ret: *mut Value) {
    unsafe {
        let out = return_list(ret, 0);
        let mut buf = ptr::null_mut();
        let mut line = 0;
        let mut id = 0;
        let mut group_buf = [0u8; 65];
        let mut group = ptr::null();
        let mut error = false;
        if (*args).kind != UNKNOWN {
            buf = buffer(args);
            if buf.is_null() {
                return;
            }
            if (*args.add(1)).kind != UNKNOWN {
                if crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_nonnull_dict(args, 1) == 0 {
                    return;
                }
                let dict = (*args.add(1)).data.dict;
                let v = find(dict, c"lnum");
                if !v.is_null() {
                    line = crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_get_lnum(v);
                    if line <= 0 {
                        return;
                    }
                }
                let v = find(dict, c"id");
                if !v.is_null() {
                    id = value::reovim_tv_get_number_chk(v, &mut error) as i32;
                    if error {
                        return;
                    }
                }
                let v = find(dict, c"group");
                if !v.is_null() {
                    group = get_string(v, &mut group_buf);
                    if group.is_null() {
                        return;
                    }
                    if *group == 0 {
                        group = ptr::null();
                    }
                }
            }
        }
        sign_get_placed(buf, line, id, group, out);
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn f_sign_jump(args: *mut Value, ret: *mut Value) {
    unsafe {
        (*ret).data.number = -1;
        let mut error = false;
        let id = value::reovim_tv_get_number_chk(args, &mut error) as i32;
        if error {
            return;
        }
        if id <= 0 {
            report_sign_error(4, ptr::null());
            return;
        }
        let mut group_buf = [0u8; 65];
        let mut group = get_string(args.add(1), &mut group_buf);
        if group.is_null() {
            return;
        }
        if *group == 0 {
            group = ptr::null();
        }
        let buf = buffer(args.add(2));
        if buf.is_null() {
            return;
        }
        (*ret).data.number = sign_jump(id, group, buf) as i64;
    }
}
/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
pub unsafe extern "C" fn sign_place_from_dict(
    mut id_tv: *mut Value,
    mut group_tv: *mut Value,
    mut name_tv: *mut Value,
    mut buf_tv: *mut Value,
    dict: *const Dict,
) -> i32 {
    unsafe {
        let mut id = 0;
        let mut error = false;
        if id_tv.is_null() {
            id_tv = find(dict, c"id");
        }
        if !id_tv.is_null() {
            id = value::reovim_tv_get_number_chk(id_tv, &mut error) as i32;
            if error {
                return -1;
            }
            if id < 0 {
                report_sign_error(4, ptr::null());
                return -1;
            }
        }
        let mut group_buf = [0u8; 65];
        let mut group = ptr::null();
        if group_tv.is_null() {
            group_tv = find(dict, c"group");
        }
        if !group_tv.is_null() {
            group = get_string(group_tv, &mut group_buf);
            if group.is_null() {
                return -1;
            }
            if *group == 0 {
                group = ptr::null();
            }
        }
        if name_tv.is_null() {
            name_tv = find(dict, c"name");
        }
        if name_tv.is_null() {
            return -1;
        }
        let mut name_buf = [0u8; 65];
        let name = get_string(name_tv, &mut name_buf);
        if name.is_null() {
            return -1;
        }
        if buf_tv.is_null() {
            buf_tv = find(dict, c"buffer");
        }
        if buf_tv.is_null() {
            return -1;
        }
        let buf = buffer(buf_tv);
        if buf.is_null() {
            return -1;
        }
        let mut line = 0;
        let tv = find(dict, c"lnum");
        if !tv.is_null() {
            line = crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_get_lnum(tv);
            if line <= 0 {
                report_sign_error(4, ptr::null());
                return -1;
            }
        }
        let mut priority = -1;
        let tv = find(dict, c"priority");
        if !tv.is_null() {
            priority = value::reovim_tv_get_number_chk(tv, &mut error) as i32;
            if error {
                return -1;
            }
        }
        let mut uid = id as u32;
        if sign_place(&mut uid, group, name, buf, line, priority) == 1 {
            uid as i32
        } else {
            -1
        }
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn f_sign_place(args: *mut Value, ret: *mut Value) {
    unsafe {
        (*ret).data.number = -1;
        let mut dict = ptr::null_mut();
        if (*args.add(4)).kind != UNKNOWN {
            if crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_nonnull_dict(args, 4) == 0 {
                return;
            }
            dict = (*args.add(4)).data.dict;
        }
        (*ret).data.number =
            sign_place_from_dict(args, args.add(1), args.add(2), args.add(3), dict) as i64;
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn f_sign_placelist(args: *mut Value, ret: *mut Value) {
    unsafe {
        let out = return_list(ret, -3);
        if (*args).kind != LIST {
            report_sign_error(5, ptr::null());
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
                )
            } else {
                report_sign_error(2, ptr::null());
                -1
            };
            value::reovim_tv_list_append_number(out, result as i64);
            node = (*node).next;
        }
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn f_sign_undefine(args: *mut Value, ret: *mut Value) {
    unsafe {
        if (*args).kind == LIST && (*args.add(1)).kind == UNKNOWN {
            let out = return_list(ret, -3);
            sign_undefine_multiple((*args).data.list, out);
            return;
        }
        (*ret).data.number = -1;
        if (*args).kind == UNKNOWN {
            free_signs();
            (*ret).data.number = 0;
        } else {
            let mut name_buf = [0u8; 65];
            let name = get_string(args, &mut name_buf);
            if !name.is_null() && sign_undefine_by_name(name) == 1 {
                (*ret).data.number = 0;
            }
        }
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn sign_unplace_from_dict(group_tv: *const Value, dict: *const Dict) -> i32 {
    unsafe {
        let mut group_buf = [0u8; 65];
        let mut group = if group_tv.is_null() {
            value::reovim_tv_dict_get_string(
                dict,
                c"group".as_ptr().cast(),
                false,
                group_buf.as_mut_ptr(),
            )
            .cast_const()
        } else {
            unchecked_string(group_tv, &mut group_buf)
        };
        if !group.is_null() && *group == 0 {
            group = ptr::null();
        }
        let mut buf = ptr::null_mut();
        let mut id = 0;
        if !dict.is_null() {
            let v = find(dict, c"buffer");
            if !v.is_null() {
                buf = buffer(v);
                if buf.is_null() {
                    return -1;
                }
            }
            if !find(dict, c"id").is_null() {
                id = value::reovim_tv_dict_get_number_def(dict, c"id".as_ptr().cast(), 0) as i32;
                if id <= 0 {
                    report_sign_error(4, ptr::null());
                    return -1;
                }
            }
        }
        sign_unplace(buf, id, group, 0) - 1
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn f_sign_unplace(args: *mut Value, ret: *mut Value) {
    unsafe {
        (*ret).data.number = -1;
        if crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_str(args, 0) == 0
            || !optional_dict(args, 1)
        {
            return;
        }
        let dict = if (*args.add(1)).kind != UNKNOWN {
            (*args.add(1)).data.dict
        } else {
            ptr::null_mut()
        };
        (*ret).data.number = sign_unplace_from_dict(args, dict) as i64;
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn f_sign_unplacelist(args: *mut Value, ret: *mut Value) {
    unsafe {
        let out = return_list(ret, -3);
        if (*args).kind != LIST {
            report_sign_error(5, ptr::null());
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
                sign_unplace_from_dict(ptr::null(), (*tv).data.dict)
            } else {
                report_sign_error(2, ptr::null());
                -1
            };
            value::reovim_tv_list_append_number(out, result as i64);
            node = (*node).next;
        }
    }
}
