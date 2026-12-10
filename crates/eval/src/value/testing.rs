//! Vimscript assertions retain Native diagnostics and reentrant command state.
use super::*;
mod retired;

const EQUALFILE_ERROR_MAX_BYTES: usize = 1024;

#[inline]
fn msg_garray(msg: &mut Vec<u8>) -> GArray {
    GArray {
        len: msg.len() as i32,
        maxlen: msg.len() as i32,
        itemsize: 1,
        growsize: 100,
        data: msg.as_mut_ptr(),
    }
}

fn matches_expected_bool(arg: ValueRef<'_>, truth: bool) -> bool {
    match arg.scalar_snapshot() {
        Some(ScalarSnapshot::Number(n)) => (n != 0) == truth,
        Some(ScalarSnapshot::Bool(b)) => b == i32::from(truth),
        _ => false,
    }
}

fn format_int_out_of_range(lower: i64, upper: i64, actual: i64) -> Option<String> {
    (actual < lower || actual > upper).then(|| format!("range {lower} - {upper},"))
}

unsafe fn fail(
    args: *mut Value,
    message: *const u8,
    expected: *mut Value,
    actual: *mut Value,
    kind: i32,
) -> i32 {
    // SAFETY: Caller guarantees `args`, `message`, `expected`, and `actual` follow Native rules.
    unsafe {
        let mut msg = Vec::with_capacity(100);
        reovim_testing_prepare(&mut msg);
        reovim_testing_fill(&mut msg, args, message, expected, actual, kind);
        retired::assert_error(&msg_garray(&mut msg));
        1
    }
}
/// # Safety
/// Assertion arguments and the shared Native value host are live on this thread.
pub(super) unsafe fn reovim_testing_equal(args: *mut Value, kind: i32) -> i32 {
    // SAFETY: Caller guarantees `args[..=2]` and host value tables are valid.
    unsafe {
        if reovim_tv_equal(args, args.add(1), false) != (kind == 0) {
            fail(args.add(2), ptr::null(), args, args.add(1), kind)
        } else {
            0
        }
    }
}
/// # Safety
/// Argument values and diagnostic callbacks follow the Native assertion contract.
pub(super) unsafe fn reovim_testing_match(args: *mut Value, kind: i32) -> i32 {
    // SAFETY: Caller guarantees `args[..=2]` and pattern matcher state are valid.
    unsafe {
        let mut first = [0; 65];
        let mut second = [0; 65];
        let pattern = reovim_tv_get_string_buf_chk(args, first.as_mut_ptr());
        let text = reovim_tv_get_string_buf_chk(args.add(1), second.as_mut_ptr());
        if !pattern.is_null()
            && !text.is_null()
            && expression::evaluator::reovim_pattern_match(pattern, text, false)
                != i32::from(kind == 2)
        {
            fail(args.add(2), ptr::null(), args, args.add(1), kind)
        } else {
            0
        }
    }
}
/// # Safety
/// Command execution may reenter; only raw Native state is retained across it.
pub(super) unsafe fn reovim_testing_beeps(args: *mut Value, no_beep: bool) -> i32 {
    // SAFETY: Caller guarantees `args[0]` and global editor beep/error state are valid.
    unsafe {
        let mut number = [0; 65];
        let command = reovim_tv_get_string_buf_chk(args, number.as_mut_ptr());
        let mut result = 0;
        reovim_base::editor_globals::set_called_vim_beep(false);
        reovim_base::editor_globals::set_suppress_errthrow(true);
        reovim_base::editor_globals::set_emsg_silent(0);
        retired::do_cmdline_cmd(command);
        if if no_beep {
            reovim_base::editor_globals::called_vim_beep()
        } else {
            !reovim_base::editor_globals::called_vim_beep()
        } {
            let mut msg = Vec::with_capacity(100);
            reovim_testing_prepare(&mut msg);
            let prefix = if no_beep {
                b"command did beep: ".as_slice()
            } else {
                b"command did not beep: ".as_slice()
            };
            msg.extend_from_slice(prefix);
            if !command.is_null() {
                msg.extend_from_slice(core::ffi::CStr::from_ptr(command.cast()).to_bytes());
            }
            retired::assert_error(&msg_garray(&mut msg));
            result = 1;
        }
        reovim_base::editor_globals::set_suppress_errthrow(false);
        reovim_base::editor_globals::set_emsg_on_display(false);
        result
    }
}
/// # Safety
/// Argument slots and `command` pointer are valid on the editor main thread.
pub(super) unsafe fn reovim_testing_append(
    out: &mut Vec<u8>,
    args: *mut Value,
    command: *const u8,
) {
    // SAFETY: Caller guarantees `args[..=2]` and `command` are valid.
    unsafe {
        if (*args.add(1)).kind != UNKNOWN && (*args.add(2)).kind != UNKNOWN {
            let text = retired::encode_tv2echo(args.add(2), ptr::null_mut());
            if !text.is_null() {
                out.extend_from_slice(core::ffi::CStr::from_ptr(text.cast()).to_bytes());
            }
            crate::allocation::xfree(text.cast());
        } else if !command.is_null() {
            out.extend_from_slice(core::ffi::CStr::from_ptr(command.cast()).to_bytes());
        }
    }
}
/// # Safety
/// Numeric values and diagnostic formats follow the Native assert_inrange contract.
pub(super) unsafe fn reovim_testing_inrange(args: *mut Value) -> i32 {
    // SAFETY: Caller guarantees `args[..=3]` follow the Native assert_inrange contract.
    unsafe {
        let mut expected = [0u8; 200];
        let outside;
        if (*args).kind == FLOAT || (*args.add(1)).kind == FLOAT || (*args.add(2)).kind == FLOAT {
            let lower = reovim_tv_get_float(args);
            let upper = reovim_tv_get_float(args.add(1));
            let actual = reovim_tv_get_float(args.add(2));
            outside = actual < lower || actual > upper;
            if outside {
                crate::message::format_to_buf(
                    expected.as_mut_ptr(),
                    expected.len(),
                    c"range %g - %g,".as_ptr().cast(),
                    &[
                        crate::message::FormatArg::Float(lower),
                        crate::message::FormatArg::Float(upper),
                    ],
                );
            }
        } else {
            let lower = ValueRef::from_value(&*args).number_checked();
            let upper = ValueRef::from_value(&*args.add(1)).number_checked();
            let actual = ValueRef::from_value(&*args.add(2)).number_checked();
            let (Some(lower), Some(upper), Some(actual)) = (lower, upper, actual) else {
                return 0;
            };
            if let Some(text) = format_int_out_of_range(lower, upper, actual) {
                outside = true;
                crate::message::copy_bytes_to_buf(
                    expected.as_mut_ptr(),
                    expected.len(),
                    text.as_bytes(),
                );
            } else {
                outside = false;
            }
        }
        if outside {
            fail(
                args.add(3),
                expected.as_ptr(),
                ptr::null_mut(),
                args.add(2),
                5,
            )
        } else {
            0
        }
    }
}
macro_rules! builtin {
    ($name:ident,($_h:ident,$args:ident,$ret:ident),$body:block) => {
        /// # Safety
        /// Native argument slots and result value remain live for the builtin call.
        pub(super) unsafe fn $name($args: *mut Value, $ret: *mut Value) {
            // SAFETY: Caller guarantees `args` and `ret` satisfy the Native builtin ABI.
            unsafe { $body }
        }
    };
}
builtin!(reovim_testing_assert_equal, (h, args, ret), {
    (*ret).data.number = reovim_testing_equal(args, 0) as i64;
});
builtin!(reovim_testing_assert_notequal, (h, args, ret), {
    (*ret).data.number = reovim_testing_equal(args, 1) as i64;
});
builtin!(reovim_testing_assert_match, (h, args, ret), {
    (*ret).data.number = reovim_testing_match(args, 2) as i64;
});
builtin!(reovim_testing_assert_notmatch, (h, args, ret), {
    (*ret).data.number = reovim_testing_match(args, 3) as i64;
});
builtin!(reovim_testing_assert_true, (h, args, ret), {
    (*ret).data.number = if matches_expected_bool(ValueRef::from_value(&*args), true) {
        0
    } else {
        fail(
            args.add(1),
            c"True".as_ptr().cast(),
            ptr::null_mut(),
            args,
            5,
        ) as i64
    };
});
builtin!(reovim_testing_assert_false, (h, args, ret), {
    (*ret).data.number = if matches_expected_bool(ValueRef::from_value(&*args), false) {
        0
    } else {
        fail(
            args.add(1),
            c"False".as_ptr().cast(),
            ptr::null_mut(),
            args,
            5,
        ) as i64
    };
});
builtin!(reovim_testing_assert_beeps, (h, args, ret), {
    (*ret).data.number = reovim_testing_beeps(args, false) as i64;
});
builtin!(reovim_testing_assert_nobeep, (h, args, ret), {
    (*ret).data.number = reovim_testing_beeps(args, true) as i64;
});
builtin!(reovim_testing_assert_inrange, (h, args, ret), {
    if retired::tv_check_for_float_or_nr_arg(args, 0) == 0
        || retired::tv_check_for_float_or_nr_arg(args, 1) == 0
        || retired::tv_check_for_float_or_nr_arg(args, 2) == 0
        || retired::tv_check_for_opt_string_arg(args, 3) == 0
    {
        return;
    }
    (*ret).data.number = reovim_testing_inrange(args) as i64;
});
builtin!(reovim_testing_assert_report, (h, args, ret), {
    let mut msg = Vec::with_capacity(100);
    reovim_testing_prepare(&mut msg);
    let mut buffer = [0; 65];
    let text = crate::value::typval_retired::reovim_value_string(args, buffer.as_mut_ptr(), false);
    if !text.is_null() {
        msg.extend_from_slice(core::ffi::CStr::from_ptr(text.cast()).to_bytes());
    }
    retired::assert_error(&msg_garray(&mut msg));
    (*ret).data.number = 1;
});
builtin!(reovim_testing_garbagecollect, (h, _args, _ret), {
    if retired::get_vim_var_nr(retired::VV_TESTING) == 0 {
        retired::emsg(
            c"E1142: Calling test_garbagecollect_now() while v:testing is not set"
                .as_ptr()
                .cast(),
        );
    } else {
        retired::garbage_collect(true);
    }
});
builtin!(reovim_testing_write_list_log, (h, args, _ret), {
    let mut buffer = [0; 65];
    let text = reovim_tv_get_string_buf_chk(args, buffer.as_mut_ptr());
    if text.is_null() {
        return;
    }
});

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    needle.is_empty() || haystack.windows(needle.len()).any(|part| part == needle)
}

