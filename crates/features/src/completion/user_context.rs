//! User-command lookup and completion context, borrowing Native parser storage.
use super::registry::{Command, local_commands};
use super::*;
pub mod usercmd_retired;

fn is_plain_cmd_name(cmd: &[u8]) -> bool {
    cmd.len() >= 8 && !cmd.iter().any(u8::is_ascii_digit)
}

fn cmp_prefix_bytes(candidate: &[u8], prefix: &[u8]) -> core::cmp::Ordering {
    let n = candidate.len().min(prefix.len());
    candidate[..n].cmp(prefix)
}

#[derive(Debug, PartialEq, Eq)]
struct UserCmdCandidateMatch {
    match_len: usize,
    exact: bool,
    full_input: bool,
}

fn match_user_cmd_name(cmd: &[u8], candidate: &[u8], plain: bool) -> Option<UserCmdCandidateMatch> {
    let length = cmd.len();
    if plain {
        if !candidate.starts_with(cmd) {
            return None;
        }
        return Some(UserCmdCandidateMatch {
            match_len: length,
            exact: candidate.len() == length,
            full_input: true,
        });
    }
    let mut k = 0;
    let mut np_idx = 0;
    while k < length && np_idx < candidate.len() {
        let equal = cmd[k] == candidate[np_idx];
        np_idx += 1;
        if !equal {
            break;
        }
        k += 1;
    }
    let np_at_nul = np_idx == candidate.len();
    if k == length || (np_at_nul && cmd[k].is_ascii_digit()) {
        Some(UserCmdCandidateMatch {
            match_len: k,
            exact: k == length && np_at_nul,
            full_input: k == length,
        })
    } else {
        None
    }
}

#[derive(Debug, PartialEq, Eq)]
enum UserCmdContextOutcome {
    SetContext { context: i32, pattern_offset: usize },
    Ignore,
    ContinueAt(usize),
}

fn skip_to_ascii_white(bytes: &[u8], start: usize) -> usize {
    start
        + bytes[start..]
            .iter()
            .position(|&b| matches!(b, b' ' | b'\t'))
            .unwrap_or(bytes.len() - start)
}

fn skip_ascii_white(bytes: &[u8], start: usize) -> usize {
    start
        + bytes[start..]
            .iter()
            .take_while(|&&b| matches!(b, b' ' | b'\t'))
            .count()
}

fn parse_user_cmd_context(input: &[u8]) -> UserCmdContextOutcome {
    let mut pos = 0;
    while pos < input.len() && input[pos] == b'-' {
        pos += 1;
        let word_end = skip_to_ascii_white(input, pos);
        if word_end == input.len() {
            let Some(equal) = input[pos..word_end].iter().position(|&b| b == b'=') else {
                return UserCmdContextOutcome::SetContext {
                    context: usercmd_retired::EXPAND_USER_CMD_FLAGS,
                    pattern_offset: pos,
                };
            };
            let flag = &input[pos..pos + equal];
            const FLAG_CONTEXTS: [(&[u8], i32); 3] = [
                (b"complete", usercmd_retired::EXPAND_USER_COMPLETE),
                (b"nargs", usercmd_retired::EXPAND_USER_NARGS),
                (b"addr", usercmd_retired::EXPAND_USER_ADDR_TYPE),
            ];
            for &(name, context) in &FLAG_CONTEXTS {
                if equal <= name.len() && flag.eq_ignore_ascii_case(&name[..equal]) {
                    return UserCmdContextOutcome::SetContext {
                        context,
                        pattern_offset: pos + equal + 1,
                    };
                }
            }
            return UserCmdContextOutcome::Ignore;
        }
        pos = skip_ascii_white(input, word_end);
    }
    let word_end = skip_to_ascii_white(input, pos);
    if word_end == input.len() {
        UserCmdContextOutcome::SetContext {
            context: usercmd_retired::EXPAND_USER_COMMANDS,
            pattern_offset: pos,
        }
    } else {
        UserCmdContextOutcome::ContinueAt(skip_ascii_white(input, word_end))
    }
}

