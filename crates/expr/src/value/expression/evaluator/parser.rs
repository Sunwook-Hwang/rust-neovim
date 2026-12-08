//! Recursive expression dispatch and literal/subscript parsing stay in Rust.
use super::vars::retired::var_host_fns as var_host;
use super::*;
pub use crate::value::abi_types::SavedEvent;
pub use crate::value::expr_types::{
    ConversionArguments, ConversionDict, ConversionList, ConversionPartial, ConversionPayload,
    ConversionValue,
};
#[repr(C)]
pub struct SavedCall {
    top: *mut c_void,
    next: *mut SavedCall,
}
pub type ParserHost = u8;
const RECURSION_LIMIT: i32 = if cfg!(target_env = "msvc") { 300 } else { 1000 };
const INVALID_OPTION: i32 = -1;
unsafe fn dict_key_error(_e: &EvaluatorFrame, len: isize, key: *const u8) {
    unsafe {
        if len > 0 {
            crate::message::semsg_fmt(
                crate::value::typval_retired::reovim_value_translate(
                    c"E716: Key not present in Dictionary: \"%.*s\""
                        .as_ptr()
                        .cast(),
                ),
                &[
                    crate::message::FormatArg::Unsigned(len as u64),
                    crate::message::FormatArg::Str(key),
                ],
            );
        } else {
            (crate::value::typval_retired::reovim_value_string_error)(
                c"E716: Key not present in Dictionary: \"%s\""
                    .as_ptr()
                    .cast(),
                key,
            );
        }
    }
}
macro_rules! parser {
    ($name:ident, ($e:ident $(, $arg:ident: $ty:ty)*) -> $ret:ty, $body:block) => {
        #[allow(clippy::too_many_arguments, unused_variables)]
        pub(super) unsafe fn $name($e: &EvaluatorFrame, $($arg: $ty),*) -> $ret $body
    };
}
#[inline]
fn is_lua_partial_ref(
    tv: reovim_features::safe_facade::TypvalRef<'_>,
    lua_partial: *const Partial,
) -> bool {
    tv.as_partial_ptr()
        .is_some_and(|p| core::ptr::eq(p.cast::<Partial>(), lua_partial))
}
parser!(eval7, (e, arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg, want_string: bool) -> i32, {
    unsafe {
        let evaluate = is_evaluating(context.as_ref());
        (*ret).kind = UNKNOWN;
        let start = (*arg).cast_const();
        while matches!(**arg, b'!' | b'-' | b'+') {
            *arg = whitespace((*arg).add(1));
        }
        let mut end = (*arg).cast_const();
        let cur = super::retired::hosts::parser_recurse_get();
        if cur == RECURSION_LIMIT {
            (crate::value::typval_retired::reovim_value_string_error)(c"E1169: Expression too recursive: %s".as_ptr().cast(), *arg);
            return 0;
        }
        super::retired::hosts::parser_recurse_set(cur + 1);
        let mut result = match **arg {
            b'0'..=b'9' => {
                let mut r = eval_number(e, arg, ret, evaluate, want_string);
                if r == 1 && evaluate && end > start {
                    r = eval7_leader(e, ret, true, start, &mut end);
                }
                r
            }
            b'"' => eval_string(e, arg, ret, evaluate, false),
            b'\'' => eval_lit_string(e, arg, ret, evaluate, false),
            b'[' => eval_list(e, arg, ret, context),
            b'#' => eval_lit_dict(e, arg, ret, context),
            b'{' => {
                let r = userfunc::reovim_user_get_lambda_tv(arg, ret, context);
                if r == 2 {
                    eval_dict(e, arg, ret, context, false)
                } else {
                    r
                }
            }
            b'&' => eval_option(e, arg.cast(), ret, evaluate),
            b'$' => {
                if matches!(*(*arg).add(1), b'"' | b'\'') {
                    eval_interp_string(e, arg, ret, evaluate)
                } else {
                    eval_env_var(e, arg, ret, i32::from(evaluate))
                }
            }
            b'@' => {
                *arg = (*arg).add(1);
                if evaluate {
                    (*ret).kind = STRING;
                    (*ret).data.string = crate::upcalls_l5_input::reovim_upcall_l5i_reg_get_contents(i32::from(**arg as i8), 2).cast();
                }
                if **arg != 0 {
                    *arg = (*arg).add(1);
                }
                1
            }
            b'(' => {
                *arg = whitespace((*arg).add(1));
                let mut r = eval1(e, arg, ret, context);
                if **arg == b')' {
                    *arg = (*arg).add(1);
                } else if r == 1 {
                    (crate::value::typval_retired::reovim_value_message)(c"E110: Missing ')'".as_ptr().cast());
                    clear_value(ret);
                    r = 0;
                }
                r
            }
            _ => 2,
        };
        if result == 2 {
            let mut name = *arg;
            let mut alias = ptr::null_mut();
            let len = get_name_len(e, arg.cast(), &mut alias, evaluate, true);
            if !alias.is_null() {
                name = alias;
            }
            result = if len <= 0 {
                0
            } else {
                let flags = if context.is_null() {
                    0
                } else {
                    (*context).flags
                };
                if *whitespace(*arg) == b'(' {
                    *arg = whitespace(*arg);
                    eval_func(e, arg, context, name, len, ret, flags, ptr::null_mut())
                } else if evaluate {
                    eval_variable(e, name, len, ret, ptr::null_mut(), true, false)
                } else {
                    vars::reovim_vars_check(name, len as usize);
                    if (*ret).kind == UNKNOWN {
                        let bytes = std::ffi::CStr::from_ptr(name.cast()).to_bytes();
                        let mut partial = ptr::null_mut();
                        if bytes.starts_with(b"v:lua.") {
                            partial = super::vars::reovim_vars_get_partial(101_i32);
                        }
                        if !partial.is_null() {
                            (*ret).kind = PARTIAL;
                            (*ret).data.pointer = partial.cast();
                            (*partial).refs += 1;
                        }
                    }
                    1
                }
            };
            crate::allocation::xfree(alias.cast());
        }
        *arg = whitespace(*arg);
        if result == 1 {
            result = handle_subscript(e, arg.cast(), ret, context, true);
        }
        if result == 1 && evaluate && end > start {
            result = eval7_leader(e, ret, false, start, &mut end);
        }
        super::retired::hosts::parser_recurse_set(super::retired::hosts::parser_recurse_get() - 1);
        result
    }
});
parser!(eval_func, (e, arg: *mut *mut u8, context: *mut EvalArg, name: *mut u8, len: i32, ret: *mut Value, flags: i32, base: *mut Value) -> i32, {
    unsafe {
        let evaluate = flags & 1 != 0;
        if !evaluate {
            vars::reovim_vars_check(name, len as usize);
        }
        let mut len = len;
        let mut partial = ptr::null_mut();
        let mut found = false;
        let name = deref_func_name(e, name, &mut len, &mut partial, !evaluate, &mut found);
        let owned = duplicate(name, len as usize);
        let line = eval_host::cursor_line();
        let mut call = FuncExec {
            firstline: line,
            lastline: line,
            evaluate,
            partial,
            basetv: base,
            found_var: found,
            ..FuncExec::evaluated()
        };
        let mut result = get_func_tv(e, owned, len, ret, arg, context, &mut call);
        crate::allocation::xfree(owned.cast());
        if (*ret).kind == UNKNOWN && !evaluate && **arg == b'(' {
            (*ret).data.string = crate::value::host::empty().cast_mut();
            (*ret).kind = FUNC;
        }
        if evaluate && crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting() {
            if result == 1 {
                clear_value(ret);
            }
            result = 0;
        }
        result
    }
});
parser!(eval_lambda, (e, arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg, verbose: bool) -> i32, {
    unsafe {
        let evaluate = is_evaluating(context.as_ref());
        *arg = (*arg).add(2);
        let mut base = ptr::read(ret);
        (*ret).kind = UNKNOWN;
        let mut result = userfunc::reovim_user_get_lambda_tv(arg, ret, context);
        if result != 1 {
            return 0;
        } else if **arg != b'(' {
            if verbose {
                if *whitespace(*arg) == b'(' {
                    (crate::value::typval_retired::reovim_value_message)(
                        c"E274: No white space allowed before parenthesis"
                            .as_ptr()
                            .cast());
                } else {
                    (crate::value::typval_retired::reovim_value_string_error)(
                        c"E107: Missing parentheses: %s".as_ptr().cast(),
                        c"lambda".as_ptr().cast());
                }
            }
            clear_value(ret);
            result = 0;
        } else {
            result = call_func_rettv(
                e,
                arg,
                context,
                ret,
                evaluate,
                ptr::null_mut(),
                &mut base,
                ptr::null());
        }
        if evaluate {
            clear_value(&mut base);
        }
        result
    }
});
parser!(eval_lit_dict, (e, arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg) -> i32, {
    unsafe {
        if *(*arg).add(1) == b'{' {
            *arg = (*arg).add(1);
            eval_dict(e, arg, ret, context, true)
        } else {
            2
        }
    }
});
parser!(eval_string, (e, arg: *mut *mut u8, ret: *mut Value, evaluate: bool, interpolate: bool) -> i32, {
    unsafe {
        let source = *arg;
        let source_end = source.add(garray::string_len(source));
        let off = usize::from(!interpolate);
        let mut extra = u32::from(interpolate);
        let mut p = source.add(off);
        while *p != 0 && *p != b'"' {
            if *p == b'\\' && *p.add(1) != 0 {
                p = p.add(1);
                if *p == b'<' {
                    let mut modifiers = 0;
                    let flags = 5 | if *p.add(1) != b'*' { 8 } else { 0 };
                    extra = extra.wrapping_add(5);
                    let mut cursor = p.cast_const();
                    if crate::keycodes::reovim_find_special_key(
                        &mut cursor,
                        source_end.offset_from(p) as usize,
                        &mut modifiers,
                        flags,
                        ptr::null_mut()) != 0
                    {
                        p = cursor.cast_mut().sub(1);
                    }
                }
            } else if interpolate && matches!(*p, b'{' | b'}') {
                if *p == b'{' && *p.add(1) != b'{' {
                    break;
                }
                let prior = *p;
                p = p.add(1);
                if prior == b'}' && *p != b'}' {
                    (crate::value::typval_retired::reovim_value_string_error)(eval_host::stray_curly(), source);
                    return 0;
                }
                extra = extra.wrapping_sub(1);
            }
            p = p.add(cluster(&e.expression, p));
        }
        if *p != b'"' && !(interpolate && *p == b'{') {
            (crate::value::typval_retired::reovim_value_string_error)(c"E114: Missing quote: %s".as_ptr().cast(), source);
            return 0;
        }
        if !evaluate {
            *arg = p.add(off);
            return 1;
        }
        (*ret).kind = STRING;
        let capacity = (p.offset_from(source) as u32).wrapping_add(extra) as i32;
        let out = crate::allocation::xmalloc(capacity as usize).cast::<u8>();
        (*ret).data.string = out;
        let mut d = out;
        p = source.add(off);
        while *p != 0 && *p != b'"' {
            if *p == b'\\' {
                p = p.add(1);
                match *p {
                    b'b' | b'e' | b'f' | b'n' | b'r' | b't' => {
                        *d = match *p {
                            b'b' => 8,
                            b'e' => 27,
                            b'f' => 12,
                            b'n' => 10,
                            b'r' => 13,
                            _ => 9,
                        };
                        d = d.add(1);
                        p = p.add(1);
                    }
                    b'X' | b'x' | b'u' | b'U' => {
                        if (*p.add(1)).is_ascii_hexdigit() {
                            let hex = matches!(*p, b'x' | b'X');
                            let mut count = if hex {
                                2
                            } else if *p == b'u' {
                                4
                            } else {
                                8
                            };
                            let mut n = 0i32;
                            while count > 0 && (*p.add(1)).is_ascii_hexdigit() {
                                p = p.add(1);
                                n = n
                                    .wrapping_shl(4)
                                    .wrapping_add(crate::text::reovim_text_hex(i32::from(*p)));
                                count -= 1;
                            }
                            p = p.add(1);
                            if hex {
                                *d = n as u8;
                                d = d.add(1);
                            } else {
                                d = d.add(crate::unicode::reovim_utf_char2bytes(n, d) as usize);
                            }
                        }
                    }
                    b'0'..=b'7' => {
                        let mut n = *p - b'0';
                        p = p.add(1);
                        for _ in 0..2 {
                            if !(b'0'..=b'7').contains(&*p) {
                                break;
                            }
                            n = n.wrapping_shl(3).wrapping_add(*p - b'0');
                            p = p.add(1);
                        }
                        *d = n;
                        d = d.add(1);
                    }
                    b'<' => {
                        let flags = 5 | if *p.add(1) != b'*' { 8 } else { 0 };
                        let mut cursor = p.cast_const();
                        let n = crate::keycodes::reovim_trans_special(
                            &mut cursor,
                            source_end.offset_from(p) as usize,
                            d,
                            flags,
                            false,
                            ptr::null_mut());
                        p = cursor.cast_mut();
                        if n != 0 {
                            d = d.add(n as usize);
                            if d >= out.add(capacity as usize) {
                                crate::value::expression::evaluator::retired::hosts::internal_error(
                                    c"eval_string() used more space than allocated"
                                        .as_ptr()
                                        .cast());
                            }
                        } else {
                            let n = cluster(&e.expression, p);
                            ptr::copy_nonoverlapping(p, d, n);
                            p = p.add(n);
                            d = d.add(n);
                        }
                    }
                    _ => {
                        let n = cluster(&e.expression, p);
                        ptr::copy_nonoverlapping(p, d, n);
                        p = p.add(n);
                        d = d.add(n);
                    }
                }
            } else {
                if interpolate && matches!(*p, b'{' | b'}') {
                    if *p == b'{' && *p.add(1) != b'{' {
                        break;
                    }
                    p = p.add(1);
                }
                let n = cluster(&e.expression, p);
                ptr::copy_nonoverlapping(p, d, n);
                p = p.add(n);
                d = d.add(n);
            }
        }
        *d = 0;
        if *p == b'"' && !interpolate {
            p = p.add(1);
        }
        *arg = p;
        1
    }
});
/// Pure Safe Rust option scope prefix parser (`g:` -> `(2, 1)`, `l:` -> `(2, 2)`, else `(0, 0)`).
#[inline]
pub fn parse_option_scope_prefix(bytes: &[u8]) -> (usize, i32) {
    match bytes {
        [b'g', b':', ..] => (2, 1),
        [b'l', b':', ..] => (2, 2),
        _ => (0, 0),
    }
}