fn c_str_bytes(buf: &[u8]) -> &[u8] {
    buf.split(|&b| b == 0).next().unwrap_or(buf)
}

const fn wrong_argument_msg(argument: i32) -> &'static core::ffi::CStr {
    match argument {
        2 => c"E856: \"assert_fails()\" second argument must be a string or a list with one or two strings",
        4 => c"E1115: \"assert_fails()\" fourth argument must be a number",
        _ => c"E1116: \"assert_fails()\" fifth argument must be a string",
    }
}

/// # Safety
/// Native stack source string is allocated and source-line service is valid.
pub(super) unsafe fn reovim_testing_prepare(out: &mut Vec<u8>) {
    // SAFETY: Caller guarantees execution stack is initialized.
    unsafe {
        let source = retired::estack_sfile(retired::ESTACK_NONE);
        let line = (*(*retired::exestack.get())
            .data
            .cast::<expression::evaluator::provider::StackEntry>()
            .offset((*retired::exestack.get()).len as isize - 1))
        .line;
        if !source.is_null() {
            out.extend_from_slice(core::ffi::CStr::from_ptr(source.cast()).to_bytes());
            if line > 0 {
                out.push(b' ');
            }
        }
        if line > 0 {
            out.extend_from_slice(format!("line {line}").as_bytes());
        }
        if !source.is_null() || line > 0 {
            out.extend_from_slice(b": ");
        }
        crate::allocation::xfree(source.cast());
    }
}
/// Appends a single character (1-byte ASCII or multi-byte UTF-8 sequence) to `out`,
/// escaping control characters and backslashes in Vim's `assert_*` diagnostic format.
fn push_escaped_char(out: &mut Vec<u8>, bytes: &[u8]) {
    if bytes.len() > 1 {
        out.extend_from_slice(bytes);
        return;
    }
    let Some(&b) = bytes.first() else {
        return;
    };
    match b {
        8 => out.extend_from_slice(b"\\b"),
        27 => out.extend_from_slice(b"\\e"),
        12 => out.extend_from_slice(b"\\f"),
        10 => out.extend_from_slice(b"\\n"),
        9 => out.extend_from_slice(b"\\t"),
        13 => out.extend_from_slice(b"\\r"),
        b'\\' => out.extend_from_slice(b"\\\\"),
        b if b < b' ' || b == 127 => {
            const HEX: &[u8; 16] = b"0123456789abcdef";
            out.extend_from_slice(&[b'\\', b'x', HEX[(b >> 4) as usize], HEX[(b & 15) as usize]]);
        }
        b => out.push(b),
    }
}

