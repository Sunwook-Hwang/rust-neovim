//! Sign Vimscript controllers connect Native argument ownership to Rust sign state.
use super::*;
use crate::upcalls_l4_eval::reovim_upcall_l4e_e_get_buf_arg as buffer;
use crate::value::{UNKNOWN, Value, ValueMut};
use reovim_features::safe_facade::{DictRef, ListRef, TypvalKind, TypvalRef};

fn get_cstr<'a>(tv: TypvalRef<'a>, buf: &'a mut [u8; 65]) -> Option<&'a CStr> {
    let ptr = tv.to_cstr_ptr(buf)?;
    // SAFETY: `to_cstr_ptr` returns a non-null NUL-terminated string backed by `tv` or `buf` for `'a`.
    Some(unsafe { CStr::from_ptr(ptr.cast()) })
}

fn as_dict<'a>(tv: TypvalRef<'a>) -> Option<&'a Dict> {
    let ptr = tv.as_dict_ptr()?;
    // SAFETY: `tv` is a live `DICT` value outliving `'a`, so non-null `ptr` points to a valid `Dict`.
    Some(unsafe { &*ptr })
}

fn as_list<'a>(tv: TypvalRef<'a>) -> Option<&'a List> {
    let ptr = tv.as_list_ptr()?;
    // SAFETY: `tv` is a live `LIST` value outliving `'a`, so non-null `ptr` points to a valid `List`.
    Some(unsafe { &*ptr })
}

fn resolve_buffer_arg(tv: &mut Value) -> Option<BufferRef> {
    // SAFETY: `tv` is a live `Value` reference on the main editor thread.
    unsafe { BufferRef::from_raw(buffer(tv)) }
}

fn resolve_buffer(tv: TypvalRef<'_>) -> Option<BufferRef> {
    let mut copy = *tv.as_raw();
    resolve_buffer_arg(&mut copy)
}

fn get_lnum(tv: TypvalRef<'_>) -> i32 {
    // SAFETY: `tv` is a live `Value` reference on the main editor thread.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_get_lnum(tv.as_raw()) }
}

fn check_str_arg(args: &[Value], index: usize) -> bool {
    if args.get(index).is_none() {
        return false;
    }
    // SAFETY: `args` is an `UNKNOWN`-terminated `argvars` slice valid through `index`.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_str(args.as_ptr(), index as i32) != 0
    }
}

fn optional_dict(args: &[Value], index: usize) -> bool {
    let Some(arg) = args.get(index) else {
        return true;
    };
    if TypvalRef::from_ref(arg).is_unknown() {
        return true;
    }
    // SAFETY: `args` is an `UNKNOWN`-terminated `argvars` slice valid through `index`.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_dict(args.as_ptr(), index as i32) != 0
    }
}

fn check_optional_nonnull_dict(args: &[Value], index: usize) -> Option<Option<&Dict>> {
    let Some(arg) = args.get(index) else {
        return Some(None);
    };
    let arg_ref = TypvalRef::from_ref(arg);
    if arg_ref.is_unknown() {
        return Some(None);
    }
    // SAFETY: `args` is an `UNKNOWN`-terminated `argvars` slice valid through `index`.
    let valid = unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_nonnull_dict(
            args.as_ptr(),
            index as i32,
        ) != 0
    };
    if !valid {
        return None;
    }
    Some(as_dict(arg_ref))
}

fn append_sign_info_dict(out: &mut value::ListMut<'_>, sp: *const Definition) {
    if sp.is_null() {
        return;
    }
    // SAFETY: `sp` is a live `Definition` pointer and `sign_get_info_dict` returns a live `Dict`.
    unsafe {
        if let Some(dict) = value::DictMut::from_raw(sign_get_info_dict(&*sp)) {
            out.append_dict(dict);
        }
    }
}

fn map_dict_list(args: &[Value], ret: &mut Value, mut f: impl FnMut(Option<&Dict>) -> i32) {
    let mut ret_val = ValueMut::from_value(ret);
    let Some(mut out) = ret_val.alloc_list(-3) else {
        return;
    };
    let Some(arg0) = args.first().map(TypvalRef::from_ref) else {
        return;
    };
    if arg0.kind() != TypvalKind::List {
        report_plain_error(SignError::ListRequired);
        return;
    }
    let Some(list) = as_list(arg0) else {
        return;
    };
    for tv in ListRef::from_ref(list).iter() {
        let result = if tv.kind() == TypvalKind::Dict {
            f(as_dict(tv))
        } else {
            report_plain_error(SignError::DictRequired);
            -1
        };
        out.append_number(i64::from(result));
    }
}