parser!(find_option_var_end, (e, arg: *mut *const u8, index: *mut i32, flags: *mut i32) -> *const u8, {
    // SAFETY: `*arg` points to a NUL-terminated option expression starting with `&` or `+`.
    unsafe {
        let _ = e;
        let base = (*arg).add(1);
        let bytes = core::ffi::CStr::from_ptr(base.cast()).to_bytes();
        let (skip, scope_flags) = parse_option_scope_prefix(bytes);
        *flags = scope_flags;
        let p = base.add(skip);
        let end = crate::options::reovim_find_option_end(p, index);
        if !end.is_null() {
            *arg = p;
        }
        end
    }
});
parser!(eval_option, (e, arg: *mut *const u8, ret: *mut Value, evaluate: bool) -> i32, {
    unsafe {
        let working = **arg == b'+';
        let mut index = 0;
        let mut flags = 0;
        let end = find_option_var_end(e, arg, &mut index, &mut flags).cast_mut();
        if end.is_null() {
            if !ret.is_null() {
                (crate::value::typval_retired::reovim_value_string_error)(c"E112: Option name missing: %s".as_ptr().cast(), *arg);
            }
            return 0;
        }
        if !evaluate {
            *arg = end;
            return 1;
        }
        let saved = *end;
        *end = 0;
        let tty = crate::value::expression::evaluator::vars::retired::reovim_evaluator_option_tty(*arg);
        let mut result = 1;
        if index == INVALID_OPTION && !tty {
            if !ret.is_null() {
                (crate::value::typval_retired::reovim_value_string_error)(c"E113: Unknown option: %s".as_ptr().cast(), *arg);
            }
            result = 0;
        } else if !ret.is_null() {
            let value = if tty {
                core::mem::transmute::<crate::options::OptionValue, OptionValue>(
                    crate::options::reovim_get_tty_option(*arg))
            } else {
                core::mem::transmute::<crate::options::OptionValue, OptionValue>(
                    crate::options::reovim_get_option_value(index, flags))
            };
            debug_assert!(value.kind != -1);
            ptr::write(ret, optval_as_tv(e, value, true));
        } else if working && !tty && super::retired::hosts::is_option_hidden(index) {
            result = 0;
        }
        *end = saved;
        *arg = end;
        result
    }
});
parser!(eval_index, (e, arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg, verbose: bool) -> i32, {
    unsafe {
        let evaluate = is_evaluating(context.as_ref());
        if check_can_index(e, ret, evaluate, verbose) == 0 {
            return 0;
        }
        let mut first: Value = core::mem::zeroed();
        let mut second: Value = core::mem::zeroed();
        let mut empty1 = false;
        let mut empty2 = false;
        let mut range = false;
        let mut key = ptr::null();
        let mut keylen = -1;
        if **arg == b'.' {
            key = (*arg).add(1);
            keylen = 0;
            while is_dict_char(i32::from(*key.offset(keylen) as i8)) {
                keylen += 1;
            }
            if keylen == 0 {
                return 0;
            }
            *arg = whitespace(key.offset(keylen).cast_mut());
        } else {
            *arg = whitespace((*arg).add(1));
            if **arg == b':' {
                empty1 = true;
            } else if eval1(e, arg, &mut first, context) == 0 {
                return 0;
            } else if evaluate && !tv_check_str(&e.expression, &first) {
                clear_value(&mut first);
                return 0;
            }
            if **arg == b':' {
                range = true;
                *arg = whitespace((*arg).add(1));
                if **arg == b']' {
                    empty2 = true;
                } else if eval1(e, arg, &mut second, context) == 0 {
                    if !empty1 {
                        clear_value(&mut first);
                    }
                    return 0;
                } else if evaluate && !tv_check_str(&e.expression, &second) {
                    if !empty1 {
                        clear_value(&mut first);
                    }
                    clear_value(&mut second);
                    return 0;
                }
            }
            if **arg != b']' {
                if verbose {
                    (crate::value::typval_retired::reovim_value_message)(c"E111: Missing ']'".as_ptr().cast());
                }
                clear_value(&mut first);
                if range {
                    clear_value(&mut second);
                }
                return 0;
            }
            *arg = whitespace((*arg).add(1));
        }
        if evaluate {
            let result = eval_index_inner(
                e,
                ret,
                range,
                if empty1 { ptr::null_mut() } else { &mut first },
                if empty2 { ptr::null_mut() } else { &mut second },
                false,
                key,
                keylen,
                verbose);
            if !empty1 {
                clear_value(&mut first);
            }
            if range {
                clear_value(&mut second);
            }
            result
        } else {
            1
        }
    }
});
parser!(eval_index_inner, (e, ret: *mut Value, range: bool, first: *mut Value, second: *mut Value, exclusive: bool, key: *const u8, keylen: isize, verbose: bool) -> i32, {
    unsafe {
        let mut key = key;
        let mut n1 = if !first.is_null() && (*ret).kind != DICT {
            value_number(first, ptr::null_mut())
        } else {
            0
        };
        let mut n2 = 0;
        if range {
            if (*ret).kind == DICT {
                if verbose {
                    (crate::value::typval_retired::reovim_value_message)(c"E719: Cannot slice a Dictionary".as_ptr().cast());
                }
                return 0;
            }
            n2 = if second.is_null() {
                i64::MAX
            } else {
                value_number(second, ptr::null_mut())
            };
        }
        match (*ret).kind {
            NUMBER | STRING => {
                let mut buf = [0u8; 65];
                let s = string_value(e, ret, &mut buf);
                let len = garray::string_len(s) as i32;
                let out = if exclusive {
                    if range {
                        string_slice(&e.expression, s, n1, n2, true)
                    } else {
                        char_from_string(&e.expression, s, n1)
                    }
                } else if range {
                    if n1 < 0 {
                        n1 = (i64::from(len) + n1).max(0);
                    }
                    if n2 < 0 {
                        n2 += i64::from(len);
                    } else if n2 >= i64::from(len) {
                        n2 = i64::from(len);
                    }
                    if n1 >= i64::from(len) || n2 < 0 || n1 > n2 {
                        ptr::null_mut()
                    } else {
                        duplicate(
                            s.add(n1 as usize),
                            n2 as usize - n1 as usize + 1)
                    }
                } else if n1 >= i64::from(len) || n1 < 0 {
                    ptr::null_mut()
                } else {
                    duplicate(s.add(n1 as usize), 1)
                };
                clear_value(ret);
                (*ret).kind = STRING;
                (*ret).data.string = out;
            }
            BLOB => {
                blob_slice_index((*ret).data.blob, range, n1, n2, exclusive, ret);
            }
            LIST => {
                if first.is_null() {
                    n1 = 0;
                }
                if second.is_null() {
                    n2 = i64::MAX;
                }
                if list_slice_index(
                    (*ret).data.list,
                    range,
                    n1,
                    n2,
                    exclusive,
                    ret,
                    verbose) == 0
                {
                    return 0;
                }
            }
            DICT => {
                let mut buf = [0u8; 65];
                if key.is_null() {
                    key = value_string(first, buf.as_mut_ptr());
                    if key.is_null() {
                        return 0;
                    }
                }
                let item = dict_find((*ret).data.dict, key, keylen);
                if item.is_null() && verbose {
                    dict_key_error(e, keylen, key);
                }
                if item.is_null()
                    || is_lua_partial_ref(
                        reovim_features::safe_facade::TypvalRef::from_ref(&(*item).value),
                        super::vars::reovim_vars_get_partial(101_i32),
                    )
                {
                    return 0;
                }
                let mut tmp = core::mem::MaybeUninit::uninit();
                value_copy(ptr::addr_of!((*item).value), tmp.as_mut_ptr());
                clear_value(ret);
                ptr::copy_nonoverlapping(tmp.as_ptr(), ret, 1);
            }
            _ => {}
        }
        1
    }
});
parser!(handle_subscript, (e, arg: *mut *const u8, ret: *mut Value, context: *mut EvalArg, verbose: bool) -> i32, {
    unsafe {
        let evaluate = is_evaluating(context.as_ref());
        let mut result = 1;
        let mut dict = ptr::null_mut();
        let mut lua_name = ptr::null();
        if is_lua_partial_ref(
            reovim_features::safe_facade::TypvalRef::from_ref(&*ret),
            super::vars::reovim_vars_get_partial(101_i32),
        ) {
            if !evaluate {
                clear_value(ret);
            }
            if **arg != b'.' {
                clear_value(ret);
                result = 0;
            } else {
                *arg = (*arg).add(1);
                lua_name = *arg;
                let len = check_luafunc_name(e, *arg, true);
                if len == 0 {
                    clear_value(ret);
                    result = 0;
                }
                *arg = (*arg).add(len as usize);
            }
        }
        while result == 1
            && (((**arg == b'['
                || (**arg == b'.' && (*ret).kind == DICT)
                || (**arg == b'(' && (!evaluate || matches!((*ret).kind, FUNC | PARTIAL))))
                && !matches!(*(*arg).sub(1), b' ' | b'\t'))
                || (**arg == b'-' && *(*arg).add(1) == b'>'))
        {
            if **arg == b'(' {
                result = call_func_rettv(
                    e,
                    arg.cast(),
                    context,
                    ret,
                    evaluate,
                    dict,
                    ptr::null_mut(),
                    lua_name);
                if crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting() {
                    if result == 1 {
                        clear_value(ret);
                    }
                    result = 0;
                }
                dict_unref(dict);
                dict = ptr::null_mut();
            } else if **arg == b'-' {
                result = if *(*arg).add(2) == b'{' {
                    eval_lambda(e, arg.cast(), ret, context, verbose)
                } else {
                    eval_method(e, arg.cast(), ret, context, verbose)
                };
            } else {
                dict_unref(dict);
                dict = if (*ret).kind == DICT {
                    (*ret).data.dict
                } else {
                    ptr::null_mut()
                };
                if !dict.is_null() {
                    (*dict).refs += 1;
                }
                if eval_index(e, arg.cast(), ret, context, verbose) == 0 {
                    clear_value(ret);
                    result = 0;
                }
            }
        }
        if !dict.is_null() && matches!((*ret).kind, FUNC | PARTIAL) {
            set_selfdict(e, ret, dict);
        }
        dict_unref(dict);
        result
    }
});
parser!(set_selfdict, (e, ret: *mut Value, dict: *mut Dict) -> (), {
    unsafe {
        let _ = e;
        if (*ret).kind == PARTIAL {
            let partial = (*ret).data.pointer.cast::<Partial>();
            if !(*partial).auto && !(*partial).dict.is_null() {
                return;
            }
        }
        userfunc::reovim_user_make_partial(dict, ret);
    }
});
parser!(var_item_copy, (e, conversion: *const c_void, source: *const Value, target: *mut Value, deep: bool, copy_id: i32) -> i32, {
    unsafe {
        let cur_copy = super::retired::hosts::parser_copy_recurse_get();
        if cur_copy >= 100 {
            (crate::value::typval_retired::reovim_value_message)(
                c"E698: Variable nested too deep for making a copy"
                    .as_ptr()
                    .cast());
            return 0;
        }
        super::retired::hosts::parser_copy_recurse_set(cur_copy + 1);
        let mut result = 1;
        match (*source).kind {
            NUMBER | FLOAT | FUNC | PARTIAL | BOOL | SPECIAL => {
                value_copy(source, target)
            }
            STRING => {
                if conversion.is_null()
                    || (*conversion.cast::<crate::value::mbyte::Conversion>()).kind == 0
                    || (*source).data.string.is_null()
                {
                    value_copy(source, target);
                } else {
                    (*target).kind = STRING;
                    (*target).lock = 0;
                    let mut s = crate::value::mbyte::reovim_string_convert_ext(conversion.cast(), (*source).data.string, ptr::null_mut(), ptr::null_mut());
                    if s.is_null() {
                        s = duplicate(
                            (*source).data.string,
                            garray::string_len((*source).data.string));
                    }
                    (*target).data.string = s;
                }
            }
            LIST => {
                (*target).kind = LIST;
                (*target).lock = 0;
                let list = (*source).data.list;
                let out = if list.is_null() {
                    ptr::null_mut()
                } else if copy_id != 0 && (*list).copy_id == copy_id {
                    let copy = (*list).copy_list;
                    if !copy.is_null() {
                        (*copy).refs += 1;
                    }
                    copy
                } else {
                    list_copy(conversion, list, deep, copy_id)
                };
                (*target).data.list = out;
                if out.is_null() && !list.is_null() {
                    result = 0;
                }
            }
            BLOB => blob_copy((*source).data.blob, target),
            DICT => {
                (*target).kind = DICT;
                (*target).lock = 0;
                let dict = (*source).data.dict;
                let out = if dict.is_null() {
                    ptr::null_mut()
                } else if copy_id != 0 && (*dict).copy_id == copy_id {
                    let copy = (*dict).copy_dict;
                    (*copy).refs += 1;
                    copy
                } else {
                    dict_copy(conversion, dict, deep, copy_id)
                };
                (*target).data.dict = out;
                if out.is_null() && !dict.is_null() {
                    result = 0;
                }
            }
            _ => {
                crate::value::expression::evaluator::retired::hosts::internal_error(c"var_item_copy(UNKNOWN)".as_ptr().cast());
                result = 0;
            }
        }
        super::retired::hosts::parser_copy_recurse_set(
            super::retired::hosts::parser_copy_recurse_get() - 1);
        result
    }
});
/// Pure Safe Rust prefix length of a `v:lua.*` callable identifier (`[A-Za-z0-9_.\-']*`).
#[inline]
pub fn skip_luafunc_name_bytes(source: &[u8]) -> usize {
    source
        .iter()
        .take_while(|&&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'\''))
        .count()
}