/// Formats `text` for `assert_*` diagnostics, escaping control characters and collapsing
/// runs of more than 20 identical characters into `\[<char> occurs <N> times]`.
fn format_shortened_text(text: Option<&[u8]>) -> Vec<u8> {
    let Some(mut rest) = text else {
        return b"NULL".to_vec();
    };
    let mut out = Vec::with_capacity(rest.len());
    while !rest.is_empty() {
        let char_len = match core::str::from_utf8(rest) {
            Ok(s) => s.chars().next().map_or(1, char::len_utf8),
            Err(e) => {
                if e.valid_up_to() > 0 {
                    rest[..e.valid_up_to()]
                        .iter()
                        .next()
                        .and_then(|_| {
                            core::str::from_utf8(&rest[..e.valid_up_to()])
                                .ok()
                                .and_then(|s| s.chars().next())
                                .map(char::len_utf8)
                        })
                        .unwrap_or(1)
                } else {
                    1
                }
            }
        };
        let unit = &rest[..char_len];
        let mut repeats = 1usize;
        let mut next = &rest[char_len..];
        while next.starts_with(unit) {
            repeats += 1;
            next = &next[char_len..];
        }
        if repeats > 20 {
            out.extend_from_slice(b"\\[");
            push_escaped_char(&mut out, unit);
            out.extend_from_slice(b" occurs ");
            out.extend_from_slice(repeats.to_string().as_bytes());
            out.extend_from_slice(b" times]");
            rest = next;
        } else {
            push_escaped_char(&mut out, unit);
            rest = &rest[char_len..];
        }
    }
    out
}
/// # Safety
/// Optional message and compared values follow Native assertion tag/ownership rules.
pub(super) unsafe fn reovim_testing_fill(
    out: &mut Vec<u8>,
    message: *mut Value,
    expected_text: *const u8,
    expected: *mut Value,
    actual: *mut Value,
    kind: i32,
) {
    // SAFETY: Caller guarantees `message`, `expected`, and `actual` follow Native rules.
    unsafe {
        let mut copied = false;
        let mut omitted = 0i32;
        if (*message).kind != UNKNOWN
            && !((*message).kind == STRING
                && ((*message).data.string.is_null() || *(*message).data.string == 0))
        {
            let text = retired::encode_tv2echo(message, ptr::null_mut());
            if !text.is_null() {
                out.extend_from_slice(core::ffi::CStr::from_ptr(text.cast()).to_bytes());
            }
            crate::allocation::xfree(text.cast());
            out.extend_from_slice(b": ");
        }
        out.extend_from_slice(match kind {
            2 | 3 => b"Pattern ",
            1 => b"Expected not equal to ",
            _ => b"Expected ",
        });
        if expected_text.is_null() {
            if kind != 1
                && (*expected).kind == DICT
                && (*actual).kind == DICT
                && !(*expected).data.dict.is_null()
                && !(*actual).data.dict.is_null()
            {
                let left = (*expected).data.dict;
                let right = (*actual).data.dict;
                copied = true;
                (*expected).data.dict = reovim_tv_dict_alloc();
                (*actual).data.dict = reovim_tv_dict_alloc();
                let mut todo = (*left).table.used as i32;
                let mut item = (*left).table.array;
                while todo > 0 {
                    let key = (*item).key;
                    if !key.is_null() && key != crate::value::host::removed() {
                        let other = reovim_tv_dict_find(right, key, -1);
                        let value = key
                            .sub(core::mem::offset_of!(DictItem, key))
                            .cast_mut()
                            .cast::<Value>();
                        if other.is_null()
                            || !reovim_tv_equal(value, ptr::addr_of_mut!((*other).value), false)
                        {
                            let length = core::ffi::CStr::from_ptr(key.cast()).to_bytes().len();
                            reovim_tv_dict_add_tv((*expected).data.dict, key, length, value);
                            if !other.is_null() {
                                reovim_tv_dict_add_tv(
                                    (*actual).data.dict,
                                    key,
                                    length,
                                    ptr::addr_of!((*other).value),
                                );
                            }
                        } else {
                            omitted = omitted.wrapping_add(1);
                        }
                        todo -= 1;
                    }
                    item = item.add(1);
                }
                let mut todo = (*right).table.used as i32;
                let mut item = (*right).table.array;
                while todo > 0 {
                    let key = (*item).key;
                    if !key.is_null() && key != crate::value::host::removed() {
                        if reovim_tv_dict_find(left, key, -1).is_null() {
                            let length = core::ffi::CStr::from_ptr(key.cast()).to_bytes().len();
                            let value = key
                                .sub(core::mem::offset_of!(DictItem, key))
                                .cast::<Value>();
                            reovim_tv_dict_add_tv((*actual).data.dict, key, length, value);
                        }
                        todo -= 1;
                    }
                    item = item.add(1);
                }
            }
            let text = retired::encode_tv2string(expected, ptr::null_mut());
            let shortened = format_shortened_text(
                (!text.is_null()).then(|| core::ffi::CStr::from_ptr(text.cast()).to_bytes()),
            );
            out.extend_from_slice(&shortened);
            crate::allocation::xfree(text.cast());
        } else {
            if kind == 4 {
                out.push(b'\'');
            }
            let shortened = format_shortened_text(
                (!expected_text.is_null())
                    .then(|| core::ffi::CStr::from_ptr(expected_text.cast()).to_bytes()),
            );
            out.extend_from_slice(&shortened);
            if kind == 4 {
                out.push(b'\'');
            }
        }
        if kind != 1 {
            out.extend_from_slice(match kind {
                2 => b" does not match ",
                3 => b" does match ",
                _ => b" but got ",
            });
            let text = retired::encode_tv2string(actual, ptr::null_mut());
            let shortened = format_shortened_text(
                (!text.is_null()).then(|| core::ffi::CStr::from_ptr(text.cast()).to_bytes()),
            );
            out.extend_from_slice(&shortened);
            crate::allocation::xfree(text.cast());
            if omitted != 0 {
                let suffix = if omitted == 1 { "" } else { "s" };
                out.extend_from_slice(
                    format!(" - {omitted} equal item{suffix} omitted").as_bytes(),
                );
            }
        }
        if copied {
            clear_value(expected);
            clear_value(actual);
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct EqualFileDiff {
    summary: Vec<u8>,
    line1: Vec<u8>,
    line2: Vec<u8>,
}

fn open_binary_file(path: &[u8]) -> std::io::Result<std::fs::File> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt as _;
        std::fs::File::open(std::ffi::OsStr::from_bytes(path))
    }
    #[cfg(not(unix))]
    {
        let text = core::str::from_utf8(path)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidInput, err))?;
        std::fs::File::open(text)
    }
}

