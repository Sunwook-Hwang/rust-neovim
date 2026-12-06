//! User-command list output and interrupt boundaries borrow Native message state.
use super::registry::Command;
use super::user::reovim_get_command_complete;
use super::user_context::usercmd_retired as retired;
use super::*;
use crate::ffi::libc_ext::strncmp;
fn write_number(output: &mut [u8], value: i64, count: bool) -> usize {
    let mut buffer = [0u8; 20];
    let mut end = buffer.len();
    let mut magnitude = value.unsigned_abs();
    loop {
        end -= 1;
        buffer[end] = b'0' + (magnitude % 10) as u8;
        magnitude /= 10;
        if magnitude == 0 {
            break;
        }
    }
    if value < 0 {
        end -= 1;
        buffer[end] = b'-';
    }
    let digits = &buffer[end..];
    let mut length = digits.len();
    output[..length].copy_from_slice(digits);
    if count {
        output[length] = b'c';
        length += 1;
    }
    output[length] = 0;
    length
}

fn write_text(output: &mut [u8], text: &[u8]) -> usize {
    let length = text.len();
    output[..length].copy_from_slice(text);
    output[length] = 0;
    length
}

fn padding(buffer: &mut [u8], length: &mut usize, target: i64) {
    loop {
        buffer[*length] = b' ';
        *length += 1;
        if *length as i64 >= target {
            break;
        }
    }
}
/// # Safety
/// Prefix, ordered arrays and message storage/services obey the original uc_list contract.
pub(crate) unsafe fn reovim_uc_list(name: *mut u8, name_length: usize) {
    unsafe {
        let buffer = crate::startup::globals_retired::IObuff.get().cast::<u8>();
        let mut found = false;
        retired::msg_ext_set_kind(c"list_cmd".as_ptr().cast());
        let global = retired::ucmds.get();
        let mut array = super::registry::local_commands();
        loop {
            let mut i = 0;
            while i < (*array).len {
                let cmd = (*array).data.cast::<Command>().offset(i as isize);
                let flags = (*cmd).flags;
                if strncmp(name.cast(), (*cmd).name.cast(), name_length) != 0
                    || retired::message_filtered((*cmd).name)
                {
                    i += 1;
                    continue;
                }
                if !found {
                    retired::reovim_usercmd_native_listing_title();
                }
                found = true;
                retired::msg_putchar(b'\n' as i32);
                if *crate::startup::globals_retired::got_int
                    .get()
                    .cast_const()
                    .cast::<bool>()
                {
                    break;
                }
                let mut spaces = 4;
                for (mask, byte) in [
                    (retired::ATTRIBUTE_MASKS[0], b'!'),
                    (retired::ATTRIBUTE_MASKS[1], b'"'),
                ] {
                    if flags & mask != 0 {
                        retired::msg_putchar(byte as i32);
                        spaces -= 1;
                    }
                }
                if array != global {
                    retired::msg_putchar(b'b' as i32);
                    spaces -= 1;
                }
                if flags & retired::ATTRIBUTE_MASKS[3] != 0 {
                    retired::msg_putchar(b'|' as i32);
                    spaces -= 1;
                }
                if spaces != 0 {
                    retired::msg_puts(c"    ".as_ptr().cast::<u8>().add(4 - spaces));
                }
                retired::msg_outtrans((*cmd).name, retired::HLF_D, false);
                let mut length = bytes((*cmd).name).len() + 4;
                if length < 21 {
                    retired::msg_puts(c"                 ".as_ptr().cast::<u8>().add(length - 4));
                    length = 21;
                }
                retired::msg_putchar(b' ' as i32);
                length += 1;
                let over = length as i64 - 22;
                length = 0;
                let extra = retired::ATTRIBUTE_MASKS[4];
                let single = retired::ATTRIBUTE_MASKS[5];
                let required = retired::ATTRIBUTE_MASKS[6];
                let arguments = flags & (extra | single | required);
                let nargs = if arguments == 0 {
                    Some(b'0')
                } else if arguments == extra {
                    Some(b'*')
                } else if arguments == extra | single {
                    Some(b'?')
                } else if arguments == extra | required {
                    Some(b'+')
                } else if arguments == extra | single | required {
                    Some(b'1')
                } else {
                    None
                };
                if let Some(byte) = nargs {
                    *buffer.add(length) = byte;
                    length += 1;
                }
                let io_buf = core::slice::from_raw_parts_mut(buffer, retired::IOSIZE);
                padding(io_buf, &mut length, 5 - over);
                if flags & (retired::ATTRIBUTE_MASKS[7] | retired::ATTRIBUTE_MASKS[10]) != 0 {
                    if flags & retired::ATTRIBUTE_MASKS[10] != 0 {
                        length += write_number(&mut io_buf[length..], (*cmd).default, true);
                    } else if flags & retired::ATTRIBUTE_MASKS[8] != 0 {
                        io_buf[length] = b'%';
                        length += 1;
                    } else if (*cmd).default >= 0 {
                        length += write_number(&mut io_buf[length..], (*cmd).default, false);
                    } else {
                        io_buf[length] = b'.';
                        length += 1;
                    }
                }
                padding(io_buf, &mut length, 8 - over);
                for j in 0..super::attributes::ADDRESS_COUNT {
                    let candidate = &retired::addr_type_complete.0[j];
                    if candidate.kind != retired::ATTRIBUTE_CONTEXTS[1]
                        && candidate.kind == (*cmd).address
                    {
                        length += write_text(&mut io_buf[length..], bytes(candidate.short_name));
                        break;
                    }
                }
                padding(io_buf, &mut length, 13 - over);
                let completion = reovim_get_command_complete((*cmd).completion);
                if !completion.is_null() {
                    length += write_text(&mut io_buf[length..], bytes(completion));
                }
                padding(io_buf, &mut length, 25 - over);
                io_buf[length] = 0;
                retired::msg_outtrans(buffer, 0, false);
                let native_reference = (*cmd).native_reference;
                let lua_reference = (*cmd).lua_reference;
                if native_reference != 0 {
                    let label = format!(
                        "{}\0",
                        crate::script::ScriptEngine::Native.label(native_reference)
                    );
                    retired::msg_puts_hl(label.as_ptr(), retired::HLF_8, false);
                } else if lua_reference != retired::LUA_NOREF {
                    let reference = retired::nlua_funcref_str(lua_reference, ptr::null_mut());
                    retired::msg_puts_hl(reference, retired::HLF_8, false);
                    reovim_base::allocation::ops::free(reference.cast());
                }
                if (native_reference != 0 || lua_reference != retired::LUA_NOREF)
                    && *(*cmd).replacement != 0
                {
                    retired::msg_puts(
                        c"\n                                               "
                            .as_ptr()
                            .cast(),
                    );
                }
                retired::msg_outtrans_special(
                    (*cmd).replacement,
                    false,
                    if name_length == 0 {
                        *crate::startup::globals_retired::Columns
                            .get()
                            .cast_const()
                            .cast::<i32>()
                            - 47
                    } else {
                        0
                    },
                );
                if *crate::startup::globals_retired::p_verbose
                    .get()
                    .cast_const()
                    .cast::<i64>()
                    > 0
                {
                    retired::last_set_msg(core::mem::transmute::<
                        crate::value::abi_types::ScriptContext,
                        crate::options::OptionContext,
                    >((*cmd).context));
                }
                retired::line_breakcheck();
                if *crate::startup::globals_retired::got_int
                    .get()
                    .cast_const()
                    .cast::<bool>()
                {
                    break;
                }
                i += 1;
            }
            if array == global || i < (*array).len {
                break;
            }
            array = global;
        }
        if !found {
            retired::reovim_usercmd_native_listing_none();
        }
    }
}

