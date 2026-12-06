//! Diagnostic strings preserve Native formatting and static-buffer lifetime.
use super::{quoted::*, *};
use crate::ffi::libc_ext::snprintf;
use core::ffi::CStr;
use core::fmt::{self, Write};
use reovim_base::SyncCell;
static CHARACTER: SyncCell<[u8; 13]> = SyncCell::new([0; 13]);
static REPRESENTATION: SyncCell<[u8; 1024]> = SyncCell::new([0; 1024]);
const TOKEN_NAMES: [&str; 27] = [
    "Invalid",
    "Missing",
    "Spacing",
    "EOC",
    "Question",
    "Colon",
    "Or",
    "And",
    "Comparison",
    "Plus",
    "Minus",
    "Dot",
    "Multiplication",
    "Not",
    "Number",
    "SingleQuotedString",
    "DoubleQuotedString",
    "Option",
    "Register",
    "Env",
    "PlainIdentifier",
    "Bracket",
    "FigureBrace",
    "Parenthesis",
    "Comma",
    "Arrow",
    "Assignment",
];

struct FixedBuf<'a> {
    buf: &'a mut [u8],
    len: usize,
}

impl<'a> FixedBuf<'a> {
    fn new(buf: &'a mut [u8]) -> Self {
        Self { buf, len: 0 }
    }

    fn max_len(&self) -> usize {
        self.buf.len().saturating_sub(1)
    }

    fn push_bytes(&mut self, bytes: &[u8]) -> fmt::Result {
        let cap = self.max_len();
        let avail = cap.saturating_sub(self.len);
        if bytes.len() > avail {
            self.buf[self.len..cap].copy_from_slice(&bytes[..avail]);
            self.len = cap;
            return Err(fmt::Error);
        }
        self.buf[self.len..self.len + bytes.len()].copy_from_slice(bytes);
        self.len += bytes.len();
        Ok(())
    }

    fn finish(self) -> usize {
        if !self.buf.is_empty() {
            self.buf[self.len] = 0;
        }
        self.len
    }
}

impl Write for FixedBuf<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.push_bytes(s.as_bytes())
    }
}

pub(crate) fn format_character_string(character: i32, out: &mut [u8; 13]) -> usize {
    if (32..127).contains(&character) {
        if (48..58).contains(&character) {
            out[0] = b'\'';
            out[1] = character as u8;
            out[2] = b'\'';
            out[3] = 0;
            3
        } else {
            out[0] = character as u8;
            out[1] = 0;
            1
        }
    } else {
        let mut writer = FixedBuf::new(out);
        let _ = write!(writer, "{character}");
        writer.finish()
    }
}

fn comparison_kind_name(kind: i32) -> &'static str {
    const NAMES: [&str; 5] = ["Equal", "Matches", "Greater", "GreaterOrEqual", "Identical"];
    NAMES[kind as usize]
}

fn comparison_case_strategy(case: i32) -> &'static str {
    match case {
        35 => "MatchCase",
        63 => "IgnoreCase",
        _ => "UseOption",
    }
}

fn mul_op_name(scalar: i32) -> &'static str {
    const NAMES: [&str; 3] = ["Mul", "Div", "Mod"];
    NAMES[scalar as usize]
}

fn assign_op_name(scalar: i32) -> &'static str {
    const NAMES: [&str; 4] = ["Plain", "Add", "Subtract", "Concat"];
    NAMES[scalar as usize]
}

fn option_scope_name(scope: i32) -> &'static str {
    match scope {
        103 => "Global",
        108 => "Local",
        _ => "Unspecified",
    }
}

