//! Vimscript assertions retain Native diagnostics and reentrant command state.
use super::*;
mod retired;
#[repr(C)]
pub struct TestingHost {
    values: *const ValueHost,
    arrays: *const ArrayHost,
    evaluator: *const expression::evaluator::EvaluatorHost,
    assert_error: unsafe extern "C" fn(*mut GArray),
    echo: unsafe extern "C" fn(*mut Value) -> *mut u8,
    called_beep: *mut bool,
    suppress: *mut bool,
    silent: *mut i32,
    error_display: *mut bool,
    command: unsafe extern "C" fn(*const u8) -> i32,
    check_number: unsafe extern "C" fn(*const Value, i32) -> i32,
    check_string: unsafe extern "C" fn(*const Value, i32) -> i32,
    float_range: unsafe extern "C" fn(*mut u8, usize, f64, f64),
    integer_range: unsafe extern "C" fn(*mut u8, usize, i64, i64),
    testing: unsafe extern "C" fn() -> i64,
    collect: unsafe extern "C" fn(bool) -> bool,
    collect_error: unsafe extern "C" fn(),
    source: unsafe extern "C" fn() -> *mut u8,
    source_line: unsafe extern "C" fn() -> i32,
    format_line: unsafe extern "C" fn(*mut u8, usize, i64) -> usize,
    format_count: unsafe extern "C" fn(*mut u8, usize, i32) -> usize,
    encode: unsafe extern "C" fn(*mut Value) -> *mut u8,
    format_omitted: unsafe extern "C" fn(*mut u8, usize, i32) -> usize,
    open: unsafe extern "C" fn(*const u8, *const u8) -> *mut c_void,
    read_mode: *const u8,
    io: *mut u8,
    io_size: usize,
    eof: i32,
    file_error: unsafe extern "C" fn(*mut u8, usize, *const u8) -> usize,
    difference: unsafe extern "C" fn(*mut u8, usize, i64, i64) -> usize,
    exception_string: unsafe extern "C" fn() -> *const u8,
    exception_value: unsafe extern "C" fn() -> *mut Value,
}
unsafe fn fail(
    h: &TestingHost,
    args: *mut Value,
    message: *const u8,
    expected: *mut Value,
    actual: *mut Value,
    kind: i32,
) -> i32 {
    unsafe {
        let mut array = core::mem::MaybeUninit::<GArray>::uninit();
        reovim_testing_prepare(array.as_mut_ptr(), h);
        reovim_testing_fill(array.as_mut_ptr(), args, message, expected, actual, kind, h);
        (h.assert_error)(array.as_mut_ptr());
        garray::reovim_ga_clear(h.arrays, array.as_mut_ptr());
        1
    }
}
/// # Safety
/// Assertion arguments and the shared Native value host are live on this thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_testing_equal(
    args: *mut Value,
    kind: i32,
    host: *const TestingHost,
) -> i32 {
    unsafe {
        let h = &*host;
        if reovim_tv_equal(h.values, args, args.add(1), false) != (kind == 0) {
            fail(h, args.add(2), ptr::null(), args, args.add(1), kind)
        } else {
            0
        }
    }
}
/// # Safety
/// Argument values and diagnostic callbacks follow the Native assertion contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_testing_match(
    args: *mut Value,
    kind: i32,
    host: *const TestingHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let mut first = [0; 65];
        let mut second = [0; 65];
        let pattern = reovim_tv_get_string_buf_chk(h.values, args, first.as_mut_ptr());
        let text = reovim_tv_get_string_buf_chk(h.values, args.add(1), second.as_mut_ptr());
        if !pattern.is_null()
            && !text.is_null()
            && expression::evaluator::reovim_pattern_match(h.evaluator, pattern, text, false)
                != i32::from(kind == 2)
        {
            fail(h, args.add(2), ptr::null(), args, args.add(1), kind)
        } else {
            0
        }
    }
}
/// # Safety
/// Values select initialized union fields; optional message is the next argument.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_testing_bool(
    args: *mut Value,
    truth: bool,
    host: *const TestingHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let mut error = false;
        if ((*args).kind != NUMBER
            || (reovim_tv_get_number_chk(h.values, args, &mut error) == 0) == truth
            || error)
            && ((*args).kind != BOOL || (*args).data.small != i32::from(truth))
        {
            fail(
                h,
                args.add(1),
                if truth { c"True" } else { c"False" }.as_ptr().cast(),
                ptr::null_mut(),
                args,
                5,
            )
        } else {
            0
        }
    }
}
/// # Safety
/// Command execution may reenter; only raw Native state is retained across it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_testing_beeps(
    args: *mut Value,
    no_beep: bool,
    host: *const TestingHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let mut number = [0; 65];
        let command = reovim_tv_get_string_buf_chk(h.values, args, number.as_mut_ptr());
        let mut result = 0;
        *h.called_beep = false;
        *h.suppress = true;
        *h.silent = 0;
        (h.command)(command);
        if if no_beep {
            *h.called_beep
        } else {
            !*h.called_beep
        } {
            let mut array = core::mem::MaybeUninit::<GArray>::uninit();
            reovim_testing_prepare(array.as_mut_ptr(), h);
            garray::reovim_ga_concat(
                h.arrays,
                array.as_mut_ptr(),
                if no_beep {
                    c"command did beep: "
                } else {
                    c"command did not beep: "
                }
                .as_ptr()
                .cast(),
            );
            garray::reovim_ga_concat(h.arrays, array.as_mut_ptr(), command);
            (h.assert_error)(array.as_mut_ptr());
            garray::reovim_ga_clear(h.arrays, array.as_mut_ptr());
            result = 1;
        }
        *h.suppress = false;
        *h.error_display = false;
        result
    }
}
/// # Safety
/// Grow array is initialized and argument echo allocation uses the Native value allocator.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_testing_append(
    array: *mut GArray,
    args: *mut Value,
    command: *const u8,
    host: *const TestingHost,
) {
    unsafe {
        let h = &*host;
        if (*args.add(1)).kind != UNKNOWN && (*args.add(2)).kind != UNKNOWN {
            let text = (h.echo)(args.add(2));
            garray::reovim_ga_concat(h.arrays, array, text);
            ((*h.values).free)(text.cast());
        } else {
            garray::reovim_ga_concat(h.arrays, array, command);
        }
    }
}
/// # Safety
/// Numeric values and diagnostic formats follow the Native assert_inrange contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_testing_inrange(args: *mut Value, host: *const TestingHost) -> i32 {
    unsafe {
        let h = &*host;
        let mut expected = [0u8; 200];
        let mut error = false;
        let outside;
        if (*args).kind == FLOAT || (*args.add(1)).kind == FLOAT || (*args.add(2)).kind == FLOAT {
            let lower = reovim_tv_get_float(h.values, args);
            let upper = reovim_tv_get_float(h.values, args.add(1));
            let actual = reovim_tv_get_float(h.values, args.add(2));
            outside = actual < lower || actual > upper;
            if outside {
                (h.float_range)(expected.as_mut_ptr(), expected.len(), lower, upper);
            }
        } else {
            let lower = reovim_tv_get_number_chk(h.values, args, &mut error);
            let upper = reovim_tv_get_number_chk(h.values, args.add(1), &mut error);
            let actual = reovim_tv_get_number_chk(h.values, args.add(2), &mut error);
            if error {
                return 0;
            }
            outside = actual < lower || actual > upper;
            if outside {
                (h.integer_range)(expected.as_mut_ptr(), expected.len(), lower, upper);
            }
        }
        if outside {
            fail(
                h,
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
    ($name:ident,($h:ident,$args:ident,$ret:ident),$body:block) => {
        /// # Safety
        /// Arguments/result and host follow the Native assertion builtin ABI.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(
            host: *const TestingHost,
            $args: *mut Value,
            $ret: *mut Value,
        ) {
            unsafe {
                let $h = &*host;
                $body
            }
        }
    };
}
builtin!(reovim_testing_assert_equal, (h, args, ret), {
    (*ret).data.number = reovim_testing_equal(args, 0, h) as i64;
});
builtin!(reovim_testing_assert_notequal, (h, args, ret), {
    (*ret).data.number = reovim_testing_equal(args, 1, h) as i64;
});
builtin!(reovim_testing_assert_match, (h, args, ret), {
    (*ret).data.number = reovim_testing_match(args, 2, h) as i64;
});
builtin!(reovim_testing_assert_notmatch, (h, args, ret), {
    (*ret).data.number = reovim_testing_match(args, 3, h) as i64;
});
builtin!(reovim_testing_assert_true, (h, args, ret), {
    (*ret).data.number = reovim_testing_bool(args, true, h) as i64;
});
builtin!(reovim_testing_assert_false, (h, args, ret), {
    (*ret).data.number = reovim_testing_bool(args, false, h) as i64;
});
builtin!(reovim_testing_assert_beeps, (h, args, ret), {
    (*ret).data.number = reovim_testing_beeps(args, false, h) as i64;
});
builtin!(reovim_testing_assert_nobeep, (h, args, ret), {
    (*ret).data.number = reovim_testing_beeps(args, true, h) as i64;
});
builtin!(reovim_testing_assert_inrange, (h, args, ret), {
    if (h.check_number)(args, 0) == 0
        || (h.check_number)(args, 1) == 0
        || (h.check_number)(args, 2) == 0
        || (h.check_string)(args, 3) == 0
    {
        return;
    }
    (*ret).data.number = reovim_testing_inrange(args, h) as i64;
});
builtin!(reovim_testing_assert_report, (h, args, ret), {
    let mut array = core::mem::MaybeUninit::<GArray>::uninit();
    reovim_testing_prepare(array.as_mut_ptr(), h);
    let mut buffer = [0; 65];
    let text = ((*h.values).string)(args, buffer.as_mut_ptr(), false);
    garray::reovim_ga_concat(h.arrays, array.as_mut_ptr(), text);
    (h.assert_error)(array.as_mut_ptr());
    garray::reovim_ga_clear(h.arrays, array.as_mut_ptr());
    (*ret).data.number = 1;
});
builtin!(reovim_testing_garbagecollect, (h, _args, _ret), {
    if (h.testing)() == 0 {
        (h.collect_error)();
    } else {
        (h.collect)(true);
    }
});
builtin!(reovim_testing_write_list_log, (h, args, _ret), {
    let mut buffer = [0; 65];
    let text = reovim_tv_get_string_buf_chk(h.values, args, buffer.as_mut_ptr());
    if text.is_null() {
        return;
    }
});

unsafe fn concat(h: &TestingHost, array: *mut GArray, text: *const u8) {
    unsafe {
        garray::reovim_ga_concat(h.arrays, array, text);
    }
}
/// # Safety
/// Native stack source string is allocated and source-line service is valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_testing_prepare(array: *mut GArray, host: *const TestingHost) {
    unsafe {
        let h = &*host;
        let source = (h.source)();
        garray::reovim_ga_init(h.arrays, array, 1, 100);
        if !source.is_null() {
            concat(h, array, source);
            if (h.source_line)() > 0 {
                concat(h, array, c" ".as_ptr().cast());
            }
        }
        if (h.source_line)() > 0 {
            let mut buffer = [0u8; 65];
            let length =
                (h.format_line)(buffer.as_mut_ptr(), buffer.len(), (h.source_line)() as i64);
            garray::reovim_ga_concat_len(h.arrays, array, buffer.as_ptr(), length);
        }
        if !source.is_null() || (h.source_line)() > 0 {
            concat(h, array, c": ".as_ptr().cast());
        }
        ((*h.values).free)(source.cast());
    }
}
/// # Safety
/// Text has at least length readable bytes; multi-byte characters fit the Native buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_testing_escape(
    array: *mut GArray,
    text: *const u8,
    length: i32,
    host: *const TestingHost,
) {
    unsafe {
        let h = &*host;
        if length > 1 {
            let mut buffer = [0u8; 65];
            ptr::copy(text, buffer.as_mut_ptr(), length as usize);
            buffer[length as usize] = 0;
            garray::reovim_ga_concat_len(h.arrays, array, buffer.as_ptr(), length as usize);
            return;
        }
        let escaped = match *text {
            8 => Some(c"\\b"),
            27 => Some(c"\\e"),
            12 => Some(c"\\f"),
            10 => Some(c"\\n"),
            9 => Some(c"\\t"),
            13 => Some(c"\\r"),
            b'\\' => Some(c"\\\\"),
            _ => None,
        };
        if let Some(escaped) = escaped {
            concat(h, array, escaped.as_ptr().cast());
        } else if *text < b' ' || *text == 127 {
            const HEX: &[u8; 16] = b"0123456789abcdef";
            let buffer = [
                b'\\',
                b'x',
                HEX[(*text >> 4) as usize],
                HEX[(*text & 15) as usize],
            ];
            garray::reovim_ga_concat_len(h.arrays, array, buffer.as_ptr(), 4);
        } else {
            garray::reovim_ga_append(h.arrays, array, *text);
        }
    }
}
/// # Safety
/// Text is NULL or a terminated Native byte string; no owned Rust state spans callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_testing_shorten(
    array: *mut GArray,
    mut text: *const u8,
    host: *const TestingHost,
) {
    unsafe {
        let h = &*host;
        if text.is_null() {
            concat(h, array, c"NULL".as_ptr().cast());
            return;
        }
        while *text != 0 {
            let mut repeats = 1i32;
            let mut next = text;
            let character = crate::text_unicode::reovim_text_char_adv(&mut next);
            let length = next.offset_from(text) as i32;
            while *next != 0 && character == crate::utf8::reovim_utf_ptr2char(next) {
                repeats = repeats.wrapping_add(1);
                next = next.add(length as usize);
            }
            if repeats > 20 {
                concat(h, array, c"\\[".as_ptr().cast());
                reovim_testing_escape(array, text, length, h);
                concat(h, array, c" occurs ".as_ptr().cast());
                let mut buffer = [0u8; 65];
                let size = (h.format_count)(buffer.as_mut_ptr(), buffer.len(), repeats);
                garray::reovim_ga_concat_len(h.arrays, array, buffer.as_ptr(), size);
                concat(h, array, c" times]".as_ptr().cast());
                text = next;
            } else {
                reovim_testing_escape(array, text, length, h);
                text = text.add(length as usize);
            }
        }
    }
}
/// # Safety
/// Optional message and compared values follow Native assertion tag/ownership rules.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_testing_fill(
    array: *mut GArray,
    message: *mut Value,
    expected_text: *const u8,
    expected: *mut Value,
    actual: *mut Value,
    kind: i32,
    host: *const TestingHost,
) {
    unsafe {
        let h = &*host;
        let mut copied = false;
        let mut omitted = 0i32;
        if (*message).kind != UNKNOWN
            && !((*message).kind == STRING
                && ((*message).data.string.is_null() || *(*message).data.string == 0))
        {
            let text = (h.echo)(message);
            concat(h, array, text);
            ((*h.values).free)(text.cast());
            concat(h, array, c": ".as_ptr().cast());
        }
        concat(
            h,
            array,
            match kind {
                2 | 3 => c"Pattern ",
                1 => c"Expected not equal to ",
                _ => c"Expected ",
            }
            .as_ptr()
            .cast(),
        );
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
                (*expected).data.dict = reovim_tv_dict_alloc(h.values);
                (*actual).data.dict = reovim_tv_dict_alloc(h.values);
                let mut todo = (*left).table.used as i32;
                let mut item = (*left).table.array;
                while todo > 0 {
                    let key = (*item).key;
                    if !key.is_null() && key != (*h.values).removed {
                        let other = reovim_tv_dict_find(h.values, right, key, -1);
                        let value = key
                            .sub(core::mem::offset_of!(DictItem, key))
                            .cast_mut()
                            .cast::<Value>();
                        if other.is_null()
                            || !reovim_tv_equal(
                                h.values,
                                value,
                                ptr::addr_of_mut!((*other).value),
                                false,
                            )
                        {
                            let length = core::ffi::CStr::from_ptr(key.cast()).to_bytes().len();
                            reovim_tv_dict_add_tv(
                                h.values,
                                (*expected).data.dict,
                                key,
                                length,
                                value,
                            );
                            if !other.is_null() {
                                reovim_tv_dict_add_tv(
                                    h.values,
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
                    if !key.is_null() && key != (*h.values).removed {
                        if reovim_tv_dict_find(h.values, left, key, -1).is_null() {
                            let length = core::ffi::CStr::from_ptr(key.cast()).to_bytes().len();
                            let value = key
                                .sub(core::mem::offset_of!(DictItem, key))
                                .cast::<Value>();
                            reovim_tv_dict_add_tv(
                                h.values,
                                (*actual).data.dict,
                                key,
                                length,
                                value,
                            );
                        }
                        todo -= 1;
                    }
                    item = item.add(1);
                }
            }
            let text = (h.encode)(expected);
            reovim_testing_shorten(array, text, h);
            ((*h.values).free)(text.cast());
        } else {
            if kind == 4 {
                concat(h, array, c"'".as_ptr().cast());
            }
            reovim_testing_shorten(array, expected_text, h);
            if kind == 4 {
                concat(h, array, c"'".as_ptr().cast());
            }
        }
        if kind != 1 {
            concat(
                h,
                array,
                match kind {
                    2 => c" does not match ",
                    3 => c" does match ",
                    _ => c" but got ",
                }
                .as_ptr()
                .cast(),
            );
            let text = (h.encode)(actual);
            reovim_testing_shorten(array, text, h);
            ((*h.values).free)(text.cast());
            if omitted != 0 {
                let mut buffer = [0u8; 100];
                let length = (h.format_omitted)(buffer.as_mut_ptr(), buffer.len(), omitted);
                garray::reovim_ga_concat_len(h.arrays, array, buffer.as_ptr(), length);
            }
        }
        if copied {
            clear_value(&*h.values, expected);
            clear_value(&*h.values, actual);
        }
    }
}

unsafe extern "C" {
    fn fgetc(file: *mut c_void) -> i32;
    fn fclose(file: *mut c_void) -> i32;
}
/// # Safety
/// File APIs and shared I/O buffer follow the Native binary-read contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_testing_equalfile(
    args: *mut Value,
    host: *const TestingHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let mut first = [0; 65];
        let mut second = [0; 65];
        let name1 = reovim_tv_get_string_buf_chk(h.values, args, first.as_mut_ptr());
        let name2 = reovim_tv_get_string_buf_chk(h.values, args.add(1), second.as_mut_ptr());
        if name1.is_null() || name2.is_null() {
            return 0;
        }
        *h.io = 0;
        let mut length = 0usize;
        let file1 = (h.open)(name1, h.read_mode);
        let mut line1 = [0u8; 200];
        let mut line2 = [0u8; 200];
        let mut index = 0usize;
        if file1.is_null() {
            length = (h.file_error)(h.io, h.io_size, name1);
        } else {
            let file2 = (h.open)(name2, h.read_mode);
            if file2.is_null() {
                fclose(file1);
                length = (h.file_error)(h.io, h.io_size, name2);
            } else {
                let mut line = 1i64;
                let mut count = 0i64;
                loop {
                    let left = fgetc(file1);
                    let right = fgetc(file2);
                    if left == h.eof {
                        if right != h.eof {
                            let message = c"first file is shorter";
                            ptr::copy_nonoverlapping(
                                message.as_ptr().cast::<u8>(),
                                h.io,
                                message.to_bytes_with_nul().len(),
                            );
                            length = message.to_bytes().len();
                        }
                        break;
                    } else if right == h.eof {
                        let message = c"second file is shorter";
                        ptr::copy_nonoverlapping(
                            message.as_ptr().cast::<u8>(),
                            h.io,
                            message.to_bytes_with_nul().len(),
                        );
                        length = message.to_bytes().len();
                        break;
                    } else {
                        line1[index] = left as u8;
                        line2[index] = right as u8;
                        index += 1;
                        if left != right {
                            length = (h.difference)(h.io, h.io_size, count, line);
                            break;
                        }
                    }
                    if left == 10 {
                        line = line.wrapping_add(1);
                        index = 0;
                    } else if index + 2 == line1.len() {
                        ptr::copy(line1.as_ptr().add(100), line1.as_mut_ptr(), index - 100);
                        ptr::copy(line2.as_ptr().add(100), line2.as_mut_ptr(), index - 100);
                        index -= 100;
                    }
                    count = count.wrapping_add(1);
                }
                fclose(file1);
                fclose(file2);
            }
        }
        if length > 0 {
            let mut array = core::mem::MaybeUninit::<GArray>::uninit();
            let array = array.as_mut_ptr();
            reovim_testing_prepare(array, h);
            if (*args.add(2)).kind != UNKNOWN {
                let message = (h.echo)(args.add(2));
                concat(h, array, message);
                ((*h.values).free)(message.cast());
                concat(h, array, c": ".as_ptr().cast());
            }
            garray::reovim_ga_concat_len(h.arrays, array, h.io, length);
            if index > 0 {
                line1[index] = 0;
                line2[index] = 0;
                concat(h, array, c" after \"".as_ptr().cast());
                garray::reovim_ga_concat_len(h.arrays, array, line1.as_ptr(), index);
                if core::ffi::CStr::from_ptr(line1.as_ptr().cast())
                    != core::ffi::CStr::from_ptr(line2.as_ptr().cast())
                {
                    concat(h, array, c"\" vs \"".as_ptr().cast());
                    garray::reovim_ga_concat_len(h.arrays, array, line2.as_ptr(), index);
                }
                concat(h, array, c"\"".as_ptr().cast());
            }
            (h.assert_error)(array);
            garray::reovim_ga_clear(h.arrays, array);
            return 1;
        }
        0
    }
}
builtin!(reovim_testing_assert_equalfile, (h, args, ret), {
    (*ret).data.number = reovim_testing_equalfile(args, h) as i64;
});
builtin!(reovim_testing_assert_exception, (h, args, ret), {
    let mut buffer = [0; 65];
    let error = reovim_tv_get_string_buf_chk(h.values, args, buffer.as_mut_ptr());
    if *(h.exception_string)() == 0 {
        let mut array = core::mem::MaybeUninit::<GArray>::uninit();
        let array = array.as_mut_ptr();
        reovim_testing_prepare(array, h);
        concat(h, array, c"v:exception is not set".as_ptr().cast());
        (h.assert_error)(array);
        garray::reovim_ga_clear(h.arrays, array);
        (*ret).data.number = 1;
    } else if !error.is_null() {
        let exception = (h.exception_string)();
        let text = core::ffi::CStr::from_ptr(exception.cast()).to_bytes();
        let expected = core::ffi::CStr::from_ptr(error.cast()).to_bytes();
        let found =
            expected.is_empty() || text.windows(expected.len()).any(|part| part == expected);
        if !found {
            let mut array = core::mem::MaybeUninit::<GArray>::uninit();
            let array = array.as_mut_ptr();
            reovim_testing_prepare(array, h);
            reovim_testing_fill(
                array,
                args.add(1),
                ptr::null(),
                args,
                (h.exception_value)(),
                5,
                h,
            );
            (h.assert_error)(array);
            garray::reovim_ga_clear(h.arrays, array);
            (*ret).data.number = 1;
        }
    }
});

