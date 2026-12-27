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
pub(crate) fn reovim_uc_list(prefix: *mut u8, name_length: usize) {
    // SAFETY: Prefix, ordered arrays and message storage/services obey the original uc_list contract.
    unsafe {
        let buffer = crate::startup::globals_retired::IObuff.get().cast::<u8>();
        let mut found = false;
        retired::msg_ext_set_kind(reovim_base::message_kind::MessageKind::ListCmd);
        // The commands of the buffer, then the global ones. The more prompt runs autocommands, which can
        // remove commands and buffers: the array is looked up for each command, of which the values
        // are taken before anything is shown.
        'arrays: for local in [true, false] {
            let array = || match local {
                true => super::registry::local_commands(),
                false => retired::ucmds_ptr(),
            };
            let mut i = 0;
            while i < (*array()).len {
                let cmd = (*array()).data.cast::<Command>().offset(i as isize);
                if strncmp(prefix.cast(), (*cmd).name.cast(), name_length) != 0
                    || crate::message::filtered_cstr(core::ffi::CStr::from_ptr((*cmd).name.cast()))
                {
                    i += 1;
                    continue;
                }
                let Command {
                    flags,
                    address,
                    default,
                    completion,
                    native_reference,
                    lua_reference,
                    context,
                    ..
                } = *cmd;
                let name = bytes((*cmd).name).to_vec();
                let replacement = bytes((*cmd).replacement).to_vec();
                let reference = if native_reference != 0 {
                    let label = crate::script::ScriptEngine::Native.label(native_reference);
                    Some(label.to_string().into_bytes())
                } else if lua_reference != retired::LUA_NOREF {
                    let reference = crate::upcalls::reovim_lua_funcref_text(lua_reference);
                    Some(reference.to_bytes().to_vec())
                } else {
                    None
                };
                if !found {
                    retired::reovim_usercmd_native_listing_title();
                }
                found = true;
                retired::msg_putchar(b'\n' as i32);
                if reovim_base::editor_globals::got_int() {
                    break 'arrays;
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
                if local {
                    retired::msg_putchar(b'b' as i32);
                    spaces -= 1;
                }
                if flags & retired::ATTRIBUTE_MASKS[3] != 0 {
                    retired::msg_putchar(b'|' as i32);
                    spaces -= 1;
                }
                if spaces != 0 {
                    crate::message::msg_puts_bytes(&b"    "[4 - spaces..]);
                }
                crate::message::msg_outtrans_bytes(&name, retired::HLF_D, false);
                let mut length = name.len() + 4;
                if length < 21 {
                    crate::message::msg_puts_bytes(&b"                 "[length - 4..]);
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
                        length += write_number(&mut io_buf[length..], default, true);
                    } else if flags & retired::ATTRIBUTE_MASKS[8] != 0 {
                        io_buf[length] = b'%';
                        length += 1;
                    } else if default >= 0 {
                        length += write_number(&mut io_buf[length..], default, false);
                    } else {
                        io_buf[length] = b'.';
                        length += 1;
                    }
                }
                padding(io_buf, &mut length, 8 - over);
                for j in 0..super::attributes::ADDRESS_COUNT {
                    let candidate = &retired::addr_type_complete.0[j];
                    if candidate.kind != retired::ATTRIBUTE_CONTEXTS[1] && candidate.kind == address
                    {
                        length += write_text(&mut io_buf[length..], bytes(candidate.short_name));
                        break;
                    }
                }
                padding(io_buf, &mut length, 13 - over);
                let completion = reovim_get_command_complete(completion);
                if !completion.is_null() {
                    length += write_text(&mut io_buf[length..], bytes(completion));
                }
                padding(io_buf, &mut length, 25 - over);
                io_buf[length] = 0;
                crate::message::msg_outtrans_bytes(&io_buf[..length], 0, false);
                if let Some(reference) = reference {
                    crate::message::msg_puts_hl_bytes(&reference, retired::HLF_8, false);
                    if !replacement.is_empty() {
                        crate::message::msg_puts_bytes(
                            b"\n                                               ",
                        );
                    }
                }
                crate::message::msg_outtrans_special_bytes(
                    &replacement,
                    false,
                    if name_length == 0 {
                        reovim_base::live_state::screen_columns() - 47
                    } else {
                        0
                    },
                );
                if reovim_base::option_values::VERBOSE.get() > 0 {
                    crate::upcalls_l4_eval::reovim_upcall_l4e_e_last_set_msg(context);
                }
                retired::line_breakcheck();
                if reovim_base::editor_globals::got_int() {
                    break 'arrays;
                }
                i += 1;
            }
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
