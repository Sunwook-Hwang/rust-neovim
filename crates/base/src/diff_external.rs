//! The diff command and what it prints: the command line, and the hunk headers of its output.

/// The lines that differ at one place: the first line and the number of lines on each side.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hunk {
    pub old_line: i32,
    pub old_count: i32,
    pub new_line: i32,
    pub new_count: i32,
}

// Pure Safe slice cursor over a diff header line.
struct Header<'a>(&'a [u8]);

impl<'a> Header<'a> {
    fn new(line: &'a [u8]) -> Self {
        let len = line.iter().position(|&b| b == 0).unwrap_or(line.len());
        Self(&line[..len])
    }

    fn peek(&self) -> Option<u8> {
        self.0.first().copied()
    }

    fn take(&mut self, byte: u8) -> bool {
        if self.peek() != Some(byte) {
            return false;
        }
        self.0 = &self.0[1..];
        true
    }

    /// Parses a base-10 integer matching `getdigits_int(pp, true, 0)`:
    /// consumes optional leading `-` and all following ASCII digits, returning `0` on overflow.
    fn number(&mut self) -> i32 {
        let negative = self.take(b'-');
        let mut acc: u64 = 0;
        let mut overflow = false;
        let mut any = false;
        let limit = if negative {
            (i32::MAX as u64) + 1
        } else {
            i32::MAX as u64
        };
        while let Some(b) = self.peek() {
            if !b.is_ascii_digit() {
                break;
            }
            self.0 = &self.0[1..];
            any = true;
            let digit = u64::from(b - b'0');
            match acc.checked_mul(10).and_then(|v| v.checked_add(digit)) {
                Some(next) if next <= limit => acc = next,
                _ => overflow = true,
            }
        }
        if !any || overflow {
            return 0;
        }
        if negative {
            if acc == (i32::MAX as u64) + 1 {
                i32::MIN
            } else {
                -(acc as i32)
            }
        } else {
            acc as i32
        }
    }

    fn suffix(&mut self, default: i32) -> i32 {
        if self.take(b',') {
            self.number()
        } else {
            default
        }
    }
}

pub fn parse_diff_ed(line: &[u8]) -> Option<Hunk> {
    let mut p = Header::new(line);
    let old_line = p.number();
    let old_end = p.suffix(old_line);
    let op = p.peek()?;
    if !matches!(op, b'a' | b'c' | b'd') {
        return None;
    }
    p.take(op);
    let new_line = p.number();
    let new_end = p.suffix(new_line);
    if old_end < old_line || new_end < new_line {
        return None;
    }
    Some(Hunk {
        old_line: old_line.wrapping_add(i32::from(op == b'a')),
        old_count: if op == b'a' {
            0
        } else {
            old_end.wrapping_sub(old_line).wrapping_add(1)
        },
        new_line: new_line.wrapping_add(i32::from(op == b'd')),
        new_count: if op == b'd' {
            0
        } else {
            new_end.wrapping_sub(new_line).wrapping_add(1)
        },
    })
}

pub fn parse_diff_unified(line: &[u8]) -> Option<Hunk> {
    let mut p = Header::new(line);
    if !b"@@ -".iter().all(|&b| p.take(b)) {
        return None;
    }
    let old_line = p.number();
    let old_count = p.suffix(1);
    if !p.take(b' ') || !p.take(b'+') {
        return None;
    }
    let new_line = p.number();
    let new_count = p.suffix(1);
    let new_line = new_line.wrapping_add(i32::from(new_count == 0));
    Some(Hunk {
        old_line: old_line.wrapping_add(i32::from(old_count == 0)),
        old_count,
        new_line: if new_line == 0 { 1 } else { new_line },
        new_count,
    })
}

pub fn normalize_write_end(start: i32, end: i32) -> (i32, bool) {
    if end < start {
        (start, true)
    } else {
        (end, false)
    }
}

pub fn build_diff_command_buf(
    orig: &[u8],
    new: &[u8],
    out_len: usize,
    redir_len: usize,
    flags: i32,
    ascii_diff: bool,
) -> Vec<u8> {
    let capacity = orig.len() + new.len() + out_len + redir_len + 27;
    let mut cmd = Vec::with_capacity(capacity);
    cmd.extend_from_slice(b"diff ");
    if ascii_diff {
        cmd.extend_from_slice(b"-a ");
    }
    for (mask, arg) in [
        (8, b"-b "),
        (16, b"-w "),
        (32, b"-Z "),
        (2, b"-B "),
        (4, b"-i "),
    ] {
        if flags & mask != 0 {
            cmd.extend_from_slice(arg);
        }
    }
    cmd.extend_from_slice(orig);
    cmd.push(b' ');
    cmd.extend_from_slice(new);
    cmd.resize(capacity, 0);
    cmd
}

pub fn is_external_diff_header(line: &[u8]) -> bool {
    line.starts_with(b"1c1") || line.starts_with(b"@@ -1 +1 @@")
}

#[cfg(test)]
mod hunk_tests {
    use super::*;

