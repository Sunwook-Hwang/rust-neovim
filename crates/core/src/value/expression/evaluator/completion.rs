//! Expression completion scanning owns context transitions in Rust.
use super::*;
#[repr(C)]
pub struct CompletionHost {
    evaluator: *const EvaluatorHost,
    context_offset: usize,
    pattern_offset: usize,
    commands: [i32; 3],
    contexts: [i32; 7],
    expression_commands: [i32; 5],
}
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
    host: *const CompletionHost,
    xp: *mut c_void,
    arg: *mut u8,
    command: i32,
) {
    unsafe {
        let h = &*host;
        let context = xp.cast::<u8>().add(h.context_offset).cast::<i32>();
        let pattern = xp.cast::<u8>().add(h.pattern_offset).cast::<*mut u8>();
        let mut arg = arg;
        let mut got_equal = false;
        if command == h.commands[0] || command == h.commands[1] {
            *context = h.contexts[USER];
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
            *context = h.contexts[if command == h.commands[2] {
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
                    *context = h.contexts[if command != h.commands[0] || got_equal {
                        EXPRESSION
                    } else {
                        NOTHING
                    }];
                } else if c != b' ' {
                    *context = h.contexts[SETTINGS];
                    if matches!(c, b'l' | b'g') && *p.add(2) == b':' {
                        *pattern = p.add(2);
                    }
                }
            } else if c == b'$' {
                *context = h.contexts[ENVIRONMENT];
            } else if c == b'=' {
                got_equal = true;
                *context = h.contexts[EXPRESSION];
            } else if (c == b'#' && *context == h.contexts[EXPRESSION])
                || (matches!(c, b'<' | b'#')
                    && *context == h.contexts[FUNCTION]
                    && !std::ffi::CStr::from_ptr(p.cast())
                        .to_bytes()
                        .contains(&b'('))
            {
                break;
            } else if command != h.commands[0] || got_equal {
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
                    *context = h.contexts[NOTHING];
                } else if c == b'\'' {
                    loop {
                        *pattern = (*pattern).add(1);
                        if matches!(**pattern, 0 | b'\'') {
                            break;
                        }
                    }
                    *context = h.contexts[NOTHING];
                } else if c == b'|' {
                    if *p.add(1) == b'|' {
                        *pattern = p.add(1);
                        *context = h.contexts[EXPRESSION];
                    } else {
                        *context = h.contexts[COMMAND];
                    }
                } else {
                    *context = h.contexts[EXPRESSION];
                }
            } else {
                *context = h.contexts[EXPRESSION];
            }
            arg = *pattern;
            if *arg != 0 {
                arg = crate::text::reovim_text_skipwhite(arg.add(1));
            }
        }
        if h.expression_commands.contains(&command) && *context == h.contexts[EXPRESSION] {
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
crate::foundations::layout!(
    reovim_expression_completion_layout,
    CompletionHost {
        evaluator,
        context_offset,
        pattern_offset,
        commands,
        contexts,
        expression_commands
    }
);
