//! User-command execution and substitution, preserving reentrant command lifetimes.
use super::expansion::{ExpansionState, reovim_uc_check_code};
use super::modifiers::CommandModifiers;
use super::registry::Command;
use super::user_context::usercmd_retired as retired;
use super::*;
use crate::startup::globals_retired;

#[derive(Debug, PartialEq, Eq)]
enum ReplacementStep {
    Special { prefix_len: usize },
    Code { prefix_len: usize, code_len: usize },
    Tail,
}

fn next_replacement_step(input: &[u8], decode_special: bool) -> ReplacementStep {
    let start = input.iter().position(|&b| b == b'<');
    let end = start.and_then(|s| {
        input[s + 1..]
            .iter()
            .position(|&b| b == b'>')
            .map(|rel| s + 1 + rel)
    });
    if decode_special
        && let Some(special) = input.iter().position(|&b| b == retired::K_SPECIAL)
        && (start.is_none_or(|s| special < s) || end.is_none())
        && input.get(special + 1) == Some(&retired::KS_SPECIAL)
        && input.get(special + 2) == Some(&retired::KE_FILLER)
    {
        return ReplacementStep::Special {
            prefix_len: special,
        };
    }
    match (start, end) {
        (Some(s), Some(e)) => ReplacementStep::Code {
            prefix_len: s,
            code_len: (e + 1) - s,
        },
        _ => ReplacementStep::Tail,
    }
}

unsafe fn state(eap: *mut c_void, cmd: *mut Command) -> ExpansionState {
    unsafe {
        let modifiers: *mut c_void = globals_retired::cmdmod.get().cast();
        ExpansionState {
            argument: load(eap, retired::EA_ARG),
            arguments: load(eap, retired::EA_ARGS),
            lengths: load(eap, retired::EA_ARGLENS),
            count: load(eap, retired::EA_ARGC),
            line1: load::<i32>(eap, retired::EA_LINE1) as i64,
            line2: load::<i32>(eap, retired::EA_LINE2) as i64,
            default: (*cmd).default,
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

/// # Safety
/// Native parser/command storage and services follow do_ucmd's original lifetime contract.
pub unsafe extern "C-unwind" fn reovim_do_ucmd(eap: *mut c_void, preview: bool) -> i32 {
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
        let mut split_length = 0;
        let mut split_buffer = ptr::null_mut();
        let mut buffer: *mut u8 = ptr::null_mut();
        let replacement = bytes((*cmd).replacement);
        loop {
            let mut offset = 0;
            let mut q = buffer;
            let mut total = 0;
            loop {
                let p = (*cmd).replacement.add(offset);
                match next_replacement_step(&replacement[offset..], !buffer.is_null()) {
                    ReplacementStep::Special { prefix_len } => {
                        if prefix_len != 0 {
                            ptr::copy(p, q, prefix_len);
                            q = q.add(prefix_len);
                        }
                        *q = retired::K_SPECIAL;
                        q = q.add(1);
                        offset += prefix_len + 3;
                    }
                    ReplacementStep::Code {
                        prefix_len,
                        code_len,
                    } => {
                        if buffer.is_null() {
                            total += prefix_len;
                        } else {
                            ptr::copy(p, q, prefix_len);
                            q = q.add(prefix_len);
                        }
                        // Snapshot each token at the original call site, without caching across services.
                        let snapshot = state(eap, cmd);
                        let mut length = reovim_uc_check_code(
                            p.add(prefix_len),
                            code_len,
                            q,
                            &snapshot,
                            &mut split_buffer,
                            &mut split_length,
                        );
                        if length == usize::MAX {
                            offset += prefix_len + 1;
                            length = 1;
                        } else {
                            offset += prefix_len + code_len;
                        }
                        if buffer.is_null() {
                            total += length;
                        } else {
                            q = q.add(length);
                        }
                    }
                    ReplacementStep::Tail => break,
                }
            }
            let remaining = replacement.len() - offset;
            if !buffer.is_null() {
                ptr::copy((*cmd).replacement.add(offset), q, remaining + 1);
                break;
            }
            total += remaining;
            buffer = reovim_base::allocation::ops::malloc(total + 1).cast::<u8>();
        }
        let restore = (*cmd).flags & retired::ATTRIBUTE_MASKS[2] == 0;
        let context = globals_retired::current_sctx
            .get()
            .cast::<crate::value::abi_types::ScriptContext>();
        let saved = ptr::read(context);
        if restore {
            (*context).id = (*cmd).context.id;
        }
        retired::reovim_usercmd_native_execution_command(buffer, eap, retired::DOCMD_FLAGS);
        // execute can redefine commands and invalidate cmd; do not dereference it again.
        if restore {
            ptr::write(context, saved);
        }
        reovim_base::allocation::ops::free(buffer.cast());
        reovim_base::allocation::ops::free(split_buffer.cast());
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_replacement_step_finds_angle_codes_and_tails() {
        assert_eq!(
            next_replacement_step(b"echo <args>!", false),
            ReplacementStep::Code {
                prefix_len: 5,
                code_len: 6,
            }
        );
        assert_eq!(
            next_replacement_step(b"plain text", false),
            ReplacementStep::Tail
        );
        assert_eq!(
            next_replacement_step(b"unclosed <args", false),
            ReplacementStep::Tail
        );
    }

    #[test]
    fn next_replacement_step_decodes_k_special_only_in_write_pass_and_before_code() {
        let mut buf = b"ab".to_vec();
        buf.extend_from_slice(&[retired::K_SPECIAL, retired::KS_SPECIAL, retired::KE_FILLER]);
        buf.extend_from_slice(b"<args>");

        assert_eq!(
            next_replacement_step(&buf, false),
            ReplacementStep::Code {
                prefix_len: 5,
                code_len: 6,
            }
        );
        assert_eq!(
            next_replacement_step(&buf, true),
            ReplacementStep::Special { prefix_len: 2 }
        );
    }

    #[test]
    fn next_replacement_step_ignores_incomplete_k_special_sequence() {
        let buf = [b'x', retired::K_SPECIAL, retired::KS_SPECIAL];
        assert_eq!(next_replacement_step(&buf, true), ReplacementStep::Tail);
    }
}
