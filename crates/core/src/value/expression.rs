//! Connected value builtins and expression traversal using borrowed C storage.
use super::*;
pub mod evaluator;
pub mod text;
use crate::grapheme::reovim_cluster_len;
pub type ExpressionHost = u8;
/// Rust-side expression host: the same global slots as the exported C table, typed directly.
#[allow(non_upper_case_globals)]
pub(crate) static reovim_expression_host: ExpressionHost = 0;
// Cache addresses only: callbacks may replace values, but the C variable slots
// remain at fixed addresses. Nested kernels share a frame; reentrant exports
// receive a fresh frame and never retain a Rust reference to mutable values.
struct ExpressionFrame<'a> {
    host: &'a ExpressionHost,
    variables: [std::cell::Cell<*mut Value>; 2],
}
impl std::ops::Deref for ExpressionFrame<'_> {
    type Target = ExpressionHost;
    fn deref(&self) -> &Self::Target {
        self.host
    }
}
impl ExpressionFrame<'_> {
    #[inline(always)]
    fn did_emsg(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::did_emsg).cast()
    }
    #[inline(always)]
    fn called_emsg(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::called_emsg).cast()
    }
    #[inline]
    unsafe fn variable(&self, which: usize) -> *mut Value {
        let slot = &self.variables[which];
        let mut value = slot.get();
        if value.is_null() {
            // SAFETY: the host returns a stable address for v:key or v:val.
            value = unsafe {
                crate::value::expression::evaluator::retired::hosts::reovim_expression_get_var(
                    which as i32,
                )
            };
            slot.set(value);
        }
        value
    }
}
macro_rules! expression {
    ($name:ident, $export:ident, ($host:ident: *const ExpressionHost $(, $arg:ident: $ty:ty)*) -> $ret:ty, $body:block) => {
        #[allow(clippy::too_many_arguments, unused_variables)]
        unsafe fn $name($host: &ExpressionFrame<'_>, $($arg: $ty),*) -> $ret $body
        /// # Safety
        /// host is immutable, non-NULL, and all arguments satisfy the existing C contract.
        pub unsafe extern "C" fn $export($host: *const ExpressionHost, $($arg: $ty),*) -> $ret {
            // SAFETY: host services are separate from mutable argument/container storage.
            unsafe {
                let frame = ExpressionFrame {
                    host: &*$host,
                    variables: [std::cell::Cell::new(ptr::null_mut()), std::cell::Cell::new(ptr::null_mut())],
                };
                $name(&frame, $($arg),*)
            }
        }
    };
    (entry $c_name:literal, $entry:ident, $name:ident, ($host:ident: *const ExpressionHost $(, $arg:ident: $ty:ty)*) -> $ret:ty, $body:block) => {
        #[allow(clippy::too_many_arguments, unused_variables)]
        unsafe fn $name($host: &ExpressionFrame<'_>, $($arg: $ty),*) -> $ret $body
        /// # Safety
        /// Retains Neovim's C expression entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: static host services are separate from mutable argument/container storage.
            unsafe {
                let frame = ExpressionFrame {
                    host: &reovim_expression_host,
                    variables: [std::cell::Cell::new(ptr::null_mut()), std::cell::Cell::new(ptr::null_mut())],
                };
                $name(&frame, $($arg),*)
            }
        }
    };
}
pub(crate) mod executor;
#[inline]
unsafe fn values(_e: &ExpressionHost) -> &ValueHost {
    // SAFETY: static C table is initialized and immutable throughout each call.
    &crate::value::typval_retired::reovim_value_host
}
#[inline]
unsafe fn argument<const MASK: u32, const BOOL_NUMBER: bool>(
    _e: &ExpressionHost,
    args: *const Value,
    idx: i32,
    message: *const u8,
) -> i32 {
    // SAFETY: idx identifies a live argument and only the active numeric union member is read.
    unsafe {
        let tv = args.add(idx as usize);
        let valid = (MASK & (1 << (*tv).kind)) != 0
            && (!BOOL_NUMBER || (*tv).kind != NUMBER || matches!((*tv).data.number, 0 | 1));
        if valid {
            1
        } else {
            crate::value::expression::evaluator::retired::hosts::reovim_expression_argument_error(
                message,
                idx + 1,
            );
            0
        }
    }
}
expression!(tv_check_for_blob_arg, reovim_tv_check_for_blob_arg, (e: *const ExpressionHost, args: *const Value, idx: i32) -> i32, {
    // SAFETY: arguments follow the original indexed C validation contract.
    unsafe { argument::<{ 1 << BLOB }, false>(e, args, idx, c"E1238: Blob required for argument %d".as_ptr().cast()) }
});
expression!(tv_check_for_bool_arg, reovim_tv_check_for_bool_arg, (e: *const ExpressionHost, args: *const Value, idx: i32) -> i32, {
    // SAFETY: arguments follow the original indexed C validation contract.
    unsafe { argument::<{ (1 << BOOL) | (1 << NUMBER) }, true>(e, args, idx, c"E1212: Bool required for argument %d".as_ptr().cast()) }
});
expression!(tv_check_for_dict_arg, reovim_tv_check_for_dict_arg, (e: *const ExpressionHost, args: *const Value, idx: i32) -> i32, {
    // SAFETY: arguments follow the original indexed C validation contract.
    unsafe { argument::<{ 1 << DICT }, false>(e, args, idx, c"E1206: Dictionary required for argument %d".as_ptr().cast()) }
});
expression!(tv_check_for_float_or_nr_arg, reovim_tv_check_for_float_or_nr_arg, (e: *const ExpressionHost, args: *const Value, idx: i32) -> i32, {
    // SAFETY: arguments follow the original indexed C validation contract.
    unsafe { argument::<{ (1 << FLOAT) | (1 << NUMBER) }, false>(e, args, idx, c"E1219: Float or Number required for argument %d".as_ptr().cast()) }
});
expression!(tv_check_for_list_arg, reovim_tv_check_for_list_arg, (e: *const ExpressionHost, args: *const Value, idx: i32) -> i32, {
    // SAFETY: arguments follow the original indexed C validation contract.
    unsafe { argument::<{ 1 << LIST }, false>(e, args, idx, c"E1211: List required for argument %d".as_ptr().cast()) }
});
expression!(tv_check_for_list_or_blob_arg, reovim_tv_check_for_list_or_blob_arg, (e: *const ExpressionHost, args: *const Value, idx: i32) -> i32, {
    // SAFETY: arguments follow the original indexed C validation contract.
    unsafe { argument::<{ (1 << LIST) | (1 << BLOB) }, false>(e, args, idx, c"E1226: List or Blob required for argument %d".as_ptr().cast()) }
});
expression!(tv_check_for_number_arg, reovim_tv_check_for_number_arg, (e: *const ExpressionHost, args: *const Value, idx: i32) -> i32, {
    // SAFETY: arguments follow the original indexed C validation contract.
    unsafe { argument::<{ 1 << NUMBER }, false>(e, args, idx, c"E1210: Number required for argument %d".as_ptr().cast()) }
});
expression!(tv_check_for_string_arg, reovim_tv_check_for_string_arg, (e: *const ExpressionHost, args: *const Value, idx: i32) -> i32, {
    // SAFETY: arguments follow the original indexed C validation contract.
    unsafe { argument::<{ 1 << STRING }, false>(e, args, idx, c"E1174: String required for argument %d".as_ptr().cast()) }
});
expression!(tv_check_for_string_or_func_arg, reovim_tv_check_for_string_or_func_arg, (e: *const ExpressionHost, args: *const Value, idx: i32) -> i32, {
    // SAFETY: arguments follow the original indexed C validation contract.
    unsafe { argument::<{ (1 << STRING) | (1 << FUNC) | (1 << PARTIAL) }, false>(e, args, idx, c"E1256: String or function required for argument %d".as_ptr().cast()) }
});
expression!(tv_check_for_string_or_list_arg, reovim_tv_check_for_string_or_list_arg, (e: *const ExpressionHost, args: *const Value, idx: i32) -> i32, {
    // SAFETY: arguments follow the original indexed C validation contract.
    unsafe { argument::<{ (1 << STRING) | (1 << LIST) }, false>(e, args, idx, c"E1222: String or List required for argument %d".as_ptr().cast()) }
});
expression!(tv_check_for_string_or_list_or_blob_arg, reovim_tv_check_for_string_or_list_or_blob_arg, (e: *const ExpressionHost, args: *const Value, idx: i32) -> i32, {
    // SAFETY: arguments follow the original indexed C validation contract.
    unsafe { argument::<{ (1 << STRING) | (1 << LIST) | (1 << BLOB) }, false>(e, args, idx, c"E1252: String, List or Blob required for argument %d".as_ptr().cast()) }
});
expression!(tv_check_for_string_or_number_arg, reovim_tv_check_for_string_or_number_arg, (e: *const ExpressionHost, args: *const Value, idx: i32) -> i32, {
    // SAFETY: arguments follow the original indexed C validation contract.
    unsafe { argument::<{ (1 << STRING) | (1 << NUMBER) }, false>(e, args, idx, c"E1220: String or Number required for argument %d".as_ptr().cast()) }
});
expression!(tv_check_for_opt_bool_arg, reovim_tv_check_for_opt_bool_arg, (e: *const ExpressionHost, args: *const Value, idx: i32) -> i32, {
    // SAFETY: optional argument slot is initialized, including the UNKNOWN terminator.
    unsafe { if (*args.add(idx as usize)).kind == UNKNOWN { 1 } else { tv_check_for_bool_arg(e, args, idx) } }
});
expression!(tv_check_for_nonempty_string_arg, reovim_tv_check_for_nonempty_string_arg, (e: *const ExpressionHost, args: *const Value, idx: i32) -> i32, {
    // SAFETY: type validation precedes union access and preserves the first diagnostic.
    unsafe {
        if tv_check_for_string_arg(e, args, idx) == 0 { return 0; }
        let tv = args.add(idx as usize);
        if (*tv).data.string.is_null() || *(*tv).data.string == 0 { crate::value::expression::evaluator::retired::hosts::reovim_expression_argument_error(c"E1175: Non-empty string required for argument %d".as_ptr().cast(), idx + 1); 0 } else { 1 }
    }
});
expression!(tv_check_for_nonnull_dict_arg, reovim_tv_check_for_nonnull_dict_arg, (e: *const ExpressionHost, args: *const Value, idx: i32) -> i32, {
    // SAFETY: type validation precedes union access and preserves the first diagnostic.
    unsafe {
        if tv_check_for_dict_arg(e, args, idx) == 0 { return 0; }
        let tv = args.add(idx as usize);
        if (*tv).data.dict.is_null() { crate::value::expression::evaluator::retired::hosts::reovim_expression_argument_error(c"E1297: Non-NULL Dictionary required for argument %d".as_ptr().cast(), idx + 1); 0 } else { 1 }
    }
});
expression!(tv_check_num, reovim_tv_check_num, (e: *const ExpressionHost, tv: *const Value) -> bool, {
    // SAFETY: only initialized type metadata and the borrowed diagnostic table are read.
    unsafe {
        if matches!((*tv).kind, NUMBER | BOOL | SPECIAL | STRING) { true }
        else { (crate::value::typval_retired::reovim_value_message)(*values(e).num_errors().add((*tv).kind as usize)); false }
    }
});
expression!(tv_check_str, reovim_tv_check_str, (e: *const ExpressionHost, tv: *const Value) -> bool, {
    // SAFETY: initialized type metadata indexes the original host diagnostic table.
    unsafe {
        if matches!((*tv).kind, NUMBER | BOOL | SPECIAL | STRING | FLOAT) { true }
        else { (crate::value::typval_retired::reovim_value_message)(*values(e).str_errors().add((*tv).kind as usize)); false }
    }
});
expression!(tv_check_str_or_nr, reovim_tv_check_str_or_nr, (e: *const ExpressionHost, tv: *const Value) -> bool, {
    // SAFETY: branch-specific original messages are translated by the existing C service.
    unsafe {
        let message = match (*tv).kind {
            NUMBER | STRING => return true,
            FLOAT => c"E805: Expected a Number or a String, Float found",
            FUNC | PARTIAL => c"E703: Expected a Number or a String, Funcref found",
            LIST => c"E745: Expected a Number or a String, List found",
            DICT => c"E728: Expected a Number or a String, Dictionary found",
            BLOB => c"E974: Expected a Number or a String, Blob found",
            BOOL => c"E5299: Expected a Number or a String, Boolean found",
            SPECIAL => c"E5300: Expected a Number or a String",
            UNKNOWN => { (crate::value::typval_retired::reovim_value_string_error)(values(e).intern_error(), c"tv_check_str_or_nr(UNKNOWN)".as_ptr().cast()); return false; }
            _ => unreachable!(),
        };
        (crate::value::typval_retired::reovim_value_message)(message.as_ptr().cast()); false
    }
});
expression!(value_check_lock, reovim_value_check_lock, (e: *const ExpressionHost, lock: i32, name: *const u8, name_len: usize) -> bool, {
    // SAFETY: translate/length services are called only on the original error path.
    unsafe {
        if lock == 0 { return false; }
        assert!(matches!(lock, 1 | 2));
        if name.is_null() {
            (crate::value::typval_retired::reovim_value_message)(if lock == 1 { c"E741: Value is locked" } else { c"E742: Cannot change value" }.as_ptr().cast());
        } else {
            let mut name = name; let mut len = name_len;
            if len == crate::value::TV_TRANSLATE { name = crate::value::typval_retired::reovim_value_translate(name); len = garray::string_len(name); }
            else if len == crate::value::TV_CSTRING { len = garray::string_len(name); }
            crate::value::expression::evaluator::retired::hosts::reovim_expression_prefix_error(if lock == 1 { c"E741: Value is locked: %.*s" } else { c"E742: Cannot change value of %.*s" }.as_ptr().cast(), len as i32, name);
        }
        true
    }
});
expression!(tv_check_lock, reovim_tv_check_lock, (e: *const ExpressionHost, tv: *const Value, name: *const u8, len: usize) -> bool, {
    // SAFETY: active nullable container pointer is checked before its lock is read.
    unsafe {
        let lock = match (*tv).kind {
            BLOB if !(*tv).data.blob.is_null() => (*(*tv).data.blob).lock,
            LIST if !(*tv).data.list.is_null() => (*(*tv).data.list).lock,
            DICT if !(*tv).data.dict.is_null() => (*(*tv).data.dict).lock,
            _ => 0,
        };
        value_check_lock(e, (*tv).lock, name, len) || (lock != 0 && value_check_lock(e, lock, name, len))
    }
});
expression!(tv_get_lnum, reovim_tv_get_lnum, (e: *const ExpressionHost, tv: *const Value) -> i32, {
    // SAFETY: error counter is sampled around conversion before resolving a symbolic position.
    unsafe {
        let before = *e.did_emsg(); let mut line = value_number(values(e), tv, ptr::null_mut()) as i32;
        if line <= 0 && before == *e.did_emsg() && (*tv).kind != NUMBER {
            let resolved = crate::value::expression::evaluator::retired::hosts::reovim_expression_line_position(tv); if resolved != i64::MIN { line = resolved as i32; }
        }
        line
    }
});
expression!(tv_get_lnum_buf, reovim_tv_get_lnum_buf, (e: *const ExpressionHost, tv: *const Value, buf: *const c_void) -> i32, {
    // SAFETY: '$' requires a terminated two-byte string; opaque buffer metadata remains host-owned.
    unsafe {
        if (*tv).kind == STRING && !(*tv).data.string.is_null() && *(*tv).data.string == b'$' && *(*tv).data.string.add(1) == 0 && !buf.is_null() {
            crate::value::expression::evaluator::retired::hosts::reovim_expression_line_count(buf) as i32
        } else { value_number(values(e), tv, ptr::null_mut()) as i32 }
    }
});
expression!(eval_isdictc, reovim_eval_isdictc, (_e: *const ExpressionHost, c: i32) -> bool, {
    (b'a' as i32..=b'z' as i32).contains(&c) || (b'A' as i32..=b'Z' as i32).contains(&c) || (b'0' as i32..=b'9' as i32).contains(&c) || c == b'_' as i32
});
expression!(eval_isnamec, reovim_eval_isnamec, (e: *const ExpressionHost, c: i32) -> bool, {
    // SAFETY: character classification borrows no storage and has no side effects.
    unsafe { eval_isdictc(e, c) || c == b':' as i32 || c == b'#' as i32 }
});
expression!(eval_isnamec1, reovim_eval_isnamec1, (_e: *const ExpressionHost, c: i32) -> bool, {
    (b'a' as i32..=b'z' as i32).contains(&c) || (b'A' as i32..=b'Z' as i32).contains(&c) || c == b'_' as i32
});
expression!(num_divide, reovim_num_divide, (_e: *const ExpressionHost, a: i64, b: i64) -> i64, {
    if b == 0 { if a == 0 { i64::MIN } else if a < 0 { -i64::MAX } else { i64::MAX } }
    else if a == i64::MIN && b == -1 { i64::MAX } else { a / b }
});
expression!(num_modulus, reovim_num_modulus, (_e: *const ExpressionHost, a: i64, b: i64) -> i64, {
    if b == 0 { 0 } else { a.wrapping_rem(b) }
});
#[inline]
unsafe fn cluster(_e: &ExpressionHost, p: *const u8) -> usize {
    // SAFETY: terminated cluster with the original borrowed break rules and current option values.
    unsafe {
        // ASCII pairs are one cluster except CRLF. A NUL needs no next-byte read.
        if *p < 0x80 && (*p == 0 || (*p.add(1) < 0x80 && !(*p == b'\r' && *p.add(1) == b'\n'))) {
            return 1;
        }
        reovim_cluster_len(
            p,
            0,
            false,
            crate::value::expression::evaluator::retired::hosts::utf8proc_grapheme_break_stateful,
            *(&raw const crate::startup::globals_retired::p_arshape).cast::<i32>() != 0
                && *(&raw const crate::startup::globals_retired::p_tbidi).cast::<i32>() == 0,
        ) as usize
    }
}
expression!(char_idx2byte, reovim_char_idx2byte, (e: *const ExpressionHost, s: *const u8, len: usize, idx: i64) -> isize, {
    // SAFETY: terminated string and its known length; backward head lookup stays within the same allocation.
    unsafe {
        let mut n = idx; let mut byte = if n < 0 { len } else { 0 };
        if n >= 0 { while n > 0 && byte < len { byte += cluster(e, s.add(byte)); n -= 1; } }
        else {
            while n < 0 && byte > 0 { byte -= 1; byte -= crate::value::expression::evaluator::retired::hosts::utf_head_off(s, s.add(byte)) as usize; n += 1; }
            if n < 0 { return -1; }
        }
        byte as isize
    }
});
expression!(char_from_string, reovim_char_from_string, (e: *const ExpressionHost, s: *const u8, idx: i64) -> *mut u8, {
    // SAFETY: NULL remains NULL; duplicate only the selected live terminated cluster.
    unsafe {
        if s.is_null() { return ptr::null_mut(); }
        let len = garray::string_len(s); let mut n = idx;
        if idx < 0 {
            let mut chars = 0i32; let mut byte = 0;
            while byte < len { byte += cluster(e, s.add(byte)); chars = chars.wrapping_add(1); }
            n = i64::from(chars).wrapping_add(idx); if n < 0 { return ptr::null_mut(); }
        }
        let mut byte = 0;
        while n > 0 && byte < len { byte += cluster(e, s.add(byte)); n -= 1; }
        if byte >= len { ptr::null_mut() } else { duplicate(values(e), s.add(byte), cluster(e, s.add(byte))) }
    }
});
expression!(string_slice, reovim_string_slice, (e: *const ExpressionHost, s: *const u8, first: i64, last: i64, exclusive: bool) -> *mut u8, {
    // SAFETY: indices normalize before borrowing the live substring; allocations remain host-owned.
    unsafe {
        if s.is_null() { return ptr::null_mut(); }
        let len = garray::string_len(s);
        let start = char_idx2byte(e, s, len, first).max(0) as usize;
        let mut end = if (last == -1 && !exclusive) || last == i64::MAX { len as isize }
                      else { char_idx2byte(e, s, len, last) };
        if !((last == -1 && !exclusive) || last == i64::MAX) && !exclusive && end >= 0 && (end as usize) < len { end += cluster(e, s.add(end as usize)) as isize; }
        if start >= len || end <= start as isize { ptr::null_mut() } else { duplicate(values(e), s.add(start), end as usize - start) }
    }
});
expression!(get_env_len, reovim_get_env_len, (e: *const ExpressionHost, arg: *mut *const u8) -> i32, {
    // SAFETY: ID chartab is sampled once; pointer advances only when a name was found.
    unsafe {
        let table = crate::value::expression::evaluator::retired::hosts::reovim_chartab(); let start = *arg; let mut p = start;
        while *p != 0 && *table.add(*p as usize) & 0x20 != 0 { p = p.add(1); }
        let len = p.offset_from(start) as i32; if len != 0 { *arg = p; } len
    }
});
expression!(get_id_len, reovim_get_id_len, (e: *const ExpressionHost, arg: *mut *const u8) -> i32, {
    // SAFETY: namespace check and whitespace advance preserve C's byte and signed-char classifications.
    unsafe {
        let start = *arg; let mut p = start;
        while eval_isnamec(e, i32::from(*p as i8)) {
            if *p == b':' {
                let len = p.offset_from(start);
                if len > 1 || (len == 1 && !b"abglstvw".contains(&*start)) { break; }
            }
            p = p.add(1);
        }
        let len = p.offset_from(start) as i32;
        if len != 0 { while matches!(*p, b' ' | b'\t') { p = p.add(1); } *arg = p; }
        len
    }
});
expression!(get_literal_key, reovim_get_literal_key, (e: *const ExpressionHost, arg: *mut *mut u8, tv: *mut Value) -> i32, {
    // SAFETY: the literal key is copied before the input cursor advances.
    unsafe {
        let start = *arg; let mut p = start;
        if !eval_isdictc(e, i32::from(*p as i8)) && *p != b'-' { return 0; }
        while eval_isdictc(e, i32::from(*p as i8)) || *p == b'-' { p = p.add(1); }
        (*tv).kind = STRING; (*tv).data.string = duplicate(values(e), start, p.offset_from(start) as usize);
        while matches!(*p, b' ' | b'\t') { p = p.add(1); } *arg = p; 1
    }
});
expression!(to_name_end, reovim_to_name_end, (e: *const ExpressionHost, arg: *const u8, namespaces: bool) -> *const u8, {
    // SAFETY: original byte classifications admit only ASCII name bytes; MB_PTR_ADV is therefore one byte.
    unsafe {
        if !eval_isnamec1(e, i32::from(*arg as i8)) { return arg; }
        let mut p = arg.add(1);
        while *p != 0 && eval_isnamec(e, i32::from(*p as i8)) {
            if *p == b':' && (p != arg.add(1) || !namespaces || !b"bgstvw".contains(&*arg)) { break; }
            p = p.add(1);
        }
        p
    }
});
expression!(eval_addblob, reovim_eval_addblob, (e: *const ExpressionHost, a: *mut Value, b: *mut Value) -> (), {
    // SAFETY: allocate disjoint result before releasing the old first operand, including self-aliasing inputs.
    unsafe {
        let one = (*a).data.blob; let two = (*b).data.blob;
        let dest = blob_alloc(values(e)); let n1 = i64::from(blob_len(one)); let n2 = i64::from(blob_len(two));
        let n = n1 + n2;
        if (0..=i64::from(i32::MAX)).contains(&n) {
            garray::grow(values(e).array(), ptr::addr_of_mut!((*dest).array), n as i32);
            if n1 > 0 { ptr::copy_nonoverlapping((*one).array.data, (*dest).array.data, n1 as usize); }
            if n2 > 0 { ptr::copy_nonoverlapping((*two).array.data, (*dest).array.data.add(n1 as usize), n2 as usize); }
            (*dest).array.len = n as i32;
        }
        clear_value(values(e), a); blob_set_ret(a, dest);
    }
});
expression!(eval_addlist, reovim_eval_addlist, (e: *const ExpressionHost, a: *mut Value, b: *mut Value) -> i32, {
    // SAFETY: temporary is initialized by concatenation before replacing the first operand.
    unsafe {
        let mut temp = core::mem::MaybeUninit::<Value>::uninit();
        if list_concat(values(e), (*a).data.list, (*b).data.list, temp.as_mut_ptr()) == 0 {
            clear_value(values(e), a); clear_value(values(e), b); return 0;
        }
        clear_value(values(e), a); ptr::copy_nonoverlapping(temp.as_ptr(), a, 1); 1
    }
});
expression!(grow_string_tv, reovim_grow_string_tv, (e: *const ExpressionHost, a: *mut Value, s: *const u8) -> i32, {
    // SAFETY: retain the original realloc/memmove input contract and allocation ownership.
    unsafe {
        if (*a).kind != STRING || (*a).data.string.is_null() { return 0; }
        let n1 = garray::string_len((*a).data.string); let n2 = garray::string_len(s);
        let dest = crate::value::expression::evaluator::retired::hosts::xrealloc((*a).data.string.cast(), n1.wrapping_add(n2).wrapping_add(1)).cast::<u8>();
        ptr::copy(s, dest.add(n1), n2 + 1); (*a).data.string = dest; 1
    }
});
expression!(eval_concat_str, reovim_eval_concat_str, (e: *const ExpressionHost, a: *mut Value, b: *mut Value) -> i32, {
    // SAFETY: separate number buffers survive until the new string is allocated; cleanup follows C order.
    unsafe {
        let mut one = [0u8;65]; let mut two = [0u8;65];
        let s1 = value_string(values(e), a, one.as_mut_ptr()); let s1 = if s1.is_null() { values(e).empty() } else { s1 };
        let s2 = value_string(values(e), b, two.as_mut_ptr());
        if s2.is_null() { clear_value(values(e), a); clear_value(values(e), b); return 0; }
        if grow_string_tv(e, a, s2) == 1 { return 1; }
        let n1 = garray::string_len(s1); let n2 = garray::string_len(s2);
        let dest = crate::allocation::xmalloc(n1.wrapping_add(n2).wrapping_add(1)).cast::<u8>();
        ptr::copy_nonoverlapping(s1, dest, n1); ptr::copy_nonoverlapping(s2, dest.add(n1), n2 + 1);
        clear_value(values(e), a); (*a).kind = STRING; (*a).data.string = dest; 1
    }
});
expression!(string_to_list, reovim_string_to_list, (e: *const ExpressionHost, s: *const u8, len: usize, keep: bool) -> *mut List, {
    // SAFETY: caller supplies a nonempty readable range when keep is false, matching the existing C precondition.
    unsafe {
        let len = if !keep && *s.add(len-1) == b'\n' { len-1 } else { len };
        let list = list_alloc(values(e), -1); crate::value::expression::evaluator::retired::hosts::encode_list_write(list.cast(), s, len); list
    }
});
use crate::ffi::libc_ext::{atan2, fmod, pow, strstr, strtod};
expression!(string2float, reovim_string2float, (e: *const ExpressionHost, s: *const u8, output: *mut f64) -> usize, {
    // SAFETY: preserve the platform/locale comparison and strtod's exact consumed endpoint.
    unsafe {
        if crate::value::expression::evaluator::retired::hosts::strncasecmp(s,c"inf".as_ptr().cast(),3)==0 { *output=f64::INFINITY; return 3; }
        if crate::value::expression::evaluator::retired::hosts::strncasecmp(s,c"-inf".as_ptr().cast(),4)==0 { *output=f64::NEG_INFINITY; return 4; }
        if crate::value::expression::evaluator::retired::hosts::strncasecmp(s,c"nan".as_ptr().cast(),3)==0 { *output=f64::NAN; return 3; }
        let mut end=ptr::null_mut(); *output=strtod(s,&mut end); end.offset_from(s) as usize
    }
});
expression!(float_op_wrapper, reovim_float_op_wrapper, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value, op: unsafe extern "C" fn(f64) -> f64) -> (), {
    // SAFETY: caller supplies a live function pointer; failed conversion retains the C zero result.
    unsafe { let mut f = 0.0; (*ret).kind = FLOAT; (*ret).data.float = if crate::value::expression::evaluator::retired::hosts::tv_get_float_chk(args, &mut f) { op(f) } else { 0.0 }; }
});
expression!(f_abs, reovim_f_abs, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: only active union members are read; integer negation preserves native wrapping bits.
    unsafe {
        if (*args).kind == FLOAT { (*ret).kind = FLOAT; (*ret).data.float = (*args).data.float.abs(); }
        else { let mut error = false; let n = value_number(values(e), args, &mut error); (*ret).data.number = if error { -1 } else if n > 0 { n } else { n.wrapping_neg() }; }
    }
});
expression!(f_and, reovim_f_and, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: both conversions keep the original diagnostic order and NULL error behavior.
    unsafe { (*ret).data.number = value_number(values(e), args, ptr::null_mut()) & value_number(values(e), args.add(1), ptr::null_mut()); }
});
expression!(f_or, reovim_f_or, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: original sequential conversions precede the bitwise operation.
    unsafe { (*ret).data.number = value_number(values(e), args, ptr::null_mut()) | value_number(values(e), args.add(1), ptr::null_mut()); }
});
expression!(f_xor, reovim_f_xor, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: original sequential conversions precede the bitwise operation.
    unsafe { (*ret).data.number = value_number(values(e), args, ptr::null_mut()) ^ value_number(values(e), args.add(1), ptr::null_mut()); }
});
expression!(f_invert, reovim_f_invert, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: number conversion shares the existing borrowed host diagnostics.
    unsafe { (*ret).data.number = !value_number(values(e), args, ptr::null_mut()); }
});
expression!(f_atan2, reovim_f_atan2, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: preserve short-circuit argument conversion and the platform math library.
    unsafe { let(mut a,mut b)=(0.0,0.0); (*ret).kind=FLOAT; (*ret).data.float=if crate::value::expression::evaluator::retired::hosts::tv_get_float_chk(args,&mut a) && crate::value::expression::evaluator::retired::hosts::tv_get_float_chk(args.add(1),&mut b) { atan2(a,b) } else { 0.0 }; }
});
expression!(f_fmod, reovim_f_fmod, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: both arguments are checked before the original platform remainder operation.
    unsafe { let(mut a,mut b)=(0.0,0.0); (*ret).kind=FLOAT; (*ret).data.float=if crate::value::expression::evaluator::retired::hosts::tv_get_float_chk(args,&mut a) && crate::value::expression::evaluator::retired::hosts::tv_get_float_chk(args.add(1),&mut b) { fmod(a,b) } else { 0.0 }; }
});
expression!(f_pow, reovim_f_pow, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: both arguments are checked before the original platform exponent operation.
    unsafe { let(mut a,mut b)=(0.0,0.0); (*ret).kind=FLOAT; (*ret).data.float=if crate::value::expression::evaluator::retired::hosts::tv_get_float_chk(args,&mut a) && crate::value::expression::evaluator::retired::hosts::tv_get_float_chk(args.add(1),&mut b) { pow(a,b) } else { 0.0 }; }
});
expression!(f_float2nr, reovim_f_float2nr, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: original limit checks precede conversion; NaN has no defined C integer-cast result.
    unsafe {
        let mut f=0.0; if !crate::value::expression::evaluator::retired::hosts::tv_get_float_chk(args,&mut f) { return; }
        (*ret).data.number=if f <= -(i64::MAX as f64) + f64::EPSILON { -i64::MAX }
                          else if f >= i64::MAX as f64 - f64::EPSILON { i64::MAX } else { f as i64 };
    }
});
expression!(f_isinf, reovim_f_isinf, (_e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: leave the preinitialized result untouched when the argument is not infinite.
    unsafe { if (*args).kind == FLOAT && (*args).data.float.is_infinite() { (*ret).data.number=if (*args).data.float > 0.0 { 1 } else { -1 }; } }
});
expression!(f_isnan, reovim_f_isnan, (_e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: short-circuit tag check precedes the active float read.
    unsafe { (*ret).data.number=i64::from((*args).kind == FLOAT && (*args).data.float.is_nan()); }
});
expression!(f_empty, reovim_f_empty, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: active nullable containers use the same empty/null and partial rules as C.
    unsafe {
        let empty = match (*args).kind {
            STRING | FUNC => (*args).data.string.is_null() || *(*args).data.string == 0,
            PARTIAL => false, NUMBER => (*args).data.number == 0, FLOAT => (*args).data.float == 0.0,
            LIST => list_len((*args).data.list)==0,
            DICT => (*args).data.dict.is_null() || (*(*args).data.dict).table.used==0,
            BOOL => (*args).data.small != 1, SPECIAL => (*args).data.small == 0,
            BLOB => blob_len((*args).data.blob)==0,
            UNKNOWN => { crate::value::expression::evaluator::retired::hosts::internal_error(c"f_empty(UNKNOWN)".as_ptr().cast()); true },
            _ => unreachable!(),
        }; (*ret).data.number=i64::from(empty);
    }
});
expression!(f_len, reovim_f_len, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: scalar stringify uses a local number buffer; container metadata is only borrowed.
    unsafe {
        (*ret).data.number = match (*args).kind {
            NUMBER | STRING => { let mut buf=[0u8;65]; let s=value_string(values(e),args,buf.as_mut_ptr()); garray::string_len(if s.is_null() { values(e).empty() } else { s }) as i64 },
            LIST => i64::from(list_len((*args).data.list)),
            BLOB => i64::from(blob_len((*args).data.blob)),
            DICT => if (*args).data.dict.is_null() { 0 } else { (*(*args).data.dict).table.used as i64 },
            _ => { (crate::value::typval_retired::reovim_value_message)(c"E701: Invalid type for len()".as_ptr().cast()); return; },
        };
    }
});
expression!(f_type, reovim_f_type, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: values retain the pinned VAR_TYPE_* mapping, including BLOB's noncontiguous value.
    unsafe {
        (*ret).data.number=match (*args).kind { NUMBER=>0,STRING=>1,FUNC|PARTIAL=>2,LIST=>3,DICT=>4,FLOAT=>5,BOOL=>6,SPECIAL=>7,BLOB=>10,
            UNKNOWN=>{ crate::value::expression::evaluator::retired::hosts::internal_error(c"f_type(UNKNOWN)".as_ptr().cast()); -1 }, _=>unreachable!() };
    }
});
expression!(f_nr2char, reovim_f_nr2char, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: validation precedes legacy UTF byte encoding into a sufficiently large stack buffer.
    unsafe {
        if (*args.add(1)).kind != UNKNOWN && !tv_check_num(e,args.add(1)) { return; }
        let mut error=false; let n=value_number(values(e),args,&mut error); if error { return; }
        if n<0 { (crate::value::typval_retired::reovim_value_message)(c"E5070: Character number must not be less than zero".as_ptr().cast()); return; }
        if n>i64::from(i32::MAX) { crate::value::expression::evaluator::retired::hosts::reovim_expression_argument_error(c"E5071: Character number must not be greater than INT_MAX (%i)".as_ptr().cast(),i32::MAX); return; }
        let mut buf=[0u8;7]; let len=crate::unicode::reovim_utf_char2bytes(n as i32,buf.as_mut_ptr()) as usize;
        (*ret).kind=STRING; (*ret).data.string=duplicate(values(e),buf.as_ptr(),len);
    }
});
expression!(f_deepcopy, reovim_f_deepcopy, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: optional boolean validation occurs before copy-ID generation and recursive copying.
    unsafe {
        if tv_check_for_opt_bool_arg(e,args,1)==0 { return; }
        let n=if (*args.add(1)).kind==UNKNOWN { 0 } else { value_number(values(e),args.add(1),ptr::null_mut()) };
        let id=if n==0 { crate::value::expression::evaluator::retired::get_copyID() } else { 0 };
        values(e).deep_copy(ptr::null(),args,ret,true,id);
    }
});
expression!(f_range, reovim_f_range, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: produce host-owned nodes with the original argument/error order and wrapping native arithmetic.
    unsafe {
        let mut error=false; let mut start=value_number(values(e),args,&mut error); let end; let mut stride=1;
        if (*args.add(1)).kind==UNKNOWN { end=start.wrapping_sub(1); start=0; }
        else { end=value_number(values(e),args.add(1),&mut error); if (*args.add(2)).kind!=UNKNOWN { stride=value_number(values(e),args.add(2),&mut error); } }
        if error { return; }
        if stride==0 { (crate::value::typval_retired::reovim_value_message)(c"E726: Stride is zero".as_ptr().cast()); return; }
        if if stride>0 { end.wrapping_add(1)<start } else { end.wrapping_sub(1)>start } { (crate::value::typval_retired::reovim_value_message)(c"E727: Start past end".as_ptr().cast()); return; }
        list_alloc_ret(values(e),ret,end.wrapping_sub(start).wrapping_div(stride) as isize);
        let mut i=start;
        while if stride>0 { i<=end } else { i>=end } { list_append_number(values(e),(*ret).data.list,i); i=i.wrapping_add(stride); }
    }
});
expression!(non_zero_arg, reovim_non_zero_arg, (_e: *const ExpressionHost, args: *mut Value) -> bool, {
    // SAFETY: only the active scalar member is read; other types are deliberately false.
    unsafe { match (*args).kind { NUMBER=>(*args).data.number!=0,BOOL=>(*args).data.small==1,STRING=>!(*args).data.string.is_null() && *(*args).data.string!=0,_=>false } }
});
expression!(splitmix32, reovim_splitmix32, (_e: *const ExpressionHost, x: *mut u32) -> u32, {
    // SAFETY: exclusive live seed; arithmetic is explicitly modulo 2^32 as in unsigned C.
    unsafe { *x=(*x).wrapping_add(0x9e3779b9); let mut z=*x; z=(z^(z>>16)).wrapping_mul(0x85ebca6b); z=(z^(z>>13)).wrapping_mul(0xc2b2ae35); z^(z>>16) }
});
expression!(shuffle_xoshiro128starstar, reovim_shuffle_xoshiro128starstar, (_e: *const ExpressionHost, x: *mut u32, y: *mut u32, z: *mut u32, w: *mut u32) -> u32, {
    // SAFETY: preserve sequential raw writes even for aliasing seed pointers; rotate/wrapping operations match unsigned C.
    unsafe {
        let result=(*y).wrapping_mul(5).rotate_left(7).wrapping_mul(9); let t=*y<<9;
        *z^=*x; *w^=*y; *y^=*z; *x^=*w; *z^=t; *w=(*w).rotate_left(11); result
    }
});
expression!(f_srand, reovim_f_srand, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: return list is allocated before seed conversion as in C, including error exits.
    unsafe {
        let l=list_alloc_ret(values(e),ret,4); let mut seed=0;
        if (*args).kind==UNKNOWN { crate::value::expression::evaluator::retired::hosts::reovim_expression_seed(&mut seed); }
        else { let mut error=false; seed=value_number(values(e),args,&mut error) as u32; if error { return; } }
        for _ in 0..4 { let n=splitmix32(e,&mut seed); list_append_number(values(e),l,i64::from(n)); }
    }
});
expression!(flatten_common, reovim_flatten_common, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value, make_copy: bool) -> (), {
    // SAFETY: validate depth and lock before modifying nodes; preserve copy/reference ownership transitions.
    unsafe {
        if (*args).kind!=LIST { (crate::value::typval_retired::reovim_value_string_error)(c"E686: Argument of %s must be a List".as_ptr().cast(),c"flatten()".as_ptr().cast()); return; }
        let mut error=false;
        let depth=if (*args.add(1)).kind==UNKNOWN { 999999 } else { value_number(values(e),args.add(1),&mut error) as i32 };
        if error { return; }
        if depth<0 { (crate::value::typval_retired::reovim_value_message)(c"E900: maxdepth must be non-negative number".as_ptr().cast()); return; }
        let mut l=(*args).data.list; (*ret).kind=LIST; (*ret).data.list=l; if l.is_null() { return; }
        if make_copy { l=list_copy(values(e),ptr::null(),l,false,crate::value::expression::evaluator::retired::get_copyID()); (*ret).data.list=l; if l.is_null() { return; } }
        else { if value_check_lock(e,(*l).lock,c"flatten() argument".as_ptr().cast(),crate::value::TV_TRANSLATE) { return; } (*l).refs+=1; }
        list_flatten(values(e),l,ptr::null_mut(),i64::from((*l).len),i64::from(depth));
    }
});
expression!(count_list, reovim_count_list, (e: *const ExpressionHost, l: *mut List, needle: *mut Value, index: i64, ic: bool) -> i64, {
    // SAFETY: linked nodes stay live for equality; normalized lookup preserves the original cached index.
    unsafe {
        if list_len(l)==0 { return 0; }
        let mut item=list_find(values(e),l,index as i32);
        if item.is_null() { (crate::value::typval_retired::reovim_value_number_error)(values(e).list_index_error(),index); return 0; }
        let mut n=0;
        while !item.is_null() { if value_equal(values(e),ptr::addr_of_mut!((*item).value),needle,ic) { n+=1; } item=(*item).next; }
        n
    }
});
expression!(count_dict, reovim_count_dict, (e: *const ExpressionHost, d: *mut Dict, needle: *mut Value, ic: bool) -> i64, {
    // SAFETY: traverse the original occupied hash slots, borrowing each live dictionary value.
    unsafe {
        if d.is_null() { return 0; } let mut n=0;
        each_dict(values(e),d,|_,item| { if value_equal(values(e),ptr::addr_of_mut!((*item).value),needle,ic) { n+=1; } true }); n
    }
});
expression!(count_string, reovim_count_string, (e: *const ExpressionHost, haystack: *const u8, needle: *const u8, ic: bool) -> i64, {
    // SAFETY: matches skip the full needle, while failures advance one character with its composing characters, like MB_PTR_ADV.
    unsafe {
        if haystack.is_null() || needle.is_null() || *needle==0 { return 0; }
        if !ic && *needle.add(1) == 0 {
            return crate::text::reovim_text_memcount(haystack, *needle as _, garray::string_len(haystack)) as i64;
        }
        let len=garray::string_len(needle); let mut p=haystack; let mut n=0;
        if ic {
            while *p!=0 { if crate::value::expression::evaluator::retired::hosts::mb_strnicmp(p,needle,len)==0 { n+=1; p=p.add(len); } else { p=p.add(cluster(e,p)); } }
        } else {
            loop { let next=strstr(p,needle); if next.is_null() { break; } n+=1; p=next.add(len); }
        }
        n
    }
});
expression!(f_count, reovim_f_count, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: optional conversions preserve error short-circuiting and dictionary's fourth-argument rule.
    unsafe {
        let mut error=false; let mut n=0; let ic=if (*args.add(2)).kind!=UNKNOWN { value_number(values(e),args.add(2),&mut error) as i32 } else { 0 };
        if !error { match (*args).kind {
            STRING => { let mut buf=[0u8;65]; n=count_string(e,(*args).data.string,value_string(values(e),args.add(1),buf.as_mut_ptr()),ic!=0); },
            LIST => { let index=if (*args.add(2)).kind!=UNKNOWN && (*args.add(3)).kind!=UNKNOWN { value_number(values(e),args.add(3),&mut error) } else { 0 }; if !error { n=count_list(e,(*args).data.list,args.add(1),index,ic!=0); } },
            DICT => { let d=(*args).data.dict; if !d.is_null() { if (*args.add(2)).kind!=UNKNOWN && (*args.add(3)).kind!=UNKNOWN { (crate::value::typval_retired::reovim_value_message)(c"E474: Invalid argument".as_ptr().cast()); } else { n=count_dict(e,d,args.add(1),ic!=0); } } },
            _ => (crate::value::typval_retired::reovim_value_string_error)(c"E706: Argument of %s must be a List, String or Dictionary".as_ptr().cast(),c"count()".as_ptr().cast()),
        } }
        (*ret).data.number=n;
    }
});
expression!(max_min, reovim_max_min, (e: *const ExpressionHost, tv: *const Value, ret: *mut Value, maximum: bool) -> (), {
    // SAFETY: leave zero on empty/error exits; preserve original numeric conversion order over live nodes/slots.
    unsafe {
        (*ret).data.number=0; let mut n=if maximum { i64::MIN } else { i64::MAX }; let mut error=false;
        let mut visit=|value:*const Value| { let i=value_number(values(e),value,&mut error); if !error && if maximum { i>n } else { i<n } { n=i; } !error };
        match (*tv).kind {
            LIST => { let l=(*tv).data.list; if list_len(l)==0 { return; } let mut item=first(l); while !item.is_null() { if !visit(ptr::addr_of!((*item).value)) { return; } item=(*item).next; } },
            DICT => { let d=(*tv).data.dict; if d.is_null() || (*d).table.used==0 { return; } each_dict(values(e),d,|_,di| visit(ptr::addr_of!((*di).value))); if error { return; } },
            _ => { (crate::value::typval_retired::reovim_value_string_error)(c"E712: Argument of %s must be a List or Dictionary".as_ptr().cast(),if maximum { c"max()" } else { c"min()" }.as_ptr().cast()); return; },
        }
        (*ret).data.number=n;
    }
});
#[inline]
unsafe fn dict2list_entries<const WHAT: i32>(e: &ExpressionFrame<'_>, d: *mut Dict, l: *mut List) {
    // SAFETY: preserve dictionary slot traversal and each mode's Native allocation/refcount order.
    unsafe {
        each_dict(values(e), d, |_, di| {
            let key = ptr::addr_of!((*di).key).cast::<u8>();
            match WHAT {
                0 => list_append_string(values(e), l, key, -1),
                1 => list_append_tv(values(e), l, ptr::addr_of!((*di).value)),
                2 => {
                    let inner = list_alloc(values(e), 2);
                    list_append_list(values(e), l, inner);
                    list_append_string(values(e), inner, key, -1);
                    list_append_tv(values(e), inner, ptr::addr_of!((*di).value));
                }
                _ => unreachable!(),
            }
            true
        });
    }
}
expression!(tv_dict2list, reovim_tv_dict2list, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value, what: i32) -> (), {
    // SAFETY: key strings and copied values transfer ownership to new unlinked nodes before insertion.
    unsafe {
        if tv_check_for_dict_arg(e,args,0)==0 { list_alloc_ret(values(e),ret,0); return; }
        let d=(*args).data.dict; let l=list_alloc_ret(values(e),ret,if d.is_null() { 0 } else { (*d).table.used as isize }); if d.is_null() { return; }
        match what {
            0 => dict2list_entries::<0>(e, d, l),
            1 => dict2list_entries::<1>(e, d, l),
            2 => dict2list_entries::<2>(e, d, l),
            _ => dict2list_entries::<-1>(e, d, l),
        }
    }
});
expression!(tv_list2items, reovim_tv_list2items, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: append distinct child lists with each original value copied once.
    unsafe {
        let source=(*args).data.list; let l=list_alloc_ret(values(e),ret,list_len(source) as isize); let mut item=first(source); let mut index=0;
        while !item.is_null() { let pair=list_alloc(values(e),2); list_append_list(values(e),l,pair); list_append_number(values(e),pair,index); list_append_tv(values(e),pair,ptr::addr_of!((*item).value)); index+=1; item=(*item).next; }
    }
});
expression!(tv_blob2items, reovim_tv_blob2items, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: empty/null blobs avoid any buffer access; each byte/index pair owns its child list.
    unsafe {
        let blob=(*args).data.blob; let l=list_alloc_ret(values(e),ret,blob_len(blob) as isize);
        for i in 0..blob_len(blob) { let pair=list_alloc(values(e),2); list_append_list(values(e),l,pair); list_append_number(values(e),pair,i64::from(i)); list_append_number(values(e),pair,i64::from(*(*blob).array.data.add(i as usize))); }
    }
});
expression!(tv_string2items, reovim_tv_string2items, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: each terminated cluster is borrowed until its owned child string is copied.
    unsafe {
        let mut p=(*args).data.string; let l=list_alloc_ret(values(e),ret,-1); if p.is_null() { return; } let mut index=0;
        while *p!=0 { let len=cluster(e,p); if len==0 { break; } let pair=list_alloc(values(e),2); list_append_list(values(e),l,pair); list_append_number(values(e),pair,index); list_append_string(values(e),pair,p,len as isize); index+=1; p=p.add(len); }
    }
});
expression!(f_has_key, reovim_f_has_key, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: type and NULL checks precede dictionary lookup; numeric keys share the original conversion.
    unsafe {
        if tv_check_for_dict_arg(e,args,0)==0 || (*args).data.dict.is_null() { return; }
        let mut buf=[0u8;65]; let key=value_string(values(e),args.add(1),buf.as_mut_ptr());
        (*ret).data.number=i64::from(!dict_find(values(e),(*args).data.dict,if key.is_null() { values(e).empty() } else { key },-1).is_null());
    }
});
expression!(f_items, reovim_f_items, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: type dispatch borrows only the selected source and allocates the corresponding items list.
    unsafe { match (*args).kind { STRING=>tv_string2items(e,args,ret),LIST=>tv_list2items(e,args,ret),BLOB=>tv_blob2items(e,args,ret),DICT=>tv_dict2list(e,args,ret,2),
        _=>crate::value::expression::evaluator::retired::hosts::reovim_expression_argument_error(c"E1225: List, Dictionary, Blob or String required for argument %d".as_ptr().cast(),1) } }
});
expression!(f_list2str, reovim_f_list2str, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: conversions retain non-NULL error semantics and legacy 1..6-byte encoding, including embedded NUL.
    unsafe {
        (*ret).kind=STRING; (*ret).data.string=ptr::null_mut(); if (*args).kind!=LIST { (crate::value::typval_retired::reovim_value_message)(c"E474: Invalid argument".as_ptr().cast()); return; }
        let l=(*args).data.list; if l.is_null() { return; } let mut array=core::mem::MaybeUninit::<GArray>::uninit(); garray::reovim_ga_init(values(e).array(),array.as_mut_ptr(),1,80); let mut array=array.assume_init();
        let mut item=first(l);
        while !item.is_null() {
            let mut error = false;
            let n = value_number(values(e), ptr::addr_of!((*item).value), &mut error) as i32;
            if (0..128).contains(&n) {
                garray::reovim_ga_append(values(e).array(), &mut array, n as u8);
            } else {
                let mut buf = [0u8; 7];
                let len = crate::unicode::reovim_utf_char2bytes(n, buf.as_mut_ptr()) as usize;
                garray::concat(values(e).array(), &mut array, buf.as_ptr(), len);
            }
            item = (*item).next;
        }
        garray::reovim_ga_append(values(e).array(),&mut array,0); (*ret).data.string=array.data;
    }
});
expression!(f_index, reovim_f_index, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: normalize offsets before raw container access and preserve optional-argument diagnostic ordering.
    unsafe {
        (*ret).data.number = -1; let mut idx=0i32; let mut ic=false;
        if (*args).kind==BLOB {
            let mut error=false;
            let mut start=if (*args.add(2)).kind!=UNKNOWN { value_number(values(e),args.add(2),&mut error) as i32 } else { 0 };
            if error { return; } let b=(*args).data.blob; if b.is_null() { return; }
            if start<0 { start=blob_len(b).wrapping_add(start).max(0); }
            for i in start..blob_len(b) { let mut tv=Value{kind:NUMBER,lock:0,data:Payload{number:i64::from(*(*b).array.data.add(i as usize))}};
                if value_equal(values(e),&mut tv,args.add(1),false) { (*ret).data.number=i64::from(i); return; }
            } return;
        }
        if (*args).kind!=LIST { (crate::value::typval_retired::reovim_value_message)(c"E897: List or Blob required".as_ptr().cast()); return; }
        let l=(*args).data.list; if l.is_null() { return; } let mut item=first(l);
        if (*args.add(2)).kind!=UNKNOWN {
            let mut error=false; idx=value_number(values(e),args.add(2),&mut error) as i32;
            if idx<0 { idx=idx.wrapping_add(list_len(l)); }
            if idx<0 || idx>=list_len(l) { idx = -1; }
            item=if error || idx== -1 { ptr::null_mut() } else { list_find(values(e),l,idx) };
            if (*args.add(3)).kind!=UNKNOWN { ic=value_number(values(e),args.add(3),&mut error)!=0; if error { item=ptr::null_mut(); } }
        }
        while !item.is_null() { if value_equal(values(e),ptr::addr_of_mut!((*item).value),args.add(1),ic) { (*ret).data.number=i64::from(idx); break; } item=(*item).next; idx=idx.wrapping_add(1); }
    }
});
expression!(f_repeat, reovim_f_repeat, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: repeat count conversions and exact byte/metadata capacities follow the original branches.
    unsafe {
        let mut error=false; let n=value_number(values(e),args.add(1),&mut error);
        match (*args).kind {
            LIST => { let l=list_alloc_ret(values(e),ret,if n>0 { n.wrapping_mul(i64::from(list_len((*args).data.list))) as isize } else { 0 });
                for _ in 0..n.max(0) { list_extend(values(e),l,(*args).data.list,ptr::null_mut()); } },
            BLOB => {
                let dest=blob_alloc_ret(values(e),ret); let source=(*args).data.blob; if source.is_null() || n<=0 { return; }
                let slen=(*source).array.len; let len=i64::from(slen).wrapping_mul(n) as i32; if len<=0 { return; }
                garray::grow(values(e).array(),ptr::addr_of_mut!((*dest).array),len); (*dest).array.len=len;
                let mut all_zero=true; for i in 0..slen { if *(*source).array.data.add(i as usize)!=0 { all_zero=false; break; } }
                if all_zero { return; }
                for i in 0..n { blob_set_range(values(e),dest,i64::from((i as i32).wrapping_mul(slen)),i64::from((i as i32).wrapping_add(1).wrapping_mul(slen).wrapping_sub(1)),args); }
            },
            _ => {
                (*ret).kind=STRING; (*ret).data.string=ptr::null_mut(); if n<=0 { return; }
                let mut buf=[0u8;65]; let s=value_string(values(e),args,buf.as_mut_ptr()); let s=if s.is_null() { values(e).empty() } else { s };
                let slen=garray::string_len(s); if slen==0 { return; }
                let len=slen.wrapping_mul(n as usize); if len/(n as usize)!=slen { return; }
                let dest=crate::allocation::xmalloc(len.wrapping_add(1)).cast::<u8>(); *dest.add(len)=0;
                if slen < 128 && n > 3 {
                    // Seed once, then copy the already initialized prefix into disjoint
                    // output regions. No callbacks occur while the allocation is filled.
                    ptr::copy(s, dest, slen);
                    let mut filled = slen;
                    while filled < len {
                        let count = filled.min(len - filled);
                        ptr::copy_nonoverlapping(dest, dest.add(filled), count);
                        filled += count;
                    }
                } else {
                    for i in 0..n as usize { ptr::copy(s,dest.add(i*slen),slen); }
                }
                (*ret).data.string=dest;
            }
        }
    }
});
expression!(tv_list_remove, reovim_tv_list_remove, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value, message: *const u8) -> (), {
    // SAFETY: returned item/range transfers existing node ownership; it is not copied or prematurely cleared.
    unsafe {
        let l=(*args).data.list; if value_check_lock(e,if l.is_null() { 2 } else { (*l).lock },message,crate::value::TV_TRANSLATE) { return; }
        let mut error=false; let idx=value_number(values(e),args.add(1),&mut error); if error { return; }
        let item=list_find(values(e),l,idx as i32); if item.is_null() { (crate::value::typval_retired::reovim_value_number_error)(values(e).list_index_error(),idx); return; }
        if (*args.add(2)).kind==UNKNOWN { list_drop(values(e),l,item,item); ptr::copy_nonoverlapping(ptr::addr_of!((*item).value),ret,1); crate::allocation::xfree(item.cast()); return; }
        let end=value_number(values(e),args.add(2),&mut error); if error { return; }
        let last=list_find(values(e),l,end as i32); if last.is_null() { (crate::value::typval_retired::reovim_value_number_error)(values(e).list_index_error(),end); return; }
        let mut count=0; let mut current=item;
        while !current.is_null() { count+=1; if current==last { break; } current=(*current).next; }
        if current.is_null() { (crate::value::typval_retired::reovim_value_message)(c"E16: Invalid range".as_ptr().cast()); }
        else { let target=list_alloc_ret(values(e),ret,count as isize); list_move(values(e),l,item,last,target,count); }
    }
});
expression!(extend_list, reovim_extend_list, (e: *const ExpressionHost, args: *mut Value, message: *const u8, is_new: bool, ret: *mut Value) -> (), {
    // SAFETY: new-copy failure/error cleanup and original-list locking occur before any insertion.
    unsafe {
        let mut one=(*args).data.list; let two=(*args.add(1)).data.list;
        if !is_new && value_check_lock(e,if one.is_null() { 2 } else { (*one).lock },message,crate::value::TV_TRANSLATE) { return; }
        if is_new { one=list_copy(values(e),ptr::null(),one,false,crate::value::expression::evaluator::retired::get_copyID()); if one.is_null() { return; } }
        let mut item=ptr::null_mut(); let mut error=false;
        if (*args.add(2)).kind!=UNKNOWN {
            let before=value_number(values(e),args.add(2),&mut error) as i32;
            if !error && before!=list_len(one) { item=list_find(values(e),one,before); if item.is_null() { (crate::value::typval_retired::reovim_value_number_error)(values(e).list_index_error(),i64::from(before)); error=true; } }
        }
        if error { if is_new { list_unref(values(e),one); } return; }
        list_extend(values(e),one,two,item);
        if is_new { ptr::write(ret,Value{kind:LIST,lock:0,data:Payload{list:one}}); }
        else { copy_temporary(values(e),args,ret); }
    }
});
expression!(extend_dict, reovim_extend_dict, (e: *const ExpressionHost, args: *mut Value, message: *const u8, is_new: bool, ret: *mut Value) -> (), {
    // SAFETY: action buffer stays live through extension and error reporting; copies own their initial reference.
    unsafe {
        let mut one=(*args).data.dict; let two=(*args.add(1)).data.dict;
        if one.is_null() { assert!(value_check_lock(e,2,message,crate::value::TV_TRANSLATE)); return; }
        if two.is_null() { copy_temporary(values(e),args,ret); return; }
        if !is_new && value_check_lock(e,(*one).lock,message,crate::value::TV_TRANSLATE) { return; }
        if is_new { one=dict_copy(values(e),ptr::null(),one,false,crate::value::expression::evaluator::retired::get_copyID()); if one.is_null() { return; } }
        let mut buf=[0u8;65]; let mut action=c"force".as_ptr().cast::<u8>();
        if (*args.add(2)).kind!=UNKNOWN {
            action=value_string(values(e),args.add(2),buf.as_mut_ptr()); if action.is_null() { if is_new { dict_unref(values(e),one); } return; }
            let bytes=std::ffi::CStr::from_ptr(action.cast()).to_bytes();
            if !matches!(bytes,b"keep"|b"force"|b"error") { if is_new { dict_unref(values(e),one); } (crate::value::typval_retired::reovim_value_string_error)(c"E475: Invalid argument: %s".as_ptr().cast(),action); return; }
        }
        dict_extend(values(e),one,two,action);
        if is_new { ptr::write(ret,Value{kind:DICT,lock:0,data:Payload{dict:one}}); } else { copy_temporary(values(e),args,ret); }
    }
});
expression!(extend, reovim_extend, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value, message: *mut u8, is_new: bool) -> (), {
    // SAFETY: dispatch only matching source/destination types, preserving the original diagnostic.
    unsafe {
        if (*args).kind==LIST && (*args.add(1)).kind==LIST { extend_list(e,args,message,is_new,ret); }
        else if (*args).kind==DICT && (*args.add(1)).kind==DICT { extend_dict(e,args,message,is_new,ret); }
        else { (crate::value::typval_retired::reovim_value_string_error)(c"E712: Argument of %s must be a List or Dictionary".as_ptr().cast(),if is_new { c"extendnew()" } else { c"extend()" }.as_ptr().cast()); }
    }
});
expression!(f_add, reovim_f_add, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: original default failure value, NULL container checks and lock-before-mutation ordering are retained.
    unsafe {
        (*ret).data.number=1; let message=c"add() argument".as_ptr().cast();
        match (*args).kind {
            LIST=>{ let l=(*args).data.list; if !value_check_lock(e,if l.is_null() {2}else{(*l).lock},message,crate::value::TV_TRANSLATE) { list_append_tv(values(e),l,args.add(1)); copy_temporary(values(e),args,ret); } },
            BLOB=>{ let b=(*args).data.blob; if !b.is_null() && !value_check_lock(e,(*b).lock,message,crate::value::TV_TRANSLATE) { let mut error=false; let n=value_number(values(e),args.add(1),&mut error); if !error { garray::reovim_ga_append(values(e).array(),ptr::addr_of_mut!((*b).array),n as u8); copy_temporary(values(e),args,ret); } } },
            _=>(crate::value::typval_retired::reovim_value_message)(c"E897: List or Blob required".as_ptr().cast()),
        }
    }
});
expression!(f_insert, reovim_f_insert, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: blob shifts use overlapping copy; list insertion validates its cached index before allocating.
    unsafe {
        let message=c"insert() argument".as_ptr().cast(); let mut error=false;
        if (*args).kind==BLOB {
            let b=(*args).data.blob; if b.is_null() || value_check_lock(e,(*b).lock,message,crate::value::TV_TRANSLATE) { return; }
            let len=blob_len(b); let mut before=0;
            if (*args.add(2)).kind!=UNKNOWN {
                before=value_number(values(e),args.add(2),&mut error) as i32; if error { return; }
                if before<0 || before>len { let mut buf=[0u8;65]; let s=value_string(values(e),args.add(2),buf.as_mut_ptr()); (crate::value::typval_retired::reovim_value_string_error)(c"E475: Invalid argument: %s".as_ptr().cast(),if s.is_null(){values(e).empty()}else{s}); return; }
            }
            let n=value_number(values(e),args.add(1),&mut error) as i32; if error { return; }
            if !(0..=255).contains(&n) { let mut buf=[0u8;65]; let s=value_string(values(e),args.add(1),buf.as_mut_ptr()); (crate::value::typval_retired::reovim_value_string_error)(c"E475: Invalid argument: %s".as_ptr().cast(),if s.is_null(){values(e).empty()}else{s}); return; }
            garray::grow(values(e).array(),ptr::addr_of_mut!((*b).array),1); let p=(*b).array.data;
            ptr::copy(p.add(before as usize),p.add(before as usize+1),(len-before) as usize); *p.add(before as usize)=n as u8; (*b).array.len+=1; copy_temporary(values(e),args,ret);
        } else if (*args).kind!=LIST { (crate::value::typval_retired::reovim_value_string_error)(c"E899: Argument of %s must be a List or Blob".as_ptr().cast(),c"insert()".as_ptr().cast()); }
        else {
            let l=(*args).data.list; if value_check_lock(e,if l.is_null(){2}else{(*l).lock},message,crate::value::TV_TRANSLATE) { return; }
            let before=if (*args.add(2)).kind==UNKNOWN {0}else{value_number(values(e),args.add(2),&mut error)}; if error { return; }
            let item=if before==i64::from(list_len(l)) { ptr::null_mut() } else { let p=list_find(values(e),l,before as i32); if p.is_null() { (crate::value::typval_retired::reovim_value_number_error)(values(e).list_index_error(),before); return; } p };
            list_insert_tv(values(e),l,args.add(1),item); copy_temporary(values(e),args,ret);
        }
    }
});
expression!(f_reverse, reovim_f_reverse, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: type validation precedes pointer access; string reversal directly shares the Rust cluster implementation.
    unsafe {
        if tv_check_for_string_or_list_or_blob_arg(e,args,0)==0 { return; }
        match (*args).kind {
            BLOB => {
                let b = (*args).data.blob;
                let len = blob_len(b);
                if len > 1 {
                    core::slice::from_raw_parts_mut((*b).array.data, len as usize).reverse();
                }
                blob_set_ret(ret, b);
            }
            STRING=>{ (*ret).kind=STRING; (*ret).data.string=if (*args).data.string.is_null(){ptr::null_mut()}else{crate::text_unicode::reovim_text_reverse_clusters((*args).data.string,crate::value::expression::evaluator::retired::hosts::utf8proc_grapheme_break_stateful,*(&raw const crate::startup::globals_retired::p_arshape).cast::<i32>() != 0 && *(&raw const crate::startup::globals_retired::p_tbidi).cast::<i32>() == 0,crate::value::expression::evaluator::retired::hosts::xmalloc)}; },
            LIST=>{ let l=(*args).data.list; if !value_check_lock(e,if l.is_null(){2}else{(*l).lock},c"reverse() argument".as_ptr().cast(),crate::value::TV_TRANSLATE) { list_reverse(values(e),l); (*ret).kind=LIST; (*ret).data.list=l; if !l.is_null(){(*l).refs+=1;} } },
            _=>unreachable!(),
        }
    }
});
#[repr(C)]
pub struct Partial {
    pub(crate) refs: i32,
    copy_id: i32,
    pub(crate) name: *mut u8,
    func: *mut c_void,
    auto: bool,
    pub(crate) argc: i32,
    pub(crate) argv: *mut Value,
    pub(crate) dict: *mut Dict,
}
#[repr(C)]
pub struct DictWatcher {
    callback: Callback,
    pattern: *mut u8,
    len: usize,
    pub(super) node: Queue,
    busy: bool,
    needs_free: bool,
}
#[repr(C)]
pub struct Join {
    string: *mut u8,
    len: usize,
    tofree: *mut u8,
}
expression!(tv_callback_equal, reovim_tv_callback_equal, (_e: *const ExpressionHost, one: *const Callback, two: *const Callback) -> bool, {
    // SAFETY: callback kind selects only its initialized union member; partial/Lua comparisons preserve identity.
    unsafe {
        if (*one).kind!=(*two).kind { return false; }
        match (*one).kind {
            0=>true,
            1=>std::ffi::CStr::from_ptr((*one).data.pointer.cast())==std::ffi::CStr::from_ptr((*two).data.pointer.cast()),
            2=>(*one).data.pointer==(*two).data.pointer,
            3..=5=>(*one).data.lua_ref==(*two).data.lua_ref,
            _=>unreachable!(),
        }
    }
});
expression!(callback_free, reovim_callback_free, (e: *const ExpressionHost, cb: *mut Callback) -> (), {
    // SAFETY: release the active reference once, then clear kind and the pointer union member as in C.
    unsafe {
        match (*cb).kind {
            1=>{ (crate::value::typval_retired::reovim_value_func_unref)((*cb).data.pointer.cast()); crate::allocation::xfree((*cb).data.pointer); },
            2=>(crate::value::typval_retired::reovim_value_partial_unref)((*cb).data.pointer),
            3=>(crate::value::typval_retired::reovim_value_clear_lua)(ptr::addr_of_mut!((*cb).data.lua_ref)),
            4|5=>crate::script::free_ref(crate::script::ScriptEngine::from_callback_kind((*cb).kind).expect("script kind"),(*cb).data.lua_ref),
            _=>{},
        }
        (*cb).kind=0; (*cb).data.pointer=ptr::null_mut();
    }
});
expression!(callback_copy, reovim_callback_copy, (e: *const ExpressionHost, dest: *mut Callback, src: *mut Callback) -> (), {
    // SAFETY: read/write only the active union member, retaining partial/function/Lua reference ownership.
    unsafe {
        (*dest).kind=(*src).kind;
        match (*src).kind {
            2=>{ let p=(*src).data.pointer; (*dest).data.pointer=p; (*p.cast::<Partial>()).refs+=1; },
            1=>{ let s=(*src).data.pointer.cast::<u8>(); (*dest).data.pointer=duplicate(values(e),s,garray::string_len(s)).cast(); (crate::value::typval_retired::reovim_value_func_ref)((*src).data.pointer.cast()); },
            3=>(*dest).data.lua_ref=crate::value::expression::evaluator::retired::hosts::api_new_luaref((*src).data.lua_ref),
            4|5=>(*dest).data.lua_ref=crate::script::copy_ref(crate::script::ScriptEngine::from_callback_kind((*src).kind).expect("script kind"),(*src).data.lua_ref),
            _=>(*dest).data.pointer=ptr::null_mut(),
        }
    }
});
expression!(callback_put, reovim_callback_put, (e: *const ExpressionHost, cb: *mut Callback, tv: *mut Value) -> (), {
    // SAFETY: output lock is deliberately preserved; only the selected active payload is written.
    unsafe {
        match (*cb).kind {
            2=>{ let p=(*cb).data.pointer; (*tv).kind=PARTIAL; (*tv).data.pointer=p; (*p.cast::<Partial>()).refs+=1; },
            1=>{ let s=(*cb).data.pointer.cast::<u8>(); (*tv).kind=FUNC; (*tv).data.string=duplicate(values(e),s,garray::string_len(s)); (crate::value::typval_retired::reovim_value_func_ref)(s); },
            _=>{ (*tv).kind=SPECIAL; (*tv).data.small=0; },
        }
    }
});
expression!(callback_to_string, reovim_callback_to_string, (e: *const ExpressionHost, cb: *mut Callback, arena: *mut c_void) -> *mut u8, {
    // SAFETY: the platform formatter retains truncation, byte strings and NULL partial-name handling.
    unsafe {
        if (*cb).kind==3 { return crate::value::expression::evaluator::retired::hosts::nlua_funcref_str((*cb).data.lua_ref,arena); }
        if let Some(engine)=crate::script::ScriptEngine::from_callback_kind((*cb).kind) {
            let label=engine.label((*cb).data.lua_ref);
            // Same ownership as `nlua_funcref_str`: in `arena` when given, else xmalloc'd.
            let out=crate::allocation::reovim_arena_alloc(arena.cast(),label.len()+1,false,crate::allocation::host()).cast::<u8>();
            ptr::copy_nonoverlapping(label.as_ptr(),out,label.len()); *out.add(label.len())=0;
            return out;
        }
        let msg=crate::allocation::xmalloc(101).cast::<u8>(); *msg.add(100)=0;
        match (*cb).kind {
            1=>crate::value::expression::evaluator::retired::hosts::reovim_expression_callback_format(msg,100,c"<vim function: %s>".as_ptr().cast(),(*cb).data.pointer.cast()),
            2=>crate::value::expression::evaluator::retired::hosts::reovim_expression_callback_format(msg,100,c"<vim partial: %s>".as_ptr().cast(),(*(*cb).data.pointer.cast::<Partial>()).name),
            _=>*msg=0,
        } msg
    }
});
expression!(tv_dict_watcher_add, reovim_tv_dict_watcher_add, (e: *const ExpressionHost, d: *mut Dict, pattern: *const u8, len: usize, cb: *const Callback) -> (), {
    // SAFETY: callback bytes transfer ownership to an allocated watcher linked at the existing queue tail.
    unsafe {
        if d.is_null() { return; } let w=crate::allocation::xmalloc(size_of::<DictWatcher>()).cast::<DictWatcher>();
        ptr::copy_nonoverlapping(cb,ptr::addr_of_mut!((*w).callback),1); (*w).pattern=duplicate(values(e),pattern,len); (*w).len=len; (*w).busy=false; (*w).needs_free=false;
        let head=ptr::addr_of_mut!((*d).watchers); let node=ptr::addr_of_mut!((*w).node); let tail=(*head).prev;
        (*node).prev=tail; (*node).next=head; (*tail).next=node; (*head).prev=node;
    }
});
expression!(tv_dict_watcher_free, reovim_tv_dict_watcher_free, (e: *const ExpressionHost, w: *mut DictWatcher) -> (), {
    // SAFETY: detached owned watcher releases callback, pattern, then its allocation exactly once.
    unsafe { callback_free(e,ptr::addr_of_mut!((*w).callback)); crate::allocation::xfree((*w).pattern.cast()); crate::allocation::xfree(w.cast()); }
});
expression!(tv_dict_watcher_matches, reovim_tv_dict_watcher_matches, (_e: *const ExpressionHost, w: *mut DictWatcher, key: *const u8) -> bool, {
    // SAFETY: prefix comparison stops at a mismatching NUL before later key bytes are read.
    unsafe {
        let len=(*w).len;
        if len>0 && *(*w).pattern.add(len-1)==b'*' {
            for i in 0..len-1 { if *key.add(i)!=*(*w).pattern.add(i) { return false; }
            if *key.add(i)==0 { return true; } } true
        } else { std::ffi::CStr::from_ptr(key.cast())==std::ffi::CStr::from_ptr((*w).pattern.cast()) }
    }
});
#[inline]
unsafe fn watcher(node: *mut Queue) -> *mut DictWatcher {
    // SAFETY: node belongs to a live DictWatcher whose actual C offset is checked by the ABI driver.
    unsafe { node.cast::<u8>().sub(offset_of!(DictWatcher, node)).cast() }
}
#[inline]
unsafe fn unlink(node: *mut Queue) {
    // SAFETY: queue neighbors remain live until the detached allocation is freed.
    unsafe {
        let next = (*node).next;
        let prev = (*node).prev;
        (*next).prev = prev;
        (*prev).next = next;
    }
}
expression!(tv_dict_watcher_remove, reovim_tv_dict_watcher_remove, (e: *const ExpressionHost, d: *mut Dict, pattern: *const u8, len: usize, cb: *const Callback) -> bool, {
    // SAFETY: traversal tracks earlier busy watchers and defers freeing exactly when the original queue is busy.
    unsafe {
        if d.is_null() { return false; } let head=ptr::addr_of_mut!((*d).watchers); let mut node=(*head).next; let mut busy=false;
        while node!=head {
            let w=watcher(node); busy|=(*w).busy;
            if tv_callback_equal(e,ptr::addr_of!((*w).callback),cb) && (*w).len==len && core::slice::from_raw_parts((*w).pattern,len)==core::slice::from_raw_parts(pattern,len) {
                if busy { (*w).needs_free=true; } else { unlink(node); tv_dict_watcher_free(e,w); } return true;
            } node=(*node).next;
        } false
    }
});
expression!(tv_dict_watcher_notify, reovim_tv_dict_watcher_notify, (e: *const ExpressionHost, d: *mut Dict, key: *const u8, new_value: *mut Value, old_value: *mut Value) -> (), {
    // SAFETY: retain dictionary during callbacks; queue iteration saves next before callbacks and deferred frees.
    unsafe {
        let key_copy=duplicate(values(e),key,garray::string_len(key));
        let data=dict_alloc(values(e)); (*data).refs+=1;
        let mut args=[Value{kind:DICT,lock:0,data:Payload{dict:d}},Value{kind:STRING,lock:0,data:Payload{string:key_copy}},Value{kind:DICT,lock:0,data:Payload{dict:data}}];
        if !new_value.is_null() { dict_add_tv(values(e),data,c"new".as_ptr().cast(),3,new_value); }
        if !old_value.is_null() && (*old_value).kind!=UNKNOWN { dict_add_tv(values(e),data,c"old".as_ptr().cast(),3,old_value); }
        (*d).refs+=1; let head=ptr::addr_of_mut!((*d).watchers); let mut node=(*head).next; let mut any_free=false;
        while node!=head {
            let next=(*node).next; let w=watcher(node);
            if !(*w).busy && tv_dict_watcher_matches(e,w,key) {
                let mut ret=Value{kind:UNKNOWN,lock:0,data:Payload{number:0}}; (*w).busy=true;
                crate::value::expression::evaluator::retired::hosts::expression_callback_call(ptr::addr_of_mut!((*w).callback),3,args.as_mut_ptr(),&mut ret);
                (*w).busy=false; clear_value(values(e),&mut ret); any_free|=(*w).needs_free;
            } node=next;
        }
        if any_free {
            node=(*head).next;
            while node!=head { let next=(*node).next; let w=watcher(node); if (*w).needs_free { unlink(node); tv_dict_watcher_free(e,w); } node=next; }
        }
        dict_unref(values(e),d); clear_value(values(e),ptr::addr_of_mut!(args[1])); clear_value(values(e),ptr::addr_of_mut!(args[2]));
    }
});
expression!(tv_dict_remove, reovim_tv_dict_remove, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value, message: *const u8) -> (), {
    // SAFETY: value ownership moves before item removal; watcher notification follows deletion as in C.
    unsafe {
        if (*args.add(2)).kind!=UNKNOWN { (crate::value::typval_retired::reovim_value_string_error)(c"E118: Too many arguments for function: %s".as_ptr().cast(),c"remove()".as_ptr().cast()); return; }
        let d=(*args).data.dict; if d.is_null() || value_check_lock(e,(*d).lock,message,crate::value::TV_TRANSLATE) { return; }
        let mut buf=[0u8;65]; let key=value_string(values(e),args.add(1),buf.as_mut_ptr()); if key.is_null() { return; }
        let item=dict_find(values(e),d,key,-1);
        if item.is_null() { (crate::value::typval_retired::reovim_value_string_error)(c"E716: Key not present in Dictionary: \"%s\"".as_ptr().cast(),key); return; }
        if crate::value::expression::evaluator::retired::hosts::reovim_expression_fixed_check((*item).flags,message,crate::value::TV_TRANSLATE) || (crate::value::typval_retired::reovim_value_readonly)((*item).flags,message,crate::value::TV_TRANSLATE) { return; }
        ptr::copy_nonoverlapping(ptr::addr_of!((*item).value),ret,1); ptr::write(ptr::addr_of_mut!((*item).value),Value{kind:UNKNOWN,lock:0,data:Payload{number:0}});
        dict_item_remove(values(e),d,item);
        let head=ptr::addr_of_mut!((*d).watchers); if (*head).next!=head { tv_dict_watcher_notify(e,d,key,ptr::null_mut(),ret); }
    }
});
expression!(f_remove, reovim_f_remove, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: dispatch selects the original removal and ownership semantics for each supported container.
    unsafe {
        let message=c"remove() argument".as_ptr().cast();
        match (*args).kind { DICT=>tv_dict_remove(e,args,ret,message),BLOB=>blob_remove(values(e),args,ret,message),LIST=>tv_list_remove(e,args,ret,message),
            _=>(crate::value::typval_retired::reovim_value_string_error)(c"E896: Argument of %s must be a List, Dictionary or Blob".as_ptr().cast(),c"remove()".as_ptr().cast()) }
    }
});
expression!(list_join_inner, reovim_list_join_inner, (e: *const ExpressionHost, gap: *mut GArray, l: *mut List, sep: *const u8, joins: *mut GArray) -> i32, {
    // SAFETY: echo strings transfer to Join storage; caller frees all successfully appended entries even on error.
    unsafe {
        let mut sum=0usize; let mut item=first(l);
        while !item.is_null() {
            if *values(e).got_int() { break; }
            let mut len=0; let string=crate::value::expression::evaluator::retired::hosts::encode_tv2echo(ptr::addr_of_mut!((*item).value),&mut len); if string.is_null() { return 0; }
            sum=sum.wrapping_add(len); let join=garray::reovim_ga_append_via_ptr(values(e).array(),joins,size_of::<Join>()).cast::<Join>();
            ptr::write(join,Join{string,len,tofree:string}); (crate::upcalls_l5_input::reovim_upcall_l5i_os_fast_breakcheck)(); item=(*item).next;
        }
        let sep_len=garray::string_len(sep); if (*joins).len>=2 { sum=sum.wrapping_add(sep_len.wrapping_mul((*joins).len as usize-1)); }
        garray::grow(values(e).array(),gap,(sum as i32).wrapping_add(2));
        for i in 0..(*joins).len as usize {
            if *values(e).got_int() { break; }
            if i!=0 { garray::concat(values(e).array(),gap,sep,sep_len); }
            let join=(*joins).data.cast::<Join>().add(i); if !(*join).string.is_null() { garray::concat(values(e).array(),gap,(*join).string,(*join).len); } (crate::upcalls_l5_input::reovim_upcall_l5i_os_fast_breakcheck)();
        }
        1
    }
});
expression!(tv_list_join, reovim_tv_list_join, (e: *const ExpressionHost, gap: *mut GArray, l: *mut List, sep: *const u8) -> i32, {
    // SAFETY: free every echo allocation in the same reverse order as the original GA_DEEP_CLEAR macro.
    unsafe {
        if list_len(l)==0 { return 1; } let mut joins=core::mem::MaybeUninit::<GArray>::uninit();
        garray::reovim_ga_init(values(e).array(),joins.as_mut_ptr(),size_of::<Join>() as i32,list_len(l)); let mut joins=joins.assume_init();
        let result=list_join_inner(e,gap,l,sep,&mut joins);
        for i in (0..joins.len as usize).rev() { crate::allocation::xfree((*joins.data.cast::<Join>().add(i)).tofree.cast()); }
        garray::clear(values(e).array(),&mut joins); result
    }
});
expression!(f_join, reovim_f_join, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: checked separator survives until the joined string owns its independent growarray buffer.
    unsafe {
        if (*args).kind!=LIST { (crate::value::typval_retired::reovim_value_message)(c"E714: List required".as_ptr().cast()); return; }
        let mut buf=[0u8;65]; let sep=if (*args.add(1)).kind==UNKNOWN {c" ".as_ptr().cast()}else{value_string(values(e),args.add(1),buf.as_mut_ptr())};
        (*ret).kind=STRING;
        if sep.is_null() { (*ret).data.string=ptr::null_mut(); return; }
        let mut ga=core::mem::MaybeUninit::<GArray>::uninit(); garray::reovim_ga_init(values(e).array(),ga.as_mut_ptr(),1,80); let mut ga=ga.assume_init();
        tv_list_join(e,&mut ga,(*args).data.list,sep); garray::reovim_ga_append(values(e).array(),&mut ga,0); (*ret).data.string=ga.data;
    }
});
#[inline(always)]
unsafe fn copy_temporary(host: &ValueHost, from: *const Value, to: *mut Value) {
    // SAFETY: match tv_copy's self-alias contract and copy inactive bytes without
    // reading them as an integer. Owning values retain the general kernel.
    unsafe {
        if matches!((*from).kind, NUMBER | FLOAT | BOOL | SPECIAL) {
            (*to).kind = (*from).kind;
            (*to).lock = 0;
            ptr::copy(
                ptr::addr_of!((*from).data),
                ptr::addr_of_mut!((*to).data),
                1,
            );
        } else {
            value_copy(host, from, to);
        }
    }
}
#[inline(always)]
unsafe fn filter_map_one_mode<const MODE: i32>(
    e: &ExpressionFrame<'_>,
    tv: *mut Value,
    expr: *mut Value,
    newtv: *mut Value,
    remove: *mut bool,
) -> i32 {
    // SAFETY: the general caller retains tv_copy's type, alias and ownership contracts.
    unsafe { filter_map_one_inner::<MODE, false>(e, tv, expr, newtv, remove, 0) }
}
#[inline(always)]
unsafe fn filter_map_one_inner<const MODE: i32, const KNOWN_STRING: bool>(
    e: &ExpressionFrame<'_>,
    tv: *mut Value,
    expr: *mut Value,
    newtv: *mut Value,
    remove: *mut bool,
    string_length: usize,
) -> i32 {
    // SAFETY: temporary v:val ownership is always released; callback arguments remain borrowed as in C.
    unsafe {
        let val = e.variable(1);
        if KNOWN_STRING {
            // This caller supplies an owned string cluster; v:val still receives an independent allocation.
            (*val).kind = (*tv).kind;
            (*val).lock = 0;
            ptr::copy(ptr::addr_of!((*tv).data), ptr::addr_of_mut!((*val).data), 1);
            let string = (*tv).data.string;
            if !string.is_null() {
                (*val).data.string = duplicate(values(e), string, string_length);
            }
        } else {
            copy_temporary(values(e), tv, val);
        }
        (*newtv).kind = UNKNOWN;
        let result;
        if MODE == 3 && (*expr).kind == STRING {
            crate::value::expression::evaluator::retired::hosts::do_cmdline_cmd(
                (*expr).data.string,
            );
            result = i32::from(*e.did_emsg() == 0);
        } else {
            let mut args = core::mem::MaybeUninit::<[Value; 3]>::uninit();
            let argv = args.as_mut_ptr().cast::<Value>();
            ptr::copy_nonoverlapping(e.variable(0), argv, 1);
            ptr::copy_nonoverlapping(val, argv.add(1), 1);
            if crate::value::expression::evaluator::retired::hosts::expression_evaluate(
                expr, false, argv, 2, newtv,
            ) == 0
            {
                result = 0;
            } else if MODE == 0 {
                let mut error = false;
                let number = match (*newtv).kind {
                    NUMBER => (*newtv).data.number,
                    BOOL => i64::from((*newtv).data.small == 1),
                    SPECIAL => 0,
                    _ => value_number(values(e), newtv, &mut error),
                };
                *remove = number == 0;
                clear_value(values(e), newtv);
                result = i32::from(!error);
            } else {
                if MODE == 3 {
                    clear_value(values(e), newtv);
                }
                result = 1;
            }
        }
        clear_value(values(e), val);
        result
    }
}
expression!(filter_map_one, reovim_filter_map_one, (e: *const ExpressionHost, tv: *mut Value, expr: *mut Value, mode: i32, newtv: *mut Value, remove: *mut bool) -> i32, {
    // SAFETY: specialize the loop once per invocation while preserving each mode.
    unsafe { match mode {
        0 => filter_map_one_mode::<0>(e, tv, expr, newtv, remove),
        1 => filter_map_one_mode::<1>(e, tv, expr, newtv, remove),
        2 => filter_map_one_mode::<2>(e, tv, expr, newtv, remove),
        3 => filter_map_one_mode::<3>(e, tv, expr, newtv, remove),
        _ => unreachable!(),
    } }
});
#[inline(always)]
unsafe fn filter_map_list_mode<const MODE: i32>(
    e: &ExpressionFrame<'_>,
    l: *mut List,
    _name: *const u8,
    message: *const u8,
    expr: *mut Value,
    ret: *mut Value,
) {
    // SAFETY: preserve list lock across callbacks; item links are reread after callback and watcher mutations.
    unsafe {
        if MODE == 2 {
            (*ret).kind = LIST;
            (*ret).data.list = ptr::null_mut();
        }
        if l.is_null()
            || (MODE == 0 && value_check_lock(e, (*l).lock, message, crate::value::TV_TRANSLATE))
        {
            return;
        }
        let dest = if MODE == 2 {
            list_alloc_ret(values(e), ret, -1)
        } else {
            ptr::null_mut()
        };
        let key = e.variable(0);
        (*key).kind = NUMBER;
        let prev = (*l).lock;
        if prev == 0 {
            (*l).lock = 1;
        }
        let mut index = 0i32;
        let mut item = first(l);
        while !item.is_null() {
            if MODE == 1
                && value_check_lock(e, (*item).value.lock, message, crate::value::TV_TRANSLATE)
            {
                break;
            }
            (*key).data.number = i64::from(index);
            let mut newtv = core::mem::MaybeUninit::<Value>::uninit();
            let mut remove = false;
            if filter_map_one_mode::<MODE>(
                e,
                ptr::addr_of_mut!((*item).value),
                expr,
                newtv.as_mut_ptr(),
                &mut remove,
            ) == 0
            {
                break;
            }
            if *e.did_emsg() != 0 {
                clear_value(values(e), newtv.as_mut_ptr());
                break;
            }
            if MODE == 1 {
                clear_value(values(e), ptr::addr_of_mut!((*item).value));
                (*newtv.as_mut_ptr()).lock = 0;
                ptr::copy_nonoverlapping(newtv.as_ptr(), ptr::addr_of_mut!((*item).value), 1);
            } else if MODE == 2 {
                list_append_owned(values(e), dest, newtv.assume_init());
            }
            item = if MODE == 0 && remove {
                list_item_remove(values(e), l, item)
            } else {
                (*item).next
            };
            index = index.wrapping_add(1);
        }
        (*l).lock = prev;
    }
}
expression!(filter_map_list, reovim_filter_map_list, (e: *const ExpressionHost, l: *mut List, mode: i32, _name: *const u8, message: *const u8, expr: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: specialize the loop once per invocation while preserving each mode.
    unsafe { match mode {
        0 => filter_map_list_mode::<0>(e, l, _name, message, expr, ret),
        1 => filter_map_list_mode::<1>(e, l, _name, message, expr, ret),
        2 => filter_map_list_mode::<2>(e, l, _name, message, expr, ret),
        3 => filter_map_list_mode::<3>(e, l, _name, message, expr, ret),
        _ => unreachable!(),
    } }
});
#[inline]
unsafe fn filter_map_dict_mode<const MODE: i32>(
    e: &ExpressionFrame<'_>,
    d: *mut Dict,
    _name: *const u8,
    message: *const u8,
    expr: *mut Value,
    ret: *mut Value,
) {
    // SAFETY: locked hash slots stay stable across callbacks; value/key temporaries follow the original cleanup branches.
    unsafe {
        if MODE == 2 {
            (*ret).kind = DICT;
            (*ret).data.dict = ptr::null_mut();
        }
        if d.is_null()
            || (MODE == 0 && value_check_lock(e, (*d).lock, message, crate::value::TV_TRANSLATE))
        {
            return;
        }
        let dest = if MODE == 2 {
            dict_alloc_ret(values(e), ret);
            (*ret).data.dict
        } else {
            ptr::null_mut()
        };
        let prev = (*d).lock;
        if prev == 0 {
            (*d).lock = 1;
        }
        crate::hashtab::reovim_hash_lock(ptr::addr_of_mut!((*d).table));
        each_dict(values(e), d, |_, di| {
            if MODE == 1
                && (value_check_lock(e, (*di).value.lock, message, crate::value::TV_TRANSLATE)
                    || (crate::value::typval_retired::reovim_value_readonly)(
                        (*di).flags,
                        message,
                        crate::value::TV_TRANSLATE,
                    ))
            {
                return false;
            }
            let key = e.variable(0);
            let key_string = ptr::addr_of!((*di).key).cast::<u8>();
            clear_value(values(e), key);
            (*key).kind = STRING;
            (*key).data.string = duplicate(values(e), key_string, garray::string_len(key_string));
            let mut newtv = core::mem::MaybeUninit::<Value>::uninit();
            let mut remove = false;
            let result = filter_map_one_mode::<MODE>(
                e,
                ptr::addr_of_mut!((*di).value),
                expr,
                newtv.as_mut_ptr(),
                &mut remove,
            );
            clear_value(values(e), key);
            if result == 0 || *e.did_emsg() != 0 {
                clear_value(values(e), newtv.as_mut_ptr());
                return false;
            }
            if MODE == 1 {
                clear_value(values(e), ptr::addr_of_mut!((*di).value));
                (*newtv.as_mut_ptr()).lock = 0;
                ptr::copy_nonoverlapping(newtv.as_ptr(), ptr::addr_of_mut!((*di).value), 1);
            } else if MODE == 2 {
                let result = dict_add_tv(
                    values(e),
                    dest,
                    key_string,
                    garray::string_len(key_string),
                    newtv.as_ptr(),
                );
                clear_value(values(e), newtv.as_mut_ptr());
                if result == 0 {
                    return false;
                }
            } else if MODE == 0 && remove {
                if crate::value::expression::evaluator::retired::hosts::reovim_expression_fixed_check((*di).flags, message, crate::value::TV_TRANSLATE)
                    || (crate::value::typval_retired::reovim_value_readonly)((*di).flags, message, crate::value::TV_TRANSLATE)
                {
                    return false;
                }
                dict_item_remove(values(e), d, di);
            }
            true
        });
        (crate::foundations::hashtab_retired::entry_hash_unlock)(ptr::addr_of_mut!((*d).table));
        (*d).lock = prev;
    }
}
expression!(filter_map_dict, reovim_filter_map_dict, (e: *const ExpressionHost, d: *mut Dict, mode: i32, _name: *const u8, message: *const u8, expr: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: select the Native mode once, preserving callback/ownership order.
    unsafe { match mode {
        0 => filter_map_dict_mode::<0>(e, d, _name, message, expr, ret),
        1 => filter_map_dict_mode::<1>(e, d, _name, message, expr, ret),
        2 => filter_map_dict_mode::<2>(e, d, _name, message, expr, ret),
        3 => filter_map_dict_mode::<3>(e, d, _name, message, expr, ret),
        _ => unreachable!(),
    } }
});
#[inline]
unsafe fn filter_map_blob_mode<const MODE: i32>(
    e: &ExpressionFrame<'_>,
    b: *mut Blob,
    expr: *mut Value,
    message: *const u8,
    ret: *mut Value,
) {
    // SAFETY: reread length/buffer after callbacks; overlapping removals preserve forward compaction and original index values.
    unsafe {
        if MODE == 2 {
            (*ret).kind = BLOB;
            (*ret).data.blob = ptr::null_mut();
        }
        if b.is_null()
            || (MODE == 0 && value_check_lock(e, (*b).lock, message, crate::value::TV_TRANSLATE))
        {
            return;
        }
        let dest = if MODE == 2 {
            blob_copy(values(e), b, ret);
            (*ret).data.blob
        } else {
            b
        };
        let key = e.variable(0);
        (*key).kind = NUMBER;
        let prev = (*b).lock;
        if prev == 0 {
            (*b).lock = 1;
        }
        let (mut i, mut index) = (0i32, 0i32);
        while i < (*b).array.len {
            let val = i64::from(*(*b).array.data.add(i as usize));
            let mut tv = Value {
                kind: NUMBER,
                lock: 0,
                data: Payload { number: val },
            };
            (*key).data.number = i64::from(index);
            let mut newtv = core::mem::MaybeUninit::<Value>::uninit();
            let mut remove = false;
            if filter_map_one_mode::<MODE>(e, &mut tv, expr, newtv.as_mut_ptr(), &mut remove) == 0
                || *e.did_emsg() != 0
            {
                break;
            }
            if MODE != 3 {
                let newp = newtv.as_mut_ptr();
                if !matches!((*newp).kind, NUMBER | BOOL) {
                    clear_value(values(e), newp);
                    (crate::value::typval_retired::reovim_value_message)(
                        c"E978: Invalid operation for Blob".as_ptr().cast(),
                    );
                    break;
                }
                if MODE != 0 {
                    let n = if (*newp).kind == BOOL {
                        i64::from((*newp).data.small)
                    } else {
                        (*newp).data.number
                    };
                    if n != val {
                        *(*dest).array.data.add(i as usize) = n as u8;
                    }
                } else if remove {
                    let p = (*b).array.data;
                    ptr::copy(
                        p.add(i as usize + 1),
                        p.add(i as usize),
                        ((*b).array.len - i - 1) as usize,
                    );
                    (*b).array.len -= 1;
                    i -= 1;
                }
            }
            index = index.wrapping_add(1);
            i += 1;
        }
        (*b).lock = prev;
    }
}
expression!(filter_map_blob, reovim_filter_map_blob, (e: *const ExpressionHost, b: *mut Blob, mode: i32, expr: *mut Value, message: *const u8, ret: *mut Value) -> (), {
    // SAFETY: select the Native mode once, preserving callback/ownership order.
    unsafe { match mode {
        0 => filter_map_blob_mode::<0>(e, b, expr, message, ret),
        1 => filter_map_blob_mode::<1>(e, b, expr, message, ret),
        2 => filter_map_blob_mode::<2>(e, b, expr, message, ret),
        3 => filter_map_blob_mode::<3>(e, b, expr, message, ret),
        _ => unreachable!(),
    } }
});
#[inline]
unsafe fn filter_map_string_mode<const MODE: i32>(
    e: &ExpressionFrame<'_>,
    string: *const u8,
    expr: *mut Value,
    ret: *mut Value,
) {
    // SAFETY: each temporary owns its cluster; callbacks and failure branches release the same values as C.
    unsafe {
        (*ret).kind = STRING;
        (*ret).data.string = ptr::null_mut();
        let key = e.variable(0);
        (*key).kind = NUMBER;
        let mut ga = core::mem::MaybeUninit::<GArray>::uninit();
        garray::reovim_ga_init(values(e).array(), ga.as_mut_ptr(), 1, 80);
        let mut ga = ga.assume_init();
        let mut p = string;
        let mut index = 0i32;
        while *p != 0 {
            let len = cluster(e, p);
            let mut tv = Value {
                kind: STRING,
                lock: 0,
                data: Payload {
                    string: duplicate(values(e), p, len),
                },
            };
            (*key).data.number = i64::from(index);
            let mut newtv = Value {
                kind: UNKNOWN,
                lock: 0,
                data: Payload { number: 0 },
            };
            let mut remove = false;
            if filter_map_one_inner::<MODE, true>(e, &mut tv, expr, &mut newtv, &mut remove, len)
                == 0
                || *e.did_emsg() != 0
            {
                clear_value(values(e), &mut newtv);
                clear_value(values(e), &mut tv);
                break;
            }
            let source = if MODE == 1 || MODE == 2 {
                if newtv.kind != STRING {
                    clear_value(values(e), &mut newtv);
                    clear_value(values(e), &mut tv);
                    (crate::value::typval_retired::reovim_value_message)(
                        c"E928: String required".as_ptr().cast(),
                    );
                    break;
                }
                newtv.data.string
            } else if MODE == 3 || !remove {
                tv.data.string
            } else {
                ptr::null_mut()
            };
            if !source.is_null() {
                // Filtering/foreach output is this frame's owned cluster, not the callback's v:val copy.
                let output_len = if MODE == 1 || MODE == 2 {
                    garray::string_len(source)
                } else {
                    len
                };
                garray::concat(values(e).array(), &mut ga, source, output_len);
            }
            clear_value(values(e), &mut newtv);
            clear_value(values(e), &mut tv);
            index = index.wrapping_add(1);
            p = p.add(len);
        }
        garray::reovim_ga_append(values(e).array(), &mut ga, 0);
        (*ret).data.string = ga.data;
    }
}
expression!(filter_map_string, reovim_filter_map_string, (e: *const ExpressionHost, string: *const u8, mode: i32, expr: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: select the Native mode once, preserving callback/ownership order.
    unsafe { match mode {
        0 => filter_map_string_mode::<0>(e, string, expr, ret),
        1 => filter_map_string_mode::<1>(e, string, expr, ret),
        2 => filter_map_string_mode::<2>(e, string, expr, ret),
        3 => filter_map_string_mode::<3>(e, string, expr, ret),
        _ => unreachable!(),
    } }
});
expression!(filter_map, reovim_filter_map, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value, mode: i32) -> (), {
    // SAFETY: save/restore v:key and v:val around all callbacks and merge the preexisting error state.
    unsafe {
        let name=match mode {1=>c"map()",2=>c"mapnew()",0=>c"filter()",_=>c"foreach()"}.as_ptr().cast();
        let message=match mode {1=>c"map() argument",2=>c"mapnew() argument",0=>c"filter() argument",_=>c"foreach() argument"}.as_ptr().cast();
        if mode!=2 && (*args).kind!=STRING { copy_temporary(values(e),args,ret); }
        if !matches!((*args).kind,BLOB|LIST|DICT|STRING) { (crate::value::typval_retired::reovim_value_string_error)(c"E1250: Argument of %s must be a List, String, Dictionary or Blob".as_ptr().cast(),name); return; }
        let expr=args.add(1); if (*expr).kind==UNKNOWN { return; }
        let mut saved_val=core::mem::MaybeUninit::<Value>::uninit(); let mut saved_key=core::mem::MaybeUninit::<Value>::uninit();
        crate::value::expression::evaluator::retired::hosts::reovim_expression_prepare_var(1,saved_val.as_mut_ptr()); crate::value::expression::evaluator::retired::hosts::reovim_expression_prepare_var(0,saved_key.as_mut_ptr()); let saved_error=*e.did_emsg(); *e.did_emsg()=0;
        match (*args).kind {
            DICT=>filter_map_dict(e,(*args).data.dict,mode,name,message,expr,ret),
            BLOB=>filter_map_blob(e,(*args).data.blob,mode,expr,message,ret),
            STRING=>{ let mut buf=[0u8;65]; let s=value_string(values(e),args,buf.as_mut_ptr()); filter_map_string(e,if s.is_null(){values(e).empty()}else{s},mode,expr,ret); },
            LIST=>filter_map_list(e,(*args).data.list,mode,name,message,expr,ret), _=>unreachable!(),
        }
        crate::value::expression::evaluator::retired::hosts::reovim_expression_restore_var(0,saved_key.as_mut_ptr()); crate::value::expression::evaluator::retired::hosts::reovim_expression_restore_var(1,saved_val.as_mut_ptr()); *e.did_emsg()|=saved_error;
    }
});
expression!(indexof_eval_expr, reovim_indexof_eval_expr, (e: *const ExpressionHost, expr: *mut Value) -> i64, {
    // SAFETY: arguments borrow v:key/v:val and the callback result is cleared after checked boolean conversion.
    unsafe {
        let mut args=core::mem::MaybeUninit::<[Value;3]>::uninit(); let argv=args.as_mut_ptr().cast::<Value>();
        ptr::copy_nonoverlapping(e.variable(0),argv,1); ptr::copy_nonoverlapping(e.variable(1),argv.add(1),1);
        let mut result=Value{kind:UNKNOWN,lock:0,data:Payload{number:0}};
        if crate::value::expression::evaluator::retired::hosts::expression_evaluate(expr,false,argv,2,&mut result)==0 { return 0; }
        let mut error=false; let found=value_number(values(e),&result,&mut error); clear_value(values(e),&mut result); if error {0}else{found}
    }
});
expression!(indexof_blob, reovim_indexof_blob, (e: *const ExpressionHost, b: *mut Blob, start: i64, expr: *mut Value) -> i64, {
    // SAFETY: callbacks can change the byte array; length and active bytes are reread on every iteration.
    unsafe {
        if b.is_null() { return -1; } let mut start=start; if start<0 { start=i64::from(blob_len(b)).wrapping_add(start).max(0); }
        let key=e.variable(0); let val=e.variable(1); (*key).kind=NUMBER; (*val).kind=NUMBER;
        let before=*e.called_emsg(); let mut idx=start;
        while idx<i64::from(blob_len(b)) {
            (*key).data.number=idx; (*val).data.number=i64::from(*(*b).array.data.add(idx as i32 as usize));
            if indexof_eval_expr(e,expr)!=0 { return idx; }
            if *e.called_emsg()!=before { return -1; } idx+=1;
        } -1
    }
});
expression!(indexof_list, reovim_indexof_list, (e: *const ExpressionHost, l: *mut List, start: i64, expr: *mut Value) -> i64, {
    // SAFETY: borrow nodes until callbacks return, then follow their current links; v:val retains its own copied reference.
    unsafe {
        if l.is_null() { return -1; } let mut idx=0; let mut item=first(l);
        if start!=0 { let mut n=start as i32; if n<0 { n=n.wrapping_add(list_len(l)); }
            if n<0 || n>=list_len(l) { n = -1; }
            idx=i64::from(n); item=if n== -1 {ptr::null_mut()}else{list_find(values(e),l,n)};
        }
        let key=e.variable(0); (*key).kind=NUMBER; let before=*e.called_emsg();
        while !item.is_null() {
            (*key).data.number=idx; let val=e.variable(1); copy_temporary(values(e),ptr::addr_of!((*item).value),val);
            let found=indexof_eval_expr(e,expr)!=0; clear_value(values(e),val);
            if found { return idx; }
            if *e.called_emsg()!=before { return -1; } item=(*item).next; idx=idx.wrapping_add(1);
        } -1
    }
});
expression!(f_indexof, reovim_f_indexof, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: optional dictionary and callback checks precede saved v:var state, which is restored on every dispatch return.
    unsafe {
        (*ret).data.number = -1;
        if tv_check_for_list_or_blob_arg(e,args,0)==0 || tv_check_for_string_or_func_arg(e,args,1)==0 || ((*args.add(2)).kind!=UNKNOWN && tv_check_for_dict_arg(e,args,2)==0) { return; }
        let expr=args.add(1);
        if ((*expr).kind==STRING && ((*expr).data.string.is_null() || *(*expr).data.string==0)) || ((*expr).kind==FUNC && (*expr).data.pointer.is_null()) { return; }
        let start=if (*args.add(2)).kind==DICT {dict_get_number(values(e),(*args.add(2)).data.dict,c"startidx".as_ptr().cast(),0)}else{0};
        let mut val=core::mem::MaybeUninit::<Value>::uninit(); let mut key=core::mem::MaybeUninit::<Value>::uninit();
        crate::value::expression::evaluator::retired::hosts::reovim_expression_prepare_var(1,val.as_mut_ptr()); crate::value::expression::evaluator::retired::hosts::reovim_expression_prepare_var(0,key.as_mut_ptr()); let error=*e.did_emsg(); *e.did_emsg()=0;
        (*ret).data.number=if (*args).kind==BLOB { indexof_blob(e,(*args).data.blob,start,expr) } else { indexof_list(e,(*args).data.list,start,expr) };
        crate::value::expression::evaluator::retired::hosts::reovim_expression_restore_var(0,key.as_mut_ptr()); crate::value::expression::evaluator::retired::hosts::reovim_expression_restore_var(1,val.as_mut_ptr()); *e.did_emsg()|=error;
    }
});
expression!(reduce_blob, reovim_reduce_blob, (e: *const ExpressionHost, args: *mut Value, expr: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: scalar callback argument ownership and the original error-counter stopping condition are retained.
    unsafe {
        let b=(*args).data.blob; let before=*e.called_emsg(); let mut index=0;
        if (*args.add(2)).kind==UNKNOWN {
            if blob_len(b)==0 { (crate::value::typval_retired::reovim_value_string_error)(c"E998: Reduce of an empty %s with no initial value".as_ptr().cast(),c"Blob".as_ptr().cast()); return; }
            let initial=Value{kind:NUMBER,lock:0,data:Payload{number:i64::from(*(*b).array.data)}}; copy_temporary(values(e),&initial,ret); index=1;
        } else { if tv_check_for_number_arg(e,args,2)==0 { return; } copy_temporary(values(e),args.add(2),ret); }
        while index<blob_len(b) {
            let mut argv=core::mem::MaybeUninit::<[Value;3]>::uninit(); let ap=argv.as_mut_ptr().cast::<Value>(); ptr::copy_nonoverlapping(ret,ap,1);
            ptr::write(ap.add(1),Value{kind:NUMBER,lock:0,data:Payload{number:i64::from(*(*b).array.data.add(index as usize))}});
            if crate::value::expression::evaluator::retired::hosts::expression_evaluate(expr,true,ap,2,ret)==0 || *e.called_emsg()!=before { return; } index+=1;
        }
    }
});
expression!(reduce_list, reovim_reduce_list, (e: *const ExpressionHost, args: *mut Value, expr: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: fixed list lock prevents mutation during callbacks; accumulator ownership moves through the borrowed argv frame.
    unsafe {
        let l=(*args).data.list; let before=*e.called_emsg(); let mut item=first(l);
        if (*args.add(2)).kind==UNKNOWN {
            if list_len(l)==0 { (crate::value::typval_retired::reovim_value_string_error)(c"E998: Reduce of an empty %s with no initial value".as_ptr().cast(),c"List".as_ptr().cast()); return; }
            copy_temporary(values(e),ptr::addr_of!((*item).value),ret); item=(*item).next;
        } else { copy_temporary(values(e),args.add(2),ret); }
        if l.is_null() { return; } let prev=(*l).lock; (*l).lock=2;
        while !item.is_null() {
            let mut argv=core::mem::MaybeUninit::<[Value;3]>::uninit(); let ap=argv.as_mut_ptr().cast::<Value>();
            ptr::copy_nonoverlapping(ret,ap,1); ptr::copy_nonoverlapping(ptr::addr_of!((*item).value),ap.add(1),1); (*ret).kind=UNKNOWN;
            let result=crate::value::expression::evaluator::retired::hosts::expression_evaluate(expr,true,ap,2,ret); clear_value(values(e),ap);
            if result==0 || *e.called_emsg()!=before { break; } item=(*item).next;
        }
        (*l).lock=prev;
    }
});
expression!(reduce_string, reovim_reduce_string, (e: *const ExpressionHost, args: *mut Value, expr: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: each owned cluster and old accumulator is released after callback evaluation, preserving error exits.
    unsafe {
        let mut buf=[0u8;65]; let p=value_string(values(e),args,buf.as_mut_ptr()); let mut p=if p.is_null(){values(e).empty()}else{p}; let before=*e.called_emsg();
        if (*args.add(2)).kind==UNKNOWN {
            if *p==0 { (crate::value::typval_retired::reovim_value_string_error)(c"E998: Reduce of an empty %s with no initial value".as_ptr().cast(),c"String".as_ptr().cast()); return; }
            let len=cluster(e,p); ptr::write(ret,Value{kind:STRING,lock:0,data:Payload{string:duplicate(values(e),p,len)}}); p=p.add(len);
        } else { if tv_check_for_string_arg(e,args,2)==0 { return; } copy_temporary(values(e),args.add(2),ret); }
        while *p!=0 {
            let mut argv=core::mem::MaybeUninit::<[Value;3]>::uninit(); let ap=argv.as_mut_ptr().cast::<Value>(); ptr::copy_nonoverlapping(ret,ap,1); let len=cluster(e,p);
            ptr::write(ap.add(1),Value{kind:STRING,lock:0,data:Payload{string:duplicate(values(e),p,len)}});
            let result=crate::value::expression::evaluator::retired::hosts::expression_evaluate(expr,true,ap,2,ret); clear_value(values(e),ap); clear_value(values(e),ap.add(1));
            if result==0 || *e.called_emsg()!=before { break; } p=p.add(len);
        }
    }
});
expression!(f_reduce, reovim_f_reduce, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: callback name validation and type dispatch retain the original argument conversion/error order.
    unsafe {
        if !matches!((*args).kind,STRING|LIST|BLOB) { (crate::value::typval_retired::reovim_value_message)(c"E1098: String, List or Blob required".as_ptr().cast()); return; }
        let expr=args.add(1); let mut buf=[0u8;65];
        let name=match (*expr).kind {FUNC=>(*expr).data.string,PARTIAL=>crate::value::expression::evaluator::retired::hosts::expression_partial_name((*expr).data.pointer),_=>{let s=value_string(values(e),expr,buf.as_mut_ptr());if s.is_null(){values(e).empty()}else{s}}};
        if name.is_null() || *name==0 { (crate::value::typval_retired::reovim_value_message)(c"E1132: Missing function argument".as_ptr().cast()); return; }
        match (*args).kind {LIST=>reduce_list(e,args,expr,ret),STRING=>reduce_string(e,args,expr,ret),BLOB=>reduce_blob(e,args,expr,ret),_=>unreachable!()}
    }
});