/// Pure Safe Rust `check_luafunc_name`: returns byte length when `source` ends with `(` (if `paren`)
/// or end-of-slice (if `!paren`), else `0`.
#[inline]
pub fn check_luafunc_name_bytes(source: &[u8], paren: bool) -> i32 {
    let n = skip_luafunc_name_bytes(source);
    let ok = if paren {
        source.get(n) == Some(&b'(')
    } else {
        n == source.len()
    };
    if ok { n as i32 } else { 0 }
}

parser!(skip_luafunc_name, (e, source: *const u8) -> *const u8, {
    let _ = e;
    // SAFETY: `source` is a valid NUL-terminated C string per caller contract.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(source.cast()).to_bytes();
        source.add(skip_luafunc_name_bytes(bytes))
    }
});
parser!(check_luafunc_name, (e, source: *const u8, paren: bool) -> i32, {
    let _ = e;
    // SAFETY: `source` is a valid NUL-terminated C string per caller contract.
    let bytes = unsafe { core::ffi::CStr::from_ptr(source.cast()).to_bytes() };
    check_luafunc_name_bytes(bytes, paren)
});
/// Pure Safe Rust variable flavour classification matching Vim's `var_flavour`:
/// - `1` (`VAR_FLAVOUR_DEFAULT`): does not start with an ASCII uppercase letter
/// - `2` (`VAR_FLAVOUR_SESSION`): starts with uppercase and contains at least one lowercase letter
/// - `4` (`VAR_FLAVOUR_SHADA`): starts with uppercase and contains no lowercase letters
#[inline]
pub fn classify_variable_bytes(source: &[u8]) -> i32 {
    let Some((&first, rest)) = source.split_first() else {
        return 1;
    };
    if !first.is_ascii_uppercase() {
        return 1;
    }
    if rest.iter().any(u8::is_ascii_lowercase) {
        2
    } else {
        4
    }
}

pub unsafe fn classify_variable(source: *const u8) -> i32 {
    // SAFETY: `source` is a valid NUL-terminated C string per the caller contract.
    let bytes = unsafe { core::ffi::CStr::from_ptr(source.cast()).to_bytes() };
    classify_variable_bytes(bytes)
}
parser!(var_flavour, (e, source: *const u8) -> i32, {
    let _ = e;
    unsafe { classify_variable(source) }
});
parser!(get_v_event, (e, saved: *mut SavedEvent) -> *mut Dict, {
    unsafe {
        let _ = e;
        let event = vars::reovim_vars_get_dict(*super::vars::retired::var_runtime_host::init_indices().add(4));
        let table = ptr::addr_of_mut!((*event).table);
        (*saved).saved = (*table).used > 0;
        if (*saved).saved {
            ptr::copy_nonoverlapping(table, ptr::addr_of_mut!((*saved).table), 1);
            crate::hashtab::reovim_hash_init(table);
        }
        event
    }
});
parser!(restore_v_event, (e, event: *mut Dict, saved: *mut SavedEvent) -> (), {
    unsafe {
        dict_free_contents(event);
        let table = ptr::addr_of_mut!((*event).table);
        if (*saved).saved {
            ptr::copy_nonoverlapping(ptr::addr_of!((*saved).table), table, 1);
        } else {
            crate::hashtab::reovim_hash_init(table);
        }
    }
});
parser!(eval_expr_ext, (e, source: *mut u8, command: *mut c_void, simple: bool) -> *mut Value, {
    unsafe {
        let tv = crate::allocation::xmalloc(size_of::<Value>()).cast();
        let mut context = EvalArg::parsing();
        fill_evalarg_from_eap(
            e,
            &mut context,
            command,
            !command.is_null() && (*command.cast::<userfunc::ExCommand>()).skip != 0);
        let mut result = 2;
        if simple {
            result = eval0_simple_funccal(e, source, tv, command, &mut context);
        }
        if result == 2 {
            result = eval0(e, source, tv, command, &mut context);
        }
        let out = if result == 0 {
            crate::allocation::xfree(tv.cast());
            ptr::null_mut()
        } else {
            tv
        };
        clear_evalarg(e, &mut context, command);
        out
    }
});
parser!(call_func_retstr, (e, name: *const u8, argc: i32, args: *mut Value) -> *mut c_void, {
    unsafe {
        let mut ret = core::mem::MaybeUninit::<Value>::uninit();
        if call_vim_function(e, name, argc, args, ret.as_mut_ptr()) == 0 {
            return ptr::null_mut();
        }
        let mut buf = [0u8; 65];
        let s = string_value(e, ret.as_ptr(), &mut buf);
        let out = duplicate(s, garray::string_len(s));
        clear_value(ret.as_mut_ptr());
        out.cast()
    }
});
parser!(call_func_retlist, (e, name: *const u8, argc: i32, args: *mut Value) -> *mut c_void, {
    unsafe {
        let mut ret = core::mem::MaybeUninit::<Value>::uninit();
        if call_vim_function(e, name, argc, args, ret.as_mut_ptr()) == 0 {
            return ptr::null_mut();
        }
        if (*ret.as_ptr()).kind != LIST {
            clear_value(ret.as_mut_ptr());
            return ptr::null_mut();
        }
        (*ret.as_ptr()).data.list.cast()
    }
});
/// Pure Safe Rust byte-index to character-index conversion on a line slice (`buf_byteidx_to_charidx`).
pub fn byteidx_to_charidx_bytes(
    line: &[u8],
    byte: i32,
    cluster_len: impl Fn(&[u8]) -> usize,
) -> i32 {
    if line.is_empty() {
        return 0;
    }
    let mut offset = 0usize;
    let mut count = 0i32;
    while offset < line.len() && (offset as isize) <= (byte as isize) {
        let step = cluster_len(&line[offset..]).max(1).min(line.len() - offset);
        offset += step;
        count += 1;
    }
    if offset == line.len() && byte != 0 && (offset as isize) == (byte as isize) {
        count += 1;
    }
    count - 1
}

/// Pure Safe Rust character-index to byte-index conversion on a line slice (`buf_charidx_to_byteidx`).
pub fn charidx_to_byteidx_bytes(
    line: &[u8],
    mut character: i32,
    cluster_len: impl Fn(&[u8]) -> usize,
) -> i32 {
    let mut offset = 0usize;
    while offset < line.len() {
        character = character.wrapping_sub(1);
        if character <= 0 {
            break;
        }
        let step = cluster_len(&line[offset..]).max(1).min(line.len() - offset);
        offset += step;
    }
    offset as i32
}

