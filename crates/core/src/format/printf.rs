//! C-style formatting for messages and for Vimscript `printf()`.
//!
//! [`format_into`] walks a format string and asks an [`Arguments`] source for the values it names, so the
//! same engine serves the fixed argument lists of our own messages and the typed values of `printf()`.
use core::ffi::CStr;
use std::borrow::Cow;

/// Largest field width or precision (`MAX_ALLOWED_STRING_WIDTH`).
const MAX_WIDTH: usize = 1_048_576;

/// Where a format string takes its arguments from. Indexes start at zero.
pub trait Arguments {
    /// What an argument above [`MAX_WIDTH`] does when it is used as a width: an error, or a clamp.
    const REJECT_WIDE: bool;
    fn count(&self) -> usize;
    /// Called when the format string names an argument that is not there.
    fn missing(&mut self);
    fn number(&mut self, index: usize) -> i64;
    fn float(&mut self, index: usize) -> f64;
    fn address(&mut self, index: usize) -> usize;
    /// The text of a `%s`, without a NUL, or `None` for a NULL string.
    fn text(&mut self, index: usize) -> Option<Cow<'_, [u8]>>;
}

/// One argument of a message that this program words itself.
#[derive(Clone, Copy, Debug)]
pub enum FormatArg<'a> {
    Str(&'a CStr),
    /// Text that is not terminated; it is printed up to a NUL.
    Bytes(&'a [u8]),
    /// A string that is not set: `%s` prints `[NULL]`, whatever its precision.
    Null,
    Signed(i64),
    Unsigned(u64),
    Float(f64),
}

impl<'a> FormatArg<'a> {
    /// The argument for text that arrives as a C pointer.
    ///
    /// # Safety
    /// `text` is null or points to a NUL-terminated string that stays unchanged for `'a`.
    pub unsafe fn from_ptr(text: *const u8) -> Self {
        // SAFETY: not null, so the caller guarantees a NUL-terminated string.
        (!text.is_null())
            .then(|| unsafe { CStr::from_ptr(text.cast()) })
            .into()
    }
}

impl<'a> From<Option<&'a CStr>> for FormatArg<'a> {
    fn from(text: Option<&'a CStr>) -> Self {
        text.map_or(Self::Null, Self::Str)
    }
}

/// The arguments of one message; surplus ones are ignored, as C ignores surplus variadic arguments.
struct MessageArgs<'a>(&'a [FormatArg<'a>]);

impl Arguments for MessageArgs<'_> {
    const REJECT_WIDE: bool = false;
    fn count(&self) -> usize {
        self.0.len()
    }
    fn missing(&mut self) {
        debug_assert!(false, "a message names more arguments than it is given");
    }
    fn number(&mut self, index: usize) -> i64 {
        match self.0[index] {
            FormatArg::Signed(number) => number,
            FormatArg::Unsigned(number) => number.cast_signed(),
            other => {
                debug_assert!(false, "%d in a message is given {other:?}");
                0
            }
        }
    }
    fn float(&mut self, index: usize) -> f64 {
        match self.0[index] {
            FormatArg::Float(number) => number,
            other => {
                debug_assert!(false, "%f in a message is given {other:?}");
                0.0
            }
        }
    }
    fn address(&mut self, index: usize) -> usize {
        self.number(index) as usize
    }
    fn text(&mut self, index: usize) -> Option<Cow<'_, [u8]>> {
        match self.0[index] {
            FormatArg::Str(text) => Some(Cow::Borrowed(text.to_bytes())),
            FormatArg::Bytes(text) => {
                let end = memchr::memchr(0, text).unwrap_or(text.len());
                Some(Cow::Borrowed(&text[..end]))
            }
            FormatArg::Null => None,
            other => {
                debug_assert!(false, "%s in a message is given {other:?}");
                None
            }
        }
    }
}

/// The text of a message that this program words itself, without a NUL.
pub fn format_message(format: &CStr, args: &[FormatArg<'_>]) -> Vec<u8> {
    let format = format.to_bytes();
    let mut out = Vec::with_capacity(format.len() + 64);
    // `REJECT_WIDE` is off, the only source of an error.
    let _ = format_into(&mut out, format, &mut MessageArgs(args));
    out
}

/// A `*` width or precision above [`MAX_WIDTH`]; `at` is where its text starts in the format string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooWide {
    pub at: usize,
}

