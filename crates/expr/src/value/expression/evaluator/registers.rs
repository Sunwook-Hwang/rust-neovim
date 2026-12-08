//! Register builtins own argument decoding, value construction and temporary strings.
use self::registers_funcs_retired::reg_recorded;
use super::*;
use crate::allocation::reovim_xstrdup as duplicate;
use crate::value::expression::text;
use reovim_features::safe_facade::{DictMut, DictRef};

const VIM_REGISTER: i32 = 32;
const GREG_EXPR_SRC: i32 = 2;
const GREG_LIST: i32 = 4;
const MCHAR: i32 = 0;
const MLINE: i32 = 1;
const MBLOCK: i32 = 2;
const MAUTO: i32 = -1;
const RECORDED: *const i32 = reg_recorded.get().cast_const().cast();

fn getreg_get_regname(args: &mut Value) -> i32 {
    // SAFETY: `args` is a live `Value` and `VIM_REGISTER` slot is initialized on the main thread.
    unsafe {
        let mut buf = [0u8; 65];
        let name = if args.kind != UNKNOWN {
            let p = crate::value::reovim_tv_get_string_buf_chk(args, buf.as_mut_ptr());
            if p.is_null() {
                return 0;
            }
            p
        } else {
            let p = crate::value::reovim_tv_get_string_buf_chk(
                ptr::addr_of_mut!(
                    (*crate::value::expression::evaluator::eval_host::variable_slot(VIM_REGISTER))
                        .value
                ),
                buf.as_mut_ptr(),
            );
            if p.is_null() {
                crate::value::host::empty()
            } else {
                p
            }
        };
        if *name == 0 {
            i32::from(b'"')
        } else {
            i32::from(*name)
        }
    }
}

pub(crate) unsafe fn reovim_f_getreg(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        let mut expression = 0;
        let mut as_list = false;
        let name = getreg_get_regname(&mut *args);
        if name == 0 {
            return;
        }
        if (*args).kind != UNKNOWN && (*args.add(1)).kind != UNKNOWN {
            let mut error = false;
            expression = crate::value::reovim_tv_get_number_chk(args.add(1), &mut error) as i32;
            if !error && (*args.add(2)).kind != UNKNOWN {
                as_list = crate::value::reovim_tv_get_number_chk(args.add(2), &mut error) != 0;
            }
            if error {
                return;
            }
        }
        let flags = if expression != 0 { GREG_EXPR_SRC } else { 0 };
        if as_list {
            (*ret).kind = LIST;
            let mut list =
                funcs_retired::native::get_reg_contents(name, flags | GREG_LIST).cast::<List>();
            if list.is_null() {
                list = crate::value::reovim_tv_list_alloc(0);
            }
            (*ret).data.list = list;
            (*list).refs += 1;
        } else {
            (*ret).kind = STRING;
            (*ret).data.string = funcs_retired::native::get_reg_contents(name, flags).cast();
        }
    }
}

pub(crate) unsafe fn reovim_f_getregtype(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        (*ret).kind = STRING;
        (*ret).data.string = ptr::null_mut();
        let name = getreg_get_regname(&mut *args);
        if name == 0 {
            return;
        }
        let mut width = 0;
        let mut buf = [0u8; 67];
        let kind = funcs_retired::native::get_reg_type(name, &mut width);
        funcs_retired::native::format_reg_type(kind, width, buf.as_mut_ptr(), 67);
        (*ret).data.string = duplicate(buf.as_ptr());
    }
}

/// Pure Safe Rust parser for register yank type specs (`"v"`, `"c"`, `"V"`, `"l"`, `"b[N]"`, `"\x16[N]"`).
/// Returns `(kind, optional_width, consumed_bytes)`.
pub(crate) fn parse_yank_type(bytes: &[u8]) -> Option<(i32, Option<i32>, usize)> {
    let &first = bytes.first()?;
    match first {
        b'v' | b'c' => Some((MCHAR, None, 1)),
        b'V' | b'l' => Some((MLINE, None, 1)),
        b'b' | 22 => {
            if bytes.get(1).is_some_and(u8::is_ascii_digit) {
                let mut val: i64 = 0;
                let mut end = 1;
                while end < bytes.len() && bytes[end].is_ascii_digit() {
                    val = val
                        .saturating_mul(10)
                        .saturating_add(i64::from(bytes[end] - b'0'));
                    end += 1;
                }
                let width = (val.min(i64::from(i32::MAX)) as i32).wrapping_sub(1);
                Some((MBLOCK, Some(width), end))
            } else {
                Some((MBLOCK, None, 1))
            }
        }
        _ => None,
    }
}