fn cant_read_file_diff(path: &[u8]) -> EqualFileDiff {
    let mut summary = Vec::with_capacity(22 + path.len());
    summary.extend_from_slice(b"E485: Can't read file ");
    summary.extend_from_slice(path);
    summary.truncate(EQUALFILE_ERROR_MAX_BYTES);
    EqualFileDiff {
        summary,
        line1: Vec::new(),
        line2: Vec::new(),
    }
}

fn next_byte(reader: &mut impl std::io::BufRead) -> Option<u8> {
    let buf = loop {
        match reader.fill_buf() {
            Ok(bytes) => break bytes,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
    };
    let byte = *buf.first()?;
    reader.consume(1);
    Some(byte)
}

fn compare_readers(
    first: &mut impl std::io::BufRead,
    second: &mut impl std::io::BufRead,
) -> Option<EqualFileDiff> {
    let mut line = 1i64;
    let mut count = 0i64;
    let mut line1 = [0u8; 200];
    let mut line2 = [0u8; 200];
    let mut index = 0usize;
    loop {
        match (next_byte(first), next_byte(second)) {
            (None, None) => return None,
            (None, Some(_)) => {
                return Some(EqualFileDiff {
                    summary: b"first file is shorter".to_vec(),
                    line1: line1[..index].to_vec(),
                    line2: line2[..index].to_vec(),
                });
            }
            (Some(_), None) => {
                return Some(EqualFileDiff {
                    summary: b"second file is shorter".to_vec(),
                    line1: line1[..index].to_vec(),
                    line2: line2[..index].to_vec(),
                });
            }
            (Some(left), Some(right)) => {
                line1[index] = left;
                line2[index] = right;
                index += 1;
                if left != right {
                    return Some(EqualFileDiff {
                        summary: format!("difference at byte {count}, line {line}").into_bytes(),
                        line1: line1[..index].to_vec(),
                        line2: line2[..index].to_vec(),
                    });
                }
                if left == b'\n' {
                    line = line.wrapping_add(1);
                    index = 0;
                } else if index + 2 == line1.len() {
                    line1.copy_within(100..index, 0);
                    line2.copy_within(100..index, 0);
                    index -= 100;
                }
                count = count.wrapping_add(1);
            }
        }
    }
}

fn compare_files_for_assert(path1: &[u8], path2: &[u8]) -> Option<EqualFileDiff> {
    let Ok(file1) = open_binary_file(path1) else {
        return Some(cant_read_file_diff(path1));
    };
    let Ok(file2) = open_binary_file(path2) else {
        return Some(cant_read_file_diff(path2));
    };
    let mut reader1 = std::io::BufReader::new(file1);
    let mut reader2 = std::io::BufReader::new(file2);
    compare_readers(&mut reader1, &mut reader2)
}

fn format_equalfile_diff(diff: &EqualFileDiff, out: &mut Vec<u8>) {
    out.extend_from_slice(&diff.summary);
    if !diff.line1.is_empty() {
        out.extend_from_slice(b" after \"");
        out.extend_from_slice(&diff.line1);
        if c_str_bytes(&diff.line1) != c_str_bytes(&diff.line2) {
            out.extend_from_slice(b"\" vs \"");
            out.extend_from_slice(&diff.line2);
        }
        out.extend_from_slice(b"\"");
    }
}

builtin!(reovim_testing_assert_equalfile, (h, args, ret), {
    let mut first = [0u8; 65];
    let mut second = [0u8; 65];
    let name1 = ValueRef::from_value(&*args).str_bytes(&mut first);
    let name2 = ValueRef::from_value(&*args.add(1)).str_bytes(&mut second);
    let (Some(name1), Some(name2)) = (name1, name2) else {
        return;
    };
    if let Some(diff) = compare_files_for_assert(name1, name2) {
        let mut msg = Vec::with_capacity(100);
        reovim_testing_prepare(&mut msg);
        if (*args.add(2)).kind != UNKNOWN {
            let message = retired::encode_tv2echo(args.add(2), ptr::null_mut());
            if !message.is_null() {
                msg.extend_from_slice(core::ffi::CStr::from_ptr(message.cast()).to_bytes());
            }
            crate::allocation::xfree(message.cast());
            msg.extend_from_slice(b": ");
        }
        format_equalfile_diff(&diff, &mut msg);
        retired::assert_error(&msg_garray(&mut msg));
        (*ret).data.number = 1;
    }
});
builtin!(reovim_testing_assert_exception, (h, args, ret), {
    let mut buffer = [0; 65];
    let error = reovim_tv_get_string_buf_chk(args, buffer.as_mut_ptr());
    let exception = retired::get_vim_var_str(retired::VV_EXCEPTION);
    if *exception == 0 {
        let mut msg = Vec::with_capacity(100);
        reovim_testing_prepare(&mut msg);
        msg.extend_from_slice(b"v:exception is not set");
        retired::assert_error(&msg_garray(&mut msg));
        (*ret).data.number = 1;
    } else if !error.is_null() {
        let text = core::ffi::CStr::from_ptr(exception.cast()).to_bytes();
        let expected = core::ffi::CStr::from_ptr(error.cast()).to_bytes();
        if !contains_bytes(text, expected) {
            let mut msg = Vec::with_capacity(100);
            reovim_testing_prepare(&mut msg);
            reovim_testing_fill(
                &mut msg,
                args.add(1),
                ptr::null(),
                args,
                retired::get_vim_var_tv(retired::VV_EXCEPTION),
                5,
            );
            retired::assert_error(&msg_garray(&mut msg));
            (*ret).data.number = 1;
        }
    }
});

/// # Safety
/// Arguments and state pointers follow the Native assert_fails contract. Command and
/// pattern callbacks may mutate global error state; it is read again after each call.
pub(super) unsafe fn reovim_testing_assert_fails(args: *mut Value, result: *mut Value) {
    // SAFETY: Caller guarantees `args`, `result`, and global error state are valid.
    unsafe {
        let saved = reovim_base::editor_globals::trylevel();
        let before = reovim_base::editor_globals::called_emsg();
        if retired::tv_check_for_string_or_number_arg(args, 0) == 0
            || retired::tv_check_for_opt_string_or_list_arg(args, 1) == 0
            || ((*args.add(1)).kind != UNKNOWN
                && (*args.add(2)).kind != UNKNOWN
                && (retired::tv_check_for_opt_number_arg(args, 3) == 0
                    || ((*args.add(3)).kind != UNKNOWN
                        && retired::tv_check_for_opt_string_arg(args, 4) == 0)))
        {
            return;
        }
        reovim_base::editor_globals::set_trylevel(0);
        reovim_base::editor_globals::set_suppress_errthrow(true);
        reovim_base::editor_globals::set_in_assert_fails(true);
        reovim_base::editor_globals::adjust_no_wait_return(1);
        let command = retired::tv_get_string_chk(args);
        retired::do_cmdline_cmd(command);
        reovim_base::editor_globals::set_trylevel(saved);
        reovim_base::editor_globals::set_suppress_errthrow(false);
        let mut wrong = 0;
        let mut allocated = ptr::null_mut();
        'check: {
            if reovim_base::editor_globals::called_emsg() == before {
                let mut msg = Vec::with_capacity(100);
                reovim_testing_prepare(&mut msg);
                msg.extend_from_slice(b"command did not fail: ");
                reovim_testing_append(&mut msg, args, command);
                retired::assert_error(&msg_garray(&mut msg));
                (*result).data.number = 1;
            } else if (*args.add(1)).kind != UNKNOWN {
                let mut buffer = [0u8; 65];
                let expected;
                let mut expected_string = ptr::null();
                let mut found = false;
                let mut index = 1usize;
                let assert_msg = reovim_base::editor_globals::EMSG_ASSERT_FAILS_MSG.get();
                let assert_context = reovim_base::editor_globals::EMSG_ASSERT_FAILS_CONTEXT.get();
                let context = assert_context
                    .as_deref()
                    .map_or(ptr::null_mut(), |c| c.as_ptr().cast_mut().cast());
                let mut actual: *const u8 = assert_msg
                    .as_deref()
                    .unwrap_or(c"[unknown]")
                    .as_ptr()
                    .cast();
                if (*args.add(1)).kind == STRING {
                    expected = reovim_tv_get_string_buf_chk(args.add(1), buffer.as_mut_ptr());
                    found = expected.is_null()
                        || !contains_bytes(
                            core::ffi::CStr::from_ptr(actual.cast()).to_bytes(),
                            core::ffi::CStr::from_ptr(expected.cast()).to_bytes(),
                        );
                } else if (*args.add(1)).kind == LIST {
                    let list = (*args.add(1)).data.list;
                    if list.is_null() || (*list).len < 1 || (*list).len > 2 {
                        wrong = 2;
                        break 'check;
                    }
                    expected = reovim_tv_get_string_buf_chk(
                        ptr::addr_of!((*(*list).first).value),
                        buffer.as_mut_ptr(),
                    );
                    if expected.is_null() {
                        break 'check;
                    }
                    if expression::evaluator::reovim_pattern_match(expected, actual, false) == 0 {
                        found = true;
                        expected_string = expected;
                    } else if (*list).len == 2 {
                        let source = retired::get_vim_var_str(retired::VV_ERRMSG);
                        allocated = duplicate(source, garray::string_len(source));
                        actual = allocated;
                        let last = reovim_tv_get_string_buf_chk(
                            ptr::addr_of!((*(*list).last).value),
                            buffer.as_mut_ptr(),
                        );
                        if last.is_null() {
                            break 'check;
                        }
                        if expression::evaluator::reovim_pattern_match(last, actual, false) == 0 {
                            found = true;
                            expected_string = last;
                        }
                    }
                } else {
                    wrong = 2;
                    break 'check;
                }
                if !found && (*args.add(2)).kind != UNKNOWN && (*args.add(3)).kind != UNKNOWN {
                    if (*args.add(3)).kind != NUMBER {
                        wrong = 4;
                        break 'check;
                    }
                    if (*args.add(3)).data.number >= 0
                        && (*args.add(3)).data.number
                            != reovim_base::editor_globals::emsg_assert_fails_lnum()
                    {
                        found = true;
                        index = 3;
                    }
                    if !found && (*args.add(4)).kind != UNKNOWN {
                        if (*args.add(4)).kind != STRING {
                            wrong = 5;
                            break 'check;
                        }
                        let pattern = (*args.add(4)).data.string;
                        if !pattern.is_null()
                            && expression::evaluator::reovim_pattern_match(pattern, context, false)
                                == 0
                        {
                            found = true;
                            index = 4;
                        }
                    }
                }
                if found {
                    let mut actual_value = Value {
                        kind: STRING,
                        lock: 0,
                        data: Payload {
                            string: actual.cast_mut(),
                        },
                    };
                    if index == 3 {
                        actual_value.kind = NUMBER;
                        actual_value.data.number =
                            reovim_base::editor_globals::emsg_assert_fails_lnum();
                    } else if index == 4 {
                        actual_value.data.string = context;
                    }
                    let mut msg = Vec::with_capacity(100);
                    reovim_testing_prepare(&mut msg);
                    reovim_testing_fill(
                        &mut msg,
                        args.add(2),
                        expected_string,
                        args.add(index),
                        &mut actual_value,
                        4,
                    );
                    msg.extend_from_slice(b": ");
                    reovim_testing_append(&mut msg, args, command);
                    retired::assert_error(&msg_garray(&mut msg));
                    (*result).data.number = 1;
                }
            }
        }
        reovim_base::editor_globals::set_trylevel(saved);
        reovim_base::editor_globals::set_suppress_errthrow(false);
        reovim_base::editor_globals::set_in_assert_fails(false);
        reovim_base::editor_globals::set_did_emsg(0);
        reovim_base::editor_globals::set_got_int(false);
        reovim_base::editor_globals::set_msg_col(0);
        reovim_base::editor_globals::adjust_no_wait_return(-1);
        reovim_base::editor_globals::set_need_wait_return(false);
        reovim_base::editor_globals::set_emsg_on_display(false);
        retired::msg_reset_scroll();
        reovim_base::editor_globals::set_lines_left(*retired::Rows());
        reovim_base::editor_globals::EMSG_ASSERT_FAILS_MSG.take();
        crate::allocation::xfree(allocated.cast());
        retired::set_vim_var_string(retired::VV_ERRMSG, ptr::null(), 0);
        if wrong != 0 {
            retired::emsg(wrong_argument_msg(wrong).as_ptr().cast());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BOOL, DICT, NUMBER, Payload, STRING, Value, ValueRef, compare_files_for_assert,
        compare_readers, format_equalfile_diff, format_int_out_of_range, format_shortened_text,
        matches_expected_bool, push_escaped_char,
    };
    use core::ptr;
    use std::io::BufReader;

    #[test]
    fn matches_expected_bool_handles_numbers_bools_and_other_kinds() {
        let num_zero = Value {
            kind: NUMBER,
            lock: 0,
            data: Payload { number: 0 },
        };
        let num_nonzero = Value {
            kind: NUMBER,
            lock: 0,
            data: Payload { number: 42 },
        };
        let bool_false = Value {
            kind: BOOL,
            lock: 0,
            data: Payload { small: 0 },
        };
        let bool_true = Value {
            kind: BOOL,
            lock: 0,
            data: Payload { small: 1 },
        };
        let null_dict = Value {
            kind: DICT,
            lock: 0,
            data: Payload {
                pointer: ptr::null_mut(),
            },
        };
        let empty_str = Value {
            kind: STRING,
            lock: 0,
            data: Payload {
                pointer: ptr::null_mut(),
            },
        };

        assert!(!matches_expected_bool(
            ValueRef::from_value(&num_zero),
            true
        ));
        assert!(matches_expected_bool(
            ValueRef::from_value(&num_zero),
            false
        ));
        assert!(matches_expected_bool(
            ValueRef::from_value(&num_nonzero),
            true
        ));
        assert!(!matches_expected_bool(
            ValueRef::from_value(&num_nonzero),
            false
        ));

        assert!(!matches_expected_bool(
            ValueRef::from_value(&bool_false),
            true
        ));
        assert!(matches_expected_bool(
            ValueRef::from_value(&bool_false),
            false
        ));
        assert!(matches_expected_bool(
            ValueRef::from_value(&bool_true),
            true
        ));
        assert!(!matches_expected_bool(
            ValueRef::from_value(&bool_true),
            false
        ));

        assert!(!matches_expected_bool(
            ValueRef::from_value(&null_dict),
            true
        ));
        assert!(!matches_expected_bool(
            ValueRef::from_value(&null_dict),
            false
        ));
        assert!(!matches_expected_bool(
            ValueRef::from_value(&empty_str),
            true
        ));
        assert!(!matches_expected_bool(
            ValueRef::from_value(&empty_str),
            false
        ));
    }

    #[test]
    fn format_int_out_of_range_checks_inclusive_bounds() {
        assert_eq!(format_int_out_of_range(1, 5, 1), None);
        assert_eq!(format_int_out_of_range(1, 5, 5), None);
        assert_eq!(
            format_int_out_of_range(1, 5, 0).as_deref(),
            Some("range 1 - 5,")
        );
        assert_eq!(
            format_int_out_of_range(1, 5, 6).as_deref(),
            Some("range 1 - 5,")
        );
    }

    #[test]
    fn compare_readers_detects_equal_shorter_and_byte_diffs() {
        let mut r1 = BufReader::new(b"abc\ndef\n".as_slice());
        let mut r2 = BufReader::new(b"abc\ndef\n".as_slice());
        assert_eq!(compare_readers(&mut r1, &mut r2), None);

        let mut r1 = BufReader::new(b"abc\n".as_slice());
        let mut r2 = BufReader::new(b"abc\ndef\n".as_slice());
        let diff = compare_readers(&mut r1, &mut r2).expect("first shorter");
        assert_eq!(diff.summary, b"first file is shorter");
        assert!(diff.line1.is_empty());

        let mut r1 = BufReader::new(b"abc\ndef\n".as_slice());
        let mut r2 = BufReader::new(b"abc\n".as_slice());
        let diff = compare_readers(&mut r1, &mut r2).expect("second shorter");
        assert_eq!(diff.summary, b"second file is shorter");
        assert!(diff.line1.is_empty());

        let mut r1 = BufReader::new(b"abc\ndef\n".as_slice());
        let mut r2 = BufReader::new(b"abc\ndxf\n".as_slice());
        let diff = compare_readers(&mut r1, &mut r2).expect("byte difference");
        let mut formatted = Vec::new();
        format_equalfile_diff(&diff, &mut formatted);
        assert_eq!(
            formatted,
            b"difference at byte 5, line 2 after \"de\" vs \"dx\""
        );
    }

    #[test]
    fn compare_readers_slides_long_line_context_and_missing_file_reports_e485() {
        let left = vec![b'a'; 220];
        let mut right = left.clone();
        right[210] = b'b';
        let mut r1 = BufReader::new(left.as_slice());
        let mut r2 = BufReader::new(right.as_slice());
        let diff = compare_readers(&mut r1, &mut r2).expect("long line diff");
        assert_eq!(diff.summary, b"difference at byte 210, line 1");
        assert_eq!(diff.line1.len(), 111);
        assert_eq!(diff.line2.last(), Some(&b'b'));

        let missing = compare_files_for_assert(b"/nonexistent/reovim-a", b"/nonexistent/reovim-b")
            .expect("missing file");
        assert_eq!(
            missing.summary,
            b"E485: Can't read file /nonexistent/reovim-a"
        );
        assert!(missing.line1.is_empty());
    }

    #[test]
    fn push_escaped_char_formats_controls_and_utf8() {
        let mut out = Vec::new();
        for ch in [
            b"\x08".as_slice(),
            b"\x1b",
            b"\x0c",
            b"\n",
            b"\t",
            b"\r",
            b"\\",
            b"\x01",
            b"\x7f",
            b"A",
            "한".as_bytes(),
        ] {
            push_escaped_char(&mut out, ch);
        }
        assert_eq!(out, "\\b\\e\\f\\n\\t\\r\\\\\\x01\\x7fA한".as_bytes());
    }

    #[test]
    fn format_shortened_text_handles_null_escapes_and_repeats() {
        assert_eq!(format_shortened_text(None), b"NULL");
        assert_eq!(format_shortened_text(Some(b"a\nb\tc")), b"a\\nb\\tc");

        let twenty = vec![b'x'; 20];
        assert_eq!(format_shortened_text(Some(&twenty)), twenty);

        let twenty_one = vec![b'x'; 21];
        assert_eq!(
            format_shortened_text(Some(&twenty_one)),
            b"\\[x occurs 21 times]"
        );

        let repeated_tabs = vec![b'\t'; 25];
        assert_eq!(
            format_shortened_text(Some(&repeated_tabs)),
            b"\\[\\t occurs 25 times]"
        );

        let repeated_utf8 = "한".repeat(22);
        assert_eq!(
            format_shortened_text(Some(repeated_utf8.as_bytes())),
            "\\[한 occurs 22 times]".as_bytes()
        );
    }
}