/// The arguments in the order the format string takes them.
struct Reader<'a, A> {
    args: &'a mut A,
    next: usize,
}

impl<A: Arguments> Reader<'_, A> {
    /// The index of the argument to take now; a missing one is reported and not stepped over.
    fn take(&mut self) -> Option<usize> {
        let index = self.next.checked_sub(1).filter(|i| *i < self.args.count());
        match index {
            Some(_) => self.next += 1,
            None => self.args.missing(),
        }
        index
    }
    fn number(&mut self) -> i64 {
        self.take().map_or(0, |index| self.args.number(index))
    }
    /// The value of a `*`, whose text starts at `at`.
    fn width(&mut self, at: usize) -> Result<i32, TooWide> {
        let value = self.number() as i32;
        if value > MAX_WIDTH as i32 {
            return if A::REJECT_WIDE {
                Err(TooWide { at })
            } else {
                Ok(MAX_WIDTH as i32)
            };
        }
        Ok(value)
    }
}

/// The decimal number at `*at`, which the caller has seen starts with a digit.
fn decimal(format: &[u8], at: &mut usize) -> usize {
    let mut value = 0usize;
    while let Some(digit) = format.get(*at).filter(|b| b.is_ascii_digit()) {
        value = (value * 10 + usize::from(digit - b'0')).min(MAX_WIDTH);
        *at += 1;
    }
    value
}

/// How many bytes of `text` fit in `limit` screen cells, and how many cells they take.
fn fit_cells(text: &[u8], limit: Option<usize>) -> (usize, usize) {
    let (mut length, mut cells) = (0, 0);
    while length < text.len() {
        let (bytes, width) = super::first_cluster(&text[length..]);
        if limit.is_some_and(|limit| cells + width > limit) {
            break;
        }
        cells += width;
        length += bytes;
    }
    (length, cells)
}

/// `value` as `%f`, `%e` or `%g` (`spec`, or its capital) prints it, without padding.
fn float_text(value: f64, spec: u8, sign: Option<u8>, precision: Option<usize>) -> Vec<u8> {
    let absolute = value.abs();
    let shortest = matches!(spec, b'g' | b'G');
    let fixed = match spec {
        b'f' | b'F' => true,
        b'e' | b'E' => false,
        _ => (0.001..10_000_000.0).contains(&absolute) || absolute == 0.0,
    };
    let capital = spec.is_ascii_uppercase();
    let mut out = Vec::new();
    if value.is_nan() {
        out.extend_from_slice(if capital { b"NAN" } else { b"nan" });
        return out;
    }
    if value.is_sign_negative() {
        out.push(b'-');
    } else if let Some(sign) = sign {
        out.push(sign);
    }
    if value.is_infinite() || (fixed && absolute > 1.0e307) {
        out.extend_from_slice(if capital { b"INF" } else { b"inf" });
        return out;
    }
    let mut maximum = 340;
    if fixed && absolute > 1.0 {
        maximum -= absolute.log10() as usize;
    }
    let digits = precision.map_or(6, |precision| precision.min(maximum));
    let text = if fixed {
        format!("{absolute:.digits$}")
    } else {
        format!("{absolute:.digits$e}")
    };
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, ""));
    out.extend_from_slice(mantissa.as_bytes());
    if shortest && precision.is_none() {
        while let [.., before, b'0'] = out[..]
            && out.len() > 3
            && before != b'.'
        {
            out.pop();
        }
    }
    if !fixed {
        out.push(if capital { b'E' } else { b'e' });
        let (minus, digits) = match exponent.strip_prefix('-') {
            Some(digits) => (true, digits),
            None => (false, exponent),
        };
        match (minus, shortest) {
            (true, _) => out.push(b'-'),
            (false, false) => out.push(b'+'),
            (false, true) => {}
        }
        if digits.len() < 2 && !shortest {
            out.push(b'0');
        }
        out.extend_from_slice(digits.as_bytes());
    }
    out
}

/// `%p`, in the wording of the C library of the platform.
fn address_text(address: usize) -> String {
    if cfg!(windows) {
        format!("{address:0width$X}", width = 2 * size_of::<usize>())
    } else if cfg!(all(target_os = "linux", target_env = "gnu")) && address == 0 {
        String::from("(nil)")
    } else {
        format!("{address:#x}")
    }
}

