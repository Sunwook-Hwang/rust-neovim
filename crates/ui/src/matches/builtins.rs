//! Match Vimscript/Ex entry controllers directly reuse Rust list/value and match logic.
use super::*;
use crate::{
    value::abi_types::Exarg,
    value::{Dict, Value},
};
fn number(tv: &Value) -> i32 {
    tv.get_number(None) as i32
}

fn string(tv: &Value, buf: &mut [u8; 65]) -> *const u8 {
    // SAFETY: `tv` is a live `Value` and `buf` is a 65-byte scratch buffer (`NUMBUFLEN`).
    let s = unsafe { value::reovim_tv_get_string_buf_chk(tv, buf.as_mut_ptr()) };
    if s.is_null() {
        crate::value::host::empty()
    } else {
        s
    }
}

fn dict_value<'d>(dict: Option<&'d Dict>, key: &[u8]) -> Option<&'d Value> {
    dict?.find_value(key)
}

use crate::signs::put_text;

fn position_key(index: i32, buf: &mut [u8; 30]) -> usize {
    buf[..3].copy_from_slice(b"pos");
    let mut n = index as u32;
    let mut digits = [0u8; 10];
    let mut len = 0;
    loop {
        digits[len] = b'0' + (n % 10) as u8;
        len += 1;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    for i in 0..len {
        buf[3 + i] = digits[len - 1 - i]
    }
    buf[3 + len] = 0;
    3 + len
}

/// Pure Safe Rust check for `:match none` argument (case-insensitive `"none"` followed by whitespace or Ex command end).
fn is_ex_match_none(arg: &[u8]) -> bool {
    arg.len() >= 4
        && arg[..4].eq_ignore_ascii_case(b"none")
        && match arg.get(4).copied() {
            None => true,
            Some(b) => {
                matches!(b, b' ' | b'\t') || reovim_base::text::ends_excmd_byte(b as i8 as i32)
            }
        }
}

pub(crate) fn matchadd_dict_arg(
    tv: &Value,
    conceal: &mut *const u8,
    conceal_buf: &mut [u8; 65],
    window: &mut WindowRef,
) -> bool {
    if tv.kind != 5 {
        report_match_error(MatchError::DictRequired, MatchErrorArg::Plain);
        return false;
    }
    // SAFETY: `tv.kind == 5` guarantees `tv.data.dict` is a valid (or null) Vimscript `Dict`.
    unsafe {
        let dict = tv.data.dict.as_ref();
        if let Some(conceal_arg) = dict_value(dict, b"conceal") {
            *conceal = string(conceal_arg, conceal_buf);
        }
        let Some(window_arg) = dict_value(dict, b"window") else {
            return true;
        };
        // `find_win_by_nr_or_id` only reads its argument.
        match WindowRef::from_raw(value::window::reovim_find_win_by_nr_or_id(
            ptr::from_ref(window_arg).cast_mut(),
        )) {
            Some(w) => {
                *window = w;
                true
            }
            None => {
                report_match_error(MatchError::InvalidWindow, MatchErrorArg::Plain);
                false
            }
        }
    }
}

pub(crate) fn f_clearmatches(args: &mut [Value], _ret: &mut Value) {
    // SAFETY: `args` is a valid `UNKNOWN`-terminated `argvars` slice on the main editor thread;
    // a non-null result is a live window.
    let window = unsafe {
        LiveWindowMut::from_raw(
            reovim_expr::value::expression::evaluator::cursor::reovim_get_optional_window(
                args.as_mut_ptr(),
                0,
            )
            .cast(),
        )
    };
    if let Some(mut window) = window {
        clear_matches(&mut window);
    }
}

pub(crate) fn f_getmatches(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args` is a valid `UNKNOWN`-terminated `argvars` slice and `ret` is a live return `Value`.
    unsafe {
        let raw: *mut c_void =
            reovim_expr::value::expression::evaluator::cursor::reovim_get_optional_window(
                args.as_mut_ptr(),
                0,
            )
            .cast();
        value::reovim_tv_list_alloc_ret(ret, -3);
        let Some(w) = WindowRef::from_raw(raw) else {
            return;
        };
        for item in items(w.as_live()) {
            let dict = value::reovim_tv_dict_alloc();
            if item.regexp.prog.is_null() {
                for (i, &p) in item.positions.iter().enumerate() {
                    if p.line == 0 {
                        break;
                    }
                    let list = value::reovim_tv_list_alloc(if p.col > 0 { 3 } else { 1 });
                    value::reovim_tv_list_append_number(list, p.line as i64);
                    if p.col > 0 {
                        value::reovim_tv_list_append_number(list, p.col as i64);
                        value::reovim_tv_list_append_number(list, p.len as i64)
                    }
                    let mut key = [0u8; 30];
                    let len = position_key((i + 1) as i32, &mut key);
                    value::reovim_tv_dict_add_list(dict, key.as_ptr(), len, list);
                }
            } else if let Some(pattern) = &item.pattern {
                put_text(dict, c"pattern", pattern.as_ptr().cast())
            }
            put_text(
                dict,
                c"group",
                boundary::reovim_group_syn_id2name(item.group),
            );
            value::reovim_tv_dict_add_nr(
                dict,
                c"priority".as_ptr().cast(),
                8,
                item.priority as i64,
            );
            value::reovim_tv_dict_add_nr(dict, c"id".as_ptr().cast(), 2, item.id as i64);
            if item.conceal != 0 {
                let mut buf = [0u8; 7];
                let len = crate::unicode::reovim_utf_char2bytes(item.conceal, buf.as_mut_ptr());
                buf[len as usize] = 0;
                put_text(dict, c"conceal", buf.as_ptr())
            }
            value::reovim_tv_list_append_dict(ret.data.list, dict);
        }
    }
}

pub(crate) fn f_setmatches(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args` is a valid `UNKNOWN`-terminated `argvars` slice and `ret` is a live return `Value`.
    unsafe {
        let raw_win: *mut c_void =
            reovim_expr::value::expression::evaluator::cursor::reovim_get_optional_window(
                args.as_mut_ptr(),
                1,
            )
            .cast();
        ret.data.number = -1;
        let Some(arg0) = args.first() else {
            return;
        };
        if arg0.kind != 4 {
            report_match_error(MatchError::ListRequired, MatchErrorArg::Plain);
            return;
        }
        let Some(window) = WindowRef::from_raw(raw_win) else {
            return;
        };
        let list = arg0.data.list;
        let mut li = if list.is_null() {
            ptr::null_mut()
        } else {
            (*list).first
        };
        let mut index = 0;
        while !li.is_null() {
            let tv = &(*li).value;
            if tv.kind != 5 || tv.data.dict.is_null() {
                report_match_error(MatchError::ListItemNotDict, MatchErrorArg::Number(index));
                return;
            }
            let dict = tv.data.dict.as_ref();
            if dict_value(dict, b"group").is_none()
                || (dict_value(dict, b"pattern").is_none() && dict_value(dict, b"pos1").is_none())
                || dict_value(dict, b"priority").is_none()
                || dict_value(dict, b"id").is_none()
            {
                report_match_error(MatchError::ListItemMissingKey, MatchErrorArg::Number(index));
                return;
            }
            index += 1;
            li = (*li).next;
        }
        let mut window = window.as_live_mut();
        clear_matches(&mut window);
        let mut failed = false;
        let mut positions: *mut List = ptr::null_mut();
        li = if list.is_null() {
            ptr::null_mut()
        } else {
            (*list).first
        };
        while !li.is_null() {
            let dict = (*li).value.data.dict;
            let dict_ref = dict.as_ref();
            let mut i = 0;
            if dict_value(dict_ref, b"pattern").is_none() {
                if positions.is_null() {
                    positions = value::reovim_tv_list_alloc(9)
                }
                i = 1;
                while i < 9 {
                    let mut key = [0u8; 30];
                    let len = position_key(i, &mut key);
                    let Some(pos) = dict_value(dict_ref, &key[..len]) else {
                        break;
                    };
                    if pos.kind != 4 {
                        return;
                    }
                    value::reovim_tv_list_append_tv(positions, pos);
                    (*positions).refs += 1;
                    i += 1;
                }
            }
            let mut group_buf = [0u8; 65];
            let group = value::reovim_tv_dict_get_string_buf(
                dict,
                c"group".as_ptr().cast(),
                group_buf.as_mut_ptr(),
            );
            let group_cstr = CStr::from_ptr(group.cast());
            let priority =
                value::reovim_tv_dict_get_number_def(dict, c"priority".as_ptr().cast(), 0) as i32;
            let id = value::reovim_tv_dict_get_number_def(dict, c"id".as_ptr().cast(), 0) as i32;
            let mut conceal_buf = [0u8; 65];
            let conceal = dict_value(dict_ref, b"conceal")
                .map(|conceal_arg| CStr::from_ptr(string(conceal_arg, &mut conceal_buf).cast()));
            if i == 0 {
                let mut pattern_buf = [0u8; 65];
                let text = value::reovim_tv_dict_get_string_buf(
                    dict,
                    c"pattern".as_ptr().cast(),
                    pattern_buf.as_mut_ptr(),
                );
                let text_cstr = CStr::from_ptr(text.cast());
                if match_add(
                    &mut window,
                    group_cstr,
                    Some(text_cstr),
                    priority,
                    id,
                    None,
                    conceal,
                ) != id
                {
                    failed = true
                }
            } else {
                if match_add(
                    &mut window,
                    group_cstr,
                    None,
                    priority,
                    id,
                    positions.as_mut(),
                    conceal,
                ) != id
                {
                    failed = true
                }
                value::reovim_tv_list_unref(positions);
                positions = ptr::null_mut()
            }
            li = (*li).next;
        }
        if !failed {
            ret.data.number = 0
        }
    }
}

pub(crate) fn f_matchadd(args: &[Value], ret: &mut Value) {
    ret.data.number = -1;
    let (Some(arg0), Some(arg1)) = (args.first(), args.get(1)) else {
        return;
    };
    // SAFETY: `args` is a valid `UNKNOWN`-terminated `argvars` slice and `ret` is a live return `Value`.
    unsafe {
        let mut group_buf = [0u8; 65];
        let mut pattern_buf = [0u8; 65];
        let name = value::reovim_tv_get_string_buf_chk(arg0, group_buf.as_mut_ptr());
        let pattern = value::reovim_tv_get_string_buf_chk(arg1, pattern_buf.as_mut_ptr());
        if name.is_null() || pattern.is_null() {
            return;
        }
        let mut conceal_buf = [0u8; 65];
        let (mut priority, mut id, mut error, mut conceal) = (10, -1, false, ptr::null());
        let mut window = WindowRef::from_raw_unchecked(*current_window());
        if let Some(arg2) = args.get(2)
            && arg2.kind != 0
        {
            priority = value::reovim_tv_get_number_chk(arg2, &mut error) as i32;
            if let Some(arg3) = args.get(3)
                && arg3.kind != 0
            {
                id = value::reovim_tv_get_number_chk(arg3, &mut error) as i32;
                if let Some(arg4) = args.get(4)
                    && arg4.kind != 0
                    && !matchadd_dict_arg(arg4, &mut conceal, &mut conceal_buf, &mut window)
                {
                    return;
                }
            }
        }
        if error {
            return;
        }
        if (1..=3).contains(&id) {
            report_match_error(
                MatchError::ReservedIdMatchAdd,
                MatchErrorArg::Number(id as i64),
            );
            return;
        }
        let conceal_cstr = (!conceal.is_null()).then(|| CStr::from_ptr(conceal.cast()));
        ret.data.number = match_add(
            &mut window.as_live_mut(),
            CStr::from_ptr(name.cast()),
            Some(CStr::from_ptr(pattern.cast())),
            priority,
            id,
            None,
            conceal_cstr,
        ) as i64;
    }
}

pub(crate) fn f_matchaddpos(args: &[Value], ret: &mut Value) {
    ret.data.number = -1;
    let (Some(arg0), Some(arg1)) = (args.first(), args.get(1)) else {
        return;
    };
    // SAFETY: `args` is a valid `UNKNOWN`-terminated `argvars` slice and `ret` is a live return `Value`.
    unsafe {
        let mut buf = [0u8; 65];
        let name = value::reovim_tv_get_string_buf_chk(arg0, buf.as_mut_ptr());
        if name.is_null() {
            return;
        }
        if arg1.kind != 4 {
            report_match_error(MatchError::MatchAddPosListArg, MatchErrorArg::Plain);
            return;
        }
        let positions = arg1.data.list;
        if positions.is_null() || (*positions).len == 0 {
            return;
        }
        let mut conceal_buf = [0u8; 65];
        let (mut priority, mut id, mut error, mut conceal) = (10, -1, false, ptr::null());
        let mut window = WindowRef::from_raw_unchecked(*current_window());
        if let Some(arg2) = args.get(2)
            && arg2.kind != 0
        {
            priority = value::reovim_tv_get_number_chk(arg2, &mut error) as i32;
            if let Some(arg3) = args.get(3)
                && arg3.kind != 0
            {
                id = value::reovim_tv_get_number_chk(arg3, &mut error) as i32;
                if let Some(arg4) = args.get(4)
                    && arg4.kind != 0
                    && !matchadd_dict_arg(arg4, &mut conceal, &mut conceal_buf, &mut window)
                {
                    return;
                }
            }
        }
        if error {
            return;
        }
        if id == 1 || id == 2 {
            report_match_error(
                MatchError::ReservedIdMatchAddPos,
                MatchErrorArg::Number(id as i64),
            );
            return;
        }
        let conceal_cstr = (!conceal.is_null()).then(|| CStr::from_ptr(conceal.cast()));
        ret.data.number = match_add(
            &mut window.as_live_mut(),
            CStr::from_ptr(name.cast()),
            None,
            priority,
            id,
            positions.as_mut(),
            conceal_cstr,
        ) as i64;
    }
}

pub(crate) fn f_matcharg(args: &[Value], ret: &mut Value) {
    let Some(arg0) = args.first() else {
        return;
    };
    // SAFETY: `args` is a valid `UNKNOWN`-terminated `argvars` slice and `ret` is a live return `Value`.
    unsafe {
        let id = number(arg0);
        let valid = (1..=3).contains(&id);
        value::reovim_tv_list_alloc_ret(ret, if valid { 2 } else { 0 });
        if valid {
            let window = WindowRef::from_raw_unchecked(*current_window()).as_live();
            let list = ret.data.list;
            if let Some(item) = get_match(window, id) {
                value::reovim_tv_list_append_string(
                    list,
                    boundary::reovim_group_syn_id2name(item.group),
                    -1,
                );
                let pattern = item
                    .pattern
                    .as_ref()
                    .map_or(ptr::null(), |p| p.as_ptr().cast());
                value::reovim_tv_list_append_string(list, pattern, -1)
            } else {
                value::reovim_tv_list_append_string(list, ptr::null(), 0);
                value::reovim_tv_list_append_string(list, ptr::null(), 0)
            }
        }
    }
}

pub(crate) fn f_matchdelete(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args` is a valid `UNKNOWN`-terminated `argvars` slice and `ret` is a live return `Value`.
    unsafe {
        let raw_win: *mut c_void =
            reovim_expr::value::expression::evaluator::cursor::reovim_get_optional_window(
                args.as_mut_ptr(),
                1,
            )
            .cast();
        ret.data.number = match (WindowRef::from_raw(raw_win), args.first()) {
            (Some(window), Some(arg0)) => {
                match_delete(&mut window.as_live_mut(), number(arg0), true) as i64
            }
            _ => -1,
        };
    }
}

pub(crate) fn ex_match(e: &mut Exarg) {
    // SAFETY: `e` is a live `Exarg` with writable NUL-terminated `arg` on the main editor thread.
    unsafe {
        if e.line2 > 3 {
            report_match_error(MatchError::InvalidCmd, MatchErrorArg::Plain);
            return;
        }
        let id = e.line2;
        let mut curwin = WindowRef::from_raw_unchecked(*current_window()).as_live_mut();
        if e.skip == 0 {
            match_delete(&mut curwin, id, false);
        }
        let arg = e.arg;
        let ends = |c: u8| reovim_base::text::ends_excmd_byte(c as i8 as i32);
        let end;
        if ends(*arg) {
            end = arg
        } else if is_ex_match_none(CStr::from_ptr(arg.cast()).to_bytes()) {
            end = arg.add(4)
        } else {
            let mut split = arg;
            while *split != 0 && !matches!(*split, b' ' | b'\t') {
                split = split.add(1)
            }
            let group: *mut u8 = if e.skip != 0 {
                ptr::null_mut()
            } else {
                allocation::reovim_xmemdupz(arg.cast(), split.offset_from(arg) as usize).cast()
            };
            let p = crate::text::reovim_text_skipwhite(split);
            if *p == 0 {
                allocation::reovim_xfree(group.cast());
                report_match_error(
                    MatchError::InvalidArg2,
                    MatchErrorArg::Text(CStr::from_ptr(arg.cast())),
                );
                return;
            }
            end = regex::reovim_skip_regexp_ex(
                p.add(1),
                *p as i8 as i32,
                1,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            );
            if e.skip == 0 {
                if *end != 0 && !ends(*crate::text::reovim_text_skipwhite(end.add(1))) {
                    allocation::reovim_xfree(group.cast());
                    e.errmsg =
                        crate::upcalls_l4_eval::reovim_upcall_l4e_ex_errmsg(trailing_error(), end);
                    return;
                }
                if *end != *p {
                    allocation::reovim_xfree(group.cast());
                    report_match_error(
                        MatchError::InvalidArg2,
                        MatchErrorArg::Text(CStr::from_ptr(p.cast())),
                    );
                    return;
                }
                let delimiter = *end;
                *end = 0;
                match_add(
                    &mut curwin,
                    CStr::from_ptr(group.cast()),
                    Some(CStr::from_ptr(p.add(1).cast())),
                    10,
                    id,
                    None,
                    None,
                );
                allocation::reovim_xfree(group.cast());
                *end = delimiter;
            }
        }
        e.nextcmd = crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_find_nextcmd(end);
    }
}

#[cfg(test)]
mod matches_builtins_safe_tests {
    use super::{is_ex_match_none, position_key};

    #[test]
    fn position_key_formats_indices_with_nul_terminator() {
        let mut buf = [0xAAu8; 30];
        let n1 = position_key(1, &mut buf);
        assert_eq!(&buf[..n1], b"pos1");
        assert_eq!(buf[n1], 0);

        let n8 = position_key(8, &mut buf);
        assert_eq!(&buf[..n8], b"pos8");
        assert_eq!(buf[n8], 0);

        let n42 = position_key(42, &mut buf);
        assert_eq!(&buf[..n42], b"pos42");
        assert_eq!(buf[n42], 0);
    }

    #[test]
    fn is_ex_match_none_matches_case_insensitive_with_delimiters() {
        assert!(is_ex_match_none(b"none"));
        assert!(is_ex_match_none(b"NONE"));
        assert!(is_ex_match_none(b"NoNe "));
        assert!(is_ex_match_none(b"none\tfoo"));
        assert!(is_ex_match_none(b"none|echo 1"));
        assert!(!is_ex_match_none(b"none2"));
        assert!(!is_ex_match_none(b"non"));
        assert!(!is_ex_match_none(b""));
    }
}