/// Pure Safe Rust formatter for `getreginfo().regtype` (`"v"`, `"V"`, or `"\x16<width+1>"`).
/// Returns `None` for invalid/uninitialized register kind (`-1`).
pub fn format_regtype_bytes(kind: i32, width: i32, out: &mut [u8; 67]) -> Option<usize> {
    out[0] = 0;
    if kind == MLINE {
        out[0] = b'V';
        out[1] = 0;
        Some(1)
    } else if kind == MCHAR {
        out[0] = b'v';
        out[1] = 0;
        Some(1)
    } else if kind == MBLOCK {
        out[0] = 22;
        let number = width.wrapping_add(1);
        let mut digits = [0u8; 11];
        let mut end = digits.len();
        let mut magnitude = number.unsigned_abs();
        loop {
            end -= 1;
            digits[end] = b'0' + (magnitude % 10) as u8;
            magnitude /= 10;
            if magnitude == 0 {
                break;
            }
        }
        if number < 0 {
            end -= 1;
            digits[end] = b'-';
        }
        let len = digits.len() - end;
        out[1..1 + len].copy_from_slice(&digits[end..]);
        out[1 + len] = 0;
        Some(1 + len)
    } else if kind == MAUTO {
        None
    } else {
        Some(0)
    }
}

pub(crate) unsafe fn reovim_f_getreginfo(args: *mut Value, ret: *mut Value) {
    // SAFETY: Caller passes valid `args` and `ret` typval pointers on the editor main thread.
    unsafe {
        let mut name = getreg_get_regname(&mut *args);
        if name == 0 {
            return;
        }
        if name == i32::from(b'@') {
            name = i32::from(b'"');
        }
        crate::value::reovim_tv_dict_alloc_ret(ret);
        let mut dict = DictMut::from_mut_ptr((*ret).data.dict).expect("dict_alloc_ret non-null");
        let list =
            funcs_retired::native::get_reg_contents(name, GREG_EXPR_SRC | GREG_LIST).cast::<List>();
        if list.is_null() {
            return;
        }
        dict.add_list_ptr("regcontents", list);
        let mut buf = [0u8; 67];
        let mut width = 0;
        let kind = funcs_retired::native::get_reg_type(name, &mut width);
        if format_regtype_bytes(kind, width, &mut buf).is_none() {
            std::process::abort();
        }
        dict.add_cstr_ptr("regtype", buf.as_ptr());
        let unnamed = registers_funcs_retired::unnamed_name() as u8;
        if name == i32::from(b'"') {
            dict.add_single_byte_str("points_to", unnamed);
        } else {
            crate::value::reovim_tv_dict_add_bool(
                dict.as_mut_ptr(),
                c"isunnamed".as_ptr().cast(),
                9,
                i32::from(name == i32::from(unnamed)),
            );
        }
    }
}

fn return_register(name: i32, ret: &mut Value) {
    let buf = [name as u8, 0];
    ret.kind = STRING;
    // SAFETY: `buf` is a valid 2-byte NUL-terminated string allocated on the stack.
    ret.data.string = unsafe { duplicate(buf.as_ptr()) };
}

pub(crate) unsafe fn reovim_f_reg_executing(_args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies a valid mutable `ret` Value.
    let ret = unsafe { &mut *ret };
    return_register(reovim_base::editor_globals::reg_executing(), ret);
}

pub(crate) unsafe fn reovim_f_reg_recording(_args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies a valid mutable `ret` Value.
    let ret = unsafe { &mut *ret };
    return_register(reovim_base::editor_globals::reg_recording(), ret);
}

pub(crate) unsafe fn reovim_f_reg_recorded(_args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies a valid mutable `ret` Value; `RECORDED` is a main-thread global.
    let (recorded, ret) = unsafe { (*RECORDED, &mut *ret) };
    return_register(recorded, ret);
}

