//! Sign Vimscript controllers connect Native argument ownership to Rust sign state.
use super::*;
use crate::value::Value;
const UNKNOWN: i32 = 0;
const LIST: i32 = 4;
const DICT: i32 = 5;
fn get_string(tv: &Value, buf: &mut [u8; 65]) -> *const u8 {
    // SAFETY: `tv` is a live `Value` and `buf` is a 65-byte scratch buffer (`NUMBUFLEN`).
    unsafe { value::reovim_tv_get_string_buf_chk(tv, buf.as_mut_ptr()) }
}

fn unchecked_string(tv: &Value, buf: &mut [u8; 65]) -> *const u8 {
    let text = get_string(tv, buf);
    if text.is_null() {
        crate::value::host::empty()
    } else {
        text
    }
}

fn find(dict: Option<&Dict>, key: &CStr) -> *mut Value {
    let Some(dict) = dict else {
        return ptr::null_mut();
    };
    // SAFETY: `dict` is a valid `Dict` on the main editor thread; `key` is a valid `&CStr`.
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

fn optional_dict(args: &[Value], index: usize) -> bool {
    let Some(arg) = args.get(index) else {
        return true;
    };
    if arg.kind == UNKNOWN {
        return true;
    }
    // SAFETY: `args` is an `UNKNOWN`-terminated `argvars` slice valid through `index`.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_dict(args.as_ptr(), index as i32) != 0
    }
}

fn return_list(ret: &mut Value, len: i32) -> *mut List {
    // SAFETY: `ret` is a valid writable Vimscript return `Value` on the main editor thread.
    unsafe {
        value::reovim_tv_list_alloc_ret(ret, len as isize);
        ret.data.list
    }
}

pub(crate) fn f_sign_define(args: &[Value], ret: &mut Value) {
    let Some(arg0) = args.first() else {
        return;
    };
    let arg1 = args.get(1);
    // SAFETY: `args` is a valid `UNKNOWN`-terminated `argvars` slice and `ret` is a live return `Value`.
    unsafe {
        if arg0.kind == LIST && arg1.is_none_or(|v| v.kind == UNKNOWN) {
            let out = return_list(ret, -3);
            sign_define_multiple(arg0.data.list.as_ref(), &mut *out);
            return;
        }
        ret.data.number = -1;
        let mut name_buf = [0u8; 65];
        let name = get_string(arg0, &mut name_buf);
        if name.is_null() || !optional_dict(args, 1) {
            return;
        }
        let dict = match arg1 {
            Some(v) if v.kind == DICT => v.data.dict.as_ref(),
            _ => None,
        };
        ret.data.number = sign_define_from_dict(Some(CStr::from_ptr(name.cast())), dict) as i64;
    }
}

pub(crate) fn f_sign_getdefined(args: &[Value], ret: &mut Value) {
    // SAFETY: `args` is a valid `UNKNOWN`-terminated `argvars` slice and `ret` is a live return `Value`.
    unsafe {
        let out = return_list(ret, 0);
        match args.first() {
            None => {}
            Some(arg0) if arg0.kind == UNKNOWN => {
                for sp in all_sign_definitions() {
                    value::reovim_tv_list_append_dict(out, sign_get_info_dict(&*sp));
                }
            }
            Some(arg0) => {
                let mut name_buf = [0u8; 65];
                let name = unchecked_string(arg0, &mut name_buf);
                let sp = lookup_bytes(CStr::from_ptr(name.cast()).to_bytes());
                if !sp.is_null() {
                    value::reovim_tv_list_append_dict(out, sign_get_info_dict(&*sp));
                }
            }
        }
    }
}