/// # Safety
/// All pointers and offsets obey the Native find_ucmd parser contract.
pub unsafe extern "C" fn reovim_find_ucmd(
    eap: *mut c_void,
    p: *mut u8,
    full: *mut i32,
    xp: *mut c_void,
    completion: *mut i32,
) -> *mut u8 {
    // SAFETY: Caller guarantees `eap`, `p`, optional outputs, and command arrays are valid.
    unsafe {
        let command = load::<*mut u8>(eap, usercmd_retired::EA_CMD);
        let length = p.offset_from(command) as i32;
        let cmd_slice = core::slice::from_raw_parts(command, length as usize);
        let plain = is_plain_cmd_name(cmd_slice);
        let mut match_length = 0;
        let mut found = false;
        let mut possible = false;
        let mut ambiguous_local = false;
        let global_arr = usercmd_retired::ucmds.get();
        let mut array = local_commands();
        loop {
            let global = array == global_arr;
            let mut j = 0;
            if plain && (*array).len >= 16 {
                let commands = core::slice::from_raw_parts(
                    (*array).data.cast::<Command>(),
                    (*array).len as usize,
                );
                j = commands
                    .partition_point(|entry| cmp_prefix_bytes(bytes(entry.name), cmd_slice).is_lt())
                    as i32;
            }
            while j < (*array).len {
                let uc = (*array).data.cast::<Command>().offset(j as isize);
                let candidate = bytes((*uc).name);
                if let Some(m) = match_user_cmd_name(cmd_slice, candidate, plain) {
                    if m.full_input && found && !m.exact {
                        if global {
                            return ptr::null_mut();
                        }
                        ambiguous_local = true;
                    }
                    if !found || m.exact {
                        if m.full_input {
                            found = true;
                        } else {
                            possible = true;
                        }
                        *field::<i32>(eap, usercmd_retired::EA_CMDIDX) = if global {
                            usercmd_retired::CMD_USER
                        } else {
                            usercmd_retired::CMD_USER_BUF
                        };
                        *field::<u32>(eap, usercmd_retired::EA_ARGT) = (*uc).flags;
                        *field::<i32>(eap, usercmd_retired::EA_USERIDX) = j;
                        *field::<i32>(eap, usercmd_retired::EA_ADDR_TYPE) = (*uc).address;
                        if !completion.is_null() {
                            *completion = (*uc).completion;
                        }
                        if !xp.is_null() {
                            *field::<i32>(xp, usercmd_retired::XP_LUAREF) =
                                (*uc).completion_reference;
                            *field::<*mut u8>(xp, usercmd_retired::XP_ARG) =
                                (*uc).completion_argument;
                            *field::<crate::value::abi_types::ScriptContext>(
                                xp,
                                usercmd_retired::XP_SCRIPT_CTX,
                            ) = (*uc).context;
                            (*field::<crate::value::abi_types::ScriptContext>(
                                xp,
                                usercmd_retired::XP_SCRIPT_CTX,
                            ))
                            .line += usercmd_retired::reovim_usercmd_native_registry_sourcing();
                        }
                        match_length = m.match_len as i32;
                        if m.exact {
                            if !full.is_null() {
                                *full = 1;
                            }
                            ambiguous_local = false;
                            break;
                        }
                    }
                }
                j += 1;
            }
            if j < (*array).len || global {
                break;
            }
            array = global_arr;
        }
        if ambiguous_local {
            if !xp.is_null() {
                *field::<i32>(xp, usercmd_retired::XP_CONTEXT) =
                    usercmd_retired::EXPAND_UNSUCCESSFUL;
            }
            return ptr::null_mut();
        }
        if found || possible {
            p.offset((match_length - length) as isize)
        } else {
            p
        }
    }
}
/// # Safety
/// Native expansion storage is writable and argument is NUL terminated.
pub unsafe extern "C" fn reovim_set_context_in_user_cmd(
    xp: *mut c_void,
    argument: *const u8,
) -> *const u8 {
    // SAFETY: Caller guarantees `xp` is writable and `argument` is NUL-terminated.
    unsafe {
        match parse_user_cmd_context(bytes(argument)) {
            UserCmdContextOutcome::SetContext {
                context,
                pattern_offset,
            } => {
                *field::<i32>(xp, usercmd_retired::XP_CONTEXT) = context;
                *field::<*const u8>(xp, usercmd_retired::XP_PATTERN) = argument.add(pattern_offset);
                ptr::null()
            }
            UserCmdContextOutcome::Ignore => ptr::null(),
            UserCmdContextOutcome::ContinueAt(offset) => argument.add(offset),
        }
    }
}
/// # Safety
/// Arguments, Native expansion state and dispatch services obey the original contract.
/// Finds the byte offset of the last unescaped space-delimited argument in
/// `argument` (the completion pattern start for user-defined commands).
fn last_user_cmdarg_offset(argument: &[u8], char_len: impl Fn(&[u8]) -> usize) -> usize {
    let mut arg = 0usize;
    let mut pos = 0usize;
    while pos < argument.len() {
        if argument[pos] == b' ' {
            arg = pos + 1;
        } else if argument[pos] == b'\\' && pos + 1 < argument.len() {
            pos += 1;
        }
        // ASCII followed by ASCII (or end-of-slice) cannot begin a multi-byte cluster.
        let step = if argument[pos] < 0x80 && argument.get(pos + 1).is_none_or(|&b| b < 0x80) {
            1
        } else {
            char_len(&argument[pos..]).max(1)
        };
        pos = (pos + step).min(argument.len());
    }
    arg
}