pub(crate) unsafe fn reovim_f_setreg(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value on the main thread.
    unsafe {
        let mut append = false;
        let mut width = -1;
        let mut kind = MAUTO;
        (*ret).data.number = 1;
        let mut namebuf = [0u8; 65];
        let nameptr = crate::value::reovim_tv_get_string_buf_chk(args, namebuf.as_mut_ptr());
        if nameptr.is_null() {
            return;
        }
        let mut name = *nameptr as i8;
        if name == 0 || name == b'@' as i8 {
            name = b'"' as i8;
        }
        let mut contents = ptr::null();
        let mut point = 0i8;
        let mut regtype_buf = [0u8; 65];
        let mut pointbuf = [0u8; 65];
        if (*args.add(1)).kind == DICT {
            let d_ptr = (*args.add(1)).data.dict;
            if d_ptr.is_null() || (*d_ptr).table.used == 0 {
                let mut lines = [ptr::null_mut(); 2];
                funcs_retired::native::write_reg_contents_lst(
                    i32::from(name),
                    lines.as_mut_ptr(),
                    false,
                    MAUTO,
                    -1,
                );
                return;
            }
            let d = DictRef::from_ptr(d_ptr).expect("checked non-null dict");
            if let Some(val) = d.find("regcontents") {
                contents = val.as_raw();
            }
            let mut option = d.get_string_raw(c"regtype", false, regtype_buf.as_mut_ptr());
            if !option.is_null() {
                let bytes = core::ffi::CStr::from_ptr(option.cast()).to_bytes();
                match parse_yank_type(bytes) {
                    Some((parsed_kind, parsed_width, consumed)) if consumed == bytes.len() => {
                        kind = parsed_kind;
                        if let Some(w) = parsed_width {
                            width = w;
                        }
                    }
                    _ => {
                        (crate::value::typval_retired::reovim_value_string_error)(
                            c"E475: Invalid value for argument %s".as_ptr().cast(),
                            c"value".as_ptr().cast(),
                        );
                        return;
                    }
                }
            }
            if name == b'"' as i8 {
                option = d.get_string_raw(c"points_to", false, pointbuf.as_mut_ptr());
                if !option.is_null() {
                    point = *option as i8;
                    name = point;
                }
            } else if d.get_number_def(c"isunnamed", 0) != 0 {
                point = name;
            }
        } else {
            contents = args.add(1);
        }
        let mut set_unnamed = false;
        if (*args.add(2)).kind != UNKNOWN {
            if kind != MAUTO {
                (crate::value::typval_retired::reovim_value_string_error)(
                    c"E118: Too many arguments for function: %s".as_ptr().cast(),
                    c"setreg".as_ptr().cast(),
                );
                return;
            }
            let mut optionbuf = [0u8; 65];
            let option =
                crate::value::reovim_tv_get_string_buf_chk(args.add(2), optionbuf.as_mut_ptr());
            if option.is_null() {
                return;
            }
            let bytes = core::ffi::CStr::from_ptr(option.cast()).to_bytes();
            let mut i = 0;
            while i < bytes.len() {
                match bytes[i] {
                    b'a' | b'A' => {
                        append = true;
                        i += 1;
                    }
                    b'u' | b'"' => {
                        set_unnamed = true;
                        i += 1;
                    }
                    _ => {
                        if let Some((parsed_kind, parsed_width, consumed)) =
                            parse_yank_type(&bytes[i..])
                        {
                            kind = parsed_kind;
                            if let Some(w) = parsed_width {
                                width = w;
                            }
                            i += consumed;
                        } else {
                            i += 1;
                        }
                    }
                }
            }
        }
        if !contents.is_null() && (*contents).kind == LIST {
            let list = (*contents).data.list;
            let len = if list.is_null() { 0 } else { (*list).len } as usize;
            let lines =
                crate::allocation::xmalloc(core::mem::size_of::<*mut u8>() * ((len + 1) * 2))
                    .cast::<*mut u8>();
            let mut output = lines;
            let allocated = lines.add(len + 2);
            let mut next_allocated = allocated;
            let mut item = if list.is_null() {
                ptr::null_mut()
            } else {
                (*list).first
            };
            let mut failed = false;
            while !item.is_null() {
                let mut buf = [0u8; 65];
                let text = crate::value::reovim_tv_get_string_buf_chk(
                    ptr::addr_of!((*item).value),
                    buf.as_mut_ptr(),
                );
                *output = text.cast_mut();
                if text.is_null() {
                    failed = true;
                    break;
                }
                if text == buf.as_ptr() {
                    *next_allocated = duplicate(text);
                    *output = *next_allocated;
                    next_allocated = next_allocated.add(1);
                }
                output = output.add(1);
                item = (*item).next;
            }
            if !failed {
                *output = ptr::null_mut();
                funcs_retired::native::write_reg_contents_lst(
                    i32::from(name),
                    lines,
                    append,
                    kind,
                    width,
                );
            }
            while next_allocated > allocated {
                next_allocated = next_allocated.sub(1);
                crate::allocation::xfree((*next_allocated).cast());
            }
            crate::allocation::xfree(lines.cast());
        } else if !contents.is_null() {
            let mut buf = [0u8; 65];
            let text = crate::value::reovim_tv_get_string_buf_chk(contents, buf.as_mut_ptr());
            if text.is_null() {
                return;
            }
            funcs_retired::native::write_reg_contents_ex(
                i32::from(name),
                text,
                garray::string_len(text) as isize,
                append,
                kind,
                width,
            );
        }
        if point != 0 {
            registers_funcs_retired::select_yank(i32::from(point));
        }
        (*ret).data.number = 0;
        if set_unnamed {
            funcs_retired::native::op_reg_set_previous(name);
        }
    }
}

#[path = "registers_funcs_retired.rs"]
pub(crate) mod registers_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{MBLOCK, MCHAR, MLINE, parse_yank_type};

    #[test]
    fn parse_yank_type_handles_char_line_and_block_widths() {
        assert_eq!(parse_yank_type(b""), None);
        assert_eq!(parse_yank_type(b"x"), None);
        assert_eq!(parse_yank_type(b"v"), Some((MCHAR, None, 1)));
        assert_eq!(parse_yank_type(b"c"), Some((MCHAR, None, 1)));
        assert_eq!(parse_yank_type(b"V"), Some((MLINE, None, 1)));
        assert_eq!(parse_yank_type(b"l"), Some((MLINE, None, 1)));
        assert_eq!(parse_yank_type(b"b"), Some((MBLOCK, None, 1)));
        assert_eq!(parse_yank_type(b"\x16"), Some((MBLOCK, None, 1)));
        assert_eq!(parse_yank_type(b"b10"), Some((MBLOCK, Some(9), 3)));
        assert_eq!(parse_yank_type(b"\x164a"), Some((MBLOCK, Some(3), 2)));
    }
}