    #[test]
    fn parse_diff_ed_handles_add_change_delete_and_ranges() {
        assert_eq!(
            parse_diff_ed(b"5a6,8\n\0"),
            Some(Hunk {
                old_line: 6,
                old_count: 0,
                new_line: 6,
                new_count: 3,
            })
        );
        assert_eq!(
            parse_diff_ed(b"2,4c3,6\0"),
            Some(Hunk {
                old_line: 2,
                old_count: 3,
                new_line: 3,
                new_count: 4,
            })
        );
        assert_eq!(
            parse_diff_ed(b"10,12d9\0"),
            Some(Hunk {
                old_line: 10,
                old_count: 3,
                new_line: 10,
                new_count: 0,
            })
        );
    }

    #[test]
    fn parse_diff_ed_rejects_invalid_op_and_reversed_ranges() {
        assert_eq!(parse_diff_ed(b"5x6\0"), None);
        assert_eq!(parse_diff_ed(b"8,5c1,2\0"), None);
        assert_eq!(parse_diff_ed(b"1,2c9,4\0"), None);
        assert_eq!(parse_diff_ed(b""), None);
    }

    #[test]
    fn parse_diff_unified_handles_standard_and_omitted_counts() {
        assert_eq!(
            parse_diff_unified(b"@@ -10,3 +12,5 @@ fn foo()\0"),
            Some(Hunk {
                old_line: 10,
                old_count: 3,
                new_line: 12,
                new_count: 5,
            })
        );
        assert_eq!(
            parse_diff_unified(b"@@ -4 +7 @@\0"),
            Some(Hunk {
                old_line: 4,
                old_count: 1,
                new_line: 7,
                new_count: 1,
            })
        );
    }

    #[test]
    fn parse_diff_unified_adjusts_zero_count_and_zero_new_line() {
        assert_eq!(
            parse_diff_unified(b"@@ -0,0 +1,2 @@\0"),
            Some(Hunk {
                old_line: 1,
                old_count: 0,
                new_line: 1,
                new_count: 2,
            })
        );
        assert_eq!(
            parse_diff_unified(b"@@ -3,2 +0,0 @@\0"),
            Some(Hunk {
                old_line: 3,
                old_count: 2,
                new_line: 1,
                new_count: 0,
            })
        );
    }

    #[test]
    fn parse_diff_unified_rejects_malformed_headers() {
        assert_eq!(parse_diff_unified(b"--- a/file"), None);
        assert_eq!(parse_diff_unified(b"@@ -1,2 -3,4 @@"), None);
        assert_eq!(parse_diff_unified(b"@@ +1,2 +3,4 @@"), None);
    }

    #[test]
    fn header_number_overflow_falls_back_to_zero_and_consumes_digits() {
        let mut h = Header::new(b"999999999999999999,5");
        assert_eq!(h.number(), 0);
        assert_eq!(h.suffix(1), 5);
    }
}

#[cfg(test)]
mod command_tests {
    use super::*;

    #[test]
    fn normalize_write_end_marks_empty_when_end_before_start() {
        assert_eq!(normalize_write_end(5, 10), (10, false));
        assert_eq!(normalize_write_end(5, 5), (5, false));
        assert_eq!(normalize_write_end(5, 4), (5, true));
        assert_eq!(normalize_write_end(1, 0), (1, true));
    }

    #[test]
    fn build_diff_command_buf_formats_plain_and_ascii_flags() {
        let buf = build_diff_command_buf(b"/tmp/a", b"/tmp/b", 6, 4, 0, false);
        assert_eq!(buf.len(), 6 + 6 + 6 + 4 + 27);
        assert!(buf.starts_with(b"diff /tmp/a /tmp/b\0"));

        let buf_ascii = build_diff_command_buf(b"a", b"b", 3, 2, 8 | 4 | 2, true);
        assert!(buf_ascii.starts_with(b"diff -a -b -B -i a b\0"));
    }

    #[test]
    fn build_diff_command_buf_preserves_flag_order() {
        let all_flags = 2 | 4 | 8 | 16 | 32;
        let buf = build_diff_command_buf(b"orig", b"new", 3, 3, all_flags, false);
        assert!(buf.starts_with(b"diff -b -w -Z -B -i orig new\0"));
    }

    #[test]
    fn is_external_diff_header_accepts_ed_and_unified_headers() {
        assert!(is_external_diff_header(b"1c1\n"));
        assert!(is_external_diff_header(b"@@ -1 +1 @@\n"));
        assert!(!is_external_diff_header(b"--- a/file\n"));
        assert!(!is_external_diff_header(b"2c2\n"));
        assert!(!is_external_diff_header(b""));
    }

    #[test]
    fn build_diff_command_buf_zero_pads_tail_for_redirect() {
        let buf = build_diff_command_buf(b"x", b"y", 5, 3, 0, false);
        let prefix = b"diff x y";
        assert_eq!(&buf[..prefix.len()], prefix);
        assert!(buf[prefix.len()..].iter().all(|&b| b == 0));
    }
}
