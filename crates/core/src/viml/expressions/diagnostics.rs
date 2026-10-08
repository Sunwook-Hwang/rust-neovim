//! Diagnostic strings preserve Native formatting and static-buffer lifetime.
use super::{quoted::*, *};
use core::ffi::CStr;
unsafe extern "C" {
    fn snprintf(buffer: *mut u8, size: usize, format: *const u8, ...) -> i32;
}
static mut CHARACTER: [u8; 13] = [0; 13];
static mut REPRESENTATION: [u8; 1024] = [0; 1024];
const TOKEN_NAMES: [&CStr; 27] = [
    c"Invalid",
    c"Missing",
    c"Spacing",
    c"EOC",
    c"Question",
    c"Colon",
    c"Or",
    c"And",
    c"Comparison",
    c"Plus",
    c"Minus",
    c"Dot",
    c"Multiplication",
    c"Not",
    c"Number",
    c"SingleQuotedString",
    c"DoubleQuotedString",
    c"Option",
    c"Register",
    c"Env",
    c"PlainIdentifier",
    c"Bracket",
    c"FigureBrace",
    c"Parenthesis",
    c"Comma",
    c"Arrow",
    c"Assignment",
];
/// # Safety
/// The caller uses the shared result before the next diagnostic call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_character_string(character: i32) -> *const u8 {
    unsafe {
        let out = ptr::addr_of_mut!(CHARACTER).cast::<u8>();
        if (32..127).contains(&character) {
            if (48..58).contains(&character) {
                *out = b'\'';
                *out.add(1) = character as u8;
                *out.add(2) = b'\'';
                *out.add(3) = 0;
            } else {
                *out = character as u8;
                *out.add(1) = 0;
            }
        } else {
            snprintf(out.cast(), 13, c"%i".as_ptr().cast::<u8>(), character);
        }
        out
    }
}
/// # Safety
/// Token payload matches its kind. Optional state and size pointers are valid.
/// Results use one shared static buffer, overwritten by the next call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_token_string(
    state: *const State,
    token: Token,
    result_size: *mut usize,
) -> *const u8 {
    unsafe {
        let buffer = ptr::addr_of_mut!(REPRESENTATION).cast::<u8>();
        let mut length = 0usize;
        macro_rules! add {($format:expr $(,$argument:expr)* $(,)?)=>{{
   let available=1024-length;
   let written=snprintf(buffer.add(length).cast(),available,$format.as_ptr().cast::<u8>() $(,$argument)*);
   if written>=available as i32{length=1023;finish(buffer,length,result_size);return buffer;}
   length+=written as usize;
  }};}
        add!(
            c"%zu:%zu:%s",
            token.start.line,
            token.start.column,
            TOKEN_NAMES[token.kind as usize].as_ptr()
        );
        match token.kind {
            8 => {
                let comparison = token.data.comparison;
                let names = [
                    c"Equal",
                    c"Matches",
                    c"Greater",
                    c"GreaterOrEqual",
                    c"Identical",
                ];
                let strategy = match comparison.case {
                    35 => c"MatchCase",
                    63 => c"IgnoreCase",
                    _ => c"UseOption",
                };
                add!(
                    c"(type=%s,ccs=%s,inv=%i)",
                    names[comparison.kind as usize].as_ptr(),
                    strategy.as_ptr(),
                    i32::from(comparison.inverted)
                );
            }
            12 => {
                let names = [c"Mul", c"Div", c"Mod"];
                add!(c"(type=%s)", names[token.data.scalar as usize].as_ptr());
            }
            26 => {
                let names = [c"Plain", c"Add", c"Subtract", c"Concat"];
                add!(c"(type=%s)", names[token.data.scalar as usize].as_ptr());
            }
            18 => {
                add!(
                    c"(name=%s)",
                    reovim_viml_character_string(token.data.scalar)
                );
            }
            15 | 16 => {
                add!(c"(closed=%i)", i32::from(token.data.closed));
            }
            17 => {
                let option = token.data.option;
                let scope = match option.scope {
                    103 => c"Global",
                    108 => c"Local",
                    _ => c"Unspecified",
                };
                add!(
                    c"(scope=%s,name=%.*s)",
                    scope.as_ptr(),
                    option.length as i32,
                    option.name
                );
            }
            20 => {
                let identifier = token.data.identifier;
                add!(
                    c"(scope=%s,autoload=%i)",
                    reovim_viml_character_string(identifier.scope),
                    i32::from(identifier.autoload)
                );
            }
            14 => {
                let number = token.data.number;
                let value = if number.float {
                    f64::from_bits(number.value)
                } else {
                    number.value as f64
                };
                add!(
                    c"(is_float=%i,base=%i,val=%lg)",
                    i32::from(number.float),
                    i32::from(number.base),
                    value
                );
            }
            0 => {
                add!(c"(msg=%s)", token.data.error.message);
            }
            _ => {}
        }
        if state.is_null() {
            add!(c"::%zu", token.length);
        } else {
            *buffer.add(length) = b':';
            length += 1;
            let count = token.length.min(1023 - length);
            let source = (*(*state).reader.lines.items.add(token.start.line))
                .data
                .add(token.start.column);
            ptr::copy(source, buffer.add(length), count);
            length += count;
        }
        finish(buffer, length, result_size);
        buffer
    }
}
unsafe fn finish(buffer: *mut u8, length: usize, result_size: *mut usize) {
    unsafe {
        *buffer.add(length) = 0;
        if !result_size.is_null() {
            *result_size = length;
        }
    }
}
unsafe extern "C" {
    fn fprintf(file: *mut c_void, format: *const u8, ...) -> i32;
}
/// # Safety
/// Link, prefix, stream and node-name host table are live and initialized.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_debug_node(
    link: *const *const Node,
    prefix: *const u8,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let node = *link;
        if node.is_null() {
            fprintf(
                (h.debug_stream)(),
                c"%s %p : NULL\n".as_ptr().cast(),
                prefix,
                link.cast::<c_void>(),
            );
        } else {
            fprintf(
                (h.debug_stream)(),
                c"%s %p : %p : %s : %zu:%zu:%zu\n".as_ptr().cast(),
                prefix,
                link.cast::<c_void>(),
                node.cast::<c_void>(),
                *h.node_names.add((*node).kind as usize),
                (*node).start.line,
                (*node).start.column,
                (*node).length,
            );
        }
    }
}
/// # Safety
/// Stack contains initialized AST links; diagnostic host and text are live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_debug_stack(
    stack: *const Vector<*mut *mut Node, 16>,
    message: *const u8,
    host: *const Host,
) {
    unsafe {
        fprintf(
            ((*host).debug_stream)(),
            c"\n%sstack: %zu:\n".as_ptr().cast(),
            message,
            (*stack).size,
        );
        for index in 0..(*stack).size {
            reovim_viml_debug_node(
                (*(*stack).items.add(index)).cast(),
                c"-".as_ptr().cast(),
                host,
            );
        }
    }
}
/// # Safety
/// Token and diagnostic host satisfy the token representation contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_debug_token(
    state: *const State,
    token: Token,
    host: *const Host,
) {
    unsafe {
        fprintf(
            ((*host).debug_stream)(),
            c"\ntkn: %s\n".as_ptr().cast(),
            reovim_viml_token_string(state, token, ptr::null_mut()),
        );
    }
}
