//! Match Vimscript/Ex entry controllers directly reuse Rust list/value and match logic.
use super::*;
use crate::{
    command::ranges::Exarg,
    value::{Dict, Value},
};
unsafe fn number(tv: *const Value, h: &Host) -> i32 {
    unsafe { value::reovim_tv_get_number_chk(h.values(), tv, ptr::null_mut()) as i32 }
}
unsafe fn string(tv: *const Value, buf: *mut u8, h: &Host) -> *const u8 {
    unsafe {
        let s = value::reovim_tv_get_string_buf_chk(h.values(), tv, buf);
        if s.is_null() { (*h.values()).empty } else { s }
    }
}
unsafe fn dictionary_item(dict: *const Dict, key: *const u8, h: &Host) -> *mut value::DictItem {
    unsafe { value::reovim_tv_dict_find(h.values(), dict, key, -1) }
}
unsafe fn put_text(dict: *mut Dict, key: &core::ffi::CStr, text: *const u8, h: &Host) {
    unsafe {
        value::reovim_tv_dict_add_str_len(
            h.values(),
            dict,
            key.as_ptr().cast(),
            key.count_bytes(),
            text,
            -1,
        );
    }
}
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
/// # Safety
/// Dictionary, conceal scratch and target-window outputs obey Native call lifetimes.
pub unsafe fn matchadd_dict_arg(
    tv: *mut Value,
    conceal: *mut *const u8,
    window: *mut *mut c_void,
    h: &Host,
) -> i32 {
    unsafe {
        if (*tv).kind != 5 {
            report_match_error(7, 0, ptr::null(), h);
            return 0;
        }
        let dict = (*tv).data.dict;
        let item = dictionary_item(dict, c"conceal".as_ptr().cast(), h);
        if !item.is_null() {
            *conceal = string(ptr::addr_of!((*item).value), h.conceal_scratch(), h)
        }
        let item = dictionary_item(dict, c"window".as_ptr().cast(), h);
        if item.is_null() {
            return 1;
        }
        *window = value::window::reovim_find_win_by_nr_or_id(
            ptr::addr_of_mut!((*item).value),
            h.windows(),
        );
        if (*window).is_null() {
            report_match_error(8, 0, ptr::null(), h);
            0
        } else {
            1
        }
    }
}
/// # Safety
/// Args/return follow Native builtin value initialization and optional-window rules.
pub unsafe fn f_clearmatches(args: *mut Value, _ret: *mut Value, h: &Host) {
    unsafe {
        let w: *mut c_void = value::expression::evaluator::cursor::reovim_get_optional_window(
            h.evaluator_cursor(),
            args,
            0,
        )
        .cast();
        if !w.is_null() {
            clear_matches(w, h)
        }
    }
}
/// # Safety
/// Return takes ownership of the Native-compatible list/dictionaries and their references.
pub unsafe fn f_getmatches(args: *mut Value, ret: *mut Value, h: &Host) {
    unsafe {
        let w: *mut c_void = value::expression::evaluator::cursor::reovim_get_optional_window(
            h.evaluator_cursor(),
            args,
            0,
        )
        .cast();
        value::reovim_tv_list_alloc_ret(h.values(), ret, -3);
        if w.is_null() {
            return;
        }
        let mut item = head(w, h);
        while !item.is_null() {
            let dict = value::reovim_tv_dict_alloc(h.values());
            if (*item).regexp.prog.is_null() {
                for i in 0..(*item).count {
                    let p = *(*item).positions.add(i as usize);
                    if p.line == 0 {
                        break;
                    }
                    let list =
                        value::reovim_tv_list_alloc(h.values(), if p.col > 0 { 3 } else { 1 });
                    value::reovim_tv_list_append_number(h.values(), list, p.line as i64);
                    if p.col > 0 {
                        value::reovim_tv_list_append_number(h.values(), list, p.col as i64);
                        value::reovim_tv_list_append_number(h.values(), list, p.len as i64)
                    }
                    let mut key = [0u8; 30];
                    let len = position_key(i + 1, &mut key);
                    value::reovim_tv_dict_add_list(h.values(), dict, key.as_ptr(), len, list);
                }
            } else {
                put_text(dict, c"pattern", (*item).pattern, h)
            }
            put_text(
                dict,
                c"group",
                boundary::reovim_group_syn_id2name((*item).group, h.groups()),
                h,
            );
            value::reovim_tv_dict_add_nr(
                h.values(),
                dict,
                c"priority".as_ptr().cast(),
                8,
                (*item).priority as i64,
            );
            value::reovim_tv_dict_add_nr(
                h.values(),
                dict,
                c"id".as_ptr().cast(),
                2,
                (*item).id as i64,
            );
            if (*item).conceal != 0 {
                let mut buf = [0u8; 7];
                let len = crate::unicode::reovim_utf_char2bytes((*item).conceal, buf.as_mut_ptr());
                buf[len as usize] = 0;
                put_text(dict, c"conceal", buf.as_ptr(), h)
            }
            value::reovim_tv_list_append_dict(h.values(), (*ret).data.list, dict);
            item = (*item).next;
        }
    }
}
/// # Safety
/// List values remain borrowed; each reconstructed position list follows Native refcounts.
pub unsafe fn f_setmatches(args: *mut Value, ret: *mut Value, h: &Host) {
    unsafe {
        let window: *mut c_void = value::expression::evaluator::cursor::reovim_get_optional_window(
            h.evaluator_cursor(),
            args,
            1,
        )
        .cast();
        (*ret).data.number = -1;
        if (*args).kind != 4 {
            report_match_error(9, 0, ptr::null(), h);
            return;
        }
        if window.is_null() {
            return;
        }
        let list = (*args).data.list;
        let mut li = if list.is_null() {
            ptr::null_mut()
        } else {
            (*list).first
        };
        let mut index = 0;
        while !li.is_null() {
            let tv = &(*li).value;
            if tv.kind != 5 || tv.data.dict.is_null() {
                report_match_error(10, index, ptr::null(), h);
                return;
            }
            let dict = tv.data.dict;
            if dictionary_item(dict, c"group".as_ptr().cast(), h).is_null()
                || (dictionary_item(dict, c"pattern".as_ptr().cast(), h).is_null()
                    && dictionary_item(dict, c"pos1".as_ptr().cast(), h).is_null())
                || dictionary_item(dict, c"priority".as_ptr().cast(), h).is_null()
                || dictionary_item(dict, c"id".as_ptr().cast(), h).is_null()
            {
                report_match_error(11, index, ptr::null(), h);
                return;
            }
            index += 1;
            li = (*li).next;
        }
        clear_matches(window, h);
        let mut failed = false;
        let mut positions: *mut List = ptr::null_mut();
        li = if list.is_null() {
            ptr::null_mut()
        } else {
            (*list).first
        };
        while !li.is_null() {
            let dict = (*li).value.data.dict;
            let pattern = dictionary_item(dict, c"pattern".as_ptr().cast(), h);
            let mut i = 0;
            if pattern.is_null() {
                if positions.is_null() {
                    positions = value::reovim_tv_list_alloc(h.values(), 9)
                }
                i = 1;
                while i < 9 {
                    let mut key = [0u8; 30];
                    position_key(i, &mut key);
                    let pos = dictionary_item(dict, key.as_ptr(), h);
                    if pos.is_null() {
                        break;
                    }
                    if (*pos).value.kind != 4 {
                        return;
                    }
                    value::reovim_tv_list_append_tv(
                        h.values(),
                        positions,
                        ptr::addr_of!((*pos).value),
                    );
                    (*positions).refs += 1;
                    i += 1;
                }
            }
            let mut group_buf = [0u8; 65];
            let group = value::reovim_tv_dict_get_string_buf(
                h.values(),
                dict,
                c"group".as_ptr().cast(),
                group_buf.as_mut_ptr(),
            );
            let priority = value::reovim_tv_dict_get_number_def(
                h.values(),
                dict,
                c"priority".as_ptr().cast(),
                0,
            ) as i32;
            let id =
                value::reovim_tv_dict_get_number_def(h.values(), dict, c"id".as_ptr().cast(), 0)
                    as i32;
            let conceal_item = dictionary_item(dict, c"conceal".as_ptr().cast(), h);
            let conceal = if conceal_item.is_null() {
                ptr::null()
            } else {
                string(ptr::addr_of!((*conceal_item).value), h.conceal_scratch(), h)
            };
            if i == 0 {
                let mut pattern_buf = [0u8; 65];
                let text = value::reovim_tv_dict_get_string_buf(
                    h.values(),
                    dict,
                    c"pattern".as_ptr().cast(),
                    pattern_buf.as_mut_ptr(),
                );
                if match_add(
                    window,
                    group,
                    text,
                    priority,
                    id,
                    ptr::null_mut(),
                    conceal,
                    h,
                ) != id
                {
                    failed = true
                }
            } else {
                if match_add(
                    window,
                    group,
                    ptr::null(),
                    priority,
                    id,
                    positions,
                    conceal,
                    h,
                ) != id
                {
                    failed = true
                }
                value::reovim_tv_list_unref(h.values(), positions);
                positions = ptr::null_mut()
            }
            li = (*li).next;
        }
        if !failed {
            (*ret).data.number = 0
        }
    }
}
/// # Safety
/// Five initialized/UNKNOWN argument slots and return value obey matchadd's Native rules.
pub unsafe fn f_matchadd(args: *mut Value, ret: *mut Value, h: &Host) {
    unsafe {
        let mut group_buf = [0u8; 65];
        let mut pattern_buf = [0u8; 65];
        let name = value::reovim_tv_get_string_buf_chk(h.values(), args, group_buf.as_mut_ptr());
        let pattern =
            value::reovim_tv_get_string_buf_chk(h.values(), args.add(1), pattern_buf.as_mut_ptr());
        (*ret).data.number = -1;
        if name.is_null() || pattern.is_null() {
            return;
        }
        let (mut priority, mut id, mut error, mut conceal, mut window) =
            (10, -1, false, ptr::null(), *h.current_window());
        if (*args.add(2)).kind != 0 {
            priority = value::reovim_tv_get_number_chk(h.values(), args.add(2), &mut error) as i32;
            if (*args.add(3)).kind != 0 {
                id = value::reovim_tv_get_number_chk(h.values(), args.add(3), &mut error) as i32;
                if (*args.add(4)).kind != 0
                    && matchadd_dict_arg(args.add(4), &mut conceal, &mut window, h) == 0
                {
                    return;
                }
            }
        }
        if error {
            return;
        }
        if (1..=3).contains(&id) {
            report_match_error(13, id as i64, ptr::null(), h);
            return;
        }
        (*ret).data.number = match_add(
            window,
            name,
            pattern,
            priority,
            id,
            ptr::null_mut(),
            conceal,
            h,
        ) as i64;
    }
}
/// # Safety
/// Position list remains live until match_add copies its initialized elements.
pub unsafe fn f_matchaddpos(args: *mut Value, ret: *mut Value, h: &Host) {
    unsafe {
        (*ret).data.number = -1;
        let mut buf = [0u8; 65];
        let name = value::reovim_tv_get_string_buf_chk(h.values(), args, buf.as_mut_ptr());
        if name.is_null() {
            return;
        }
        if (*args.add(1)).kind != 4 {
            report_match_error(12, 0, ptr::null(), h);
            return;
        }
        let positions = (*args.add(1)).data.list;
        if positions.is_null() || (*positions).len == 0 {
            return;
        }
        let (mut priority, mut id, mut error, mut conceal, mut window) =
            (10, -1, false, ptr::null(), *h.current_window());
        if (*args.add(2)).kind != 0 {
            priority = value::reovim_tv_get_number_chk(h.values(), args.add(2), &mut error) as i32;
            if (*args.add(3)).kind != 0 {
                id = value::reovim_tv_get_number_chk(h.values(), args.add(3), &mut error) as i32;
                if (*args.add(4)).kind != 0
                    && matchadd_dict_arg(args.add(4), &mut conceal, &mut window, h) == 0
                {
                    return;
                }
            }
        }
        if error {
            return;
        }
        if id == 1 || id == 2 {
            report_match_error(14, id as i64, ptr::null(), h);
            return;
        }
        (*ret).data.number = match_add(
            window,
            name,
            ptr::null(),
            priority,
            id,
            positions,
            conceal,
            h,
        ) as i64;
    }
}
/// # Safety
/// Return acquires a list; reserved IDs borrow Native match names/patterns only while copying.
pub unsafe fn f_matcharg(args: *mut Value, ret: *mut Value, h: &Host) {
    unsafe {
        let id = number(args, h);
        let valid = (1..=3).contains(&id);
        value::reovim_tv_list_alloc_ret(h.values(), ret, if valid { 2 } else { 0 });
        if valid {
            let item = get_match(*h.current_window(), id, h);
            let list = (*ret).data.list;
            if !item.is_null() {
                value::reovim_tv_list_append_string(
                    h.values(),
                    list,
                    boundary::reovim_group_syn_id2name((*item).group, h.groups()),
                    -1,
                );
                value::reovim_tv_list_append_string(h.values(), list, (*item).pattern, -1)
            } else {
                value::reovim_tv_list_append_string(h.values(), list, ptr::null(), 0);
                value::reovim_tv_list_append_string(h.values(), list, ptr::null(), 0)
            }
        }
    }
}
/// # Safety
/// Window selection and return numbering match Native builtin value contracts.
pub unsafe fn f_matchdelete(args: *mut Value, ret: *mut Value, h: &Host) {
    unsafe {
        let window: *mut c_void = value::expression::evaluator::cursor::reovim_get_optional_window(
            h.evaluator_cursor(),
            args,
            1,
        )
        .cast();
        (*ret).data.number = if window.is_null() {
            -1
        } else {
            match_delete(window, number(args, h), true, h) as i64
        };
    }
}
/// # Safety
/// Exarg owns mutable command text; delimiter mutation is restored after match creation.
pub unsafe fn ex_match(e: *mut Exarg, h: &Host) {
    unsafe {
        if (*e).line2 > 3 {
            report_match_error(15, 0, ptr::null(), h);
            return;
        }
        let id = (*e).line2;
        if (*e).skip == 0 {
            match_delete(*h.current_window(), id, false, h);
        }
        let arg = (*e).arg;
        let ends = |c: u8| crate::completion::user::reovim_ends_excmd(c as i8 as i32) != 0;
        let end;
        if ends(*arg) {
            end = arg
        } else {
            let mut none = true;
            for (i, c) in b"none".iter().enumerate() {
                let byte = *arg.add(i);
                if byte.to_ascii_lowercase() != *c {
                    none = false;
                    break;
                }
            }
            if none && (matches!(*arg.add(4), b' ' | b'\t') || ends(*arg.add(4))) {
                end = arg.add(4)
            } else {
                let mut split = arg;
                while *split != 0 && !matches!(*split, b' ' | b'\t') {
                    split = split.add(1)
                }
                let group: *mut u8 = if (*e).skip != 0 {
                    ptr::null_mut()
                } else {
                    allocation::reovim_xmemdupz(
                        arg.cast(),
                        split.offset_from(arg) as usize,
                        h.allocation(),
                    )
                    .cast()
                };
                let p = crate::text::reovim_text_skipwhite(split);
                if *p == 0 {
                    allocation::reovim_xfree(group.cast(), h.allocation());
                    report_match_error(2, 0, arg, h);
                    return;
                }
                end = regex::reovim_skip_regexp_ex(
                    p.add(1),
                    *p as i8 as i32,
                    1,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    h.regex(),
                );
                if (*e).skip == 0 {
                    if *end != 0 && !ends(*crate::text::reovim_text_skipwhite(end.add(1))) {
                        allocation::reovim_xfree(group.cast(), h.allocation());
                        (*e).errmsg = crate::command::services::reovim_ex_errmsg(
                            h.trailing_error(),
                            end,
                            h.services(),
                        );
                        return;
                    }
                    if *end != *p {
                        allocation::reovim_xfree(group.cast(), h.allocation());
                        report_match_error(2, 0, p, h);
                        return;
                    }
                    let delimiter = *end;
                    *end = 0;
                    match_add(
                        *h.current_window(),
                        group,
                        p.add(1),
                        10,
                        id,
                        ptr::null_mut(),
                        ptr::null(),
                        h,
                    );
                    allocation::reovim_xfree(group.cast(), h.allocation());
                    *end = delimiter;
                }
            }
        }
        (*e).nextcmd = crate::command::arguments::reovim_cmd_find_nextcmd(end);
    }
}