/// Appends `format` with its conversions replaced to `out`. Returns how many arguments it took when it
/// takes them in order (one past the last one for `%N$`).
///
/// `%N$` positions are taken as they are: `printf()` checks them before this call.
pub fn format_into<A: Arguments>(
    out: &mut Vec<u8>,
    format: &[u8],
    args: &mut A,
) -> Result<usize, TooWide> {
    let mut args = Reader { args, next: 1 };
    // Where the first `%S` stands whose text has more cells than bytes and width together, and how
    // many bytes nvim counts less than it prints.
    let mut flooded: Option<(usize, usize)> = None;
    let byte = |at: usize| format.get(at).copied().unwrap_or(0);
    let mut at = 0;
    while at < format.len() {
        let plain = memchr::memchr(b'%', &format[at..]).unwrap_or(format.len() - at);
        out.extend_from_slice(&format[at..at + plain]);
        at += plain;
        if at == format.len() {
            break;
        }
        at += 1;
        let mut position = None;
        let digits = format[at..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        if digits > 0 && byte(at + digits) == b'$' {
            position = Some(decimal(format, &mut at));
            at += 1;
        }
        let (mut zero, mut left, mut alternate) = (false, false, false);
        let (mut signed, mut blank) = (false, true);
        loop {
            match byte(at) {
                b'0' => zero = true,
                b'-' => left = true,
                b'+' => (signed, blank) = (true, false),
                b' ' => signed = true,
                b'#' => alternate = true,
                b'\'' => {}
                _ => break,
            }
            at += 1;
        }
        let sign = signed.then_some(if blank { b' ' } else { b'+' });
        let mut width = 0;
        if byte(at) == b'*' {
            at += 1;
            let start = at;
            if byte(at).is_ascii_digit() {
                args.next = decimal(format, &mut at);
                at += 1;
            }
            let value = args.width(start)?;
            left |= value < 0;
            width = value.unsigned_abs() as usize;
        } else if byte(at).is_ascii_digit() {
            width = decimal(format, &mut at);
        }
        let mut precision = None;
        if byte(at) == b'.' {
            at += 1;
            precision = Some(0);
            if byte(at).is_ascii_digit() {
                precision = Some(decimal(format, &mut at));
            } else if byte(at) == b'*' {
                let start = at;
                at += 1;
                if byte(at).is_ascii_digit() {
                    args.next = decimal(format, &mut at);
                    at += 1;
                }
                precision = usize::try_from(args.width(start)?).ok();
            }
        }
        let mut modifier = 0;
        if matches!(byte(at), b'h' | b'l' | b'z') {
            modifier = byte(at);
            at += 1;
            if modifier == b'l' && byte(at) == b'l' {
                modifier = b'L';
                at += 1;
            }
        }
        let mut spec = byte(at);
        match spec {
            b'i' => spec = b'd',
            b'D' | b'U' | b'O' => (spec, modifier) = (spec.to_ascii_lowercase(), b'l'),
            _ => {}
        }
        if let Some(position) = position {
            args.next = position;
        }
        let known = at < format.len();
        // `text` is printed with `zeros` zeros after its first `prefix` bytes, padded to `width`.
        let mut zeros = 0;
        let mut prefix = 0;
        let mut missing = 0;
        let mut text: Cow<'_, [u8]>;
        match spec {
            b'%' => text = Cow::Borrowed(b"%"),
            b'c' => text = Cow::Owned(vec![args.number() as u8]),
            b's' | b'S' => {
                let index = args.take();
                let value = index.and_then(|index| args.args.text(index));
                let is_null = value.is_none();
                text = value.unwrap_or(Cow::Borrowed(b"[NULL]"));
                let mut length = match precision {
                    Some(precision) if spec == b's' && !is_null => text.len().min(precision),
                    _ => text.len(),
                };
                if spec == b'S' {
                    let (bytes, cells) = fit_cells(&text[..length], precision);
                    length = bytes;
                    if width != 0 {
                        missing = cells.saturating_sub(width + bytes);
                        width = (width + bytes).saturating_sub(cells);
                    }
                }
                match &mut text {
                    Cow::Borrowed(text) => *text = &text[..length],
                    Cow::Owned(text) => text.truncate(length),
                }
            }
            b'd' | b'u' | b'b' | b'B' | b'o' | b'x' | b'X' | b'p' => {
                let mut number = Vec::new();
                let digits = match spec {
                    b'd' => {
                        let value = args.number();
                        let value = match modifier {
                            b'h' => i64::from(value as i16),
                            b'l' if cfg!(windows) => i64::from(value as i32),
                            b'z' => value as isize as i64,
                            _ => value,
                        };
                        if value < 0 {
                            number.push(b'-');
                        } else {
                            number.extend(sign);
                        }
                        (value != 0 || precision != Some(0))
                            .then(|| value.unsigned_abs().to_string())
                    }
                    b'p' => {
                        let index = args.take();
                        let address = index.map_or(0, |index| args.args.address(index));
                        (address != 0 || precision != Some(0)).then(|| address_text(address))
                    }
                    _ => {
                        let value = args.number().cast_unsigned();
                        let value = match modifier {
                            // Binary numbers have no size.
                            _ if matches!(spec, b'b' | b'B') => value,
                            b'h' => u64::from(value as u16),
                            b'l' if cfg!(windows) => u64::from(value as u32),
                            b'z' => value as usize as u64,
                            _ => value,
                        };
                        if alternate && value != 0 && !matches!(spec, b'u' | b'o') {
                            number.extend([b'0', spec]);
                        }
                        (value != 0 || precision != Some(0)).then(|| match spec {
                            b'b' | b'B' => format!("{value:b}"),
                            b'o' => format!("{value:o}"),
                            b'x' => format!("{value:x}"),
                            b'X' => format!("{value:X}"),
                            _ => value.to_string(),
                        })
                    }
                }
                .unwrap_or_default();
                prefix = number.len() + if digits.starts_with("0x") { 2 } else { 0 };
                number.extend_from_slice(digits.as_bytes());
                let count = number.len() - prefix;
                let mut least = precision.unwrap_or(1);
                if alternate
                    && spec == b'o'
                    && number.get(prefix) != Some(&b'0')
                    && precision.is_none_or(|precision| precision < count + 1)
                {
                    least = count + 1;
                }
                zeros = least.saturating_sub(count);
                zero &= precision.is_none();
                if zero && !left {
                    zeros += width.saturating_sub(number.len() + zeros);
                }
                text = Cow::Owned(number);
            }
            b'f' | b'F' | b'e' | b'E' | b'g' | b'G' => {
                let index = args.take();
                let value = index.map_or(0.0, |index| args.args.float(index));
                let number = float_text(value, spec, sign, precision);
                zero &= number.last().is_some_and(u8::is_ascii_digit);
                if zero && width > number.len() && (number[0] == b'-' || signed) {
                    zeros = width - number.len();
                    prefix = 1;
                }
                text = Cow::Owned(number);
            }
            _ => {
                (zero, left, width) = (false, true, 0);
                text = Cow::Borrowed(&format[at..at + usize::from(known)]);
            }
        }
        at += usize::from(known);
        let padding = width.saturating_sub(text.len() + zeros);
        if !left {
            out.resize(out.len() + padding, if zero { b'0' } else { b' ' });
        }
        out.extend_from_slice(&text[..prefix]);
        out.resize(out.len() + zeros, b'0');
        out.extend_from_slice(&text[prefix..]);
        if left {
            out.resize(out.len() + padding, b' ');
        }
        if missing > 0 {
            let start = if left {
                out.len()
            } else {
                out.len() - text.len()
            };
            let (start, before) = flooded.unwrap_or((start, 0));
            flooded = Some((start, before + missing + text.len()));
        }
    }
    // The width of such a `%S` wraps around in nvim: blanks without end follow, and the length of the
    // whole result, which is too small, cuts them. nvim runs out of memory when it is below zero.
    if let Some((start, uncounted)) = flooded
        && let Some(length) = out.len().checked_sub(uncounted)
    {
        out.truncate(start);
        out.resize(length, b' ');
    }
    Ok(args.next - 1)
}

#[cfg(test)]
mod tests {
    use super::FormatArg::{Bytes, Float, Null, Signed, Str, Unsigned};
    use super::*;

    fn text(format: &CStr, args: &[FormatArg<'_>]) -> String {
        String::from_utf8(format_message(format, args)).unwrap()
    }

    #[test]
    fn strings_take_a_width_and_a_precision() {
        assert_eq!(
            text(c"E484: Can't open file %s", &[Str(c"a b")]),
            "E484: Can't open file a b"
        );
        assert_eq!(
            text(c"[%5s|%-5s|%.2s]", &[Str(c"ab"), Str(c"cd"), Str(c"xyz")]),
            "[   ab|cd   |xy]"
        );
        assert_eq!(text(c"%.*s!", &[Signed(3), Bytes(b"abcdef")]), "abc!");
        assert_eq!(
            text(c"%*s|%-*s|", &[Signed(-4), Str(c"a"), Signed(3), Str(c"b")]),
            "a   |b  |"
        );
        assert_eq!(text(c"%s", &[Bytes(b"ab\0cd")]), "ab");
        // Four cells for a byte that is not UTF-8.
        let bad = Bytes(b"\xff\xff");
        assert_eq!(text(c"abc%1Sdefgh%s", &[bad, Str(c"ij")]), "abc  ");
        assert_eq!(text(c"abcd%-1Se", &[Bytes(b"")]), "abcd e");
        assert_eq!(
            text(c"%.1s and %.*s", &[Null, Signed(2), Null]),
            "[NULL] and [NULL]"
        );
    }

    #[test]
    fn numbers_follow_c() {
        assert_eq!(
            text(
                c"%d %5d %-5d| %05d",
                &[Signed(-7), Signed(42), Signed(42), Signed(-42)]
            ),
            "-7    42 42   | -0042"
        );
        assert_eq!(
            text(
                c"%+d % d %.3d %.0d|",
                &[Signed(3), Signed(3), Signed(7), Signed(0)]
            ),
            "+3  3 007 |"
        );
        assert_eq!(
            text(
                c"%#x %#X %#o %o %#b %b",
                &[
                    Unsigned(255),
                    Unsigned(255),
                    Unsigned(8),
                    Unsigned(8),
                    Unsigned(5),
                    Unsigned(0)
                ]
            ),
            "0xff 0XFF 010 10 0b101 0"
        );
        assert_eq!(
            text(
                c"%#06x|%#.0x|%08.3d",
                &[Unsigned(255), Unsigned(0), Signed(5)]
            ),
            "0x00ff||     005"
        );
        assert_eq!(
            text(
                c"%hd %lld %llu",
                &[Signed(65537), Signed(i64::MIN), Unsigned(u64::MAX)]
            ),
            "1 -9223372036854775808 18446744073709551615"
        );
        assert_eq!(text(c"%c%% %y%", &[Signed(65)]), "A% y");
    }

    #[test]
    fn floats_follow_c() {
        let one = |format: &CStr, value: f64| text(format, &[Float(value)]);
        assert_eq!(one(c"%f", 1.5), "1.500000");
        assert_eq!(one(c"%.2f", 2.675), "2.67");
        assert_eq!(one(c"%e", 12345.678), "1.234568e+04");
        assert_eq!(one(c"%.1E", 1e-100), "1.0E-100");
        assert_eq!(one(c"%g", 1e7), "1.0e7");
        assert_eq!(one(c"%G", 1.5e-5), "1.5E-5");
        assert_eq!(one(c"%g", 0.1), "0.1");
        assert_eq!(one(c"%g", 100.0), "100.0");
        assert_eq!(one(c"%.3g", 0.5), "0.500");
        assert_eq!(one(c"%+08.2f", 3.25), "+0003.25");
        assert_eq!(one(c"%08.2f", -3.25), "-0003.25");
        assert_eq!(one(c"% f", 1.0), " 1.000000");
        assert_eq!(one(c"%+05f", f64::INFINITY), " +inf");
        assert_eq!(one(c"%F", f64::NEG_INFINITY), "-INF");
        assert_eq!(one(c"%5f", f64::NAN), "  nan");
        assert_eq!(one(c"%f", -0.0), "-0.000000");
        assert_eq!(one(c"%f", 1e308), "inf");
    }

    #[test]
    fn positions_name_the_argument() {
        assert_eq!(text(c"%2$s %1$s", &[Str(c"a"), Str(c"b")]), "b a");
        assert_eq!(text(c"%1$*2$d|", &[Signed(5), Signed(4)]), "   5|");
        assert_eq!(text(c"%1$.*2$s|", &[Str(c"abcdef"), Signed(4)]), "abcd|");
    }
}