#[repr(C)]
pub struct FailsHost {
    testing: *const TestingHost,
    check_first: unsafe extern "C" fn(*const Value, i32) -> i32,
    check_second: unsafe extern "C" fn(*const Value, i32) -> i32,
    check_number: unsafe extern "C" fn(*const Value, i32) -> i32,
    command_string: unsafe extern "C" fn(*const Value) -> *const u8,
    trylevel: *mut i32,
    called_emsg: *mut i32,
    in_assert: *mut bool,
    no_wait: *mut i32,
    did_emsg: *mut i32,
    got_int: *mut bool,
    msg_col: *mut i32,
    need_wait: *mut bool,
    lines_left: *mut i32,
    rows: *const i32,
    error_message: *mut *mut u8,
    error_line: *mut core::ffi::c_long,
    error_context: *mut *mut u8,
    errmsg: unsafe extern "C" fn() -> *const u8,
    clear_errmsg: unsafe extern "C" fn(),
    reset_scroll: unsafe extern "C" fn(),
    wrong_argument: unsafe extern "C" fn(i32),
}
unsafe fn contains_text(text: *const u8, needle: *const u8) -> bool {
    unsafe {
        if needle.is_null() {
            return false;
        }
        let needle = core::ffi::CStr::from_ptr(needle.cast()).to_bytes();
        needle.is_empty()
            || core::ffi::CStr::from_ptr(text.cast())
                .to_bytes()
                .windows(needle.len())
                .any(|w| w == needle)
    }
}
/// # Safety
/// Arguments and state pointers follow the Native assert_fails contract. Command and
/// pattern callbacks may mutate global error state; it is read again after each call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_testing_assert_fails(
    host: *const FailsHost,
    args: *mut Value,
    result: *mut Value,
) {
    unsafe {
        let f = &*host;
        let h = &*f.testing;
        let saved = *f.trylevel;
        let before = *f.called_emsg;
        if (f.check_first)(args, 0) == 0
            || (f.check_second)(args, 1) == 0
            || ((*args.add(1)).kind != UNKNOWN
                && (*args.add(2)).kind != UNKNOWN
                && ((f.check_number)(args, 3) == 0
                    || ((*args.add(3)).kind != UNKNOWN && (h.check_string)(args, 4) == 0)))
        {
            return;
        }
        *f.trylevel = 0;
        *h.suppress = true;
        *f.in_assert = true;
        *f.no_wait = (*f.no_wait).wrapping_add(1);
        let command = (f.command_string)(args);
        (h.command)(command);
        *f.trylevel = saved;
        *h.suppress = false;
        let mut wrong = 0;
        let mut allocated = ptr::null_mut();
        'check: {
            if *f.called_emsg == before {
                let mut array = core::mem::MaybeUninit::<GArray>::uninit();
                let a = array.as_mut_ptr();
                reovim_testing_prepare(a, h);
                garray::reovim_ga_concat(h.arrays, a, c"command did not fail: ".as_ptr().cast());
                reovim_testing_append(a, args, command, h);
                (h.assert_error)(a);
                garray::reovim_ga_clear(h.arrays, a);
                (*result).data.number = 1;
            } else if (*args.add(1)).kind != UNKNOWN {
                let mut buffer = [0u8; 65];
                let expected;
                let mut expected_string = ptr::null();
                let mut found = false;
                let mut index = 1usize;
                let mut actual = if (*f.error_message).is_null() {
                    c"[unknown]".as_ptr().cast()
                } else {
                    *f.error_message
                };
                if (*args.add(1)).kind == STRING {
                    expected =
                        reovim_tv_get_string_buf_chk(h.values, args.add(1), buffer.as_mut_ptr());
                    found = !contains_text(actual, expected);
                } else if (*args.add(1)).kind == LIST {
                    let list = (*args.add(1)).data.list;
                    if list.is_null() || (*list).len < 1 || (*list).len > 2 {
                        wrong = 2;
                        break 'check;
                    }
                    expected = reovim_tv_get_string_buf_chk(
                        h.values,
                        ptr::addr_of!((*(*list).first).value),
                        buffer.as_mut_ptr(),
                    );
                    if expected.is_null() {
                        break 'check;
                    }
                    if expression::evaluator::reovim_pattern_match(
                        h.evaluator,
                        expected,
                        actual,
                        false,
                    ) == 0
                    {
                        found = true;
                        expected_string = expected;
                    } else if (*list).len == 2 {
                        let source = (f.errmsg)();
                        allocated = duplicate(&*h.values, source, garray::string_len(source));
                        actual = allocated;
                        let last = reovim_tv_get_string_buf_chk(
                            h.values,
                            ptr::addr_of!((*(*list).last).value),
                            buffer.as_mut_ptr(),
                        );
                        if last.is_null() {
                            break 'check;
                        }
                        if expression::evaluator::reovim_pattern_match(
                            h.evaluator,
                            last,
                            actual,
                            false,
                        ) == 0
                        {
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
                        && (*args.add(3)).data.number != *f.error_line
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
                            && expression::evaluator::reovim_pattern_match(
                                h.evaluator,
                                pattern,
                                *f.error_context,
                                false,
                            ) == 0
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
                        actual_value.data.number = *f.error_line;
                    } else if index == 4 {
                        actual_value.data.string = *f.error_context;
                    }
                    let mut array = core::mem::MaybeUninit::<GArray>::uninit();
                    let a = array.as_mut_ptr();
                    reovim_testing_prepare(a, h);
                    reovim_testing_fill(
                        a,
                        args.add(2),
                        expected_string,
                        args.add(index),
                        &mut actual_value,
                        4,
                        h,
                    );
                    garray::reovim_ga_concat(h.arrays, a, c": ".as_ptr().cast());
                    reovim_testing_append(a, args, command, h);
                    (h.assert_error)(a);
                    garray::reovim_ga_clear(h.arrays, a);
                    (*result).data.number = 1;
                }
            }
        }
        *f.trylevel = saved;
        *h.suppress = false;
        *f.in_assert = false;
        *f.did_emsg = 0;
        *f.got_int = false;
        *f.msg_col = 0;
        *f.no_wait = (*f.no_wait).wrapping_sub(1);
        *f.need_wait = false;
        *h.error_display = false;
        (f.reset_scroll)();
        *f.lines_left = *f.rows;
        ((*h.values).free)((*f.error_message).cast());
        *f.error_message = ptr::null_mut();
        ((*h.values).free)(allocated.cast());
        (f.clear_errmsg)();
        if wrong != 0 {
            (f.wrong_argument)(wrong);
        }
    }
}

crate::foundations::layout!(
    reovim_final_layout_11,
    TestingHost {
        values,
        arrays,
        evaluator,
        assert_error,
        echo,
        called_beep,
        suppress,
        silent,
        error_display,
        command,
        check_number,
        check_string,
        float_range,
        integer_range,
        testing,
        collect,
        collect_error,
        source,
        source_line,
        format_line,
        format_count,
        encode,
        format_omitted,
        open,
        read_mode,
        io,
        io_size,
        eof,
        file_error,
        difference,
        exception_string,
        exception_value
    }
);

crate::foundations::layout!(
    reovim_final_layout_12,
    FailsHost {
        testing,
        check_first,
        check_second,
        check_number,
        command_string,
        trylevel,
        called_emsg,
        in_assert,
        no_wait,
        did_emsg,
        got_int,
        msg_col,
        need_wait,
        lines_left,
        rows,
        error_message,
        error_line,
        error_context,
        errmsg,
        clear_errmsg,
        reset_scroll,
        wrong_argument
    }
);
