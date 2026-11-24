//! Vimscript assertions retain Native diagnostics and reentrant command state.
use super::*;
mod retired;
unsafe fn fail(
    args: *mut Value,
    message: *const u8,
    expected: *mut Value,
    actual: *mut Value,
    kind: i32,
) -> i32 {
    unsafe {
        let mut array = core::mem::MaybeUninit::<GArray>::uninit();
        reovim_testing_prepare(array.as_mut_ptr());
        reovim_testing_fill(array.as_mut_ptr(), args, message, expected, actual, kind);
        retired::assert_error(array.as_mut_ptr());
        garray::reovim_ga_clear((&raw const retired::reovim_array_host), array.as_mut_ptr());
        1
    }
}
/// # Safety
/// Assertion arguments and the shared Native value host are live on this thread.
pub(super) unsafe fn reovim_testing_equal(args: *mut Value, kind: i32) -> i32 {
    unsafe {
        if reovim_tv_equal(
            (&raw const retired::reovim_value_host),
            args,
            args.add(1),
            false,
        ) != (kind == 0)
        {
            fail(args.add(2), ptr::null(), args, args.add(1), kind)
        } else {
            0
        }
    }
}
/// # Safety
/// Argument values and diagnostic callbacks follow the Native assertion contract.
pub(super) unsafe fn reovim_testing_match(args: *mut Value, kind: i32) -> i32 {
    unsafe {
        let mut first = [0; 65];
        let mut second = [0; 65];
        let pattern = reovim_tv_get_string_buf_chk(
            (&raw const retired::reovim_value_host),
            args,
            first.as_mut_ptr(),
        );
        let text = reovim_tv_get_string_buf_chk(
            (&raw const retired::reovim_value_host),
            args.add(1),
            second.as_mut_ptr(),
        );
        if !pattern.is_null()
            && !text.is_null()
            && expression::evaluator::reovim_pattern_match(
                (&raw const retired::reovim_evaluator_host),
                pattern,
                text,
                false,
            ) != i32::from(kind == 2)
        {
            fail(args.add(2), ptr::null(), args, args.add(1), kind)
        } else {
            0
        }
    }
}
/// # Safety
/// Values select initialized union fields; optional message is the next argument.
pub(super) unsafe fn reovim_testing_bool(args: *mut Value, truth: bool) -> i32 {
    unsafe {
        let mut error = false;
        if ((*args).kind != NUMBER
            || (reovim_tv_get_number_chk(
                (&raw const retired::reovim_value_host),
                args,
                &mut error,
            ) == 0)
                == truth
            || error)
            && ((*args).kind != BOOL || (*args).data.small != i32::from(truth))
        {
            fail(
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
pub(super) unsafe fn reovim_testing_beeps(args: *mut Value, no_beep: bool) -> i32 {
    unsafe {
        let mut number = [0; 65];
        let command = reovim_tv_get_string_buf_chk(
            (&raw const retired::reovim_value_host),
            args,
            number.as_mut_ptr(),
        );
        let mut result = 0;
        (*retired::called_vim_beep()) = false;
        (*retired::suppress_errthrow()) = true;
        (*retired::emsg_silent()) = 0;
        retired::do_cmdline_cmd(command);
        if if no_beep {
            *retired::called_vim_beep()
        } else {
            !(*retired::called_vim_beep())
        } {
            let mut array = core::mem::MaybeUninit::<GArray>::uninit();
            reovim_testing_prepare(array.as_mut_ptr());
            garray::reovim_ga_concat(
                (&raw const retired::reovim_array_host),
                array.as_mut_ptr(),
                if no_beep {
                    c"command did beep: "
                } else {
                    c"command did not beep: "
                }
                .as_ptr()
                .cast(),
            );
            garray::reovim_ga_concat(
                (&raw const retired::reovim_array_host),
                array.as_mut_ptr(),
                command,
            );
            retired::assert_error(array.as_mut_ptr());
            garray::reovim_ga_clear((&raw const retired::reovim_array_host), array.as_mut_ptr());
            result = 1;
        }
        (*retired::suppress_errthrow()) = false;
        (*retired::emsg_on_display()) = false;
        result
    }
}
/// # Safety
/// Grow array is initialized and argument echo allocation uses the Native value allocator.
pub(super) unsafe fn reovim_testing_append(
    array: *mut GArray,
    args: *mut Value,
    command: *const u8,
) {
    unsafe {
        if (*args.add(1)).kind != UNKNOWN && (*args.add(2)).kind != UNKNOWN {
            let text = retired::reovim_testing_echo(args.add(2));
            garray::reovim_ga_concat((&raw const retired::reovim_array_host), array, text);
            (retired::reovim_value_host.free)(text.cast());
        } else {
            garray::reovim_ga_concat((&raw const retired::reovim_array_host), array, command);
        }
    }
}
/// # Safety
/// Numeric values and diagnostic formats follow the Native assert_inrange contract.
pub(super) unsafe fn reovim_testing_inrange(args: *mut Value) -> i32 {
    unsafe {
        let mut expected = [0u8; 200];
        let mut error = false;
        let outside;
        if (*args).kind == FLOAT || (*args.add(1)).kind == FLOAT || (*args.add(2)).kind == FLOAT {
            let lower = reovim_tv_get_float((&raw const retired::reovim_value_host), args);
            let upper = reovim_tv_get_float((&raw const retired::reovim_value_host), args.add(1));
            let actual = reovim_tv_get_float((&raw const retired::reovim_value_host), args.add(2));
            outside = actual < lower || actual > upper;
            if outside {
                retired::reovim_testing_float_range(
                    expected.as_mut_ptr(),
                    expected.len(),
                    lower,
                    upper,
                );
            }
        } else {
            let lower =
                reovim_tv_get_number_chk((&raw const retired::reovim_value_host), args, &mut error);
            let upper = reovim_tv_get_number_chk(
                (&raw const retired::reovim_value_host),
                args.add(1),
                &mut error,
            );
            let actual = reovim_tv_get_number_chk(
                (&raw const retired::reovim_value_host),
                args.add(2),
                &mut error,
            );
            if error {
                return 0;
            }
            outside = actual < lower || actual > upper;
            if outside {
                retired::reovim_testing_integer_range(
                    expected.as_mut_ptr(),
                    expected.len(),
                    lower,
                    upper,
                );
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
    (*ret).data.number = reovim_testing_bool(args, true) as i64;
});
builtin!(reovim_testing_assert_false, (h, args, ret), {
    (*ret).data.number = reovim_testing_bool(args, false) as i64;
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
    let mut array = core::mem::MaybeUninit::<GArray>::uninit();
    reovim_testing_prepare(array.as_mut_ptr());
    let mut buffer = [0; 65];
    let text = (retired::reovim_value_host.string)(args, buffer.as_mut_ptr(), false);
    garray::reovim_ga_concat(
        (&raw const retired::reovim_array_host),
        array.as_mut_ptr(),
        text,
    );
    retired::assert_error(array.as_mut_ptr());
    garray::reovim_ga_clear((&raw const retired::reovim_array_host), array.as_mut_ptr());
    (*ret).data.number = 1;
});
builtin!(reovim_testing_garbagecollect, (h, _args, _ret), {
    if retired::reovim_testing_flag() == 0 {
        retired::reovim_testing_collect_error();
    } else {
        retired::garbage_collect(true);
    }
});
builtin!(reovim_testing_write_list_log, (h, args, _ret), {
    let mut buffer = [0; 65];
    let text = reovim_tv_get_string_buf_chk(
        (&raw const retired::reovim_value_host),
        args,
        buffer.as_mut_ptr(),
    );
    if text.is_null() {
        return;
    }
});

unsafe fn concat(array: *mut GArray, text: *const u8) {
    unsafe {
        garray::reovim_ga_concat((&raw const retired::reovim_array_host), array, text);
    }
}
/// # Safety
/// Native stack source string is allocated and source-line service is valid.
pub(super) unsafe fn reovim_testing_prepare(array: *mut GArray) {
    unsafe {
        let source = retired::reovim_testing_source();
        garray::reovim_ga_init((&raw const retired::reovim_array_host), array, 1, 100);
        if !source.is_null() {
            concat(array, source);
            if retired::reovim_testing_line() > 0 {
                concat(array, c" ".as_ptr().cast());
            }
        }
        if retired::reovim_testing_line() > 0 {
            let mut buffer = [0u8; 65];
            let length = retired::reovim_testing_format_line(
                buffer.as_mut_ptr(),
                buffer.len(),
                retired::reovim_testing_line() as i64,
            );
            garray::reovim_ga_concat_len(
                (&raw const retired::reovim_array_host),
                array,
                buffer.as_ptr(),
                length,
            );
        }
        if !source.is_null() || retired::reovim_testing_line() > 0 {
            concat(array, c": ".as_ptr().cast());
        }
        (retired::reovim_value_host.free)(source.cast());
    }
}
/// # Safety
/// Text has at least length readable bytes; multi-byte characters fit the Native buffer.
pub(super) unsafe fn reovim_testing_escape(array: *mut GArray, text: *const u8, length: i32) {
    unsafe {
        if length > 1 {
            let mut buffer = [0u8; 65];
            ptr::copy(text, buffer.as_mut_ptr(), length as usize);
            buffer[length as usize] = 0;
            garray::reovim_ga_concat_len(
                (&raw const retired::reovim_array_host),
                array,
                buffer.as_ptr(),
                length as usize,
            );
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
            concat(array, escaped.as_ptr().cast());
        } else if *text < b' ' || *text == 127 {
            const HEX: &[u8; 16] = b"0123456789abcdef";
            let buffer = [
                b'\\',
                b'x',
                HEX[(*text >> 4) as usize],
                HEX[(*text & 15) as usize],
            ];
            garray::reovim_ga_concat_len(
                (&raw const retired::reovim_array_host),
                array,
                buffer.as_ptr(),
                4,
            );
        } else {
            garray::reovim_ga_append((&raw const retired::reovim_array_host), array, *text);
        }
    }
}
/// # Safety
/// Text is NULL or a terminated Native byte string; no owned Rust state spans callbacks.
pub(super) unsafe fn reovim_testing_shorten(array: *mut GArray, mut text: *const u8) {
    unsafe {
        if text.is_null() {
            concat(array, c"NULL".as_ptr().cast());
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
                concat(array, c"\\[".as_ptr().cast());
                reovim_testing_escape(array, text, length);
                concat(array, c" occurs ".as_ptr().cast());
                let mut buffer = [0u8; 65];
                let size = retired::reovim_testing_format_count(
                    buffer.as_mut_ptr(),
                    buffer.len(),
                    repeats,
                );
                garray::reovim_ga_concat_len(
                    (&raw const retired::reovim_array_host),
                    array,
                    buffer.as_ptr(),
                    size,
                );
                concat(array, c" times]".as_ptr().cast());
                text = next;
            } else {
                reovim_testing_escape(array, text, length);
                text = text.add(length as usize);
            }
        }
    }
}
/// # Safety
/// Optional message and compared values follow Native assertion tag/ownership rules.
pub(super) unsafe fn reovim_testing_fill(
    array: *mut GArray,
    message: *mut Value,
    expected_text: *const u8,
    expected: *mut Value,
    actual: *mut Value,
    kind: i32,
) {
    unsafe {
        let mut copied = false;
        let mut omitted = 0i32;
        if (*message).kind != UNKNOWN
            && !((*message).kind == STRING
                && ((*message).data.string.is_null() || *(*message).data.string == 0))
        {
            let text = retired::reovim_testing_echo(message);
            concat(array, text);
            (retired::reovim_value_host.free)(text.cast());
            concat(array, c": ".as_ptr().cast());
        }
        concat(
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
                (*expected).data.dict = reovim_tv_dict_alloc(&raw const retired::reovim_value_host);
                (*actual).data.dict = reovim_tv_dict_alloc(&raw const retired::reovim_value_host);
                let mut todo = (*left).table.used as i32;
                let mut item = (*left).table.array;
                while todo > 0 {
                    let key = (*item).key;
                    if !key.is_null() && key != retired::reovim_value_host.removed {
                        let other = reovim_tv_dict_find(
                            (&raw const retired::reovim_value_host),
                            right,
                            key,
                            -1,
                        );
                        let value = key
                            .sub(core::mem::offset_of!(DictItem, key))
                            .cast_mut()
                            .cast::<Value>();
                        if other.is_null()
                            || !reovim_tv_equal(
                                (&raw const retired::reovim_value_host),
                                value,
                                ptr::addr_of_mut!((*other).value),
                                false,
                            )
                        {
                            let length = core::ffi::CStr::from_ptr(key.cast()).to_bytes().len();
                            reovim_tv_dict_add_tv(
                                (&raw const retired::reovim_value_host),
                                (*expected).data.dict,
                                key,
                                length,
                                value,
                            );
                            if !other.is_null() {
                                reovim_tv_dict_add_tv(
                                    (&raw const retired::reovim_value_host),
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
                    if !key.is_null() && key != retired::reovim_value_host.removed {
                        if reovim_tv_dict_find(
                            (&raw const retired::reovim_value_host),
                            left,
                            key,
                            -1,
                        )
                        .is_null()
                        {
                            let length = core::ffi::CStr::from_ptr(key.cast()).to_bytes().len();
                            let value = key
                                .sub(core::mem::offset_of!(DictItem, key))
                                .cast::<Value>();
                            reovim_tv_dict_add_tv(
                                (&raw const retired::reovim_value_host),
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
            let text = retired::reovim_testing_encode(expected);
            reovim_testing_shorten(array, text);
            (retired::reovim_value_host.free)(text.cast());
        } else {
            if kind == 4 {
                concat(array, c"'".as_ptr().cast());
            }
            reovim_testing_shorten(array, expected_text);
            if kind == 4 {
                concat(array, c"'".as_ptr().cast());
            }
        }
        if kind != 1 {
            concat(
                array,
                match kind {
                    2 => c" does not match ",
                    3 => c" does match ",
                    _ => c" but got ",
                }
                .as_ptr()
                .cast(),
            );
            let text = retired::reovim_testing_encode(actual);
            reovim_testing_shorten(array, text);
            (retired::reovim_value_host.free)(text.cast());
            if omitted != 0 {
                let mut buffer = [0u8; 100];
                let length =
                    retired::reovim_testing_omitted(buffer.as_mut_ptr(), buffer.len(), omitted);
                garray::reovim_ga_concat_len(
                    (&raw const retired::reovim_array_host),
                    array,
                    buffer.as_ptr(),
                    length,
                );
            }
        }
        if copied {
            clear_value(&retired::reovim_value_host, expected);
            clear_value(&retired::reovim_value_host, actual);
        }
    }
}

use crate::ffi::libc_ext::{fclose, fgetc};
/// # Safety
/// File APIs and shared I/O buffer follow the Native binary-read contract.
pub(super) unsafe fn reovim_testing_equalfile(args: *mut Value) -> i32 {
    unsafe {
        let mut first = [0; 65];
        let mut second = [0; 65];
        let name1 = reovim_tv_get_string_buf_chk(
            (&raw const retired::reovim_value_host),
            args,
            first.as_mut_ptr(),
        );
        let name2 = reovim_tv_get_string_buf_chk(
            (&raw const retired::reovim_value_host),
            args.add(1),
            second.as_mut_ptr(),
        );
        if name1.is_null() || name2.is_null() {
            return 0;
        }
        *(&raw mut (*retired::IObuff())).cast::<u8>() = 0;
        let mut length = 0usize;
        let file1 = retired::os_fopen(name1, c"rb".as_ptr().cast::<u8>());
        let mut line1 = [0u8; 200];
        let mut line2 = [0u8; 200];
        let mut index = 0usize;
        if file1.is_null() {
            length = retired::reovim_testing_file_error(
                (&raw mut (*retired::IObuff())).cast::<u8>(),
                retired::IOSIZE,
                name1,
            );
        } else {
            let file2 = retired::os_fopen(name2, c"rb".as_ptr().cast::<u8>());
            if file2.is_null() {
                fclose(file1);
                length = retired::reovim_testing_file_error(
                    (&raw mut (*retired::IObuff())).cast::<u8>(),
                    retired::IOSIZE,
                    name2,
                );
            } else {
                let mut line = 1i64;
                let mut count = 0i64;
                loop {
                    let left = fgetc(file1);
                    let right = fgetc(file2);
                    if left == retired::EOF {
                        if right != retired::EOF {
                            let message = c"first file is shorter";
                            ptr::copy_nonoverlapping(
                                message.as_ptr().cast::<u8>(),
                                (&raw mut (*retired::IObuff())).cast::<u8>(),
                                message.to_bytes_with_nul().len(),
                            );
                            length = message.to_bytes().len();
                        }
                        break;
                    } else if right == retired::EOF {
                        let message = c"second file is shorter";
                        ptr::copy_nonoverlapping(
                            message.as_ptr().cast::<u8>(),
                            (&raw mut (*retired::IObuff())).cast::<u8>(),
                            message.to_bytes_with_nul().len(),
                        );
                        length = message.to_bytes().len();
                        break;
                    } else {
                        line1[index] = left as u8;
                        line2[index] = right as u8;
                        index += 1;
                        if left != right {
                            length = retired::reovim_testing_difference(
                                (&raw mut (*retired::IObuff())).cast::<u8>(),
                                retired::IOSIZE,
                                count,
                                line,
                            );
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
            reovim_testing_prepare(array);
            if (*args.add(2)).kind != UNKNOWN {
                let message = retired::reovim_testing_echo(args.add(2));
                concat(array, message);
                (retired::reovim_value_host.free)(message.cast());
                concat(array, c": ".as_ptr().cast());
            }
            garray::reovim_ga_concat_len(
                (&raw const retired::reovim_array_host),
                array,
                (&raw mut (*retired::IObuff())).cast::<u8>(),
                length,
            );
            if index > 0 {
                line1[index] = 0;
                line2[index] = 0;
                concat(array, c" after \"".as_ptr().cast());
                garray::reovim_ga_concat_len(
                    (&raw const retired::reovim_array_host),
                    array,
                    line1.as_ptr(),
                    index,
                );
                if core::ffi::CStr::from_ptr(line1.as_ptr().cast())
                    != core::ffi::CStr::from_ptr(line2.as_ptr().cast())
                {
                    concat(array, c"\" vs \"".as_ptr().cast());
                    garray::reovim_ga_concat_len(
                        (&raw const retired::reovim_array_host),
                        array,
                        line2.as_ptr(),
                        index,
                    );
                }
                concat(array, c"\"".as_ptr().cast());
            }
            retired::assert_error(array);
            garray::reovim_ga_clear((&raw const retired::reovim_array_host), array);
            return 1;
        }
        0
    }
}
builtin!(reovim_testing_assert_equalfile, (h, args, ret), {
    (*ret).data.number = reovim_testing_equalfile(args) as i64;
});
builtin!(reovim_testing_assert_exception, (h, args, ret), {
    let mut buffer = [0; 65];
    let error = reovim_tv_get_string_buf_chk(
        (&raw const retired::reovim_value_host),
        args,
        buffer.as_mut_ptr(),
    );
    if *retired::reovim_testing_exception_string() == 0 {
        let mut array = core::mem::MaybeUninit::<GArray>::uninit();
        let array = array.as_mut_ptr();
        reovim_testing_prepare(array);
        concat(array, c"v:exception is not set".as_ptr().cast());
        retired::assert_error(array);
        garray::reovim_ga_clear((&raw const retired::reovim_array_host), array);
        (*ret).data.number = 1;
    } else if !error.is_null() {
        let exception = retired::reovim_testing_exception_string();
        let text = core::ffi::CStr::from_ptr(exception.cast()).to_bytes();
        let expected = core::ffi::CStr::from_ptr(error.cast()).to_bytes();
        let found =
            expected.is_empty() || text.windows(expected.len()).any(|part| part == expected);
        if !found {
            let mut array = core::mem::MaybeUninit::<GArray>::uninit();
            let array = array.as_mut_ptr();
            reovim_testing_prepare(array);
            reovim_testing_fill(
                array,
                args.add(1),
                ptr::null(),
                args,
                retired::reovim_testing_exception_value(),
                5,
            );
            retired::assert_error(array);
            garray::reovim_ga_clear((&raw const retired::reovim_array_host), array);
            (*ret).data.number = 1;
        }
    }
});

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
pub(super) unsafe fn reovim_testing_assert_fails(args: *mut Value, result: *mut Value) {
    unsafe {
        let saved = *retired::trylevel();
        let before = *retired::called_emsg();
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
        (*retired::trylevel()) = 0;
        (*retired::suppress_errthrow()) = true;
        (*retired::in_assert_fails()) = true;
        (*retired::no_wait_return()) = (*retired::no_wait_return()).wrapping_add(1);
        let command = retired::tv_get_string_chk(args);
        retired::do_cmdline_cmd(command);
        (*retired::trylevel()) = saved;
        (*retired::suppress_errthrow()) = false;
        let mut wrong = 0;
        let mut allocated = ptr::null_mut();
        'check: {
            if (*retired::called_emsg()) == before {
                let mut array = core::mem::MaybeUninit::<GArray>::uninit();
                let a = array.as_mut_ptr();
                reovim_testing_prepare(a);
                garray::reovim_ga_concat(
                    (&raw const retired::reovim_array_host),
                    a,
                    c"command did not fail: ".as_ptr().cast(),
                );
                reovim_testing_append(a, args, command);
                retired::assert_error(a);
                garray::reovim_ga_clear((&raw const retired::reovim_array_host), a);
                (*result).data.number = 1;
            } else if (*args.add(1)).kind != UNKNOWN {
                let mut buffer = [0u8; 65];
                let expected;
                let mut expected_string = ptr::null();
                let mut found = false;
                let mut index = 1usize;
                let mut actual = if (*retired::emsg_assert_fails_msg()).is_null() {
                    c"[unknown]".as_ptr().cast()
                } else {
                    *retired::emsg_assert_fails_msg()
                };
                if (*args.add(1)).kind == STRING {
                    expected = reovim_tv_get_string_buf_chk(
                        (&raw const retired::reovim_value_host),
                        args.add(1),
                        buffer.as_mut_ptr(),
                    );
                    found = !contains_text(actual, expected);
                } else if (*args.add(1)).kind == LIST {
                    let list = (*args.add(1)).data.list;
                    if list.is_null() || (*list).len < 1 || (*list).len > 2 {
                        wrong = 2;
                        break 'check;
                    }
                    expected = reovim_tv_get_string_buf_chk(
                        (&raw const retired::reovim_value_host),
                        ptr::addr_of!((*(*list).first).value),
                        buffer.as_mut_ptr(),
                    );
                    if expected.is_null() {
                        break 'check;
                    }
                    if expression::evaluator::reovim_pattern_match(
                        (&raw const retired::reovim_evaluator_host),
                        expected,
                        actual,
                        false,
                    ) == 0
                    {
                        found = true;
                        expected_string = expected;
                    } else if (*list).len == 2 {
                        let source = retired::reovim_testing_errmsg();
                        allocated = duplicate(
                            &retired::reovim_value_host,
                            source,
                            garray::string_len(source),
                        );
                        actual = allocated;
                        let last = reovim_tv_get_string_buf_chk(
                            (&raw const retired::reovim_value_host),
                            ptr::addr_of!((*(*list).last).value),
                            buffer.as_mut_ptr(),
                        );
                        if last.is_null() {
                            break 'check;
                        }
                        if expression::evaluator::reovim_pattern_match(
                            (&raw const retired::reovim_evaluator_host),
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
                        && (*args.add(3)).data.number != (*retired::emsg_assert_fails_lnum())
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
                                (&raw const retired::reovim_evaluator_host),
                                pattern,
                                *retired::emsg_assert_fails_context(),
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
                        actual_value.data.number = *retired::emsg_assert_fails_lnum();
                    } else if index == 4 {
                        actual_value.data.string = *retired::emsg_assert_fails_context();
                    }
                    let mut array = core::mem::MaybeUninit::<GArray>::uninit();
                    let a = array.as_mut_ptr();
                    reovim_testing_prepare(a);
                    reovim_testing_fill(
                        a,
                        args.add(2),
                        expected_string,
                        args.add(index),
                        &mut actual_value,
                        4,
                    );
                    garray::reovim_ga_concat(
                        (&raw const retired::reovim_array_host),
                        a,
                        c": ".as_ptr().cast(),
                    );
                    reovim_testing_append(a, args, command);
                    retired::assert_error(a);
                    garray::reovim_ga_clear((&raw const retired::reovim_array_host), a);
                    (*result).data.number = 1;
                }
            }
        }
        (*retired::trylevel()) = saved;
        (*retired::suppress_errthrow()) = false;
        (*retired::in_assert_fails()) = false;
        (*retired::did_emsg()) = 0;
        (*retired::got_int()) = false;
        (*retired::msg_col()) = 0;
        (*retired::no_wait_return()) = (*retired::no_wait_return()).wrapping_sub(1);
        (*retired::need_wait_return()) = false;
        (*retired::emsg_on_display()) = false;
        retired::msg_reset_scroll();
        (*retired::lines_left()) = *retired::Rows();
        (retired::reovim_value_host.free)((*retired::emsg_assert_fails_msg()).cast());
        (*retired::emsg_assert_fails_msg()) = ptr::null_mut();
        (retired::reovim_value_host.free)(allocated.cast());
        retired::reovim_testing_clear_errmsg();
        if wrong != 0 {
            retired::reovim_testing_wrong_argument(wrong);
        }
    }
}
