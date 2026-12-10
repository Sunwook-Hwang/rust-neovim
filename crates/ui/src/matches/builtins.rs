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

/// `pos{index}`: the `getmatches()`/`setmatches()` key of a position entry.
fn position_key(index: usize) -> Vec<u8> {
    format!("pos{index}").into_bytes()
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
    let dict = tv.as_dict();
    if let Some(conceal_arg) = dict_value(dict, b"conceal") {
        *conceal = string(conceal_arg, conceal_buf);
    }
    let Some(window_arg) = dict_value(dict, b"window") else {
        return true;
    };
    // SAFETY: `window_arg` is a live `Value`; `find_win_by_nr_or_id` only reads it.
    let found =
        unsafe { value::window::reovim_find_win_by_nr_or_id(ptr::from_ref(window_arg).cast_mut()) };
    match WindowRef::from_raw(found) {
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

/// The optional window argument `args[index]` (the current window when absent); `None`
/// after an invalid window was reported.
fn optional_window<'w>(args: &mut [Value], index: i32) -> Option<LiveWindowMut<'w>> {
    // SAFETY: `args` is a valid `UNKNOWN`-terminated `argvars` slice; a non-null result is a
    // live window on the main editor thread.
    unsafe {
        LiveWindowMut::from_raw(
            reovim_expr::value::expression::evaluator::cursor::reovim_get_optional_window(
                args.as_mut_ptr(),
                index,
            )
            .cast(),
        )
    }
}

pub(crate) fn f_clearmatches(args: &mut [Value], _ret: &mut Value) {
    if let Some(mut window) = optional_window(args, 0) {
        clear_matches(&mut window);
    }
}

pub(crate) fn f_getmatches(args: &mut [Value], ret: &mut Value) {
    let window = optional_window(args, 0);
    let Some(mut out) = ret.alloc_list(-3) else {
        return;
    };
    let Some(window) = window else {
        return;
    };
    for item in items(window.as_ref()) {
        out.append_dict(match_info_dict(item));
    }
}

/// The `getmatches()` dictionary describing `item`.
fn match_info_dict(item: &Item) -> value::DictMut<'static> {
    let mut dict = value::DictMut::alloc().expect("getmatches dict alloc");
    if item.regexp.prog.is_null() {
        let set = item.positions.iter().take_while(|p| p.line != 0);
        for (i, p) in set.enumerate() {
            let len = if p.col > 0 { 3 } else { 1 };
            dict.add_new_list(&position_key(i + 1), len, |list| {
                list.append_number(i64::from(p.line));
                if p.col > 0 {
                    list.append_number(i64::from(p.col));
                    list.append_number(i64::from(p.len));
                }
            });
        }
    } else if let Some(pattern) = &item.pattern {
        dict.add_string(b"pattern", pattern.to_bytes());
    }
    dict.add_string(b"group", &group_name(item.group));
    dict.add_number(b"priority", i64::from(item.priority));
    dict.add_number(b"id", i64::from(item.id));
    if item.conceal != 0 {
        let mut buf = [0u8; 6];
        let len = reovim_base::unicode::char2bytes_slice(item.conceal, &mut buf);
        dict.add_string(b"conceal", &buf[..len]);
    }
    dict
}

pub(crate) fn f_setmatches(args: &mut [Value], ret: &mut Value) {
    let window = optional_window(args, 1);
    // SAFETY: `args` is a valid `UNKNOWN`-terminated `argvars` slice and `ret` is a live return `Value`.
    unsafe {
        ret.data.number = -1;
        let Some(arg0) = args.first() else {
            return;
        };
        if arg0.kind != 4 {
            report_match_error(MatchError::ListRequired, MatchErrorArg::Plain);
            return;
        }
        let Some(mut window) = window else {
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
                    let Some(pos) = dict_value(dict_ref, &position_key(i)) else {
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
    ret.data.number = match (optional_window(args, 1), args.first()) {
        (Some(mut window), Some(arg0)) => match_delete(&mut window, number(arg0), true) as i64,
        _ => -1,
    };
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
    fn position_key_formats_indices() {
        assert_eq!(position_key(1), b"pos1");
        assert_eq!(position_key(8), b"pos8");
        assert_eq!(position_key(42), b"pos42");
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
