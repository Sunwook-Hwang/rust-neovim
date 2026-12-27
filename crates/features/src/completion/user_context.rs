//! User-command lookup and completion context, borrowing Native parser storage.
use super::registry::{Command, Table};
use super::*;
use reovim_base::expand::UserCommandMatch;
use std::rc::Rc;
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

/// The command that `name` is or abbreviates. A full name wins over an abbreviation; the commands of
/// the buffer come first, but one of them does not hide a global command with the same prefix.
fn find_command<'a>(
    name: &[u8],
    local: &'a [Rc<Command>],
    global: &'a [Rc<Command>],
) -> Option<(UserCommandMatch, &'a Rc<Command>)> {
    let plain = is_plain_cmd_name(name);
    let mut best = None;
    let mut found = false;
    let mut ambiguous = false;
    'arrays: for (buffer_local, commands) in [(true, local), (false, global)] {
        let start = if plain && commands.len() >= 16 {
            commands.partition_point(|entry| cmp_prefix_bytes(entry.name.to_bytes(), name).is_lt())
        } else {
            0
        };
        for (index, command) in commands.iter().enumerate().skip(start) {
            let Some(candidate) = match_user_cmd_name(name, command.name.to_bytes(), plain) else {
                continue;
            };
            if found && !candidate.exact {
                ambiguous |= candidate.full_input;
                if ambiguous && !buffer_local {
                    break 'arrays;
                }
                continue;
            }
            found |= candidate.full_input;
            let found = UserCommandMatch {
                buffer_local,
                index: index as i32,
                flags: command.definition.flags,
                address: command.definition.address,
                name_length: Some(candidate.match_len),
                exact: candidate.exact,
            };
            best = Some((found, command));
            if candidate.exact {
                return best;
            }
        }
    }
    if let Some((found, _)) = &mut best
        && ambiguous
    {
        found.name_length = None;
    }
    best
}

/// [`find_command`] among the commands of the current buffer and the global ones.
pub(crate) fn find_user_command(name: &[u8]) -> Option<(UserCommandMatch, Rc<Command>)> {
    Table::local().read(|local| {
        Table::Global.read(|global| {
            let (found, command) = find_command(name, local, global)?;
            Some((found, command.clone()))
        })
    })
}
/// Offset in `argument` where the command that `:command` defines starts, once its attributes and
/// name are complete.
pub(crate) fn set_context_in_user_cmd(xp: &Expand, argument: &CStr) -> Option<usize> {
    match parse_user_cmd_context(argument.to_bytes()) {
        UserCmdContextOutcome::SetContext {
            context,
            pattern_offset,
        } => {
            xp.complete(context, argument, pattern_offset);
            None
        }
        UserCmdContextOutcome::Ignore => None,
        UserCmdContextOutcome::ContinueAt(offset) => Some(offset),
    }
}
/// Finds the byte offset of the last unescaped space-delimited argument in
/// `argument` (the completion pattern start for user-defined commands).
pub(crate) fn last_user_cmdarg_offset(argument: &[u8], char_len: impl Fn(&[u8]) -> usize) -> usize {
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