expression!(f_extend, reovim_f_extend, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {unsafe {extend(e,args,ret,c"extend() argument".as_ptr().cast_mut().cast(),false);}});

expression!(f_extendnew, reovim_f_extendnew, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {unsafe {extend(e,args,ret,c"extendnew() argument".as_ptr().cast_mut().cast(),true);}});

expression!(f_filter, reovim_f_filter, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {unsafe {filter_map(e,args,ret,0);}});

expression!(f_map, reovim_f_map, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {unsafe {filter_map(e,args,ret,1);}});

expression!(f_mapnew, reovim_f_mapnew, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {unsafe {filter_map(e,args,ret,2);}});

expression!(f_foreach, reovim_f_foreach, (e: *const ExpressionHost, args: *mut Value, ret: *mut Value) -> (), {unsafe {filter_map(e,args,ret,3);}});

pub use crate::value::abi_types::EvalFuncData;

macro_rules! list_builtin_entry {
    ($c_name:literal, $entry:ident, $reovim:ident) => {
        /// # Safety
        /// Retains Neovim's `eval/list.c` VimLFunc C entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry(
            argvars: *mut Value,
            rettv: *mut Value,
            _fptr: EvalFuncData,
        ) {
            unsafe { $reovim(&raw const reovim_expression_host, argvars, rettv) }
        }
    };
}

