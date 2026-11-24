//! User-command quoting and replacement tokens, using the adopted Rust child kernels.
use super::*;
use super::{
    attributes::AttributeHost,
    modifiers::{CommandModifiers, ModifierHost},
    user::UserHost,
};
#[repr(C)]
pub struct ExpansionHost {
    pub user: *const UserHost,
    pub attributes: *const AttributeHost,
    pub modifiers: *const ModifierHost,
    pub breaks: crate::grapheme::Break,
    pub arabic: unsafe extern "C" fn() -> bool,
}
#[repr(C)]
pub struct ExpansionState {
    pub argument: *const u8,
    pub arguments: *const *const u8,
    pub lengths: *const usize,
    pub count: usize,
    pub line1: i64,
    pub line2: i64,
    pub default: i64,
    pub address_count: i32,
    pub register: i32,
    pub force: bool,
    pub single_argument: bool,
    pub modifiers: CommandModifiers,
}
unsafe fn emit(output: *mut u8, position: &mut usize, text: &[u8]) {
    if !output.is_null() {
        unsafe {
            ptr::copy_nonoverlapping(text.as_ptr(), output.add(*position), text.len());
        }
    }
    *position += text.len();
}
unsafe fn quote_argument<const WRITE: bool, const BATCH: bool>(
    mut input: *const u8,
    end: Option<*const u8>,
    output: *mut u8,
    position: &mut usize,
    host: &ExpansionHost,
    arabic: bool,
) {
    unsafe {
        while end.map_or(*input != 0, |end| input < end) {
            let byte = *input;
            if end.is_none() && byte == b'\\' && *input.add(1) == b'\\' {
                emit(output, position, b"\\\\");
                input = input.add(2);
            } else if end.is_none() && byte == b'\\' && matches!(*input.add(1), b' ' | b'\t') {
                emit(
                    output,
                    position,
                    core::slice::from_raw_parts(input.add(1), 1),
                );
                input = input.add(2);
            } else if matches!(byte, b'\\' | b'"') {
                emit(output, position, b"\\");
                emit(output, position, core::slice::from_raw_parts(input, 1));
                input = input.add(1);
            } else if end.is_none() && matches!(byte, b' ' | b'\t') {
                while matches!(*input, b' ' | b'\t') {
                    input = input.add(1);
                }
                if *input == 0 {
                    break;
                }
                emit(output, position, b"\", \"");
            } else if BATCH && byte < 128 && *input.add(1) < 128 {
                let start = input;
                while end.map_or(*input != 0, |end| input < end)
                    && *input < 128
                    && !matches!(*input, b'\\' | b'"')
                    && (end.is_some() || !matches!(*input, b' ' | b'\t'))
                    && *input.add(1) < 128
                {
                    input = input.add(1);
                }
                emit(
                    output,
                    position,
                    core::slice::from_raw_parts(start, input.offset_from(start) as usize),
                );
            } else {
                if WRITE {
                    let mut destination = output.add(*position);
                    let before = input;
                    crate::text_unicode::reovim_text_copy_char(
                        &mut input,
                        &mut destination,
                        host.breaks,
                        arabic,
                    );
                    *position += input.offset_from(before) as usize;
                } else {
                    let length =
                        crate::grapheme::reovim_cluster_len(input, 0, false, host.breaks, arabic)
                            as usize;
                    *position += length;
                    input = input.add(length);
                }
            }
        }
    }
}
unsafe fn quote_selected<const WRITE: bool>(
    input: *const u8,
    end: Option<*const u8>,
    output: *mut u8,
    position: &mut usize,
    host: &ExpansionHost,
    arabic: bool,
) {
    unsafe {
        if *input != 0 && *input < 128 && *input.add(1) < 128 {
            quote_argument::<WRITE, true>(input, end, output, position, host, arabic);
        } else {
            quote_argument::<WRITE, false>(input, end, output, position, host, arabic);
        }
    }
}
unsafe fn split<const WRITE: bool>(
    argument: *const u8,
    arguments: *const *const u8,
    lengths: *const usize,
    count: usize,
    output: *mut u8,
    host: &ExpansionHost,
    arabic: bool,
) -> usize {
    unsafe {
        let mut position = 0;
        emit(output, &mut position, b"\"");
        if arguments.is_null() {
            quote_selected::<WRITE>(argument, None, output, &mut position, host, arabic);
        } else {
            for index in 0..count {
                let input = *arguments.add(index);
                quote_selected::<WRITE>(
                    input,
                    Some(input.add(*lengths.add(index))),
                    output,
                    &mut position,
                    host,
                    arabic,
                );
                if index + 1 < count {
                    emit(output, &mut position, b"\", \"");
                }
            }
        }
        emit(output, &mut position, b"\"");
        position
    }
}
/// # Safety
/// Native terminated strings and explicit argument bounds are valid (bounds may cut a cluster).
/// Output length pointer/host are valid and total quoted output fits the original signed-int limit.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_uc_split_args(
    argument: *const u8,
    arguments: *const *const u8,
    lengths: *const usize,
    count: usize,
    output_length: *mut usize,
    host: *const ExpansionHost,
) -> *mut u8 {
    unsafe {
        let host = &*host;
        if arguments.is_null() && *argument == 0 {
            let output = ((*(*(*host.user).windows).values).malloc)(3).cast::<u8>();
            ptr::copy_nonoverlapping(c"\"\"".as_ptr().cast(), output, 3);
            *output_length = 2;
            return output;
        }
        let arabic = (host.arabic)();
        let length = split::<false>(
            argument,
            arguments,
            lengths,
            count,
            ptr::null_mut(),
            host,
            arabic,
        );
        let output = ((*(*(*host.user).windows).values).malloc)(length + 1).cast::<u8>();
        let written = split::<true>(argument, arguments, lengths, count, output, host, arabic);
        *output.add(written) = 0;
        *output_length = length;
        output
    }
}
fn decimal(number: i64, storage: &mut [u8; 20]) -> &[u8] {
    let mut magnitude = number.unsigned_abs();
    let mut start = storage.len();
    loop {
        start -= 1;
        storage[start] = b'0' + (magnitude % 10) as u8;
        magnitude /= 10;
        if magnitude == 0 {
            break;
        }
    }
    if number < 0 {
        start -= 1;
        storage[start] = b'-';
    }
    // Native snprintf has capacity20 including NUL: preserve truncation of INT64_MIN.
    &storage[start..storage.len().min(start + 19)]
}
/// # Safety
/// Code is a readable Native replacement token including '<' and '>'; output has sufficient space.
/// State, cache and host are valid. The cache retains Native allocator ownership until the caller frees it.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_uc_check_code(
    code: *const u8,
    length: usize,
    output: *mut u8,
    state: *const ExpansionState,
    split_buffer: *mut *mut u8,
    split_length: *mut usize,
    host: *const ExpansionHost,
) -> usize {
    unsafe {
        let state = &*state;
        let host = &*host;
        let mut input = code.add(1);
        let mut count = length.wrapping_sub(2);
        let mut quote = 0;
        if matches!(*input, b'q' | b'Q' | b'f' | b'F') && *input.add(1) == b'-' {
            quote = if matches!(*input, b'q' | b'Q') { 1 } else { 2 };
            input = input.add(2);
            count = count.wrapping_sub(2);
        }
        count = count.wrapping_add(1);
        let names = [
            c"args>",
            c"bang>",
            c"count>",
            c"line1>",
            c"line2>",
            c"range>",
            c"lt>",
            c"reg>",
            c"register>",
            c"mods>",
        ];
        let kind = if count <= 1 {
            None
        } else {
            names.iter().position(|name| {
                ((*host.attributes).compare)(input, name.as_ptr().cast(), count) == 0
            })
        };
        let mut position = 0;
        match kind {
            Some(0) => {
                if *state.argument == 0 {
                    if quote == 1 {
                        if !output.is_null() {
                            ptr::copy_nonoverlapping(c"''".as_ptr().cast(), output, 3);
                        }
                        return 2;
                    }
                    return 0;
                }
                if state.single_argument && quote == 2 {
                    quote = 1;
                }
                match quote {
                    0 => {
                        let text = bytes(state.argument);
                        emit(output, &mut position, text);
                        if !output.is_null() {
                            *output.add(position) = 0;
                        }
                    }
                    1 => {
                        emit(output, &mut position, b"\"");
                        let text = bytes(state.argument);
                        let mut prefix = 0;
                        if text.len() >= 32 {
                            let start = text.as_ptr();
                            let slash =
                                crate::text::reovim_text_memscan(start, b'\\' as _, text.len());
                            let end = crate::text::reovim_text_memscan(
                                start,
                                b'"' as _,
                                slash.offset_from(start) as usize,
                            );
                            prefix = end.offset_from(start) as usize;
                            emit(output, &mut position, &text[..prefix]);
                        }
                        for &byte in &text[prefix..] {
                            if matches!(byte, b'\\' | b'"') {
                                emit(output, &mut position, b"\\");
                            }
                            emit(output, &mut position, &[byte]);
                        }
                        emit(output, &mut position, b"\"");
                    }
                    _ => {
                        if (*split_buffer).is_null() {
                            *split_buffer = reovim_uc_split_args(
                                state.argument,
                                state.arguments,
                                state.lengths,
                                state.count,
                                split_length,
                                host,
                            );
                        }
                        position = *split_length;
                        if !output.is_null() && position != 0 {
                            ptr::copy_nonoverlapping(*split_buffer, output, position + 1);
                        }
                    }
                }
            }
            Some(1) => {
                if quote != 0 {
                    emit(output, &mut position, b"\"");
                }
                if state.force {
                    emit(output, &mut position, b"!");
                }
                if quote != 0 {
                    emit(output, &mut position, b"\"");
                }
            }
            Some(kind @ 2..=5) => {
                let number = match kind {
                    2 => {
                        if state.address_count > 0 {
                            state.line2
                        } else {
                            state.default
                        }
                    }
                    3 => state.line1,
                    4 => state.line2,
                    _ => state.address_count as i64,
                };
                let mut storage = [0; 20];
                let text = decimal(number, &mut storage);
                if quote != 0 {
                    emit(output, &mut position, b"\"");
                }
                emit(output, &mut position, text);
                if !output.is_null() {
                    *output.add(position) = 0;
                }
                if quote != 0 {
                    emit(output, &mut position, b"\"");
                }
            }
            Some(6) => {
                emit(output, &mut position, b"<");
            }
            Some(7 | 8) => {
                if quote != 0 {
                    emit(output, &mut position, b"'");
                }
                if state.register != 0 {
                    emit(output, &mut position, &[state.register as u8]);
                }
                if quote != 0 {
                    emit(output, &mut position, b"'");
                }
            }
            Some(9) => {
                return super::modifiers::reovim_uc_mods(
                    output,
                    &state.modifiers,
                    quote != 0,
                    host.modifiers,
                );
            }
            _ => {
                if !output.is_null() {
                    *output = b'<';
                }
                return usize::MAX;
            }
        }
        position
    }
}
crate::foundations::layout!(
    reovim_expansion_host_layout,
    ExpansionHost {
        user,
        attributes,
        modifiers,
        breaks,
        arabic
    }
);
crate::foundations::layout!(
    reovim_expansion_state_layout,
    ExpansionState {
        argument,
        arguments,
        lengths,
        count,
        line1,
        line2,
        default,
        address_count,
        register,
        force,
        single_argument,
        modifiers
    }
);