/// # Safety
/// The caller uses the shared result before the next diagnostic call.
pub unsafe extern "C" fn reovim_viml_character_string(character: i32) -> *const u8 {
    // SAFETY: `CHARACTER` is a single-threaded diagnostic static buffer per C contract.
    unsafe {
        let out = &mut *CHARACTER.get();
        format_character_string(character, out);
        out.as_ptr()
    }
}
/// # Safety
/// Token payload matches its kind. Optional state and size pointers are valid.
/// Results use one shared static buffer, overwritten by the next call.
pub unsafe extern "C" fn reovim_viml_token_string(
    state: *const State,
    token: Token,
    result_size: *mut usize,
) -> *const u8 {
    // SAFETY: Caller guarantees `token` payload matches `token.kind`, and optional `state`/`result_size` are valid.
    unsafe {
        let storage = &mut *REPRESENTATION.get();
        let length = {
            let mut writer = FixedBuf::new(storage);
            let formatted = (|| -> fmt::Result {
                write!(
                    writer,
                    "{}:{}:{}",
                    token.start.line, token.start.column, TOKEN_NAMES[token.kind as usize],
                )?;
                match token.kind {
                    8 => {
                        let comparison = token.data.comparison;
                        write!(
                            writer,
                            "(type={},ccs={},inv={})",
                            comparison_kind_name(comparison.kind),
                            comparison_case_strategy(comparison.case),
                            i32::from(comparison.inverted),
                        )?;
                    }
                    12 => {
                        write!(writer, "(type={})", mul_op_name(token.data.scalar))?;
                    }
                    26 => {
                        write!(writer, "(type={})", assign_op_name(token.data.scalar))?;
                    }
                    18 => {
                        let mut char_buf = [0u8; 13];
                        let n = format_character_string(token.data.scalar, &mut char_buf);
                        writer.push_bytes(b"(name=")?;
                        writer.push_bytes(&char_buf[..n])?;
                        writer.push_bytes(b")")?;
                    }
                    15 | 16 => {
                        write!(writer, "(closed={})", i32::from(token.data.closed))?;
                    }
                    17 => {
                        let option = token.data.option;
                        write!(writer, "(scope={},name=", option_scope_name(option.scope))?;
                        if option.length > 0 && !option.name.is_null() {
                            writer.push_bytes(core::slice::from_raw_parts(
                                option.name,
                                option.length,
                            ))?;
                        }
                        writer.push_bytes(b")")?;
                    }
                    20 => {
                        let identifier = token.data.identifier;
                        let mut char_buf = [0u8; 13];
                        let n = format_character_string(identifier.scope, &mut char_buf);
                        writer.push_bytes(b"(scope=")?;
                        writer.push_bytes(&char_buf[..n])?;
                        write!(writer, ",autoload={})", i32::from(identifier.autoload))?;
                    }
                    14 => {
                        let number = token.data.number;
                        let value = if number.float {
                            f64::from_bits(number.value)
                        } else {
                            number.value as f64
                        };
                        let available = writer.buf.len() - writer.len;
                        let written = snprintf(
                            writer.buf.as_mut_ptr().add(writer.len).cast(),
                            available,
                            c"(is_float=%i,base=%i,val=%lg)".as_ptr().cast::<u8>(),
                            i32::from(number.float),
                            i32::from(number.base),
                            value,
                        );
                        if written < 0 || written >= available as i32 {
                            writer.len = writer.max_len();
                            return Err(fmt::Error);
                        }
                        writer.len += written as usize;
                    }
                    0 => {
                        writer.push_bytes(b"(msg=")?;
                        if !token.data.error.message.is_null() {
                            writer.push_bytes(
                                CStr::from_ptr(token.data.error.message.cast()).to_bytes(),
                            )?;
                        }
                        writer.push_bytes(b")")?;
                    }
                    _ => {}
                }
                if state.is_null() {
                    write!(writer, "::{}", token.length)?;
                } else {
                    writer.push_bytes(b":")?;
                    let count = token
                        .length
                        .min(writer.max_len().saturating_sub(writer.len));
                    if count > 0 {
                        let source = (*(*state).reader.lines.items.add(token.start.line))
                            .data
                            .add(token.start.column);
                        writer.push_bytes(core::slice::from_raw_parts(source, count))?;
                    }
                }
                Ok(())
            })();
            let _ = formatted;
            writer.finish()
        };
        if !result_size.is_null() {
            *result_size = length;
        }
        storage.as_ptr()
    }
}
use crate::ffi::libc_ext::fprintf;
/// # Safety
/// Link, prefix, stream and node-name host table are live and initialized.
#[allow(dead_code)]
pub(crate) unsafe fn reovim_viml_debug_node(link: *const *const Node, prefix: *const u8) {
    unsafe {
        let node = *link;
        if node.is_null() {
            fprintf(
                crate::viml::retired::stderr,
                c"%s %p : NULL\n".as_ptr().cast(),
                prefix,
                link.cast::<c_void>(),
            );
        } else {
            fprintf(
                crate::viml::retired::stderr,
                c"%s %p : %p : %s : %zu:%zu:%zu\n".as_ptr().cast(),
                prefix,
                link.cast::<c_void>(),
                node.cast::<c_void>(),
                *(&raw const crate::viml::expressions::retired::east_node_type_tab
                    as *const *const u8)
                    .add((*node).kind as usize),
                (*node).start.line,
                (*node).start.column,
                (*node).length,
            );
        }
    }
}
/// # Safety
/// Stack contains initialized AST links; diagnostic host and text are live.
#[allow(dead_code)]
pub(crate) unsafe fn reovim_viml_debug_stack(
    stack: *const Vector<*mut *mut Node, 16>,
    message: *const u8,
) {
    unsafe {
        fprintf(
            crate::viml::retired::stderr,
            c"\n%sstack: %zu:\n".as_ptr().cast(),
            message,
            (*stack).size,
        );
        for index in 0..(*stack).size {
            reovim_viml_debug_node((*(*stack).items.add(index)).cast(), c"-".as_ptr().cast());
        }
    }
}
/// # Safety
/// Token and diagnostic host satisfy the token representation contract.
#[allow(dead_code)]
pub(crate) unsafe fn reovim_viml_debug_token(state: *const State, token: Token) {
    // SAFETY: Caller guarantees `state` and `token` satisfy `reovim_viml_token_string`'s contract.
    unsafe {
        fprintf(
            crate::viml::retired::stderr,
            c"\ntkn: %s\n".as_ptr().cast(),
            reovim_viml_token_string(state, token, ptr::null_mut()),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_character_string_handles_digits_printable_and_non_printable() {
        let mut buf = [0u8; 13];
        let n = format_character_string(i32::from(b'5'), &mut buf);
        assert_eq!(&buf[..n], b"'5'");
        assert_eq!(buf[n], 0);

        let n = format_character_string(i32::from(b'a'), &mut buf);
        assert_eq!(&buf[..n], b"a");
        assert_eq!(buf[n], 0);

        let n = format_character_string(0, &mut buf);
        assert_eq!(&buf[..n], b"0");
        assert_eq!(buf[n], 0);

        let n = format_character_string(-1, &mut buf);
        assert_eq!(&buf[..n], b"-1");
        assert_eq!(buf[n], 0);

        let n = format_character_string(127, &mut buf);
        assert_eq!(&buf[..n], b"127");
        assert_eq!(buf[n], 0);
    }

    #[test]
    fn fixed_buf_truncates_and_nul_terminates_at_capacity() {
        let mut buf = [b'X'; 6];
        let mut w = FixedBuf::new(&mut buf);
        assert!(w.push_bytes(b"abc").is_ok());
        assert!(w.push_bytes(b"defg").is_err());
        let len = w.finish();
        assert_eq!(len, 5);
        assert_eq!(&buf[..len], b"abcde");
        assert_eq!(buf[len], 0);
    }

    #[test]
    fn token_metadata_lookup_helpers_match_viml_names() {
        assert_eq!(comparison_kind_name(0), "Equal");
        assert_eq!(comparison_kind_name(4), "Identical");
        assert_eq!(comparison_case_strategy(b'#' as i32), "MatchCase");
        assert_eq!(comparison_case_strategy(b'?' as i32), "IgnoreCase");
        assert_eq!(comparison_case_strategy(0), "UseOption");
        assert_eq!(mul_op_name(0), "Mul");
        assert_eq!(mul_op_name(2), "Mod");
        assert_eq!(assign_op_name(0), "Plain");
        assert_eq!(assign_op_name(3), "Concat");
        assert_eq!(option_scope_name(b'g' as i32), "Global");
        assert_eq!(option_scope_name(b'l' as i32), "Local");
        assert_eq!(option_scope_name(0), "Unspecified");
    }
}