#[cfg(test)]
mod listing_format_tests {
    use super::{padding, write_number, write_text};

    #[test]
    fn write_number_formats_signed_zero_and_count_suffix() {
        let mut buf = [0xffu8; 32];
        assert_eq!(write_number(&mut buf, 0, false), 1);
        assert_eq!(&buf[..2], b"0\0");

        assert_eq!(write_number(&mut buf, 42, true), 3);
        assert_eq!(&buf[..4], b"42c\0");

        assert_eq!(write_number(&mut buf, -7, false), 2);
        assert_eq!(&buf[..3], b"-7\0");

        assert_eq!(write_number(&mut buf, i64::MIN, false), 20);
        assert_eq!(&buf[..21], b"-9223372036854775808\0");
    }

    #[test]
    fn write_text_and_padding_format_columns() {
        let mut buf = [0u8; 16];
        let mut len = write_text(&mut buf, b"line");
        assert_eq!(len, 4);
        assert_eq!(&buf[..5], b"line\0");

        padding(&mut buf, &mut len, 8);
        assert_eq!(len, 8);
        assert_eq!(&buf[..8], b"line    ");

        // Always writes at least one space even when already past target.
        padding(&mut buf, &mut len, 4);
        assert_eq!(len, 9);
        assert_eq!(&buf[..9], b"line     ");
    }
}
