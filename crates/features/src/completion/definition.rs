//! `:command`: its attributes, then the list of commands or the definition of one.
use super::attributes::{Attributes, skip_blanks, word_length};
use super::registry::{Definition, Table, add_command};
use super::user::validate_user_cmd_name;
use super::user_context::usercmd_retired as retired;
use super::*;
pub(super) fn reovim_ex_command(argument: &CStr, force: bool) {
    let argument = argument.to_bytes();
    let mut attributes = Attributes {
        flags: 0,
        default: -1,
        buffer: false,
        completion: retired::EXPAND_NOTHING,
        completion_argument: None,
        address: retired::ATTRIBUTE_CONTEXTS[0],
    };
    let mut line = argument;
    while let Some(text) = line.strip_prefix(b"-") {
        let length = word_length(text);
        if attributes.scan(text, length).is_none() {
            return;
        }
        line = skip_blanks(&text[length..]);
    }
    let Some(length) = validate_user_cmd_name(line) else {
        retired::reovim_usercmd_native_definition_error(0);
        return;
    };
    let name = &line[..length];
    let replacement = skip_blanks(&line[length..]);
    if !argument.starts_with(b"-")
        && matches!(replacement.first(), None | Some(b'|' | b'"' | b'\n'))
    {
        super::listing::reovim_uc_list(name);
    } else if !line.first().is_some_and(u8::is_ascii_uppercase) {
        retired::reovim_usercmd_native_definition_error(1);
    } else if b"Next".starts_with(name) {
        retired::reovim_usercmd_native_definition_error(2);
    } else if attributes.completion > 0 && attributes.flags & retired::ATTRIBUTE_MASKS[4] == 0 {
        retired::reovim_usercmd_native_definition_error(3);
    } else {
        let table = if attributes.buffer {
            Table::current()
        } else {
            Table::Global
        };
        let definition = Definition {
            flags: attributes.flags,
            default: i64::from(attributes.default),
            completion: attributes.completion,
            address: attributes.address,
            completion_argument: attributes.completion_argument,
            completion_callback: None,
            preview: None,
            callback: None,
        };
        // The message about a command that is there already shows the rest of the line.
        add_command(table, name, line, replacement, definition, force);
    }
}
