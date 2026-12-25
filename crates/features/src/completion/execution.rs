//! User-command execution and substitution, preserving reentrant command lifetimes.
use super::expansion::{ExpansionState, expand_token};
use super::modifiers::CommandModifiers;
use super::registry::Command;
use super::user_context::usercmd_retired as retired;
use super::*;
use crate::startup::globals_retired;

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

fn state<'a>(eap: *mut c_void, cmd: &Command) -> ExpansionState<'a> {
    // SAFETY: Caller passes a valid `exarg_T` pointer whose argument arrays hold `EA_ARGC`
    // entries, and editor `cmdmod` is initialized.
    unsafe {
        let modifiers: *mut c_void = globals_retired::cmdmod.get().cast();
        let arguments: *const *const u8 = load(eap, retired::EA_ARGS);
        let lengths: *const usize = load(eap, retired::EA_ARGLENS);
        ExpansionState {
            argument: bytes(load(eap, retired::EA_ARG)),
            arguments: (!arguments.is_null()).then(|| {
                (0..load::<usize>(eap, retired::EA_ARGC))
                    .map(|at| core::slice::from_raw_parts(*arguments.add(at), *lengths.add(at)))
                    .collect()
            }),
            line1: load::<i32>(eap, retired::EA_LINE1) as i64,
            line2: load::<i32>(eap, retired::EA_LINE2) as i64,
            default: cmd.default,
            address_count: load(eap, retired::EA_ADDR_COUNT),
            register: load(eap, retired::EA_REGNAME),
            force: load::<i32>(eap, retired::EA_FORCEIT) != 0,
            single_argument: load::<u32>(eap, retired::EA_ARGT) & retired::ATTRIBUTE_MASKS[5] != 0,
            modifiers: CommandModifiers {
                flags: load(modifiers, retired::CMOD_FLAGS_AT),
                split: load(modifiers, retired::CMOD_SPLIT_AT),
                tab: load(modifiers, retired::CMOD_TAB_AT),
                verbose: load(modifiers, retired::CMOD_VERBOSE_AT),
            },
        }
    }
}

pub(crate) extern "C-unwind" fn reovim_do_ucmd(eap: *mut c_void, preview: bool) -> i32 {
    // SAFETY: Caller guarantees `eap`, command arrays, and replacement strings are valid.
    unsafe {
        let array = if load::<i32>(eap, retired::EA_CMDIDX) == retired::CMD_USER {
            retired::ucmds_ptr()
        } else {
            super::registry::local_commands()
        };
        let cmd = (*array)
            .data
            .cast::<Command>()
            .offset(load::<i32>(eap, retired::EA_USERIDX) as isize);
        if preview {
            assert!((*cmd).preview_reference > 0);
            return retired::nlua_do_ucmd(cmd.cast(), eap.cast(), true);
        }
        if (*cmd).native_reference != 0 {
            let id = (*cmd).native_reference;
            let _ = crate::script::native::call(
                crate::script::native::NativeRef(id),
                &crate::script::native::NativeEvent::Call(&[]),
            );
            return 0;
        }
        if (*cmd).lua_reference > 0 {
            retired::nlua_do_ucmd(cmd.cast(), eap.cast(), false);
            return 0;
        }
        let mut command = expand_replacement(bytes((*cmd).replacement), &state(eap, &*cmd));
        command.push(0);
        let restore = (*cmd).flags & retired::ATTRIBUTE_MASKS[2] == 0;
        let context = globals_retired::current_sctx
            .get()
            .cast::<crate::value::abi_types::ScriptContext>();
        let saved = ptr::read(context);
        if restore {
            (*context).id = (*cmd).context.id;
        }
        crate::upcalls_l4_eval::reovim_upcall_l4e_run_lines(
            CStr::from_bytes_until_nul(&command).ok(),
            (*eap.cast::<crate::value::abi_types::Exarg>()).source.get(),
            retired::DOCMD_FLAGS,
        );
        // execute can redefine commands and invalidate cmd; do not dereference it again.
        if restore {
            ptr::write(context, saved);
        }
        0
    }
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
