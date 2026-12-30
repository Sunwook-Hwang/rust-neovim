//! Expression completion scanning owns context transitions in Rust.
use core::ffi::CStr;
use reovim_base::expand::Expand;

/// `CMD_let`, `CMD_const`, `CMD_call`
const COMMANDS: [i32; 3] = [231, 99, 53];
/// `EXPAND_USER_VARS`, `EXPAND_FUNCTIONS`, `EXPAND_EXPRESSION`, `EXPAND_NOTHING`,
/// `EXPAND_SETTINGS`, `EXPAND_ENV_VARS`, `EXPAND_COMMANDS`
const CONTEXTS: [i32; 7] = [15, 18, 20, 0, 4, 26, 1];
/// `CMD_execute`, `CMD_echo`, `CMD_echon`, `CMD_echomsg`, `CMD_echoerr`
const EXPRESSION_COMMANDS: [i32; 5] = [151, 135, 139, 138, 136];
const USER: usize = 0;
const FUNCTION: usize = 1;
const EXPRESSION: usize = 2;
const NOTHING: usize = 3;
const SETTINGS: usize = 4;
const ENVIRONMENT: usize = 5;
const COMMAND: usize = 6;

#[inline]
fn find_special_offset(bytes: &[u8]) -> Option<usize> {
    bytes
        .iter()
        .position(|b| b"\"'+-*/%.=!?~|&$([<>,#".contains(b))
}

#[inline]
fn skip_ascii_ws(bytes: &[u8], mut idx: usize) -> usize {
    while idx < bytes.len() && matches!(bytes[idx], b' ' | b'\t') {
        idx += 1;
    }
    idx
}

#[inline]
fn skip_to_ascii_ws(bytes: &[u8], mut idx: usize) -> usize {
    while idx < bytes.len() && !matches!(bytes[idx], b' ' | b'\t') {
        idx += 1;
    }
    idx
}

/// Pure Safe Rust scanner for Vim expression completion (`set_context_for_expression`).
/// Returns `(xp_context, pattern_byte_offset)` within `bytes`.
pub(crate) fn resolve_expression_context(bytes: &[u8], command: i32) -> (i32, usize) {
    let mut arg = 0usize;
    let mut got_equal = false;
    let mut context = if command == COMMANDS[0] || command == COMMANDS[1] {
        if find_special_offset(bytes).is_none() {
            let mut idx = bytes.len();
            let mut pattern;
            loop {
                pattern = idx;
                if idx == 0 {
                    break;
                }
                idx -= 1;
                while idx > 0 && (bytes[idx] & 0xC0) == 0x80 {
                    idx -= 1;
                }
                if matches!(bytes[idx], b' ' | b'\t') {
                    break;
                }
            }
            return (CONTEXTS[USER], pattern);
        }
        CONTEXTS[USER]
    } else if command == COMMANDS[2] {
        CONTEXTS[FUNCTION]
    } else {
        CONTEXTS[EXPRESSION]
    };

    while let Some(rel) = find_special_offset(&bytes[arg..]) {
        let p = arg + rel;
        let mut pattern = p;
        let c = bytes[p];
        if c == b'&' {
            let next = bytes.get(p + 1).copied().unwrap_or(0);
            if next == b'&' {
                pattern = p + 1;
                context = CONTEXTS[if command != COMMANDS[0] || got_equal {
                    EXPRESSION
                } else {
                    NOTHING
                }];
            } else if next != b' ' {
                context = CONTEXTS[SETTINGS];
                if matches!(next, b'l' | b'g') && bytes.get(p + 2) == Some(&b':') {
                    pattern = p + 2;
                }
            }
        } else if c == b'$' {
            context = CONTEXTS[ENVIRONMENT];
        } else if c == b'=' {
            got_equal = true;
            context = CONTEXTS[EXPRESSION];
        } else if (c == b'#' && context == CONTEXTS[EXPRESSION])
            || (matches!(c, b'<' | b'#')
                && context == CONTEXTS[FUNCTION]
                && !bytes[p..].contains(&b'('))
        {
            break;
        } else if command != COMMANDS[0] || got_equal {
            if c == b'"' {
                loop {
                    pattern += 1;
                    let ch = bytes.get(pattern).copied().unwrap_or(0);
                    if ch == 0 || ch == b'"' {
                        break;
                    }
                    if ch == b'\\' && bytes.get(pattern + 1).copied().unwrap_or(0) != 0 {
                        pattern += 1;
                    }
                }
                context = CONTEXTS[NOTHING];
            } else if c == b'\'' {
                loop {
                    pattern += 1;
                    if matches!(bytes.get(pattern).copied().unwrap_or(0), 0 | b'\'') {
                        break;
                    }
                }
                context = CONTEXTS[NOTHING];
            } else if c == b'|' {
                if bytes.get(p + 1) == Some(&b'|') {
                    pattern = p + 1;
                    context = CONTEXTS[EXPRESSION];
                } else {
                    context = CONTEXTS[COMMAND];
                }
            } else {
                context = CONTEXTS[EXPRESSION];
            }
        } else {
            context = CONTEXTS[EXPRESSION];
        }
        arg = pattern;
        if arg < bytes.len() {
            arg = skip_ascii_ws(bytes, arg + 1);
        }
    }

    if EXPRESSION_COMMANDS.contains(&command) && context == CONTEXTS[EXPRESSION] {
        loop {
            let n = skip_to_ascii_ws(bytes, arg);
            let next = skip_ascii_ws(bytes, n);
            if n == arg || next >= bytes.len() || matches!(bytes[next], b' ' | b'\t') {
                break;
            }
            arg = next;
        }
    }

    (context, arg)
}

/// Sets what the expression argument of `command` completes to.
pub(crate) fn reovim_expression_context(xp: &Expand, argument: &CStr, command: i32) {
    let (context, offset) = resolve_expression_context(argument.to_bytes(), command);
    xp.complete(context, argument, offset);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reovim_expression_context_points_the_pattern_into_the_argument() {
        let xp = Expand::empty();
        let argument = c"a = $HO";
        reovim_expression_context(&xp, argument, COMMANDS[0]);
        assert_eq!(xp.context.get(), reovim_base::expand::ENV_VARS);
        assert_eq!(xp.pattern().unwrap().to_bytes(), &argument.to_bytes()[5..]);
    }

    #[test]
    fn resolve_expression_context_handles_let_call_env_and_options() {
        // `:let foo` -> USER var completion on `foo`
        assert_eq!(resolve_expression_context(b"foo", COMMANDS[0]), (15, 0));
        // `:let a = $HO` -> ENVIRONMENT completion on `HO`
        assert_eq!(resolve_expression_context(b"a = $HO", COMMANDS[0]), (26, 5));
        // `:let a = &l:tw` -> SETTINGS completion on `tw`
        assert_eq!(
            resolve_expression_context(b"a = &l:tw", COMMANDS[0]),
            (4, 7)
        );
        // `:call foo#bar` -> FUNCTION completion without `(` stops at `#`
        assert_eq!(resolve_expression_context(b"foo#bar", COMMANDS[2]), (18, 0));
        // `:echo foo bar` -> EXPRESSION completion advances to `bar`
        assert_eq!(
            resolve_expression_context(b"foo bar", EXPRESSION_COMMANDS[1]),
            (20, 4)
        );
        // `:let a = "str" | cmd` -> COMMAND completion on `cmd`
        assert_eq!(
            resolve_expression_context(b"a = \"str\" | cmd", COMMANDS[0]),
            (1, 12)
        );
    }
}