pub(crate) fn f_sign_define(args: &[Value], ret: &mut Value) {
    let Some(arg0) = args.first().map(TypvalRef::from_ref) else {
        return;
    };
    let arg1 = args.get(1).map(TypvalRef::from_ref);
    if arg0.kind() == TypvalKind::List && arg1.is_none_or(|v| v.is_unknown()) {
        if let Some(mut out) = ValueMut::from_value(ret).alloc_list(-3) {
            // SAFETY: `out.as_ptr()` is a freshly allocated live `List` on the main editor thread.
            unsafe {
                sign_define_multiple(as_list(arg0), &mut *out.as_ptr());
            }
        }
        return;
    }
    ret.data.number = -1;
    let mut name_buf = [0u8; 65];
    let Some(name) = get_cstr(arg0, &mut name_buf) else {
        return;
    };
    if !optional_dict(args, 1) {
        return;
    }
    let dict = arg1
        .filter(|v| v.kind() == TypvalKind::Dict)
        .and_then(as_dict);
    ret.data.number = i64::from(sign_define_from_dict(Some(name), dict));
}

pub(crate) fn f_sign_getdefined(args: &[Value], ret: &mut Value) {
    let mut ret_val = ValueMut::from_value(ret);
    let Some(mut out) = ret_val.alloc_list(0) else {
        return;
    };
    match args.first().map(TypvalRef::from_ref) {
        None => {}
        Some(arg0) if arg0.is_unknown() => {
            for sp in all_sign_definitions() {
                append_sign_info_dict(&mut out, sp);
            }
        }
        Some(arg0) => {
            let mut name_buf = [0u8; 65];
            let name = get_cstr(arg0, &mut name_buf).map_or(b"".as_slice(), CStr::to_bytes);
            append_sign_info_dict(&mut out, lookup_bytes(name));
        }
    }
}

pub(crate) fn f_sign_getplaced(args: &mut [Value], ret: &mut Value) {
    let mut ret_val = ValueMut::from_value(ret);
    let Some(mut out) = ret_val.alloc_list(0) else {
        return;
    };
    let mut buf = None;
    let mut line = 0;
    let mut id = 0;
    let mut group_buf = [0u8; 65];
    let mut group: Option<&CStr> = None;

    if let Some(arg0) = args.first_mut()
        && arg0.kind != UNKNOWN
    {
        buf = resolve_buffer_arg(arg0);
        if buf.is_none() {
            return;
        }
        let Some(dict_opt) = check_optional_nonnull_dict(args, 1) else {
            return;
        };
        if let Some(dict) = dict_opt {
            let d = DictRef::from_ref(dict);
            if let Some(tv) = d.find("lnum") {
                line = get_lnum(tv);
                if line <= 0 {
                    return;
                }
            }
            if let Some(tv) = d.find("id") {
                let Some(n) = tv.get_number_checked() else {
                    return;
                };
                id = n as i32;
            }
            if let Some(tv) = d.find("group") {
                let Some(g) = get_cstr(tv, &mut group_buf) else {
                    return;
                };
                if !g.to_bytes().is_empty() {
                    group = Some(g);
                }
            }
        }
    }
    // SAFETY: `out.as_ptr()` is a freshly allocated live `List` on the main editor thread.
    unsafe {
        sign_get_placed(buf, line, id, group, &mut *out.as_ptr());
    }
}

pub(crate) fn f_sign_jump(args: &mut [Value], ret: &mut Value) {
    ret.data.number = -1;
    let [arg0, arg1, arg2, ..] = args else {
        return;
    };
    let Some(n) = TypvalRef::from_ref(arg0).get_number_checked() else {
        return;
    };
    let id = n as i32;
    if id <= 0 {
        report_plain_error(SignError::InvalidArgument);
        return;
    }
    let mut group_buf = [0u8; 65];
    let Some(g) = get_cstr(TypvalRef::from_ref(arg1), &mut group_buf) else {
        return;
    };
    let group = (!g.to_bytes().is_empty()).then_some(g);
    let Some(buf) = resolve_buffer_arg(arg2) else {
        return;
    };
    ret.data.number = i64::from(sign_jump(id, group, buf));
}

