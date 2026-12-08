//! Register builtins own argument decoding, value construction and temporary strings.
use self::registers_funcs_retired::reg_recorded;
use super::*;
use crate::value::expression::text;
use reovim_features::safe_facade::DictRef;

const VIM_REGISTER: i32 = 32;
const GREG_EXPR_SRC: i32 = 2;
const GREG_LIST: i32 = 4;
const MCHAR: i32 = 0;
const MLINE: i32 = 1;
const MBLOCK: i32 = 2;
const MAUTO: i32 = -1;
const RECORDED: *const i32 = reg_recorded.get().cast_const().cast();

enum RegContents {
    Text(*mut u8),
    List(Option<&'static mut List>),
}

enum RegWrite<'a> {
    Skip,
    List(&'a mut [*mut u8]),
    Text(&'a [u8]),
}

fn reg_contents(name: i32, flags: i32, as_list: bool) -> RegContents {
    let query_flags = if as_list { flags | GREG_LIST } else { flags };
    // SAFETY: `get_reg_contents` returns null, a C-allocated NUL-terminated string,
    // or a live `List` pointer when `GREG_LIST` is set on the editor main thread.
    unsafe {
        let raw = funcs_retired::native::get_reg_contents(name, query_flags);
        if as_list {
            RegContents::List(raw.cast::<List>().as_mut())
        } else {
            RegContents::Text(raw.cast())
        }
    }
}

fn reg_type(name: i32) -> (i32, i32) {
    let mut width = 0;
    // SAFETY: `width` is a live writable `i32` on the editor main thread.
    let kind = unsafe { funcs_retired::native::get_reg_type(name, &mut width) };
    (kind, width)
}

fn getreg_get_regname(arg0: Option<&Value>) -> i32 {
    let mut buf = [0u8; 65];
    let byte = if let Some(arg) = arg0 {
        let Some(s) = safe_tv::get_string_buf(arg, &mut buf) else {
            return 0;
        };
        s.to_bytes().first().copied().unwrap_or(0)
    } else {
        // SAFETY: `VIM_REGISTER` is a valid index into the initialized main-thread `v:` table.
        let val = unsafe { &(*eval_host::variable_slot(VIM_REGISTER)).value };
        safe_tv::get_string_buf(val, &mut buf)
            .and_then(|s| s.to_bytes().first().copied())
            .unwrap_or(0)
    };
    if byte == 0 {
        i32::from(b'"')
    } else {
        i32::from(byte)
    }
}

pub(crate) fn reovim_f_getreg(args: &mut [Value], ret: &mut Value) {
    let name = getreg_get_regname(args.first());
    if name == 0 {
        return;
    }
    let mut expression = 0;
    let mut as_list = false;
    if let Some(arg1) = args.get(1) {
        let (val, error) = safe_tv::get_number_checked(arg1);
        expression = val as i32;
        if error {
            return;
        }
        if let Some(arg2) = args.get(2) {
            let (flag, error2) = safe_tv::get_number_checked(arg2);
            as_list = flag != 0;
            if error2 {
                return;
            }
        }
    }
    let flags = if expression != 0 { GREG_EXPR_SRC } else { 0 };
    match reg_contents(name, flags, as_list) {
        RegContents::List(Some(list)) => {
            ret.kind = LIST;
            ret.data.list = list;
            list.refs += 1;
        }
        RegContents::List(None) => {
            let _ = ValueMut::from_value(ret).alloc_list(0);
        }
        RegContents::Text(text) => {
            ValueMut::from_value(ret).set_owned_string(text);
        }
    }
}

pub(crate) fn reovim_f_getregtype(args: &mut [Value], ret: &mut Value) {
    ValueMut::from_value(ret).set_empty_string();
    let name = getreg_get_regname(args.first());
    if name == 0 {
        return;
    }
    let (kind, width) = reg_type(name);
    let mut buf = [0u8; 67];
    let len = format_regtype_bytes(kind, width, &mut buf).unwrap_or(0);
    ValueMut::from_value(ret).set_bytes(&buf[..len]);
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

pub(crate) fn reovim_f_getreginfo(args: &mut [Value], ret: &mut Value) {
    let mut name = getreg_get_regname(args.first());
    if name == 0 {
        return;
    }
    if name == i32::from(b'@') {
        name = i32::from(b'"');
    }
    let Some(dict) = Dict::alloc_new(1) else {
        return;
    };
    ret.kind = DICT;
    ret.data.dict = dict;
    let RegContents::List(Some(list)) = reg_contents(name, GREG_EXPR_SRC, true) else {
        return;
    };
    dict.add_list(b"regcontents", list);
    let mut buf = [0u8; 67];
    let (kind, width) = reg_type(name);
    let Some(len) = format_regtype_bytes(kind, width, &mut buf) else {
        std::process::abort();
    };
    dict.add_allocated_string(b"regtype", duplicate_bytes(&buf[..len]));
    let unnamed = registers_funcs_retired::unnamed_name() as u8;
    if name == i32::from(b'"') {
        dict.add_allocated_string(b"points_to", duplicate_bytes(&[unnamed]));
    } else {
        dict.add_bool(b"isunnamed", i32::from(name == i32::from(unnamed)));
    }
}

fn return_register(name: i32, ret: &mut Value) {
    let byte = name as u8;
    let slice: &[u8] = if byte == 0 { &[] } else { &[byte] };
    ValueMut::from_value(ret).set_bytes(slice);
}

pub(crate) fn reovim_f_reg_executing(ret: &mut Value) {
    return_register(reovim_base::editor_globals::reg_executing(), ret);
}

pub(crate) fn reovim_f_reg_recording(ret: &mut Value) {
    return_register(reovim_base::editor_globals::reg_recording(), ret);
}

pub(crate) fn reovim_f_reg_recorded(ret: &mut Value) {
    // SAFETY: `RECORDED` is a main-thread editor global.
    let recorded = unsafe { *RECORDED };
    return_register(recorded, ret);
}

fn parse_setreg_options(bytes: &[u8], kind: &mut i32, width: &mut i32) -> (bool, bool) {
    let mut append = false;
    let mut set_unnamed = false;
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
                if let Some((parsed_kind, parsed_width, consumed)) = parse_yank_type(&bytes[i..]) {
                    *kind = parsed_kind;
                    if let Some(w) = parsed_width {
                        *width = w;
                    }
                    i += consumed;
                } else {
                    i += 1;
                }
            }
        }
    }
    (append, set_unnamed)
}