pub(crate) fn f_sign_getplaced(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args` is a valid `UNKNOWN`-terminated `argvars` slice and `ret` is a live return `Value`.
    unsafe {
        let out = return_list(ret, 0);
        let mut buf = None;
        let mut line = 0;
        let mut id = 0;
        let mut group_buf = [0u8; 65];
        let mut group: Option<&CStr> = None;
        let mut error = false;
        let args_ptr = args.as_ptr();
        if let Some(arg0) = args.first_mut()
            && arg0.kind != UNKNOWN
        {
            buf = BufferRef::from_raw(buffer(arg0));
            if buf.is_none() {
                return;
            }
            if let Some(arg1) = args.get(1)
                && arg1.kind != UNKNOWN
            {
                if crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_nonnull_dict(args_ptr, 1)
                    == 0
                {
                    return;
                }
                let dict = arg1.data.dict.as_ref();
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
                    let g = get_string(&*v, &mut group_buf);
                    if g.is_null() {
                        return;
                    }
                    if *g != 0 {
                        group = Some(CStr::from_ptr(g.cast()));
                    }
                }
            }
        }
        sign_get_placed(buf, line, id, group, &mut *out);
    }
}

pub(crate) fn f_sign_jump(args: &mut [Value], ret: &mut Value) {
    ret.data.number = -1;
    let [arg0, arg1, arg2, ..] = args else {
        return;
    };
    // SAFETY: `args` has at least 3 live `Value` elements on the main editor thread.
    unsafe {
        let mut error = false;
        let id = value::reovim_tv_get_number_chk(arg0, &mut error) as i32;
        if error {
            return;
        }
        if id <= 0 {
            report_plain_error(SignError::InvalidArgument);
            return;
        }
        let mut group_buf = [0u8; 65];
        let g = get_string(arg1, &mut group_buf);
        if g.is_null() {
            return;
        }
        let group = (*g != 0).then(|| CStr::from_ptr(g.cast()));
        let Some(buf) = BufferRef::from_raw(buffer(arg2)) else {
            return;
        };
        ret.data.number = sign_jump(id, group, buf) as i64;
    }
}

pub(crate) fn sign_place_from_dict(
    id_tv: Option<&Value>,
    group_tv: Option<&Value>,
    name_tv: Option<&Value>,
    buf_tv: Option<&mut Value>,
    dict: Option<&Dict>,
) -> i32 {
    // SAFETY: Optional `Value` and `Dict` references are live on the main editor thread.
    unsafe {
        let mut id = 0;
        let mut error = false;
        let id_ptr: *const Value = match id_tv {
            Some(v) => v,
            None => find(dict, c"id"),
        };
        if !id_ptr.is_null() {
            id = value::reovim_tv_get_number_chk(id_ptr, &mut error) as i32;
            if error {
                return -1;
            }
            if id < 0 {
                report_plain_error(SignError::InvalidArgument);
                return -1;
            }
        }
        let mut group_buf = [0u8; 65];
        let mut group: Option<&CStr> = None;
        let group_ptr: *const Value = match group_tv {
            Some(v) => v,
            None => find(dict, c"group"),
        };
        if !group_ptr.is_null() {
            let g = get_string(&*group_ptr, &mut group_buf);
            if g.is_null() {
                return -1;
            }
            if *g != 0 {
                group = Some(CStr::from_ptr(g.cast()));
            }
        }
        let name_ptr: *const Value = match name_tv {
            Some(v) => v,
            None => find(dict, c"name"),
        };
        if name_ptr.is_null() {
            return -1;
        }
        let mut name_buf = [0u8; 65];
        let name = get_string(&*name_ptr, &mut name_buf);
        if name.is_null() {
            return -1;
        }
        let buf_ptr: *mut Value = match buf_tv {
            Some(v) => v,
            None => find(dict, c"buffer"),
        };
        if buf_ptr.is_null() {
            return -1;
        }
        let Some(buf) = BufferRef::from_raw(buffer(buf_ptr)) else {
            return -1;
        };
        let mut line = 0;
        let tv = find(dict, c"lnum");
        if !tv.is_null() {
            line = crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_get_lnum(tv);
            if line <= 0 {
                report_plain_error(SignError::InvalidArgument);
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
        if sign_place(
            &mut uid,
            group,
            CStr::from_ptr(name.cast()),
            buf,
            line,
            priority,
        ) == 1
        {
            uid as i32
        } else {
            -1
        }
    }
}

pub(crate) fn f_sign_place(args: &mut [Value], ret: &mut Value) {
    ret.data.number = -1;
    // SAFETY: `args` is a valid `UNKNOWN`-terminated `argvars` slice on the main editor thread.
    unsafe {
        let mut dict = None;
        if let Some(arg4) = args.get(4)
            && arg4.kind != UNKNOWN
        {
            if crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_nonnull_dict(args.as_ptr(), 4)
                == 0
            {
                return;
            }
            dict = arg4.data.dict.as_ref();
        }
        let (head, tail) = if args.len() >= 4 {
            let (h, t) = args.split_at_mut(3);
            (h, Some(&mut t[0]))
        } else {
            (&mut args[..], None)
        };
        ret.data.number =
            sign_place_from_dict(head.first(), head.get(1), head.get(2), tail, dict) as i64;
    }
}

pub(crate) fn f_sign_placelist(args: &[Value], ret: &mut Value) {
    // SAFETY: `args` is a valid `UNKNOWN`-terminated `argvars` slice and `ret` is a live return `Value`.
    unsafe {
        let out = return_list(ret, -3);
        let Some(arg0) = args.first() else {
            return;
        };
        if arg0.kind != LIST {
            report_plain_error(SignError::ListRequired);
            return;
        }
        let list = arg0.data.list;
        let mut node = if list.is_null() {
            ptr::null_mut()
        } else {
            (*list).first
        };
        while !node.is_null() {
            let tv = ptr::addr_of!((*node).value);
            let result = if (*tv).kind == DICT {
                sign_place_from_dict(None, None, None, None, (*tv).data.dict.as_ref())
            } else {
                report_plain_error(SignError::DictRequired);
                -1
            };
            value::reovim_tv_list_append_number(out, result as i64);
            node = (*node).next;
        }
    }
}

pub(crate) fn f_sign_undefine(args: &[Value], ret: &mut Value) {
    let Some(arg0) = args.first() else {
        return;
    };
    let arg1 = args.get(1);
    // SAFETY: `args` is a valid `UNKNOWN`-terminated `argvars` slice and `ret` is a live return `Value`.
    unsafe {
        if arg0.kind == LIST && arg1.is_none_or(|v| v.kind == UNKNOWN) {
            let out = return_list(ret, -3);
            if let Some(mut list_out) = crate::value::ListMut::from_raw(out) {
                sign_undefine_multiple(arg0.data.list.as_ref(), &mut list_out);
            }
            return;
        }
        ret.data.number = -1;
        if arg0.kind == UNKNOWN {
            free_signs();
            ret.data.number = 0;
        } else {
            let mut name_buf = [0u8; 65];
            let name = get_string(arg0, &mut name_buf);
            if !name.is_null() && sign_undefine_by_name(CStr::from_ptr(name.cast())) == 1 {
                ret.data.number = 0;
            }
        }
    }
}

pub(crate) fn sign_unplace_from_dict(group_tv: Option<&Value>, dict: Option<&Dict>) -> i32 {
    // SAFETY: Optional `group_tv` and `dict` references are live on the main editor thread.
    unsafe {
        let mut group_buf = [0u8; 65];
        let g = match group_tv {
            None => value::reovim_tv_dict_get_string(
                dict.map_or(ptr::null(), core::ptr::from_ref),
                c"group".as_ptr().cast(),
                false,
                group_buf.as_mut_ptr(),
            )
            .cast_const(),
            Some(tv) => unchecked_string(tv, &mut group_buf),
        };
        let group = (!g.is_null() && *g != 0).then(|| CStr::from_ptr(g.cast()));
        let mut buf = None;
        let mut id = 0;
        if let Some(d) = dict {
            let v = find(Some(d), c"buffer");
            if !v.is_null() {
                buf = BufferRef::from_raw(buffer(v));
                if buf.is_none() {
                    return -1;
                }
            }
            if !find(Some(d), c"id").is_null() {
                id = value::reovim_tv_dict_get_number_def(d, c"id".as_ptr().cast(), 0) as i32;
                if id <= 0 {
                    report_plain_error(SignError::InvalidArgument);
                    return -1;
                }
            }
        }
        sign_unplace(buf, id, group, 0) - 1
    }
}

pub(crate) fn f_sign_unplace(args: &[Value], ret: &mut Value) {
    ret.data.number = -1;
    // SAFETY: `args` is a valid `UNKNOWN`-terminated `argvars` slice on the main editor thread.
    unsafe {
        if crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_str(args.as_ptr(), 0) == 0
            || !optional_dict(args, 1)
        {
            return;
        }
        let dict = match args.get(1) {
            Some(arg1) if arg1.kind != UNKNOWN => arg1.data.dict.as_ref(),
            _ => None,
        };
        ret.data.number = sign_unplace_from_dict(args.first(), dict) as i64;
    }
}

pub(crate) fn f_sign_unplacelist(args: &[Value], ret: &mut Value) {
    // SAFETY: `args` is a valid `UNKNOWN`-terminated `argvars` slice and `ret` is a live return `Value`.
    unsafe {
        let out = return_list(ret, -3);
        let Some(arg0) = args.first() else {
            return;
        };
        if arg0.kind != LIST {
            report_plain_error(SignError::ListRequired);
            return;
        }
        let list = arg0.data.list;
        let mut node = if list.is_null() {
            ptr::null_mut()
        } else {
            (*list).first
        };
        while !node.is_null() {
            let tv = ptr::addr_of!((*node).value);
            let result = if (*tv).kind == DICT {
                sign_unplace_from_dict(None, (*tv).data.dict.as_ref())
            } else {
                report_plain_error(SignError::DictRequired);
                -1
            };
            value::reovim_tv_list_append_number(out, result as i64);
            node = (*node).next;
        }
    }
}
