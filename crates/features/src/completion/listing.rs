//! `:command` without a definition: the list of the user commands.
use super::attributes::address_name;
use super::registry::{Callback, Command, Table};
use super::user::completion_name;
use super::user_context::usercmd_retired as retired;

/// The value of `-nargs=` that the flags of a command stand for.
pub(super) fn nargs(flags: u32) -> Option<u8> {
    let [extra, single, required] = [4, 5, 6].map(|mask| retired::ATTRIBUTE_MASKS[mask]);
    let arguments = flags & (extra | single | required);
    if arguments == 0 {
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
    }
}

/// Adds at least one space, and more up to the column `target`.
fn pad(line: &mut Vec<u8>, target: i64) {
    line.push(b' ');
    while (line.len() as i64) < target {
        line.push(b' ');
    }
}

/// The columns between the name and the definition: arguments, default count, address and
/// completion. `over` is what the name takes more than its column has.
fn attribute_columns(command: &Command, over: i64) -> Vec<u8> {
    let definition = &command.definition;
    let has = |mask: usize| definition.flags & retired::ATTRIBUTE_MASKS[mask] != 0;
    let mut line = Vec::new();
    line.extend(nargs(definition.flags));
    pad(&mut line, 5 - over);
    if has(10) {
        line.extend_from_slice(format!("{}c", definition.default).as_bytes());
    } else if has(7) {
        if has(8) {
            line.push(b'%');
        } else if definition.default >= 0 {
            line.extend_from_slice(definition.default.to_string().as_bytes());
        } else {
            line.push(b'.');
        }
    }
    pad(&mut line, 8 - over);
    if let Some(address) = address_name(definition.address) {
        line.extend_from_slice(address.short_name.to_bytes());
    }
    pad(&mut line, 13 - over);
    if let Some(completion) = completion_name(definition.completion) {
        line.extend_from_slice(completion.to_bytes());
    }
    pad(&mut line, 25 - over);
    line
}

/// Shows one command; false when the user interrupted the list.
fn show(command: &Command, local: bool, all: bool) -> bool {
    let definition = &command.definition;
    let has = |mask: usize| definition.flags & retired::ATTRIBUTE_MASKS[mask] != 0;
    retired::msg_putchar(b'\n' as i32);
    if reovim_base::editor_globals::got_int() {
        return false;
    }
    let mut spaces = 4;
    for (shown, byte) in [
        (has(0), b'!'),
        (has(1), b'"'),
        (local, b'b'),
        (has(3), b'|'),
    ] {
        if shown {
            retired::msg_putchar(i32::from(byte));
            spaces -= 1;
        }
    }
    if spaces != 0 {
        crate::message::msg_puts_bytes(&b"    "[4 - spaces..]);
    }
    let name = command.name.to_bytes();
    crate::message::msg_outtrans_bytes(name, retired::HLF_D, false);
    let mut length = name.len() + 4;
    if length < 21 {
        crate::message::msg_puts_bytes(&b"                 "[length - 4..]);
        length = 21;
    }
    retired::msg_putchar(b' ' as i32);
    let columns = attribute_columns(command, length as i64 - 21);
    crate::message::msg_outtrans_bytes(&columns, 0, false);
    let reference = match &definition.callback {
        Some(Callback::Native(callback)) => {
            let label = crate::script::ScriptEngine::Native.label(callback.reference());
            Some(label.to_string().into_bytes())
        }
        Some(Callback::Lua(callback)) => {
            let text = crate::upcalls::reovim_lua_funcref_text(callback.reference());
            Some(text.to_bytes().to_vec())
        }
        None => None,
    };
    let replacement = command.replacement.to_bytes();
    if let Some(reference) = reference {
        crate::message::msg_puts_hl_bytes(&reference, retired::HLF_8, false);
        if !replacement.is_empty() {
            crate::message::msg_puts_bytes(b"\n                                               ");
        }
    }
    let width = if all {
        reovim_base::live_state::screen_columns() - 47
    } else {
        0
    };
    crate::message::msg_outtrans_special_bytes(replacement, false, width);
    if reovim_base::option_values::VERBOSE.get() > 0 {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_last_set_msg(command.context);
    }
    retired::line_breakcheck();
    !reovim_base::editor_globals::got_int()
}

/// Lists the commands that start with `prefix`: those of the buffer, then the global ones.
///
/// The more prompt runs autocommands, which can delete commands and buffers: the table is looked up
/// for each command, and the command that is shown is held.
pub(super) fn reovim_uc_list(prefix: &[u8]) {
    let prefix = prefix.to_vec();
    let mut found = false;
    retired::msg_ext_set_kind(reovim_base::message_kind::MessageKind::ListCmd);
    'tables: for local in [true, false] {
        let mut index = 0;
        loop {
            let table = if local { Table::local() } else { Table::Global };
            let Some(command) = table.get(index) else {
                break;
            };
            index += 1;
            if !command.name.to_bytes().starts_with(&prefix)
                || crate::message::filtered_cstr(&command.name)
            {
                continue;
            }
            if !found {
                retired::reovim_usercmd_native_listing_title();
            }
            found = true;
            if !show(&command, local, prefix.is_empty()) {
                break 'tables;
            }
        }
    }
    if !found {
        retired::reovim_usercmd_native_listing_none();
    }
}

#[cfg(test)]
mod tests {
    use super::super::registry::Definition;
    use super::*;
    use crate::value::abi_types::ScriptContext;

    fn columns(flags: u32, default: i64, address: i32, completion: i32, over: i64) -> Vec<u8> {
        let command = Command {
            name: c"Name".into(),
            replacement: c"echo".into(),
            context: ScriptContext {
                id: 0,
                sequence: 0,
                line: 0,
                channel: 0,
            },
            definition: Definition {
                flags,
                default,
                completion,
                address,
                completion_argument: None,
                completion_callback: None,
                preview: None,
                callback: None,
            },
        };
        attribute_columns(&command, over)
    }

    #[test]
    fn columns_of_the_attributes_are_aligned() {
        let masks = retired::ATTRIBUTE_MASKS;
        let lines = retired::ATTRIBUTE_CONTEXTS[1];
        assert_eq!(columns(0, -1, lines, 0, 0), b"0                        ");
        assert_eq!(
            columns(masks[4] | masks[7] | masks[8], -1, lines, 2, 0),
            b"*    %       file        "
        );
        assert_eq!(
            columns(masks[4] | masks[6] | masks[7], -1, lines, 0, 0),
            b"+    .                   "
        );
        assert_eq!(
            columns(masks[7] | masks[10], 42, lines, 0, 0),
            b"0    42c                 "
        );
        // A long name takes the room; one space stays between two columns.
        assert_eq!(columns(masks[7], 12, lines, 3, 30), b"0 12  dir ");
    }
}