pub unsafe extern "C" fn reovim_set_context_in_user_cmdarg(
    cmd: *const u8,
    argument: *const u8,
    flags: u32,
    context: i32,
    xp: *mut c_void,
    force: bool,
) -> *const u8 {
    unsafe {
        if context == usercmd_retired::EXPAND_NOTHING || flags & usercmd_retired::EX_XFILE != 0 {
            return ptr::null();
        }
        if context == usercmd_retired::EXPAND_MENUS {
            return usercmd_retired::set_context_in_menu_cmd(xp, cmd, argument.cast_mut(), force)
                .cast_const();
        }
        if context == usercmd_retired::EXPAND_COMMANDS {
            return argument;
        }
        if context == usercmd_retired::EXPAND_MAPPINGS {
            return usercmd_retired::reovim_usercmd_native_context_mapping(xp, argument, force);
        }
        let bytes = core::ffi::CStr::from_ptr(argument.cast()).to_bytes();
        let offset = last_user_cmdarg_offset(bytes, |s| {
            usercmd_retired::utfc_ptr2len(s.as_ptr()) as usize
        });
        *field::<*const u8>(xp, usercmd_retired::XP_PATTERN) = argument.add(offset);
        *field::<i32>(xp, usercmd_retired::XP_CONTEXT) = context;
        ptr::null()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cmp::Ordering;

    #[test]
    fn is_plain_cmd_name_requires_len_8_and_no_digits() {
        assert!(!is_plain_cmd_name(b"Short"));
        assert!(!is_plain_cmd_name(b"LongCmd1"));
        assert!(is_plain_cmd_name(b"LongCommand"));
    }

    #[test]
    fn cmp_prefix_bytes_orders_candidates_against_prefix() {
        assert_eq!(cmp_prefix_bytes(b"AlphaBeta", b"Alpha"), Ordering::Equal);
        assert_eq!(cmp_prefix_bytes(b"Alp", b"Alpha"), Ordering::Less);
        assert_eq!(cmp_prefix_bytes(b"Beta", b"Alpha"), Ordering::Greater);
    }

    #[test]
    fn match_user_cmd_name_handles_plain_prefix_exact_and_digit_suffix() {
        assert_eq!(
            match_user_cmd_name(b"LongCommand", b"LongCommand", true),
            Some(UserCmdCandidateMatch {
                match_len: 11,
                exact: true,
                full_input: true,
            })
        );
        assert_eq!(
            match_user_cmd_name(b"LongComm", b"LongCommand", true),
            Some(UserCmdCandidateMatch {
                match_len: 8,
                exact: false,
                full_input: true,
            })
        );
        assert_eq!(match_user_cmd_name(b"OtherCmd", b"LongCommand", true), None);
        assert_eq!(
            match_user_cmd_name(b"Foo12", b"Foo", false),
            Some(UserCmdCandidateMatch {
                match_len: 3,
                exact: false,
                full_input: false,
            })
        );
        assert_eq!(match_user_cmd_name(b"FooBar", b"Foo", false), None);
    }

    #[test]
    fn parse_user_cmd_context_classifies_flags_values_and_commands() {
        assert_eq!(
            parse_user_cmd_context(b"-bang"),
            UserCmdContextOutcome::SetContext {
                context: usercmd_retired::EXPAND_USER_CMD_FLAGS,
                pattern_offset: 1,
            }
        );
        assert_eq!(
            parse_user_cmd_context(b"-comp=file"),
            UserCmdContextOutcome::SetContext {
                context: usercmd_retired::EXPAND_USER_COMPLETE,
                pattern_offset: 6,
            }
        );
        assert_eq!(
            parse_user_cmd_context(b"-NARGS=*"),
            UserCmdContextOutcome::SetContext {
                context: usercmd_retired::EXPAND_USER_NARGS,
                pattern_offset: 7,
            }
        );
        assert_eq!(
            parse_user_cmd_context(b"-addr=lines"),
            UserCmdContextOutcome::SetContext {
                context: usercmd_retired::EXPAND_USER_ADDR_TYPE,
                pattern_offset: 6,
            }
        );
        assert_eq!(
            parse_user_cmd_context(b"-unknown=val"),
            UserCmdContextOutcome::Ignore
        );
        assert_eq!(
            parse_user_cmd_context(b"-bang  MyCmd"),
            UserCmdContextOutcome::SetContext {
                context: usercmd_retired::EXPAND_USER_COMMANDS,
                pattern_offset: 7,
            }
        );
        assert_eq!(
            parse_user_cmd_context(b"-bang MyCmd   echo 1"),
            UserCmdContextOutcome::ContinueAt(14)
        );
    }

    #[test]
    fn last_user_cmdarg_offset_respects_escaped_spaces() {
        let utf8_len = |s: &[u8]| {
            core::str::from_utf8(s)
                .ok()
                .and_then(|t| t.chars().next().map(char::len_utf8))
                .unwrap_or(1)
        };
        assert_eq!(super::last_user_cmdarg_offset(b"", utf8_len), 0);
        assert_eq!(super::last_user_cmdarg_offset(b"foo bar", utf8_len), 4);
        assert_eq!(super::last_user_cmdarg_offset(b"foo\\ bar", utf8_len), 0);
        assert_eq!(super::last_user_cmdarg_offset(b"a b\\ c d", utf8_len), 7);
        assert_eq!(super::last_user_cmdarg_offset(b"trailing ", utf8_len), 9);
    }
}
