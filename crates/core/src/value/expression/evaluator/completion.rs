//! Expression completion scanning owns context transitions in Rust.
use super::*;
/// `offsetof(expand_T, xp_context)`
const CONTEXT_OFFSET: usize = 8;
/// `offsetof(expand_T, xp_pattern)`
const PATTERN_OFFSET: usize = 0;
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
unsafe fn special(mut p: *mut u8) -> *mut u8 {
    unsafe {
        while *p != 0 {
            if b"\"'+-*/%.=!?~|&$([<>,#".contains(&*p) {
                return p;
            }
            p = p.add(1);
        }
        ptr::null_mut()
    }
}
/// # Safety
/// Expansion offsets and terminated mutable source obey native completion rules.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_expression_context(
    _host: *const c_void,
    xp: *mut c_void,
    arg: *mut u8,
    command: i32,
) {
    unsafe {
        let context = xp.cast::<u8>().add(CONTEXT_OFFSET).cast::<i32>();
        let pattern = xp.cast::<u8>().add(PATTERN_OFFSET).cast::<*mut u8>();
        let mut arg = arg;
        let mut got_equal = false;
        if command == COMMANDS[0] || command == COMMANDS[1] {
            *context = CONTEXTS[USER];
            if special(arg).is_null() {
                let mut p = arg.add(garray::string_len(arg));
                loop {
                    *pattern = p;
                    if p == arg {
                        break;
                    }
                    p = p.sub(
                        crate::value::expression::evaluator::retired::hosts::utf_head_off(
                            arg,
                            p.sub(1),
                        ) as usize
                            + 1,
                    );
                    if matches!(*p, b' ' | b'\t') {
                        break;
                    }
                }
                return;
            }
        } else {
            *context = CONTEXTS[if command == COMMANDS[2] {
                FUNCTION
            } else {
                EXPRESSION
            }];
        }
        loop {
            let p = special(arg);
            *pattern = p;
            if p.is_null() {
                break;
            }
            let c = *p;
            if c == b'&' {
                let c = *p.add(1);
                if c == b'&' {
                    *pattern = p.add(1);
                    *context = CONTEXTS[if command != COMMANDS[0] || got_equal {
                        EXPRESSION
                    } else {
                        NOTHING
                    }];
                } else if c != b' ' {
                    *context = CONTEXTS[SETTINGS];
                    if matches!(c, b'l' | b'g') && *p.add(2) == b':' {
                        *pattern = p.add(2);
                    }
                }
            } else if c == b'$' {
                *context = CONTEXTS[ENVIRONMENT];
            } else if c == b'=' {
                got_equal = true;
                *context = CONTEXTS[EXPRESSION];
            } else if (c == b'#' && *context == CONTEXTS[EXPRESSION])
                || (matches!(c, b'<' | b'#')
                    && *context == CONTEXTS[FUNCTION]
                    && !std::ffi::CStr::from_ptr(p.cast())
                        .to_bytes()
                        .contains(&b'('))
            {
                break;
            } else if command != COMMANDS[0] || got_equal {
                if c == b'"' {
                    loop {
                        *pattern = (*pattern).add(1);
                        let c = **pattern;
                        if c == 0 || c == b'"' {
                            break;
                        }
                        if c == b'\\' && *(*pattern).add(1) != 0 {
                            *pattern = (*pattern).add(1);
                        }
                    }
                    *context = CONTEXTS[NOTHING];
                } else if c == b'\'' {
                    loop {
                        *pattern = (*pattern).add(1);
                        if matches!(**pattern, 0 | b'\'') {
                            break;
                        }
                    }
                    *context = CONTEXTS[NOTHING];
                } else if c == b'|' {
                    if *p.add(1) == b'|' {
                        *pattern = p.add(1);
                        *context = CONTEXTS[EXPRESSION];
                    } else {
                        *context = CONTEXTS[COMMAND];
                    }
                } else {
                    *context = CONTEXTS[EXPRESSION];
                }
            } else {
                *context = CONTEXTS[EXPRESSION];
            }
            arg = *pattern;
            if *arg != 0 {
                arg = crate::text::reovim_text_skipwhite(arg.add(1));
            }
        }
        if EXPRESSION_COMMANDS.contains(&command) && *context == CONTEXTS[EXPRESSION] {
            loop {
                let n = crate::text::reovim_text_skiptowhite(arg);
                let next = crate::text::reovim_text_skipwhite(n);
                if n == arg || matches!(*next, 0 | b' ' | b'\t') {
                    break;
                }
                arg = next;
            }
        }
        *pattern = arg;
    }
}
