//! User-command execution and substitution, preserving reentrant command lifetimes.
use super::expansion::{ExpansionState, expand_token};
use super::modifiers::CommandModifiers;
use super::registry::{Callback, Command};
use super::user_context::usercmd_retired as retired;
use super::*;
use crate::{script::LuaCallback, startup::globals_retired, value::abi_types::Exarg};

/// The command to execute for one call: `replacement` with its `<...>` tokens expanded and
/// `K_SPECIAL` decoded.
fn expand_replacement(replacement: &[u8], state: &ExpansionState<'_>) -> Vec<u8> {
    let mut out = Vec::with_capacity(replacement.len() + state.argument.len() + 1);
    let mut rest = replacement;
    while let Some(at) = rest
        .iter()
        .position(|&byte| matches!(byte, b'<' | retired::K_SPECIAL))
    {
        out.extend_from_slice(&rest[..at]);
        rest = &rest[at..];
        if let [
            retired::K_SPECIAL,
            retired::KS_SPECIAL,
            retired::KE_FILLER,
            tail @ ..,
        ] = rest
        {
            out.push(retired::K_SPECIAL);
            rest = tail;
            continue;
        }
        if rest[0] == b'<'
            && let Some(end) = rest.iter().position(|&byte| byte == b'>')
            && expand_token(&rest[..=end], state, &mut out)
        {
            rest = &rest[end + 1..];
            continue;
        }
        out.push(rest[0]);
        rest = &rest[1..];
    }
    out.extend_from_slice(rest);
    out
}

fn state<'a>(command: &'a Exarg, cmd: &Command) -> ExpansionState<'a> {
    // SAFETY: `cmdmod` is initialized.
    unsafe {
        let modifiers: *mut c_void = globals_retired::cmdmod.get().cast();
        ExpansionState {
            argument: command.argument().to_bytes(),
            arguments: command.words().map(Iterator::collect),
            line1: i64::from(command.line1),
            line2: i64::from(command.line2),
            default: cmd.definition.default,
            address_count: command.addr_count,
            register: command.regname,
            force: command.forceit != 0,
            single_argument: command.argt & retired::ATTRIBUTE_MASKS[5] != 0,
            modifiers: CommandModifiers {
                flags: load(modifiers, retired::CMOD_FLAGS_AT),
                split: load(modifiers, retired::CMOD_SPLIT_AT),
                tab: load(modifiers, retired::CMOD_TAB_AT),
                verbose: load(modifiers, retired::CMOD_VERBOSE_AT),
            },
        }
    }
}

/// Runs a user command. It can be deleted or defined again meanwhile: what runs is the command that
/// was found, which this holds.
pub fn do_ucmd(record: &mut ExCommand<'_>, preview: bool) -> i32 {
    // The arguments of the command line can hold an expression that deleted it.
    let Some(cmd) = super::registry::user_command(record.useridx, record.cmdidx) else {
        return 0;
    };
    let definition = &cmd.definition;
    let lua = |callback: &LuaCallback, record: &mut ExCommand<'_>| {
        crate::upcalls::reovim_lua_do_ucmd(
            &crate::script::LuaCommand {
                reference: callback.reference(),
                name: &cmd.name,
                flags: definition.flags,
                default: definition.default,
            },
            record,
            preview,
        )
    };
    if preview {
        let callback = definition.preview.as_ref();
        return lua(callback.expect("a command with a preview"), record);
    }
    match &definition.callback {
        Some(Callback::Native(callback)) => {
            let _ = crate::script::native::call(
                crate::script::native::NativeRef(callback.reference()),
                &crate::script::native::NativeEvent::Call(&[]),
            );
            return 0;
        }
        Some(Callback::Lua(callback)) => {
            lua(callback, record);
            return 0;
        }
        None => {}
    }
    let mut command = expand_replacement(cmd.replacement.to_bytes(), &state(record, &cmd));
    command.push(0);
    let keep_script = definition.flags & retired::ATTRIBUTE_MASKS[2] != 0;
    let script = (!keep_script).then(|| {
        reovim_base::editor_globals::CURRENT_SCRIPT.enter(crate::value::abi_types::ScriptContext {
            id: cmd.context.id,
            ..reovim_base::editor_globals::CURRENT_SCRIPT.get()
        })
    });
    crate::upcalls_l4_eval::reovim_upcall_l4e_run_lines(
        CStr::from_bytes_until_nul(&command).ok(),
        record.source.get(),
        retired::DOCMD_FLAGS,
    );
    drop(script);
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expand(replacement: &[u8]) -> Vec<u8> {
        let state = ExpansionState {
            argument: b"x y",
            arguments: None,
            line1: 1,
            line2: 1,
            default: 0,
            address_count: 0,
            register: 0,
            force: false,
            single_argument: false,
            modifiers: CommandModifiers {
                flags: 0,
                split: 0,
                tab: 0,
                verbose: 0,
            },
        };
        expand_replacement(replacement, &state)
    }

    #[test]
    fn replacement_expands_tokens_and_keeps_other_text() {
        assert_eq!(expand(b"echo <args>!"), b"echo x y!");
        assert_eq!(expand(b"<f-args>,<args>"), b"\"x\", \"y\",x y");
        assert_eq!(expand(b"plain text"), b"plain text");
        assert_eq!(expand(b"unclosed <args"), b"unclosed <args");
        assert_eq!(expand(b"map <Tab> <<args>>"), b"map <Tab> <x y>");
    }

    #[test]
    fn replacement_decodes_escaped_k_special() {
        assert_eq!(expand(b"a\x80\xfeX<args>"), b"a\x80x y");
        assert_eq!(expand(b"<\x80\xfeX>\x80\xfeX<"), b"<\x80>\x80<");
        assert_eq!(expand(b"x\x80\xfe"), b"x\x80\xfe");
    }
}