pub(crate) fn reovim_f_setreg(args: &mut [Value], ret: &mut Value) {
    let mut append = false;
    let mut width = -1;
    let mut kind = MAUTO;
    ValueMut::from_value(ret).set_number(1);
    let mut namebuf = [0u8; 65];
    let Some(name_cstr) = safe_tv::get_string_buf(&args[0], &mut namebuf) else {
        return;
    };
    let mut name = name_cstr.to_bytes().first().copied().unwrap_or(0) as i8;
    if name == 0 || name == b'@' as i8 {
        name = b'"' as i8;
    }

    let mut point = 0i8;
    let mut set_unnamed = false;
    let mut regtype_buf = [0u8; 65];
    let mut pointbuf = [0u8; 65];
    let mut empty_lines = [ptr::null_mut(); 2];
    let mut owned_strings: Vec<Vec<u8>> = Vec::new();
    let mut line_ptrs: Vec<*mut u8> = Vec::new();
    let mut text_buf = [0u8; 65];

    let empty_dict =
        args[1].kind == DICT && safe_tv::dict_ref(&args[1]).is_none_or(|d| d.table.used == 0);

    let write_op = if empty_dict {
        RegWrite::List(&mut empty_lines)
    } else {
        let mut contents = None;
        if let Some(dict) = safe_tv::dict_ref(&args[1]) {
            let d = DictRef::from_ref(dict);
            if let Some(val) = d.find("regcontents") {
                contents = Some(val.as_raw());
            }
            if let Some(regtype_val) = d.find("regtype") {
                let bytes = safe_tv::get_string_buf(regtype_val.as_raw(), &mut regtype_buf)
                    .map_or(&b""[..], CStr::to_bytes);
                match parse_yank_type(bytes) {
                    Some((parsed_kind, parsed_width, consumed)) if consumed == bytes.len() => {
                        kind = parsed_kind;
                        if let Some(w) = parsed_width {
                            width = w;
                        }
                    }
                    _ => {
                        safe_tv::emit_string_error(
                            c"E475: Invalid value for argument %s",
                            c"value",
                        );
                        return;
                    }
                }
            }
            if name == b'"' as i8 {
                if let Some(pt_val) = d.find("points_to") {
                    let bytes = safe_tv::get_string_buf(pt_val.as_raw(), &mut pointbuf)
                        .map_or(&b""[..], CStr::to_bytes);
                    point = bytes.first().copied().unwrap_or(0) as i8;
                    name = point;
                }
            } else if d.get_number_def(c"isunnamed", 0) != 0 {
                point = name;
            }
        } else {
            contents = Some(&args[1]);
        }

        if let Some(arg2) = args.get(2) {
            if kind != MAUTO {
                safe_tv::emit_string_error(
                    c"E118: Too many arguments for function: %s",
                    c"setreg",
                );
                return;
            }
            let mut optionbuf = [0u8; 65];
            let Some(option) = safe_tv::get_string_buf(arg2, &mut optionbuf) else {
                return;
            };
            (append, set_unnamed) = parse_setreg_options(option.to_bytes(), &mut kind, &mut width);
        }

        match contents {
            Some(contents_val) if contents_val.kind == LIST => {
                let mut failed = false;
                for item in safe_tv::ListIter::from_val(contents_val) {
                    let mut buf = [0u8; 65];
                    let Some(text) = safe_tv::get_string_buf(item, &mut buf) else {
                        failed = true;
                        break;
                    };
                    if item.kind == STRING {
                        line_ptrs.push(text.as_ptr().cast_mut().cast());
                    } else {
                        let mut owned = text.to_bytes_with_nul().to_vec();
                        line_ptrs.push(owned.as_mut_ptr());
                        owned_strings.push(owned);
                    }
                }
                if failed {
                    RegWrite::Skip
                } else {
                    if line_ptrs.is_empty() {
                        line_ptrs.push(ptr::null_mut());
                    }
                    line_ptrs.push(ptr::null_mut());
                    RegWrite::List(&mut line_ptrs)
                }
            }
            Some(contents_val) => {
                let Some(text) = safe_tv::get_string_buf(contents_val, &mut text_buf) else {
                    return;
                };
                RegWrite::Text(text.to_bytes())
            }
            None => RegWrite::Skip,
        }
    };

    // SAFETY: `write_op` holds live NULL-terminated / length-bounded buffers (`owned_strings`
    // outlives this block) and `name` is a validated register byte on the editor main thread.
    unsafe {
        match write_op {
            RegWrite::Skip => {}
            RegWrite::List(lines) => funcs_retired::native::write_reg_contents_lst(
                i32::from(name),
                lines.as_mut_ptr(),
                append,
                kind,
                width,
            ),
            RegWrite::Text(bytes) => funcs_retired::native::write_reg_contents_ex(
                i32::from(name),
                bytes.as_ptr(),
                bytes.len() as isize,
                append,
                kind,
                width,
            ),
        }
        if set_unnamed {
            funcs_retired::native::op_reg_set_previous(name);
        }
    }

    if empty_dict {
        return;
    }
    if point != 0 {
        registers_funcs_retired::select_yank(i32::from(point));
    }
    ValueMut::from_value(ret).set_number(0);
}

#[path = "registers_funcs_retired.rs"]
pub(crate) mod registers_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{
        MAUTO, MBLOCK, MCHAR, MLINE, format_regtype_bytes, parse_setreg_options, parse_yank_type,
    };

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

    #[test]
    fn format_regtype_bytes_formats_all_kinds() {
        let mut out = [0u8; 67];
        assert_eq!(format_regtype_bytes(MCHAR, 0, &mut out), Some(1));
        assert_eq!(&out[..2], b"v\0");
        assert_eq!(format_regtype_bytes(MLINE, 0, &mut out), Some(1));
        assert_eq!(&out[..2], b"V\0");
        assert_eq!(format_regtype_bytes(MBLOCK, 4, &mut out), Some(2));
        assert_eq!(&out[..3], b"\x165\0");
        assert_eq!(format_regtype_bytes(MAUTO, 0, &mut out), None);
    }

    #[test]
    fn parse_setreg_options_parses_flags_and_types() {
        let mut kind = MAUTO;
        let mut width = -1;
        let (append, set_unnamed) = parse_setreg_options(b"aub12", &mut kind, &mut width);
        assert!(append);
        assert!(set_unnamed);
        assert_eq!(kind, MBLOCK);
        assert_eq!(width, 11);
    }
}