parser!(buf_byteidx_to_charidx, (e, buffer: *mut c_void, line: i32, byte: i32) -> i32, {
    // SAFETY: `buffer` is NULL or a valid `buf_T*` with live memfile/line storage.
    unsafe {
        if buffer.is_null()
            || (*buffer
                .byte_add(crate::value::window::BUFFER_MEMFILE)
                .cast::<*mut c_void>())
            .is_null()
        {
            return -1;
        }
        let line = line.min(*buffer.byte_add(crate::value::window::BUF_LINES).cast::<i32>());
        let s = crate::storage::memline::reovim_ml_get_buf(buffer, line);
        let bytes = core::ffi::CStr::from_ptr(s.cast()).to_bytes();
        byteidx_to_charidx_bytes(bytes, byte, |rest| cluster(&e.expression, rest.as_ptr()))
    }
});
parser!(buf_charidx_to_byteidx, (e, buffer: *mut c_void, line: i32, character: i32) -> i32, {
    // SAFETY: `buffer` is NULL or a valid `buf_T*` with live memfile/line storage.
    unsafe {
        if buffer.is_null()
            || (*buffer
                .byte_add(crate::value::window::BUFFER_MEMFILE)
                .cast::<*mut c_void>())
            .is_null()
        {
            return -1;
        }
        let line = line.min(*buffer.byte_add(crate::value::window::BUF_LINES).cast::<i32>());
        let s = crate::storage::memline::reovim_ml_get_buf(buffer, line);
        let bytes = core::ffi::CStr::from_ptr(s.cast()).to_bytes();
        charidx_to_byteidx_bytes(bytes, character, |rest| {
            cluster(&e.expression, rest.as_ptr())
        })
    }
});
parser!(typval_tostring, (e, tv: *mut Value, quotes: bool) -> *mut u8, {
    unsafe {
        if tv.is_null() {
            let s = c"(does not exist)".as_ptr().cast();
            duplicate(s, 16)
        } else if !quotes && (*tv).kind == STRING {
            let s = if (*tv).data.string.is_null() {
                crate::value::host::empty()
            } else {
                (*tv).data.string
            };
            duplicate(s, garray::string_len(s))
        } else {
            encode_tv2string(e, tv, ptr::null_mut())
        }
    }
});
parser!(var_set_global, (e, name: *const u8, value: Value) -> (), {
    unsafe {
        let mut value = value;
        let mut saved = core::mem::MaybeUninit::<SavedCall>::uninit();
        userfunc::reovim_user_save_funccal(saved.as_mut_ptr().cast());
        eval_host::set_var(name, garray::string_len(name), &mut value, false);
        userfunc::reovim_user_restore_funccal();
    }
});
#[inline]
unsafe fn string_value(_e: &EvaluatorFrame, tv: *const Value, buf: &mut [u8; 65]) -> *const u8 {
    unsafe {
        let s = value_string(tv, buf.as_mut_ptr());
        if s.is_null() {
            crate::value::host::empty()
        } else {
            s
        }
    }
}
#[inline]
unsafe fn append(_e: &EvaluatorFrame, array: *mut GArray, source: *const u8, len: usize) {
    unsafe {
        if len == 0 {
            return;
        }
        garray::grow(array, len as i32);
        ptr::copy(source, (*array).data.add((*array).len as usize), len);
        (*array).len += len as i32;
    }
}
#[inline]
fn watched(dict: Option<&Dict>) -> bool {
    let Some(dict) = dict else {
        return false;
    };
    !ptr::eq(dict.watchers.next.cast_const(), &dict.watchers)
}
parser!(eval_one_expr_in_str, (e, source: *mut u8, array: *mut GArray, evaluate: bool) -> *mut u8, {
    unsafe {
        let start = whitespace(source.add(1));
        let mut end = start;
        if *start == 0 {
            (crate::value::typval_retired::reovim_value_string_error)(c"E1279: Missing '}': %s".as_ptr().cast(), source);
            return ptr::null_mut();
        }
        if skip_expr(e, &mut end, ptr::null_mut()) == 0 {
            return ptr::null_mut();
        }
        end = whitespace(end);
        if *end != b'}' {
            (crate::value::typval_retired::reovim_value_string_error)(c"E1279: Missing '}': %s".as_ptr().cast(), source);
            return ptr::null_mut();
        }
        if evaluate {
            *end = 0;
            let result = eval_to_string_eap(e, start, false, ptr::null_mut(), false);
            *end = b'}';
            if result.is_null() {
                return ptr::null_mut();
            }
            append(e, array, result, garray::string_len(result));
            crate::allocation::xfree(result.cast());
        }
        end.add(1)
    }
});
parser!(eval_all_expr_in_str, (e, source: *mut u8) -> *mut u8, {
    unsafe {
        let mut array = GArray {
            len: 0,
            maxlen: 0,
            itemsize: 1,
            growsize: 80,
            data: ptr::null_mut(),
        };
        let mut p = source;
        while *p != 0 {
            let start = p;
            while !matches!(*p, b'{' | b'}' | 0) {
                p = p.add(1);
            }
            let escaped = *p != 0 && *p == *p.add(1);
            if escaped {
                p = p.add(1);
            } else if *p == b'}' {
                (crate::value::typval_retired::reovim_value_string_error)(eval_host::stray_curly(), source);
                garray::clear(&mut array);
                return ptr::null_mut();
            }
            append(e, &mut array, start, p.offset_from(start) as usize);
            if *p == 0 {
                break;
            }
            if escaped {
                p = p.add(1);
                continue;
            }
            p = eval_one_expr_in_str(e, p, &mut array, true);
            if p.is_null() {
                garray::clear(&mut array);
                return ptr::null_mut();
            }
        }
        append(e, &mut array, c"".as_ptr().cast(), 1);
        array.data
    }
});
parser!(ex_let_env, (e, source: *mut u8, tv: *const Value, constant: bool, endchars: *const u8, operation: *const u8) -> *mut u8, {
    unsafe {
        if constant {
            (crate::value::typval_retired::reovim_value_message)(c"E996: Cannot lock an environment variable".as_ptr().cast());
            return ptr::null_mut();
        }
        let mut arg = source.add(1).cast_const();
        let name = arg;
        let len = get_env_len(&e.expression, &mut arg);
        if len == 0 {
            (crate::value::typval_retired::reovim_value_string_error)(c"E475: Invalid argument: %s".as_ptr().cast(), source);
            return ptr::null_mut();
        }
        if !operation.is_null() && b"+-*/%".contains(&*operation) {
            (crate::value::typval_retired::reovim_value_string_error)(
                c"E734: Wrong variable type for %s=".as_ptr().cast(),
                operation);
            return ptr::null_mut();
        }
        if !endchars.is_null()
            && crate::text::reovim_text_find_nul(
                endchars,
                *whitespace(arg.cast_mut()) as std::ffi::c_char)
            .is_null()
        {
            (crate::value::typval_retired::reovim_value_message)(c"E18: Unexpected characters in :let".as_ptr().cast());
            return ptr::null_mut();
        }
        if eval_host::secure() {
            return ptr::null_mut();
        }
        let end = name.add(len as usize).cast_mut();
        let saved = *end;
        *end = 0;
        let mut buf = [0u8; 65];
        let mut s = value_string(tv, buf.as_mut_ptr());
        let mut owned: Vec<u8> = Vec::new();
        if !s.is_null() && !operation.is_null() && *operation == b'.' {
            let previous = eval_host::getenv(name);
            if !previous.is_null() {
                let prev_bytes = core::ffi::CStr::from_ptr(previous.cast()).to_bytes();
                let s_bytes = core::ffi::CStr::from_ptr(s.cast()).to_bytes();
                owned.reserve(prev_bytes.len() + s_bytes.len() + 1);
                owned.extend_from_slice(prev_bytes);
                owned.extend_from_slice(s_bytes);
                owned.push(0);
                s = owned.as_ptr();
                crate::allocation::xfree(previous.cast());
            }
        }
        let out = if s.is_null() {
            ptr::null_mut()
        } else {
            crate::environment::access::reovim_vim_setenv_ext(name, s);
            arg.cast_mut()
        };
        *end = saved;
        out
    }
});
parser!(ex_let_register, (e, source: *mut u8, tv: *const Value, constant: bool, endchars: *const u8, operation: *const u8) -> *mut u8, {
    unsafe {
        if constant {
            (crate::value::typval_retired::reovim_value_message)(c"E996: Cannot lock a register".as_ptr().cast());
            return ptr::null_mut();
        }
        let arg = source.add(1);
        if !operation.is_null() && b"+-*/%".contains(&*operation) {
            (crate::value::typval_retired::reovim_value_string_error)(
                c"E734: Wrong variable type for %s=".as_ptr().cast(),
                operation);
            return ptr::null_mut();
        }
        if !endchars.is_null()
            && crate::text::reovim_text_find_nul(
                endchars,
                *whitespace(arg.add(1)) as std::ffi::c_char)
            .is_null()
        {
            (crate::value::typval_retired::reovim_value_message)(c"E18: Unexpected characters in :let".as_ptr().cast());
            return ptr::null_mut();
        }
        let register = if *arg == b'@' {
            34
        } else {
            i32::from(*arg as i8)
        };
        let mut buf = [0u8; 65];
        let mut s = value_string(tv, buf.as_mut_ptr());
        let mut owned: Vec<u8> = Vec::new();
        if !s.is_null() && !operation.is_null() && *operation == b'.' {
            let previous = crate::upcalls_l5_input::reovim_upcall_l5i_reg_get_contents(register, 2).cast::<u8>();
            if !previous.is_null() {
                let prev_bytes = core::ffi::CStr::from_ptr(previous.cast()).to_bytes();
                let s_bytes = core::ffi::CStr::from_ptr(s.cast()).to_bytes();
                owned.reserve(prev_bytes.len() + s_bytes.len() + 1);
                owned.extend_from_slice(prev_bytes);
                owned.extend_from_slice(s_bytes);
                owned.push(0);
                s = owned.as_ptr();
                crate::allocation::xfree(previous.cast());
            }
        }
        if s.is_null() {
            ptr::null_mut()
        } else {
            crate::upcalls_l5_input::reovim_upcall_l5i_reg_write_contents(register, s, garray::string_len(s) as isize, 0);
            arg.add(1)
        }
    }
});
parser!(do_unlet_var, (e, value: *mut LValue, name_end: *mut u8, command: *mut c_void, _deep: i32) -> i32, {
    unsafe {
        if (*value).tv.is_null() {
            let saved = *name_end;
            *name_end = 0;
            let result = if *(*value).name == b'$' {
                crate::environment::access::reovim_vim_unsetenv_ext((*value).name.add(1));
                1
            } else {
                do_unlet(
                    e,
                    (*value).name,
                    (*value).len,
                    (*command.cast::<userfunc::ExCommand>()).force != 0)
            };
            *name_end = saved;
            return result;
        }
        if (!(*value).list.is_null()
            && value_check_lock(
                &e.expression,
                (*(*value).list).lock,
                (*value).name,
                (*value).len))
            || (!(*value).dict.is_null()
                && value_check_lock(
                    &e.expression,
                    (*(*value).dict).lock,
                    (*value).name,
                    (*value).len))
        {
            return 0;
        }
        if (*value).range {
            tv_list_unlet_range(
                e,
                (*value).list,
                (*value).item,
                (*value).first,
                !(*value).empty_end,
                (*value).last);
        } else if !(*value).list.is_null() {
            list_item_remove((*value).list, (*value).item);
        } else {
            let dict = (*value).dict;
            debug_assert!(!dict.is_null());
            let item = (*value).dict_item;
            let watched = watched(dict.as_ref());
            let mut old = core::mem::MaybeUninit::uninit();
            let mut key = ptr::null_mut();
            if watched {
                value_copy(ptr::addr_of!((*item).value), old.as_mut_ptr());
                let source = ptr::addr_of!((*item).key).cast::<u8>();
                key = duplicate(source, garray::string_len(source));
            }
            dict_item_remove(dict, item);
            if watched {
                tv_dict_watcher_notify(&e.expression, dict, key, ptr::null_mut(), old.as_mut_ptr());
                clear_value(old.as_mut_ptr());
                crate::allocation::xfree(key.cast());
            }
        }
        1
    }
});
parser!(do_unlet, (e, name: *const u8, len: usize, force: bool) -> i32, {
    unsafe {
        let mut varname = ptr::null();
        let mut dict = ptr::null_mut();
        let mut table = find_var_ht_dict(e, name, len, &mut varname, &mut dict);
        if !table.is_null() && *varname != 0 {
            let mut d = userfunc::reovim_user_get_current_funccal_dict(table);
            if d.is_null() {
                d = if table == ptr::addr_of_mut!((*eval_host::global_dict()).table) {
                    eval_host::global_dict()
                } else if table == eval_host::compat_table() {
                    eval_host::vim_dict()
                } else {
                    let item =
                        find_var_in_ht(e, table, i32::from(*name as i8), c"".as_ptr().cast(), 0, 0);
                    (*item).value.data.dict
                };
                if d.is_null() {
                    crate::value::expression::evaluator::retired::hosts::internal_error(c"do_unlet()".as_ptr().cast());
                    return 0;
                }
            }
            let mut slot = crate::hashtab::reovim_hash_find(
                (*table).array,
                (*table).mask,
                varname,
                crate::value::host::removed());
            if (*slot).key.is_null() || (*slot).key == crate::value::host::removed() {
                slot = userfunc::reovim_user_find_hi_in_scoped_ht(name, &mut table);
            }
            if !slot.is_null() && !(*slot).key.is_null() && (*slot).key != crate::value::host::removed() {
                let item = dict_slot_item(slot);
                if var_check_fixed(e, i32::from((*item).flags), name, usize::MAX)
                    || var_check_ro(e, i32::from((*item).flags), name, usize::MAX)
                    || value_check_lock(&e.expression, (*d).lock, name, usize::MAX)
                {
                    return 0;
                }
                if value_check_lock(&e.expression, (*d).lock, name, usize::MAX) {
                    return 0;
                }
                let watched = watched(dict.as_ref());
                let mut old = core::mem::MaybeUninit::uninit();
                if watched {
                    value_copy(ptr::addr_of!((*item).value), old.as_mut_ptr());
                }
                vars::reovim_vars_delete(table, slot);
                if watched {
                    tv_dict_watcher_notify(
                        &e.expression,
                        dict,
                        varname,
                        ptr::null_mut(),
                        old.as_mut_ptr());
                    clear_value(old.as_mut_ptr());
                }
                return 1;
            }
        }
        if force {
            1
        } else {
            (crate::value::typval_retired::reovim_value_string_error)(c"E108: No such variable: \"%s\"".as_ptr().cast(), name);
            0
        }
    }
});
parser!(set_reg_var, (e, register: i32) -> (), {
    unsafe {
        let index = *var_host::indices();
        let item = eval_host::variable_slot(index);
        let value = ptr::addr_of_mut!((*item).value);
        let name = [
            if register == 0 || register == 32 {
                34
            } else {
                register as u8
            },
            0,
        ];
        if (*value).data.string.is_null() || i32::from(*(*value).data.string as i8) != register {
            set_vim_var_string(e, index, name.as_ptr(), 1);
        }
    }
});
parser!(v_exception, (e, old: *mut u8) -> *mut u8, {
    unsafe {
        let item = eval_host::variable_slot(*var_host::indices().add(1));
        if old.is_null() {
            (*item).value.data.string
        } else {
            (*item).value.data.string = old;
            ptr::null_mut()
        }
    }
});
parser!(v_throwpoint, (e, old: *mut u8) -> *mut u8, {
    unsafe {
        let item = eval_host::variable_slot(*var_host::indices().add(2));
        if old.is_null() {
            (*item).value.data.string
        } else {
            (*item).value.data.string = old;
            ptr::null_mut()
        }
    }
});
parser!(set_vcount, (e, count: i64, count1: i64, previous: bool) -> (), {
    unsafe {
        let ids = var_host::indices();
        let current = eval_host::variable_slot(*ids.add(4));
        if previous {
            let prev = eval_host::variable_slot(*ids.add(3));
            (*prev).value.data.number = (*current).value.data.number;
        }
        (*current).value.data.number = count;
        let second = eval_host::variable_slot(*ids.add(5));
        (*second).value.data.number = count1;
    }
});
parser!(var_exists, (e, source: *const u8) -> bool, {
    unsafe {
        let mut arg = source;
        let mut owned = ptr::null_mut();
        let len = get_name_len(e, &mut arg, &mut owned, true, false);
        let mut result = false;
        if len > 0 {
            let name = if owned.is_null() { source } else { owned };
            let mut tv = core::mem::MaybeUninit::uninit();
            result =
                eval_variable(e, name, len, tv.as_mut_ptr(), ptr::null_mut(), false, true) == 1;
            if result {
                result =
                    handle_subscript(e, &mut arg, tv.as_mut_ptr(), eval_host::evaluate_context(), false) == 1;
                if result {
                    clear_value(tv.as_mut_ptr());
                }
            }
        }
        if *arg != 0 {
            result = false;
        }
        crate::allocation::xfree(owned.cast());
        result
    }
});
parser!(var_redir_start, (e, name: *mut u8, append_value: bool) -> i32, {
    unsafe {
        if !is_name_start_char(i32::from(*name as i8)) {
            (crate::value::typval_retired::reovim_value_message)(c"E474: Invalid argument".as_ptr().cast());
            return 0;
        }
        *var_host::redir_name() = duplicate(name, garray::string_len(name));
        *var_host::redir_value() = crate::allocation::xcalloc(1, size_of::<LValue>()).cast();
        ptr::write(
            var_host::redir_array(),
            GArray {
                len: 0,
                maxlen: 0,
                itemsize: 1,
                growsize: 500,
                data: ptr::null_mut(),
            });
        *var_host::redir_end() = lvalue::reovim_lvalue_get(super::vars::retired::var_runtime_host::lvalue(), *var_host::redir_name(), ptr::null_mut(), *var_host::redir_value(), false, false, 0, 2);
        let end = *var_host::redir_end();
        if end.is_null() || (**var_host::redir_value()).name.is_null() || *end != 0 {
            lvalue::reovim_lvalue_clear(super::vars::retired::var_runtime_host::lvalue(), *var_host::redir_value());
            if !end.is_null() && *end != 0 {
                (crate::value::typval_retired::reovim_value_string_error)(eval_host::trailing_arg(), end);
            } else {
                (crate::value::typval_retired::reovim_value_string_error)(c"E475: Invalid argument: %s".as_ptr().cast(), name);
            }
            *var_host::redir_end() = ptr::null_mut();
            var_redir_stop(e);
            return 0;
        }
        let before = reovim_base::editor_globals::called_emsg();
        *e.expression.did_emsg() = 0;
        let mut tv = Value {
            kind: STRING,
            lock: 0,
            data: Payload {
                string: crate::value::host::empty().cast_mut(),
            },
        };
        lvalue::reovim_lvalue_set(
            super::vars::retired::var_runtime_host::lvalue(),
            *var_host::redir_value(),
            end,
            &mut tv,
            true,
            false,
            if append_value {
                c".".as_ptr().cast()
            } else {
                c"=".as_ptr().cast()
            });
        lvalue::reovim_lvalue_clear(super::vars::retired::var_runtime_host::lvalue(), *var_host::redir_value());
        if reovim_base::editor_globals::called_emsg() > before {
            *var_host::redir_end() = ptr::null_mut();
            var_redir_stop(e);
            return 0;
        }
        1
    }
});
parser!(var_redir_str, (e, source: *const u8, length: i32) -> (), {
    unsafe {
        if (*var_host::redir_value()).is_null() {
            return;
        }
        let len = if length == -1 {
            garray::string_len(source)
        } else {
            length as usize
        };
        append(e, var_host::redir_array(), source, len);
    }
});
parser!(var_redir_stop, (e) -> (), {
    unsafe {
        if !(*var_host::redir_value()).is_null() {
            if !(*var_host::redir_end()).is_null() {
                append(e, var_host::redir_array(), c"".as_ptr().cast(), 1);
                let mut tv = Value {
                    kind: STRING,
                    lock: 0,
                    data: Payload {
                        string: (*var_host::redir_array()).data,
                    },
                };
                *var_host::redir_end() = lvalue::reovim_lvalue_get(super::vars::retired::var_runtime_host::lvalue(), *var_host::redir_name(), ptr::null_mut(), *var_host::redir_value(), false, false, 0, 2);
                if !(*var_host::redir_end()).is_null() && !(**var_host::redir_value()).name.is_null() {
                    lvalue::reovim_lvalue_set(
                        super::vars::retired::var_runtime_host::lvalue(),
                        *var_host::redir_value(),
                        *var_host::redir_end(),
                        &mut tv,
                        false,
                        false,
                        c".".as_ptr().cast());
                }
                lvalue::reovim_lvalue_clear(super::vars::retired::var_runtime_host::lvalue(), *var_host::redir_value());
            }
            crate::allocation::xfree((*var_host::redir_array()).data.cast());
            (*var_host::redir_array()).data = ptr::null_mut();
            crate::allocation::xfree((*var_host::redir_value()).cast());
            *var_host::redir_value() = ptr::null_mut();
        }
        crate::allocation::xfree((*var_host::redir_name()).cast());
        *var_host::redir_name() = ptr::null_mut();
    }
});
parser!(cat_prefix_varname, (e, prefix: i32, name: *const u8) -> *mut u8, {
    unsafe {
        let n = garray::string_len(name);
        let len = n + 3;
        if len > *var_host::prefix_capacity() {
            crate::allocation::xfree((*var_host::prefix_buffer()).cast());
            *var_host::prefix_capacity() = len + 10;
            *var_host::prefix_buffer() = crate::allocation::xmalloc(len + 10).cast();
        }
        let out = *var_host::prefix_buffer();
        *out = prefix as u8;
        *out.add(1) = b':';
        ptr::copy_nonoverlapping(name, out.add(2), n + 1);
        out
    }
});
/// Pure Safe Rust check for whether `name` can denote a Vimscript builtin function:
/// starts with ASCII lowercase, does not have a `:` scope prefix at index 1, and contains no `#`.
#[inline]
pub fn is_builtin_function_bytes(name: &[u8]) -> bool {
    let Some(&first) = name.first() else {
        return false;
    };
    if !first.is_ascii_lowercase() || name.get(1) == Some(&b':') {
        return false;
    }
    !name.contains(&b'#')
}

