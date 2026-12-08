//! Diagnostic strings preserve Native formatting and static-buffer lifetime.
use core::fmt::{self, Write};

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