pub(crate) fn sign_place_from_dict(
    id_tv: Option<&Value>,
    group_tv: Option<&Value>,
    name_tv: Option<&Value>,
    buf_tv: Option<&mut Value>,
    dict: Option<&Dict>,
) -> i32 {
    let dict_ref = dict.map(DictRef::from_ref);
    let id = match id_tv
        .map(TypvalRef::from_ref)
        .or_else(|| dict_ref.and_then(|d| d.find("id")))
    {
        Some(tv) => {
            let Some(n) = tv.get_number_checked() else {
                return -1;
            };
            let n = n as i32;
            if n < 0 {
                report_plain_error(SignError::InvalidArgument);
                return -1;
            }
            n
        }
        None => 0,
    };

    let mut group_buf = [0u8; 65];
    let group = match group_tv
        .map(TypvalRef::from_ref)
        .or_else(|| dict_ref.and_then(|d| d.find("group")))
    {
        Some(tv) => {
            let Some(g) = get_cstr(tv, &mut group_buf) else {
                return -1;
            };
            (!g.to_bytes().is_empty()).then_some(g)
        }
        None => None,
    };

    let Some(name_ref) = name_tv
        .map(TypvalRef::from_ref)
        .or_else(|| dict_ref.and_then(|d| d.find("name")))
    else {
        return -1;
    };
    let mut name_buf = [0u8; 65];
    let Some(name) = get_cstr(name_ref, &mut name_buf) else {
        return -1;
    };

    let buf = match buf_tv {
        Some(v) => resolve_buffer_arg(v),
        None => dict_ref
            .and_then(|d| d.find("buffer"))
            .and_then(resolve_buffer),
    };
    let Some(buf) = buf else {
        return -1;
    };

    let line = match dict_ref.and_then(|d| d.find("lnum")) {
        Some(tv) => {
            let l = get_lnum(tv);
            if l <= 0 {
                report_plain_error(SignError::InvalidArgument);
                return -1;
            }
            l
        }
        None => 0,
    };

    let priority = match dict_ref.and_then(|d| d.find("priority")) {
        Some(tv) => {
            let Some(n) = tv.get_number_checked() else {
                return -1;
            };
            n as i32
        }
        None => -1,
    };

    let mut uid = id as u32;
    if sign_place(&mut uid, group, name, buf, line, priority) == 1 {
        uid as i32
    } else {
        -1
    }
}

pub(crate) fn f_sign_place(args: &mut [Value], ret: &mut Value) {
    ret.data.number = -1;
    if check_optional_nonnull_dict(args, 4).is_none() {
        return;
    }
    let (prefix, dict_slot) = if args.len() > 4 {
        let (p, r) = args.split_at_mut(4);
        (p, r.first())
    } else {
        (&mut args[..], None)
    };
    let dict = dict_slot
        .map(TypvalRef::from_ref)
        .filter(|v| !v.is_unknown())
        .and_then(as_dict);
    let (head, tail) = if prefix.len() >= 4 {
        let (h, t) = prefix.split_at_mut(3);
        (h, Some(&mut t[0]))
    } else {
        (prefix, None)
    };
    ret.data.number = i64::from(sign_place_from_dict(
        head.first(),
        head.get(1),
        head.get(2),
        tail,
        dict,
    ));
}

pub(crate) fn f_sign_placelist(args: &[Value], ret: &mut Value) {
    map_dict_list(args, ret, |dict| {
        sign_place_from_dict(None, None, None, None, dict)
    });
}

pub(crate) fn f_sign_undefine(args: &[Value], ret: &mut Value) {
    let Some(arg0) = args.first().map(TypvalRef::from_ref) else {
        return;
    };
    let arg1 = args.get(1).map(TypvalRef::from_ref);
    if arg0.kind() == TypvalKind::List && arg1.is_none_or(|v| v.is_unknown()) {
        if let Some(mut list_out) = ValueMut::from_value(ret).alloc_list(-3) {
            sign_undefine_multiple(as_list(arg0), &mut list_out);
        }
        return;
    }
    ret.data.number = -1;
    if arg0.is_unknown() {
        free_signs();
        ret.data.number = 0;
    } else {
        let mut name_buf = [0u8; 65];
        if let Some(name) = get_cstr(arg0, &mut name_buf)
            && sign_undefine_by_name(name) == 1
        {
            ret.data.number = 0;
        }
    }
}

pub(crate) fn sign_unplace_from_dict(group_tv: Option<&Value>, dict: Option<&Dict>) -> i32 {
    let dict_ref = dict.map(DictRef::from_ref);
    let mut group_buf = [0u8; 65];
    let group = group_tv
        .map(TypvalRef::from_ref)
        .or_else(|| dict_ref.and_then(|d| d.find("group")))
        .and_then(|tv| get_cstr(tv, &mut group_buf))
        .filter(|s| !s.to_bytes().is_empty());

    let mut buf = None;
    let mut id = 0;
    if let Some(d) = dict_ref {
        if let Some(tv) = d.find("buffer") {
            buf = resolve_buffer(tv);
            if buf.is_none() {
                return -1;
            }
        }
        if let Some(tv) = d.find("id") {
            id = tv.get_number_checked().unwrap_or(0) as i32;
            if id <= 0 {
                report_plain_error(SignError::InvalidArgument);
                return -1;
            }
        }
    }
    sign_unplace(buf, id, group, 0) - 1
}

pub(crate) fn f_sign_unplace(args: &[Value], ret: &mut Value) {
    ret.data.number = -1;
    if !check_str_arg(args, 0) || !optional_dict(args, 1) {
        return;
    }
    let dict = args
        .get(1)
        .map(TypvalRef::from_ref)
        .filter(|v| !v.is_unknown())
        .and_then(as_dict);
    ret.data.number = i64::from(sign_unplace_from_dict(args.first(), dict));
}

pub(crate) fn f_sign_unplacelist(args: &[Value], ret: &mut Value) {
    map_dict_list(args, ret, |dict| sign_unplace_from_dict(None, dict));
}