parser!(builtin_function, (e, name: *const u8, length: i32) -> bool, {
    let _ = e;
    // SAFETY: Caller supplies a NUL-terminated string (if `length == -1`) or `length` readable bytes.
    let bytes = unsafe {
        if length == -1 {
            core::ffi::CStr::from_ptr(name.cast()).to_bytes()
        } else {
            core::slice::from_raw_parts(name, length as usize)
        }
    };
    is_builtin_function_bytes(bytes)
});
/// Pure Safe Rust script-prefix length (`<SID>`/`<SNR>` case-insensitively -> 5, `s:` -> 2, else 0).
#[inline]
pub fn eval_fname_script_bytes(name: &[u8]) -> i32 {
    if name.len() >= 5
        && name[0] == b'<'
        && (name[1..5].eq_ignore_ascii_case(b"SID>") || name[1..5].eq_ignore_ascii_case(b"SNR>"))
    {
        5
    } else if name.starts_with(b"s:") {
        2
    } else {
        0
    }
}

/// Pure Safe Rust `<SNR><id>_` binary prefix formatter (`[0x80, 0xfd, 0x52, ...]`).
/// Returns `Ok((buf, used))` or `Err(3)` when `script_id <= 0` is required.
#[inline]
fn format_sid_prefix_bytes(name: &[u8], script_id: i32) -> ([u8; 32], usize, Option<i32>) {
    let mut buf = [0u8; 32];
    buf[0] = 128;
    buf[1] = 253;
    buf[2] = 82;
    let mut used = 3;
    let needs_id =
        name.first() == Some(&b's') || name.get(2).is_some_and(|b| b.eq_ignore_ascii_case(&b'I'));
    if !needs_id {
        return (buf, used, None);
    }
    if script_id <= 0 {
        return (buf, used, Some(3));
    }
    let mut digits = [0u8; 16];
    let mut n = script_id as u32;
    let mut i = digits.len();
    while n > 0 {
        i -= 1;
        digits[i] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    let num_slice = &digits[i..];
    buf[used..used + num_slice.len()].copy_from_slice(num_slice);
    used += num_slice.len();
    buf[used] = b'_';
    used += 1;
    (buf, used, None)
}

parser!(eval_fname_script, (_e, name: *const u8) -> i32, {
    // SAFETY: `name` is a valid NUL-terminated C string.
    let bytes = unsafe { core::ffi::CStr::from_ptr(name.cast()).to_bytes() };
    eval_fname_script_bytes(bytes)
});
parser!(fname_trans_sid, (e, name: *const u8, buffer: *mut u8, owned: *mut *mut u8, error: *mut i32) -> *mut u8, {
    unsafe {
        let name_bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        let prefix = eval_fname_script_bytes(name_bytes);
        if prefix == 0 {
            return name.cast_mut();
        }
        let suffix = &name_bytes[prefix as usize..];
        let (sid_buf, used, err) = format_sid_prefix_bytes(name_bytes, *eval_host::script_id());
        if let Some(code) = err {
            *error = code;
        }
        let len = used + suffix.len();
        if len < 40 {
            ptr::copy_nonoverlapping(sid_buf.as_ptr(), buffer, used);
            ptr::copy_nonoverlapping(suffix.as_ptr(), buffer.add(used), suffix.len());
            *buffer.add(len) = 0;
            buffer
        } else {
            let out = crate::allocation::xmalloc(len + 1).cast::<u8>();
            *owned = out;
            ptr::copy_nonoverlapping(sid_buf.as_ptr(), out, used);
            ptr::copy_nonoverlapping(suffix.as_ptr(), out.add(used), suffix.len());
            *out.add(len) = 0;
            out
        }
    }
});
parser!(get_func_arity, (e, name: *const u8, required: *mut i32, optional: *mut i32, varargs: *mut bool) -> i32, {
    unsafe {
        let builtin = crate::value::expression::evaluator::vars::retired::builtin_lookup(name);
        let count;
        let min;
        if !builtin.is_null() {
            count = i32::from((*builtin).max);
            min = i32::from((*builtin).min);
            *varargs = false;
        } else {
            let mut buffer = [0u8; 41];
            let mut owned = ptr::null_mut();
            let mut error = 5;
            let translated = fname_trans_sid(e, name, buffer.as_mut_ptr(), &mut owned, &mut error);
            let function = if error == 5 {
                userfunc::reovim_user_find_func(translated).cast::<c_void>()
            } else {
                ptr::null_mut()
            };
            crate::allocation::xfree(owned.cast());
            if function.is_null() {
                return 0;
            }
            let f = &*function.cast::<userfunc::Function>();
            let args = f.args.len;
            let defaults = f.defaults.len;
            *varargs = f.varargs != 0;
            count = args;
            min = args - defaults;
        }
        *required = min;
        *optional = count - min;
        1
    }
});
parser!(deref_func_name, (e, name: *const u8, length: *mut i32, partial: *mut *mut Partial, no_autoload: bool, found: *mut bool) -> *mut u8, {
    unsafe {
        if !partial.is_null() {
            *partial = ptr::null_mut();
        }
        let item = find_var(
            e,
            name,
            *length as usize,
            ptr::null_mut(),
            i32::from(no_autoload));
        if item.is_null() {
            return name.cast_mut();
        }
        if !found.is_null() {
            *found = true;
        }
        let tv = ptr::addr_of!((*item).value);
        match (*tv).kind {
            FUNC => {
                let name = (*tv).data.string;
                if name.is_null() {
                    *length = 0;
                    crate::value::host::empty().cast_mut()
                } else {
                    *length = garray::string_len(name) as i32;
                    name
                }
            }
            PARTIAL => {
                let p = (*tv).data.pointer.cast::<Partial>();
                if p.is_null() {
                    *length = 0;
                    return crate::value::host::empty().cast_mut();
                }
                if !partial.is_null() {
                    *partial = p;
                }
                let name = partial_name(e, p);
                *length = garray::string_len(name) as i32;
                name
            }
            _ => name.cast_mut(),
        }
    }
});
parser!(func_call, (e, name: *mut u8, args: *const Value, partial: *mut Partial, dict: *mut Dict, ret: *mut Value) -> i32, {
    unsafe {
        let mut argv: [Value; 21] = core::mem::zeroed();
        let mut argc = 0;
        let mut result = 0;
        let mut item = first((*args).data.list);
        let limit = 20
            - if partial.is_null() {
                0
            } else {
                (*partial).argc
            };
        let mut valid = true;
        while !item.is_null() {
            if argc == limit {
                (crate::value::typval_retired::reovim_value_message)(c"E699: Too many arguments".as_ptr().cast());
                valid = false;
                break;
            }
            value_copy(
                ptr::addr_of!((*item).value),
                argv.as_mut_ptr().add(argc as usize));
            argc += 1;
            item = (*item).next;
        }
        if valid {
            let line = eval_host::cursor_line();
            let mut call = FuncExec {
                firstline: line,
                lastline: line,
                partial,
                selfdict: dict,
                ..FuncExec::evaluated()
            };
            result = eval_host::call_func(name, -1, ret, argc, argv.as_mut_ptr(), &mut call);
        }
        while argc > 0 {
            argc -= 1;
            clear_value(argv.as_mut_ptr().add(argc as usize));
        }
        result
    }
});
parser!(get_func_arguments, (e, arg: *mut *mut u8, context: *mut EvalArg, partial_argc: i32, argv: *mut Value, argc: *mut i32) -> i32, {
    unsafe {
        let mut p = *arg;
        let mut result = 1;
        while *argc < 20 - partial_argc {
            p = whitespace(p.add(1));
            if matches!(*p, b')' | b',' | 0) {
                break;
            }
            if eval1(e, &mut p, argv.add(*argc as usize), context) == 0 {
                result = 0;
                break;
            }
            *argc += 1;
            if *p != b',' {
                break;
            }
        }
        p = whitespace(p);
        if *p == b')' {
            p = p.add(1);
        } else {
            result = 0;
        }
        *arg = p;
        result
    }
});
parser!(get_func_tv, (e, name: *const u8, length: i32, ret: *mut Value, arg: *mut *mut u8, context: *mut EvalArg, call: *mut FuncExec) -> i32, {
    unsafe {
        let mut argv: [Value; 21] = core::mem::zeroed();
        let mut argc = 0;
        let evaluate = is_evaluating(context.as_ref());
        let mut p = *arg;
        let partial = (*call).partial;
        let mut result = get_func_arguments(
            e,
            &mut p,
            context,
            if partial.is_null() {
                0
            } else {
                (*partial).argc
            },
            argv.as_mut_ptr(),
            &mut argc);
        debug_assert!(matches!(result, 0 | 1));
        if result == 1 {
            let mut saved = 0;
            if super::userfunc::retired::reovim_user_testing() {
                let array = super::userfunc::retired::function_arguments();
                if (*array).itemsize == 0 {
                    ptr::write(
                        array,
                        GArray {
                            len: 0,
                            maxlen: 0,
                            itemsize: size_of::<*mut Value>() as i32,
                            growsize: 50,
                            data: ptr::null_mut(),
                        });
                }
                for i in 0..argc {
                    garray::grow(array, 1);
                    *(*array)
                        .data
                        .cast::<*mut Value>()
                        .add((*array).len as usize) = argv.as_mut_ptr().add(i as usize);
                    (*array).len += 1;
                    saved += 1;
                }
            }
            result = eval_host::call_func(name, length, ret, argc, argv.as_mut_ptr(), call);
            (*super::userfunc::retired::function_arguments()).len -= saved;
        } else if !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting() && evaluate {
            eval_host::function_error(
                if argc == 20 {
                    c"E740: Too many arguments for function %s".as_ptr().cast()
                } else {
                    c"E116: Invalid arguments for function %s".as_ptr().cast()
                },
                name);
        }
        while argc > 0 {
            argc -= 1;
            clear_value(argv.as_mut_ptr().add(argc as usize));
        }
        *arg = whitespace(p);
        result
    }
});
pub type CodecHost = u8;
parser!(encode_list_write, (e, data:*mut c_void, source:*const u8, len:usize)->(), {
    unsafe {
        if len == 0 {
            return;
        }
        let list = data.cast::<List>();
        let scan_for = |byte: u8, from: usize| {
            let at = source.add(from);
            crate::text::reovim_text_memscan(at, byte as _, len - from).offset_from(at) as usize
        };
        let scan = |from: usize| scan_for(b'\n', from);
        // Command output rarely holds NUL: scan once instead of once per line.
        let has_nul = scan_for(0, 0) < len;
        let mut offset = 0usize;
        let last = (*list).last;
        if !last.is_null() {
            let n = scan(0);
            if n > 0 {
                let old = (*last).value.data.string;
                let old_len = if old.is_null() {
                    0
                } else {
                    garray::string_len(old)
                };
                let out = crate::value::expression::evaluator::retired::hosts::xrealloc(old.cast(), old_len + n + 1).cast::<u8>();
                (*last).value.data.string = out;
                let tail = out.add(old_len);
                ptr::copy_nonoverlapping(source, tail, n);
                *tail.add(n) = 0;
                if has_nul {
                    crate::text::reovim_text_memsub(tail, 0, b'\n' as _, n);
                }
            }
            offset = n + 1;
        }
        while offset < len {
            let start = offset;
            let n = scan(start);
            offset = start + n;
            let out = if n == 0 {
                ptr::null_mut()
            } else {
                let out = duplicate(source.add(start), n);
                if has_nul {
                    crate::text::reovim_text_memsub(out, 0, b'\n' as _, n);
                }
                out
            };
            list_append_allocated(list, out);
            offset += 1;
        }
        if offset == len {
            list_append_allocated(list, ptr::null_mut());
        }
    }
});
parser!(encode_init_lrstate, (e, list:*const List)->ListReader, {
    unsafe {
        let _ = e;
        let item = first(list);
        let s = (*item).value.data.string;
        ListReader {
            list,
            item,
            offset: 0,
            len: if s.is_null() {
                0
            } else {
                garray::string_len(s)
            },
        }
    }
});
// Keep one-byte reads on their original scalar path; no callbacks occur here.
#[inline(never)]
/// Copies up to `min(src.len(), dst.len())` bytes from `src` into `dst`,
/// translating Vim's internal `\n` (`0x0a`) line-embedded NUL representation
/// back to `0x00`.
fn copy_vim_line_chunk(src: &[u8], dst: &mut [u8]) -> usize {
    let n = src.len().min(dst.len());
    for (out, &b) in dst[..n].iter_mut().zip(&src[..n]) {
        *out = if b == b'\n' { 0 } else { b };
    }
    n
}

unsafe fn encode_read_single(
    state: *mut ListReader,
    output: *mut u8,
    capacity: usize,
    read: *mut usize,
) -> i32 {
    unsafe {
        let out_buf = core::slice::from_raw_parts_mut(output, capacity);
        let mut used = 0usize;
        while used < capacity {
            debug_assert!((*state).len == 0 || !(*(*state).item).value.data.string.is_null());
            if (*state).offset < (*state).len {
                let remaining = (*state).len - (*state).offset;
                let src = core::slice::from_raw_parts(
                    (*(*state).item).value.data.string.add((*state).offset),
                    remaining,
                );
                let copied = copy_vim_line_chunk(src, &mut out_buf[used..]);
                (*state).offset += copied;
                used += copied;
            }
            if used < capacity {
                (*state).item = (*(*state).item).next;
                if (*state).item.is_null() {
                    *read = used;
                    return 1;
                }
                out_buf[used] = b'\n';
                used += 1;
                if (*(*state).item).value.kind != STRING {
                    *read = used;
                    return 0;
                }
                (*state).offset = 0;
                let s = (*(*state).item).value.data.string;
                (*state).len = if s.is_null() {
                    0
                } else {
                    garray::string_len(s)
                };
            }
        }
        *read = capacity;
        if (*state).offset < (*state).len || !(*(*state).item).next.is_null() {
            2
        } else {
            1
        }
    }
}
parser!(encode_read_from_list, (e, state:*mut ListReader, output:*mut u8, capacity:usize, read:*mut usize)->i32, {
    unsafe {
        let _ = e;
        if capacity <= 1 {
            return encode_read_single(state, output, capacity, read);
        }
        let mut used = 0usize;
        while used < capacity {
            debug_assert!((*state).len == 0 || !(*(*state).item).value.data.string.is_null());
            let n = (*state).len.saturating_sub((*state).offset).min(capacity - used);
            let source = (*(*state).item).value.data.string;
            let offset = (*state).offset;
            for i in 0..n {
                let b = *source.add(offset + i);
                *output.add(used + i) = if b == 10 { 0 } else { b };
            }
            (*state).offset += n;
            used += n;
            if used < capacity {
                (*state).item = (*(*state).item).next;
                if (*state).item.is_null() {
                    *read = used;
                    return 1;
                }
                *output.add(used) = 10;
                used += 1;
                if (*(*state).item).value.kind != STRING {
                    *read = used;
                    return 0;
                }
                (*state).offset = 0;
                let s = (*(*state).item).value.data.string;
                (*state).len = if s.is_null() {
                    0
                } else {
                    garray::string_len(s)
                };
            }
        }
        *read = capacity;
        if (*state).offset < (*state).len || !(*(*state).item).next.is_null() {
            2
        } else {
            1
        }
    }
});
parser!(encode_vim_list_to_buf, (e, list:*const List, len_out:*mut usize, buffer:*mut *mut u8)->bool, {
    unsafe {
        let mut len = 0usize;
        let mut item = first(list);
        while !item.is_null() {
            if (*item).value.kind != STRING {
                return false;
            }
            len += 1;
            let s = (*item).value.data.string;
            if !s.is_null() {
                len += garray::string_len(s);
            }
            item = (*item).next;
        }
        len = len.saturating_sub(1);
        *len_out = len;
        if len == 0 {
            *buffer = ptr::null_mut();
            return true;
        }
        let mut state = encode_init_lrstate(e, list);
        let out = crate::allocation::xmalloc(len).cast();
        let mut read = 0;
        if encode_read_from_list(e, &mut state, out, len, &mut read) != 1 {
            std::process::abort();
        }
        debug_assert_eq!(len, read);
        *buffer = out;
        true
    }
});
#[inline]
unsafe fn encode_result<const KIND: i32>(
    e: &EvaluatorFrame,
    tv: *mut Value,
    len: *mut usize,
) -> *mut u8 {
    unsafe {
        let mut array = GArray {
            len: 0,
            maxlen: 0,
            itemsize: 1,
            growsize: 80,
            data: ptr::null_mut(),
        };
        if KIND == 1 && matches!((*tv).kind, STRING | FUNC) {
            let s = (*tv).data.string;
            if !s.is_null() {
                append(e, &mut array, s, garray::string_len(s));
            }
        } else {
            let label = match KIND {
                0 => c"encode_tv2string() argument",
                1 => c":echo argument",
                _ => c"encode_tv2json() argument",
            };
            let result = encoding::encode(
                e,
                ptr::addr_of_mut!(array).cast(),
                tv,
                label.as_ptr().cast(),
                KIND,
            );
            if KIND == 2 {
                if result == 0 {
                    garray::clear(&mut array);
                }
            } else {
                debug_assert_eq!(result, 1);
            }
        }
        if KIND != 1 {
            encoding::retired::did_echo_string_emsg_set(false);
        }
        if !len.is_null() {
            *len = array.len as usize;
        }
        append(e, &mut array, c"".as_ptr().cast(), 1);
        array.data
    }
}
parser!(encode_tv2string, (e, tv:*mut Value, len:*mut usize)->*mut u8, {
    unsafe { encode_result::<0>(e, tv, len) }
});
parser!(encode_tv2echo, (e, tv:*mut Value, len:*mut usize)->*mut u8, {
    unsafe { encode_result::<1>(e, tv, len) }
});
parser!(encode_tv2json, (e, tv:*mut Value, len:*mut usize)->*mut u8, {
    unsafe { encode_result::<2>(e, tv, len) }
});
parser!(encode_check_json_key, (e, tv:*const Value)->bool, {
    unsafe {
        if (*tv).kind == STRING {
            return true;
        }
        if (*tv).kind != DICT {
            return false;
        }
        let dict = (*tv).data.dict;
        if (*dict).table.used != 2 {
            return false;
        }
        let tag = dict_find(dict, c"_TYPE".as_ptr().cast(), 5);
        if tag.is_null()
            || (*tag).value.kind != LIST
            || (*tag).value.data.list.cast_const() != encoding::retired::reovim_codec_msgpack_string()
        {
            return false;
        }
        let value = dict_find(dict, c"_VAL".as_ptr().cast(), 4);
        if value.is_null() || (*value).value.kind != LIST {
            return false;
        }
        let mut item = first((*value).value.data.list);
        while !item.is_null() {
            if (*item).value.kind != STRING {
                return false;
            }
            item = (*item).next;
        }
        true
    }
});
#[inline]
fn format_json_unicode_escape(c: i32) -> [u8; 6] {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    [
        b'\\',
        b'u',
        HEX[((c >> 12) & 15) as usize],
        HEX[((c >> 8) & 15) as usize],
        HEX[((c >> 4) & 15) as usize],
        HEX[(c & 15) as usize],
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct JsonStringError {
    kind: i32,
    offset: usize,
}

/// Pure Safe Rust JSON string encoder (`convert_to_json_string`), validating UTF-8
/// and surrogate bounds and escaping control/unprintable characters into a quoted `Vec<u8>`.
fn encode_json_string_bytes(
    source: &[u8],
    decode_bounded: impl Fn(&[u8]) -> Option<(usize, i32)>,
    is_printable: impl Fn(i32) -> bool,
    charlen: impl Fn(i32) -> usize,
) -> Result<Vec<u8>, JsonStringError> {
    let len = source.len();
    let decode_at = |i: usize| {
        let byte = source[i];
        if byte < 0x80 {
            (1, i32::from(byte))
        } else {
            decode_bounded(&source[i..]).unwrap_or((1, i32::from(byte)))
        }
    };
    let mut size = 0usize;
    let mut i = 0usize;
    while i < len {
        let (width, c) = decode_at(i);
        // An overlong NUL advances one byte, as in C.
        let shift = if c == 0 { 1 } else { width };
        let start = i;
        i += shift;
        match c {
            8 | 9 | 10 | 12 | 13 | 34 | 92 => size += 2,
            _ => {
                if c > 127 && shift == 1 {
                    return Err(JsonStringError {
                        kind: 0,
                        offset: start,
                    });
                }
                if (0xd800..=0xdfff).contains(&c) {
                    return Err(JsonStringError {
                        kind: 1,
                        offset: start,
                    });
                }
                size += if c >= 32 && is_printable(c) {
                    shift
                } else {
                    6 * (1 + usize::from(c >= 0x10000))
                };
            }
        }
    }
    let mut out = Vec::with_capacity(size + 2);
    out.push(b'"');
    i = 0;
    let mut span_start = 0usize;
    while i < len {
        let (_, c) = decode_at(i);
        // Output copies source spans. As in C, it advances by the length of
        // the decoded character, which is shorter than an overlong sequence.
        let shift = if c < 0x80 { 1 } else { charlen(c) };
        match c {
            8 | 9 | 10 | 12 | 13 | 34 | 92 => {
                out.extend_from_slice(&source[span_start..i]);
                span_start = i + shift;
                out.push(b'\\');
                out.push(match c {
                    8 => b'b',
                    9 => b't',
                    10 => b'n',
                    12 => b'f',
                    13 => b'r',
                    34 => b'"',
                    _ => b'\\',
                });
            }
            _ => {
                if c < 32 || !is_printable(c) {
                    out.extend_from_slice(&source[span_start..i]);
                    span_start = i + shift;
                    if c < 0x10000 {
                        out.extend_from_slice(&format_json_unicode_escape(c));
                    } else {
                        let tmp = c - 0x10000;
                        out.extend_from_slice(&format_json_unicode_escape(
                            0xd800 + ((tmp >> 10) & 1023),
                        ));
                        out.extend_from_slice(&format_json_unicode_escape(0xdfff + (tmp & 1023)));
                    }
                }
            }
        }
        i += shift;
    }
    if span_start < len {
        out.extend_from_slice(&source[span_start..len]);
    }
    if i > len && span_start <= len {
        // C copies the terminating NUL with a trail byte left over at the end.
        out.push(0);
    }
    out.push(b'"');
    Ok(out)
}

parser!(convert_to_json_string, (e, array:*mut GArray, source:*const u8, len:usize)->i32, {
    // SAFETY: `array` is a live `GArray`; `source` is NULL or valid for `len` bytes.
    unsafe {
        if source.is_null() {
            append(e, array, c"\"\"".as_ptr().cast(), 2);
            return 1;
        }
        let slice = core::slice::from_raw_parts(source, len);
        match encode_json_string_bytes(
            slice,
            |rest| crate::render::decode_bounded(rest.as_ptr(), rest.len()),
            crate::unicode::reovim_utf_printable,
            |c| crate::text_unicode::reovim_text_charlen(c) as usize,
        ) {
            Ok(encoded) => {
                append(e, array, encoded.as_ptr(), encoded.len());
                1
            }
            Err(err) => {
                encoding::retired::reovim_codec_json_error(
                    err.kind,
                    (len - err.offset) as i32,
                    source.add(err.offset),
                );
                0
            }
        }
    }
});
parser!(conv_error, (e, message:*const u8, stack:*const c_void, object:*const u8)->i32, {
    unsafe {
        let mut size = 0usize;
        let entries = encoding::retired::reovim_codec_stack(stack, &mut size);
        let mut array = GArray {
            len: 0,
            maxlen: 0,
            itemsize: 1,
            growsize: 80,
            data: ptr::null_mut(),
        };
        for i in 0..size {
            if i != 0 {
                append(e, &mut array, c", ".as_ptr().cast(), 2);
            }
            let v = ptr::read(entries.add(i));
            let path = match v.kind {
                0 => {
                    let dict = v.data.dict;
                    let slot = if dict.slot.is_null() {
                        (*dict.dict).table.array
                    } else {
                        dict.slot.sub(1)
                    };
                    let mut tv = Value {
                        kind: STRING,
                        lock: 0,
                        data: Payload {
                            string: (*slot).key.cast_mut(),
                        },
                    };
                    let key = encode_tv2string(e, &mut tv, ptr::null_mut());
                    let path = encoding::retired::reovim_codec_path(0, 0, key);
                    crate::allocation::xfree(key.cast());
                    path
                }
                1 | 2 => {
                    let list = v.data.list;
                    let idx = if list.item == first(list.list) {
                        0
                    } else if list.item.is_null() {
                        list_len(list.list) - 1
                    } else {
                        list_idx(list.list, (*list.item).prev)
                    };
                    let item = if list.item.is_null() {
                        (*list.list).last
                    } else {
                        (*list.item).prev
                    };
                    if v.kind == 1
                        || item.is_null()
                        || ((*item).value.kind != LIST && list_len((*item).value.data.list) <= 0)
                    {
                        encoding::retired::reovim_codec_path(1, idx, ptr::null())
                    } else {
                        let first = first((*item).value.data.list);
                        debug_assert!(!first.is_null());
                        let mut tv = ptr::read(ptr::addr_of!((*first).value));
                        let key = encode_tv2echo(e, &mut tv, ptr::null_mut());
                        let path = encoding::retired::reovim_codec_path(2, idx, key);
                        crate::allocation::xfree(key.cast());
                        path
                    }
                }
                3 => match v.data.partial.stage {
                    0 => std::process::abort(),
                    1 => crate::value::typval_retired::reovim_value_translate(c"partial".as_ptr().cast()),
                    _ => crate::value::typval_retired::reovim_value_translate(c"partial self dictionary".as_ptr().cast()),
                },
                4 => {
                    let args = v.data.arguments;
                    let index = args.argument.offset_from(args.argv) as i32 - 1;
                    encoding::retired::reovim_codec_path(3, index, ptr::null())
                }
                _ => ptr::null(),
            };
            if !path.is_null() {
                append(e, &mut array, path, garray::string_len(path));
            }
        }
        append(e, &mut array, c"".as_ptr().cast(), 1);
        let fmt = crate::value::typval_retired::reovim_value_translate(message);
        let arg1 = crate::value::typval_retired::reovim_value_translate(object);
        let arg2 = if size == 0 {
            crate::value::typval_retired::reovim_value_translate(c"itself".as_ptr().cast())
        } else {
            array.data
        };
        crate::message::semsg_fmt(
            fmt,
            &[
                crate::message::FormatArg::Str(arg1),
                crate::message::FormatArg::Str(arg2),
            ],
        );
        garray::clear(&mut array);
        0
    }
});
pub use crate::value::abi_types::ScriptContext;
parser!(eval_to_string_safe, (e, source:*mut u8, sandbox:bool, simple:bool)->*mut u8, {
    unsafe {
        let mut saved = core::mem::MaybeUninit::<SavedCall>::uninit();
        userfunc::reovim_user_save_funccal(saved.as_mut_ptr().cast());
        if sandbox {
            *eval_host::sandbox().cast_mut() += 1;
        }
        *eval_host::textlock() += 1;
        let result = eval_to_string_eap(e, source, false, ptr::null_mut(), simple);
        if sandbox {
            *eval_host::sandbox().cast_mut() -= 1;
        }
        *eval_host::textlock() -= 1;
        userfunc::reovim_user_restore_funccal();
        result
    }
});
/// Option indexes of 'foldexpr' / 'foldtext' (upstream passes `kOptFoldexpr` / `kOptFoldtext`).
use crate::options::ids::{K_OPT_FOLDEXPR, K_OPT_FOLDTEXT};
parser!(eval_foldexpr, (e, window:*const c_void, prefix:*mut i32)->i32, {
    unsafe {
        let script_context = super::retired::hosts::current_sctx.get().cast::<ScriptContext>();
        let saved = ptr::read(script_context);
        let sandbox = crate::options::reovim_was_set_insecurely(window.cast_mut(), K_OPT_FOLDEXPR, 2) != 0;
        let source = whitespace(super::retired::hosts::reovim_parser_window_expression(window, false));
        ptr::write(script_context, super::retired::hosts::reovim_parser_window_context(window));
        reovim_base::editor_globals::add_emsg_off(1);
        if sandbox {
            *eval_host::sandbox().cast_mut() += 1;
        }
        *eval_host::textlock() += 1;
        *prefix = 0;
        let mut tv = core::mem::MaybeUninit::<Value>::uninit();
        let result;
        if eval0_simple_funccal(
            e,
            source,
            tv.as_mut_ptr(),
            ptr::null_mut(),
            eval_host::evaluate_context()) == 0
        {
            result = 0;
        } else {
            let value = tv.as_ptr();
            result = match (*value).kind {
                NUMBER => (*value).data.number,
                STRING if !(*value).data.string.is_null() => {
                    let bytes = core::ffi::CStr::from_ptr((*value).data.string.cast()).to_bytes();
                    let (parsed_prefix, level) = parse_foldexpr_string_bytes(bytes);
                    if let Some(ch) = parsed_prefix {
                        *prefix = i32::from(ch);
                    }
                    level
                }
                _ => 0,
            };
            clear_value(tv.as_mut_ptr());
        }
        reovim_base::editor_globals::add_emsg_off(-1);
        if sandbox {
            *eval_host::sandbox().cast_mut() -= 1;
        }
        *eval_host::textlock() -= 1;
        clear_evalarg(e, eval_host::evaluate_context(), ptr::null_mut());
        ptr::write(script_context, saved);
        result as i32
    }
});
parser!(eval_foldtext, (e, window:*const c_void, output:*mut c_void)->(), {
    unsafe {
        let sandbox = crate::options::reovim_was_set_insecurely(window.cast_mut(), K_OPT_FOLDTEXT, 2) != 0;
        let source = super::retired::hosts::reovim_parser_window_expression(window, true);
        let mut saved = core::mem::MaybeUninit::<SavedCall>::uninit();
        userfunc::reovim_user_save_funccal(saved.as_mut_ptr().cast());
        if sandbox {
            *eval_host::sandbox().cast_mut() += 1;
        }
        *eval_host::textlock() += 1;
        let mut tv = core::mem::MaybeUninit::<Value>::uninit();
        if eval0_simple_funccal(
            e,
            source,
            tv.as_mut_ptr(),
            ptr::null_mut(),
            eval_host::evaluate_context()) == 0
        {
            super::retired::hosts::reovim_parser_empty_object(output);
        } else {
            if (*tv.as_ptr()).kind == LIST {
                crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_parser_list_object(
                    tv.as_mut_ptr().cast(),
                    output);
            } else {
                let mut buf = [0u8; 65];
                crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_parser_string_object(
                    string_value(e, tv.as_ptr(), &mut buf).cast(),
                    output);
            }
            clear_value(tv.as_mut_ptr());
        }
        clear_evalarg(e, eval_host::evaluate_context(), ptr::null_mut());
        if sandbox {
            *eval_host::sandbox().cast_mut() -= 1;
        }
        *eval_host::textlock() -= 1;
        userfunc::reovim_user_restore_funccal();
    }
});
/// Pure Safe Rust parser for `foldexpr` string results (`[prefix]<signed-int>`).
pub fn parse_foldexpr_string_bytes(bytes: &[u8]) -> (Option<u8>, i64) {
    match bytes.first().copied() {
        Some(ch) if !ch.is_ascii_digit() && ch != b'-' => {
            (Some(ch), super::features::parse_c_atol_bytes(&bytes[1..]))
        }
        _ => (None, super::features::parse_c_atol_bytes(bytes)),
    }
}

parser!(do_string_sub, (e, source:*mut u8, length:usize, pattern:*mut u8, replacement:*mut u8, expression:*mut Value, flags:*const u8, result_len:*mut usize)->*mut u8, {
    unsafe {
        let saved = *eval_host::cpoptions();
        *eval_host::cpoptions() = eval_host::empty_option();
        let mut array = GArray {
            len: 0,
            maxlen: 0,
            itemsize: 1,
            growsize: 200,
            data: ptr::null_mut(),
        };
        let mut reg: RegMatch = core::mem::zeroed();
        reg.ignorecase = *eval_host::ignorecase() != 0;
        reg.program = crate::regex::reovim_vim_regcomp(pattern, 3).cast();
        if !reg.program.is_null() {
            let mut tail = source;
            let end = source.add(length);
            let all = *flags == b'g';
            let mut zero = ptr::null_mut();
            while crate::regex::boundaries::reovim_regex_exec_newlines(
                ptr::addr_of_mut!(reg).cast(),
                source,
                tail.offset_from(source) as i32,
            ) {
                if reg.start[0] == reg.end[0] {
                    if zero == reg.start[0] {
                        let n = cluster(&e.expression, tail);
                        ptr::copy(tail, array.data.add(array.len as usize), n);
                        array.len += n as i32;
                        tail = tail.add(n);
                        continue;
                    }
                    zero = reg.start[0];
                }
                let sublen =
                    crate::regex::reovim_vim_regsub(ptr::addr_of_mut!(reg).cast(), replacement, expression, tail, 0, 2);
                if sublen <= 0 {
                    garray::clear(&mut array);
                    break;
                }
                let space =
                    end.offset_from(tail) + sublen as isize - reg.end[0].offset_from(reg.start[0]);
                garray::grow(&mut array, space as i32);
                let prefix = reg.start[0].offset_from(tail) as i32;
                ptr::copy(tail, array.data.add(array.len as usize), prefix as usize);
                crate::regex::reovim_vim_regsub(
                    ptr::addr_of_mut!(reg).cast(),
                    replacement,
                    expression,
                    array.data.add((array.len + prefix) as usize),
                    sublen,
                    3);
                array.len += prefix + sublen - 1;
                tail = reg.end[0];
                if *tail == 0 || !all {
                    break;
                }
            }
            if !array.data.is_null() {
                ptr::copy(
                    tail,
                    array.data.add(array.len as usize),
                    garray::string_len(tail) + 1);
                array.len += end.offset_from(tail) as i32;
            }
            crate::regex::boundaries::reovim_regex_free_program(reg.program.cast());
        }
        let (copy, len) = if array.data.is_null() {
            (source, length)
        } else {
            (array.data, array.len as usize)
        };
        // xstrnsave pads after the first embedded NUL; the caller can still request the logical length.
        let out = crate::allocation::xmalloc(len + 1).cast::<u8>();
        let prefix = garray::string_len(copy).min(len);
        ptr::copy_nonoverlapping(copy, out, prefix);
        ptr::write_bytes(out.add(prefix), 0, len + 1 - prefix);
        garray::clear(&mut array);
        if *eval_host::cpoptions() == eval_host::empty_option() {
            *eval_host::cpoptions() = saved;
        } else {
            if **eval_host::cpoptions() == 0 {
                let opt_val: crate::options::OptionValue = core::mem::transmute(OptionValue {
                    kind: 2,
                    data: OptionData {
                        string: NativeString {
                            data: saved,
                            len: garray::string_len(saved),
                        },
                    },
                });
                crate::options::reovim_set_option_value_give_err(
                    crate::options::lookup::reovim_find_option(c"cpoptions".as_ptr().cast()),
                    opt_val,
                    0);
            }
            crate::options::strings::reovim_free_string_option(saved);
        }
        if !result_len.is_null() {
            *result_len = len;
        }
        out
    }
});

macro_rules! parser_export {
    ($name:ident, $export:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// C-owned storage and arguments obey the original function's contract.
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "C-unwind" fn $export($($arg:$ty),*) -> $ret {
            // SAFETY: tables are immutable; callbacks retain no Rust references to mutable C state.
            unsafe {
                let frame=EvaluatorFrame { expression: ExpressionFrame { variables: [std::cell::Cell::new(ptr::null_mut()), std::cell::Cell::new(ptr::null_mut())] } };
                $name(&frame,$($arg),*)
            }
        }
    };
}
parser_export!(eval7, reovim_eval7, (arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg, want_string: bool) -> i32);
parser_export!(eval_func, reovim_eval_func, (arg: *mut *mut u8, context: *mut EvalArg, name: *mut u8, len: i32, ret: *mut Value, flags: i32, base: *mut Value) -> i32);
parser_export!(eval_lambda, reovim_eval_lambda, (arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg, verbose: bool) -> i32);
parser_export!(eval_lit_dict, reovim_eval_lit_dict, (arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg) -> i32);
parser_export!(eval_string, reovim_eval_string, (arg: *mut *mut u8, ret: *mut Value, evaluate: bool, interpolate: bool) -> i32);
parser_export!(find_option_var_end, reovim_find_option_var_end, (arg: *mut *const u8, index: *mut i32, flags: *mut i32) -> *const u8);
parser_export!(eval_option, reovim_eval_option, (arg: *mut *const u8, ret: *mut Value, evaluate: bool) -> i32);
parser_export!(eval_index, reovim_eval_index, (arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg, verbose: bool) -> i32);
parser_export!(eval_index_inner, reovim_eval_index_inner, (ret: *mut Value, range: bool, first: *mut Value, second: *mut Value, exclusive: bool, key: *const u8, keylen: isize, verbose: bool) -> i32);
parser_export!(handle_subscript, reovim_handle_subscript, (arg: *mut *const u8, ret: *mut Value, context: *mut EvalArg, verbose: bool) -> i32);
parser_export!(set_selfdict, reovim_set_selfdict, (ret: *mut Value, dict: *mut Dict) -> ());
parser_export!(var_item_copy, reovim_var_item_copy, (conversion: *const c_void, source: *const Value, target: *mut Value, deep: bool, copy_id: i32) -> i32);
parser_export!(skip_luafunc_name, reovim_skip_luafunc_name, (source: *const u8) -> *const u8);
parser_export!(check_luafunc_name, reovim_check_luafunc_name, (source: *const u8, paren: bool) -> i32);
parser_export!(var_flavour, reovim_var_flavour, (source: *const u8) -> i32);
parser_export!(get_v_event, reovim_get_v_event, (saved: *mut SavedEvent) -> *mut Dict);
parser_export!(restore_v_event, reovim_restore_v_event, (event: *mut Dict, saved: *mut SavedEvent) -> ());
parser_export!(eval_expr_ext, reovim_eval_expr_ext, (source: *mut u8, command: *mut c_void, simple: bool) -> *mut Value);
parser_export!(call_func_retstr, reovim_call_func_retstr, (name: *const u8, argc: i32, args: *mut Value) -> *mut c_void);
parser_export!(call_func_retlist, reovim_call_func_retlist, (name: *const u8, argc: i32, args: *mut Value) -> *mut c_void);
parser_export!(buf_byteidx_to_charidx, reovim_buf_byteidx_to_charidx, (buffer: *mut c_void, line: i32, byte: i32) -> i32);
parser_export!(buf_charidx_to_byteidx, reovim_buf_charidx_to_byteidx, (buffer: *mut c_void, line: i32, character: i32) -> i32);
parser_export!(typval_tostring, reovim_typval_tostring, (tv: *mut Value, quotes: bool) -> *mut u8);
parser_export!(var_set_global, reovim_var_set_global, (name: *const u8, value: Value) -> ());
parser_export!(eval_one_expr_in_str, reovim_eval_one_expr_in_str, (source: *mut u8, array: *mut GArray, evaluate: bool) -> *mut u8);
parser_export!(eval_all_expr_in_str, reovim_eval_all_expr_in_str, (source: *mut u8) -> *mut u8);
parser_export!(ex_let_env, reovim_ex_let_env, (source: *mut u8, tv: *const Value, constant: bool, endchars: *const u8, operation: *const u8) -> *mut u8);
parser_export!(ex_let_register, reovim_ex_let_register, (source: *mut u8, tv: *const Value, constant: bool, endchars: *const u8, operation: *const u8) -> *mut u8);
parser_export!(do_unlet_var, reovim_do_unlet_var, (value: *mut LValue, name_end: *mut u8, command: *mut c_void, _deep: i32) -> i32);
parser_export!(do_unlet, reovim_do_unlet, (name: *const u8, len: usize, force: bool) -> i32);
parser_export!(set_reg_var, reovim_set_reg_var, (register: i32) -> ());
parser_export!(v_exception, reovim_v_exception, (old: *mut u8) -> *mut u8);
parser_export!(v_throwpoint, reovim_v_throwpoint, (old: *mut u8) -> *mut u8);
parser_export!(set_vcount, reovim_set_vcount, (count: i64, count1: i64, previous: bool) -> ());
parser_export!(var_exists, reovim_var_exists, (source: *const u8) -> bool);
parser_export!(var_redir_start, reovim_var_redir_start, (name: *mut u8, append_value: bool) -> i32);
parser_export!(var_redir_str, reovim_var_redir_str, (source: *const u8, length: i32) -> ());
parser_export!(var_redir_stop, reovim_var_redir_stop, () -> ());
parser_export!(cat_prefix_varname, reovim_cat_prefix_varname, (prefix: i32, name: *const u8) -> *mut u8);
parser_export!(builtin_function, reovim_builtin_function, (name: *const u8, length: i32) -> bool);
parser_export!(eval_fname_script, reovim_eval_fname_script, (name: *const u8) -> i32);
parser_export!(fname_trans_sid, reovim_fname_trans_sid, (name: *const u8, buffer: *mut u8, owned: *mut *mut u8, error: *mut i32) -> *mut u8);
parser_export!(get_func_arity, reovim_get_func_arity, (name: *const u8, required: *mut i32, optional: *mut i32, varargs: *mut bool) -> i32);
parser_export!(deref_func_name, reovim_deref_func_name, (name: *const u8, length: *mut i32, partial: *mut *mut Partial, no_autoload: bool, found: *mut bool) -> *mut u8);
parser_export!(func_call, reovim_func_call, (name: *mut u8, args: *const Value, partial: *mut Partial, dict: *mut Dict, ret: *mut Value) -> i32);
parser_export!(get_func_arguments, reovim_get_func_arguments, (arg: *mut *mut u8, context: *mut EvalArg, partial_argc: i32, argv: *mut Value, argc: *mut i32) -> i32);
parser_export!(get_func_tv, reovim_get_func_tv, (name: *const u8, length: i32, ret: *mut Value, arg: *mut *mut u8, context: *mut EvalArg, call: *mut FuncExec) -> i32);
parser_export!(encode_list_write, reovim_encode_list_write, (data:*mut c_void, source:*const u8, len:usize) -> ());
parser_export!(encode_init_lrstate, reovim_encode_init_lrstate, (list:*const List) -> ListReader);
parser_export!(encode_read_from_list, reovim_encode_read_from_list, (state:*mut ListReader, output:*mut u8, capacity:usize, read:*mut usize) -> i32);
parser_export!(encode_vim_list_to_buf, reovim_encode_vim_list_to_buf, (list:*const List, len_out:*mut usize, buffer:*mut *mut u8) -> bool);
parser_export!(encode_tv2string, reovim_encode_tv2string, (tv:*mut Value, len:*mut usize) -> *mut u8);
parser_export!(encode_tv2echo, reovim_encode_tv2echo, (tv:*mut Value, len:*mut usize) -> *mut u8);
parser_export!(encode_tv2json, reovim_encode_tv2json, (tv:*mut Value, len:*mut usize) -> *mut u8);
parser_export!(encode_check_json_key, reovim_encode_check_json_key, (tv:*const Value) -> bool);
parser_export!(convert_to_json_string, reovim_convert_to_json_string, (array:*mut GArray, source:*const u8, len:usize) -> i32);
parser_export!(conv_error, reovim_conv_error, (message:*const u8, stack:*const c_void, object:*const u8) -> i32);
parser_export!(eval_to_string_safe, reovim_eval_to_string_safe, (source:*mut u8, sandbox:bool, simple:bool) -> *mut u8);
parser_export!(eval_foldexpr, reovim_eval_foldexpr, (window:*const c_void, prefix:*mut i32) -> i32);
parser_export!(eval_foldtext, reovim_eval_foldtext, (window:*const c_void, output:*mut c_void) -> ());
parser_export!(do_string_sub, reovim_do_string_sub, (source:*mut u8, length:usize, pattern:*mut u8, replacement:*mut u8, expression:*mut Value, flags:*const u8, result_len:*mut usize) -> *mut u8);

parser!(f_string,(e,args:*mut Value,ret:*mut Value)->(),{
    unsafe {(*ret).kind=STRING;(*ret).data.string=encode_tv2string(e,args,ptr::null_mut());}
});
parser_export!(f_string,reovim_f_string,(args:*mut Value,ret:*mut Value)->());

parser!(eval_method,(e,arg:*mut *mut u8,ret:*mut Value,context:*mut EvalArg,verbose:bool)->i32,{
 unsafe{
  let evaluate=is_evaluating(context.as_ref());*arg=(*arg).add(2);let mut base=*ret;(*ret).kind=UNKNOWN;
  let mut name=*arg;let mut lua=ptr::null_mut();let mut alias=ptr::null_mut();
  let bytes=std::ffi::CStr::from_ptr(name.cast()).to_bytes();
  let len=if bytes.starts_with(b"v:lua."){
   lua=name.add(6);*arg=crate::text::reovim_text_skipwhite(skip_luafunc_name(e,lua).cast_mut());(*arg).offset_from(lua) as i32
  }else{let n=get_name_len(e,arg.cast(),&mut alias,evaluate,true);if !alias.is_null(){name=alias;}n};
  let mut len=len;let mut owned=ptr::null_mut();let mut result=1;
  if len<=0{if verbose{if lua.is_null(){(crate::value::typval_retired::reovim_value_message)(c"E260: Missing name after ->".as_ptr().cast());}else{(crate::value::typval_retired::reovim_value_string_error)(eval_host::invexpr(),name);}}result=0;}
  else{
   *arg=crate::text::reovim_text_skipwhite(*arg);let mut paren=*arg;while *paren!=0 && *paren!=b'('{paren=paren.add(1);}
   if **arg!=b'(' && lua.is_null() && alias.is_null() && *paren==b'('{
    *arg=name;*paren=0;let mut reference=Value{kind:UNKNOWN,lock:0,data:Payload{number:0}};
    if eval7(e,arg,&mut reference,context,false)==0{*arg=name.add(len as usize);result=0;}
    else if *crate::text::reovim_text_skipwhite(*arg)!=0{if verbose{(crate::value::typval_retired::reovim_value_string_error)(eval_host::trailing_arg(),*arg);}result=0;}
    else if reference.kind==FUNC && !reference.data.string.is_null(){name=reference.data.string;reference.data.string=ptr::null_mut();owned=name;len=garray::string_len(name) as i32;}
    else if reference.kind==PARTIAL && !reference.data.pointer.is_null(){
     let partial=reference.data.pointer.cast::<Partial>();
     if (*partial).argc>0 || !(*partial).dict.is_null(){if verbose{(crate::value::typval_retired::reovim_value_message)(c"E1265: Cannot use a partial here".as_ptr().cast());}result=0;}
     else{let source=crate::value::expression::evaluator::retired::hosts::expression_partial_name(partial.cast());name=duplicate(source,garray::string_len(source));owned=name;if name.is_null(){result=0;name= *arg;}else{len=garray::string_len(name) as i32;}}
    }else{if verbose{(crate::value::typval_retired::reovim_value_string_error)(c"E1085: Not a callable type: %s".as_ptr().cast(),name);}result=0;}
    clear_value(&mut reference);*paren=b'(';
   }
   if result==1{
    if **arg!=b'('{if verbose{(crate::value::typval_retired::reovim_value_string_error)(c"E107: Missing parentheses: %s".as_ptr().cast(),name);}result=0;}
    else if matches!(*(*arg).sub(1),b' '|b'\t'){if verbose{(crate::value::typval_retired::reovim_value_message)(c"E274: No white space allowed before parenthesis".as_ptr().cast());}result=0;}
    else if !lua.is_null(){if evaluate{
        let partial=super::vars::reovim_vars_get_partial(101_i32);(*ret).kind=PARTIAL;(*ret).data.pointer=partial.cast();(*partial).refs+=1;}result=call_func_rettv(e,arg,context,ret,evaluate,ptr::null_mut(),&mut base,lua);}
    else{result=eval_func(e,arg,context,name,len,ret,i32::from(evaluate),&mut base);}
   }
  }
  if evaluate{clear_value(&mut base);}crate::allocation::xfree(owned.cast());if !alias.is_null(){crate::allocation::xfree(alias.cast());}result
 }
});
parser_export!(eval_method,reovim_eval_method,(arg:*mut *mut u8,ret:*mut Value,context:*mut EvalArg,verbose:bool)->i32);

parser!(f_slice,(e,args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{if check_can_index(e,args,true,false)!=1{return;}value_copy(args,ret);let second=if (*args.add(2)).kind==UNKNOWN{ptr::null_mut()}else{args.add(2)};eval_index_inner(e,ret,true,args.add(1),second,true,ptr::null(),0,false);}
});
parser_export!(f_slice,reovim_f_slice,(args:*mut Value,ret:*mut Value)->());

/// # Safety
/// Native blob and input slice remain live for this append operation.
pub unsafe extern "C" fn reovim_encode_blob_write(
    data: *mut c_void,
    buffer: *const u8,
    length: usize,
) -> i32 {
    unsafe {
        crate::garray::reovim_ga_concat_len(
            ptr::addr_of_mut!((*data.cast::<Blob>()).array),
            buffer,
            length,
        );
        length as i32
    }
}

pub mod encoding;

pub(super) unsafe fn encode_messagepack(
    e: &EvaluatorFrame,
    packer: *mut PackerBuffer,
    value: *mut Value,
    label: *const u8,
) -> i32 {
    unsafe { encoding::encode(e, packer.cast(), value, label, 3) }
}

pub mod direct {
    pub use super::{
        reovim_get_v_event as get_v_event, reovim_restore_v_event as restore_v_event,
        reovim_set_reg_var as set_reg_var, reovim_var_flavour as var_flavour,
        reovim_var_set_global as var_set_global,
    };
}

#[cfg(test)]
mod fold_option_index_tests {
    #[test]
    fn fold_option_indexes_match_lookup_table() {
        assert_eq!(
            crate::options::lookup::find(b"foldexpr"),
            super::K_OPT_FOLDEXPR
        );
        assert_eq!(
            crate::options::lookup::find(b"foldtext"),
            super::K_OPT_FOLDTEXT
        );
    }

    #[test]
    fn classify_variable_bytes_matches_vim_flavour_rules() {
        assert_eq!(super::classify_variable_bytes(b""), 1);
        assert_eq!(super::classify_variable_bytes(b"foo"), 1);
        assert_eq!(super::classify_variable_bytes(b"Foo"), 2);
        assert_eq!(super::classify_variable_bytes(b"FOO_BAR"), 4);
        assert_eq!(super::classify_variable_bytes(b"FOO_bAR"), 2);
    }

    #[test]
    fn format_json_unicode_escape_matches_uppercase_hex() {
        assert_eq!(&super::format_json_unicode_escape(0x0000), b"\\u0000");
        assert_eq!(&super::format_json_unicode_escape(0x001f), b"\\u001F");
        assert_eq!(&super::format_json_unicode_escape(0x2028), b"\\u2028");
    }

    #[test]
    fn eval_fname_script_and_sid_prefix_match_vim_rules() {
        assert_eq!(super::eval_fname_script_bytes(b"s:foo"), 2);
        assert_eq!(super::eval_fname_script_bytes(b"<SID>foo"), 5);
        assert_eq!(super::eval_fname_script_bytes(b"<sid>foo"), 5);
        assert_eq!(super::eval_fname_script_bytes(b"<SNR>12_foo"), 5);
        assert_eq!(super::eval_fname_script_bytes(b"g:foo"), 0);
        assert_eq!(super::eval_fname_script_bytes(b"s"), 0);

        let (buf, used, err) = super::format_sid_prefix_bytes(b"s:foo", 42);
        assert_eq!(err, None);
        assert_eq!(&buf[..used], b"\x80\xfdR42_");

        let (buf, used, err) = super::format_sid_prefix_bytes(b"<SID>foo", 0);
        assert_eq!(err, Some(3));
        assert_eq!(&buf[..used], b"\x80\xfdR");

        let (buf, used, err) = super::format_sid_prefix_bytes(b"<SNR>7_foo", 0);
        assert_eq!(err, None);
        assert_eq!(&buf[..used], b"\x80\xfdR");
    }

    #[test]
    fn copy_vim_line_chunk_translates_newlines_to_nul_and_respects_capacity() {
        let mut dst = [0xffu8; 4];
        assert_eq!(super::copy_vim_line_chunk(b"a\nb\nc", &mut dst), 4);
        assert_eq!(&dst, b"a\0b\0");

        let mut larger = [0xffu8; 6];
        assert_eq!(super::copy_vim_line_chunk(b"xy", &mut larger), 2);
        assert_eq!(&larger[..2], b"xy");
    }

    #[test]
    fn byteidx_and_charidx_bytes_roundtrip_utf8_lines() {
        let utf8_step = |s: &[u8]| {
            core::str::from_utf8(s)
                .ok()
                .and_then(|t| t.chars().next())
                .map_or(1, char::len_utf8)
        };
        let line = "aé😀z".as_bytes();
        assert_eq!(super::byteidx_to_charidx_bytes(b"", 0, utf8_step), 0);
        assert_eq!(super::byteidx_to_charidx_bytes(line, 0, utf8_step), 0);
        assert_eq!(super::byteidx_to_charidx_bytes(line, 1, utf8_step), 1);
        assert_eq!(super::byteidx_to_charidx_bytes(line, 3, utf8_step), 2);
        assert_eq!(super::byteidx_to_charidx_bytes(line, 7, utf8_step), 3);
        assert_eq!(super::byteidx_to_charidx_bytes(line, 8, utf8_step), 4);
        assert_eq!(super::charidx_to_byteidx_bytes(line, 1, utf8_step), 0);
        assert_eq!(super::charidx_to_byteidx_bytes(line, 2, utf8_step), 1);
        assert_eq!(super::charidx_to_byteidx_bytes(line, 3, utf8_step), 3);
        assert_eq!(super::charidx_to_byteidx_bytes(line, 4, utf8_step), 7);
        assert_eq!(super::charidx_to_byteidx_bytes(line, 5, utf8_step), 8);
    }

    #[test]
    fn encode_json_string_bytes_escapes_controls_and_rejects_invalid_utf8() {
        let decode = |s: &[u8]| {
            core::str::from_utf8(s)
                .ok()
                .and_then(|t| t.chars().next())
                .map(|c| (c.len_utf8(), c as i32))
        };
        let printable = |c: i32| c >= 32;
        let charlen = |c: i32| char::from_u32(c as u32).map_or(1, char::len_utf8);
        assert_eq!(
            super::encode_json_string_bytes(b"a\"b\\c\n\t\x01", decode, printable, charlen),
            Ok(b"\"a\\\"b\\\\c\\n\\t\\u0001\"".to_vec())
        );
        assert_eq!(
            super::encode_json_string_bytes(&[b'a', 0xff], decode, printable, charlen),
            Err(super::JsonStringError { kind: 0, offset: 1 })
        );
    }
}