list_builtin_entry!("f_filter", entry_f_filter, reovim_f_filter);
list_builtin_entry!("f_map", entry_f_map, reovim_f_map);
list_builtin_entry!("f_mapnew", entry_f_mapnew, reovim_f_mapnew);
list_builtin_entry!("f_foreach", entry_f_foreach, reovim_f_foreach);
list_builtin_entry!("f_add", entry_f_add, reovim_f_add);
list_builtin_entry!("f_count", entry_f_count, reovim_f_count);
list_builtin_entry!("f_extend", entry_f_extend, reovim_f_extend);
list_builtin_entry!("f_extendnew", entry_f_extendnew, reovim_f_extendnew);
list_builtin_entry!("f_insert", entry_f_insert, reovim_f_insert);
list_builtin_entry!("f_remove", entry_f_remove, reovim_f_remove);
list_builtin_entry!("f_reverse", entry_f_reverse, reovim_f_reverse);

macro_rules! expr_entry {
    ($c:literal, $name:ident, $target:ident, ($($arg:ident : $ty:ty),* $(,)?) -> $ret:ty) => {
        /// # Safety
        /// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { $target(&raw const reovim_expression_host $(, $arg)*) }
        }
    };
}
expr_entry!("tv_list_join", entry_tv_list_join, reovim_tv_list_join, (gap: *mut GArray, l: *mut List, sep: *const u8) -> i32);
expr_entry!("tv_list_remove", entry_tv_list_remove, reovim_tv_list_remove, (args: *mut Value, ret: *mut Value, message: *const u8) -> ());
expr_entry!("tv_dict_watcher_add", entry_tv_dict_watcher_add, reovim_tv_dict_watcher_add, (d: *mut Dict, pattern: *const u8, len: usize, cb: *const Callback) -> ());
expr_entry!("tv_callback_equal", entry_tv_callback_equal, reovim_tv_callback_equal, (one: *const Callback, two: *const Callback) -> bool);
expr_entry!("callback_free", entry_callback_free, reovim_callback_free, (cb: *mut Callback) -> ());
expr_entry!("callback_put", entry_callback_put, reovim_callback_put, (cb: *mut Callback, tv: *mut Value) -> ());
expr_entry!("callback_copy", entry_callback_copy, reovim_callback_copy, (dest: *mut Callback, src: *mut Callback) -> ());
expr_entry!("callback_to_string", entry_callback_to_string, reovim_callback_to_string, (cb: *mut Callback, arena: *mut c_void) -> *mut u8);
expr_entry!("tv_dict_watcher_remove", entry_tv_dict_watcher_remove, reovim_tv_dict_watcher_remove, (d: *mut Dict, pattern: *const u8, len: usize, cb: *const Callback) -> bool);
expr_entry!("tv_dict_watcher_notify", entry_tv_dict_watcher_notify, reovim_tv_dict_watcher_notify, (d: *mut Dict, key: *const u8, new_value: *mut Value, old_value: *mut Value) -> ());
expr_entry!("tv_dict_remove", entry_tv_dict_remove, reovim_tv_dict_remove, (args: *mut Value, ret: *mut Value, message: *const u8) -> ());
expr_entry!("tv_check_lock", entry_tv_check_lock, reovim_tv_check_lock, (tv: *const Value, name: *const u8, len: usize) -> bool);
expr_entry!("value_check_lock", entry_value_check_lock, reovim_value_check_lock, (lock: i32, name: *const u8, name_len: usize) -> bool);
expr_entry!("tv_check_str_or_nr", entry_tv_check_str_or_nr, reovim_tv_check_str_or_nr, (tv: *const Value) -> bool);
expr_entry!("tv_check_num", entry_tv_check_num, reovim_tv_check_num, (tv: *const Value) -> bool);
expr_entry!("tv_check_str", entry_tv_check_str, reovim_tv_check_str, (tv: *const Value) -> bool);
expr_entry!("tv_get_lnum", entry_tv_get_lnum, reovim_tv_get_lnum, (tv: *const Value) -> i32);
expr_entry!("tv_get_lnum_buf", entry_tv_get_lnum_buf, reovim_tv_get_lnum_buf, (tv: *const Value, buf: *const c_void) -> i32);
expr_entry!("tv_check_for_string_arg", entry_tv_check_for_string_arg, reovim_tv_check_for_string_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_nonempty_string_arg", entry_tv_check_for_nonempty_string_arg, reovim_tv_check_for_nonempty_string_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_number_arg", entry_tv_check_for_number_arg, reovim_tv_check_for_number_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_float_or_nr_arg", entry_tv_check_for_float_or_nr_arg, reovim_tv_check_for_float_or_nr_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_bool_arg", entry_tv_check_for_bool_arg, reovim_tv_check_for_bool_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_opt_bool_arg", entry_tv_check_for_opt_bool_arg, reovim_tv_check_for_opt_bool_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_blob_arg", entry_tv_check_for_blob_arg, reovim_tv_check_for_blob_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_list_arg", entry_tv_check_for_list_arg, reovim_tv_check_for_list_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_dict_arg", entry_tv_check_for_dict_arg, reovim_tv_check_for_dict_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_nonnull_dict_arg", entry_tv_check_for_nonnull_dict_arg, reovim_tv_check_for_nonnull_dict_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_string_or_number_arg", entry_tv_check_for_string_or_number_arg, reovim_tv_check_for_string_or_number_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_string_or_list_arg", entry_tv_check_for_string_or_list_arg, reovim_tv_check_for_string_or_list_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_string_or_list_or_blob_arg", entry_tv_check_for_string_or_list_or_blob_arg, reovim_tv_check_for_string_or_list_or_blob_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_string_or_func_arg", entry_tv_check_for_string_or_func_arg, reovim_tv_check_for_string_or_func_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_list_or_blob_arg", entry_tv_check_for_list_or_blob_arg, reovim_tv_check_for_list_or_blob_arg, (args: *const Value, idx: i32) -> i32);
