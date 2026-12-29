//! Replacement parsing, nested evaluation state, and capture copying.
use super::*;
use core::ffi::CStr;
use reovim_base::heap_text::HeapSlice;
/// Case transformation requested by `\u` / `\l` / `\U` / `\L` in regex replacement strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseTransform {
    None,
    Upper,
    Lower,
}

/// Pure Safe Rust state transition for one-shot (`once`) vs sticky (`all`) case transforms.
pub fn next_case_transform(once: &mut i32, all: i32) -> CaseTransform {
    let mode = if *once != 0 {
        let mode = *once;
        *once = 0;
        mode
    } else {
        all
    };
    match mode {
        1 => CaseTransform::Upper,
        2 => CaseTransform::Lower,
        _ => CaseTransform::None,
    }
}

/// Pure Safe Rust normalization of evaluated `\=` replacement bytes: converts `\n` to `\r`
/// when `preserve_linebreak` is false and reports whether any escaped backslash pair was seen.
pub fn normalize_eval_sub_bytes(bytes: &mut [u8], preserve_linebreak: bool) -> bool {
    let mut i = 0usize;
    let mut slash = false;
    while i < bytes.len() {
        if bytes[i] == b'\n' && !preserve_linebreak {
            bytes[i] = b'\r';
            i += 1;
        } else if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 1;
            if bytes[i] == b'\n' && !preserve_linebreak {
                bytes[i] = b'\r';
            }
            slash = true;
            i += 1;
        } else {
            i += 1;
        }
    }
    slash
}

fn transformed(c: i32, once: &mut i32, all: i32) -> i32 {
    match next_case_transform(once, all) {
        CaseTransform::Upper => super::case_upper(c),
        CaseTransform::Lower => super::case_lower(c),
        CaseTransform::None => c,
    }
}
/// How a replacement is read and written.
#[derive(Clone, Copy)]
pub struct SubOptions {
    /// `&` stands for the match and `\&` for itself, rather than the other way round.
    pub magic: bool,
    /// A backslash or CR that is not meant to be special gets a backslash, for the caller to remove.
    pub escape: bool,
}

/// The match the engine state points at, whose groups a replacement quotes.
enum Quoted<'m> {
    Text(TextMatch<'m>),
    /// In the current buffer of `count` lines, searched from line `first`.
    Lines {
        found: &'m MultiMatch,
        first: i32,
        count: i32,
    },
}

/// A match and the text it is in.
pub struct TextMatch<'m> {
    found: &'m Match,
    text: &'m CStr,
}

impl TextMatch<'_> {
    /// Capture group `n`, `None` when it did not take part in the match.
    pub fn group(&self, n: usize) -> Option<&[u8]> {
        self.found.group(n, self.text.to_bytes())
    }
}

/// A group reaches past the end of its text.
struct Damaged;

/// Writes replacement text, changing case as `\u`, `\L` and the like ask.
struct Writer<'o> {
    out: &'o mut Vec<u8>,
    once: i32,
    all: i32,
    escape: bool,
}

impl Writer<'_> {
    fn keeps_case(&self) -> bool {
        self.once == 0 && self.all == 0
    }

    fn character(&mut self, c: i32) {
        let c = transformed(c, &mut self.once, self.all);
        let mut bytes = [0; 6];
        let len = unicode::char2bytes_slice(c, &mut bytes);
        self.out.extend_from_slice(&bytes[..len]);
    }

    /// Writes the first `len` bytes of `text`, a group and the rest of its line.
    fn group(&mut self, text: &[u8], len: usize) -> Result<(), Damaged> {
        let mut at = 0;
        while at != len {
            let rest = match text.get(at..) {
                Some(rest) if !rest.is_empty() => rest,
                _ => return Err(Damaged),
            };
            if self.keeps_case() {
                let plain = rest[..rest.len().min(len.saturating_sub(at))]
                    .iter()
                    .position(|&c| c >= 128 || (self.escape && matches!(c, b'\r' | b'\\')))
                    .unwrap_or(rest.len().min(len.saturating_sub(at)));
                if plain != 0 {
                    self.out.extend_from_slice(&rest[..plain]);
                    at += plain;
                    continue;
                }
            }
            if self.escape && matches!(rest[0], b'\r' | b'\\') {
                self.out.extend_from_slice(&[b'\\', rest[0]]);
                at += 1;
            } else {
                let (width, c) = utf8::decode_with_length_slice(rest);
                self.character(c);
                at += width;
            }
        }
        Ok(())
    }
}

impl Quoted<'_> {
    /// Appends group `n`. The lines of a match in a buffer are joined with CR.
    fn append(&self, n: usize, writer: &mut Writer<'_>) -> Result<(), Damaged> {
        match self {
            Self::Text(TextMatch { found, text }) => {
                let Some((from, end)) = found.range(n) else {
                    return Ok(());
                };
                // A group that ends before it starts runs into the end of the text, as in nvim.
                let len = group_len(from, end, || usize::MAX);
                // So does one that ends inside a character: `k` matches the first byte of U+212A with
                // 'ignorecase' and regexpengine=1. The rest of the text is measured only then.
                let rest = text.to_bytes().get(from..).unwrap_or_default();
                let text = match rest.get(len) {
                    Some(byte) if byte & 0xc0 != 0x80 => &rest[..len],
                    _ => rest,
                };
                writer.group(text, len)
            }
            Self::Lines {
                found: m,
                first,
                count,
            } => {
                let (start, end) = (m.start[n], m.end[n]);
                if start.line < 0 || end.line < 0 {
                    return Ok(());
                }
                let mut from = start.col as usize;
                for number in start.line.. {
                    let last = number == end.line;
                    let mut append = |text: &[u8]| {
                        let text = text.get(from..).unwrap_or_default();
                        let len = if last {
                            group_len(from, end.col as usize, || usize::MAX)
                        } else {
                            text.len()
                        };
                        writer.group(text, len)
                    };
                    match reovim_base::live_state::current_buffer() {
                        Some(buffer) if (1..=*count).contains(&(first + number)) => {
                            let mut done = Ok(());
                            super::with_buffer_line(buffer, first + number, |text| {
                                done = append(text);
                            });
                            done?;
                        }
                        _ => append(b"")?,
                    }
                    if last {
                        break;
                    }
                    writer.out.push(b'\r');
                    from = 0;
                }
                Ok(())
            }
        }
    }
}

/// Appends the text that `template` stands for in a match.
fn append_template(
    template: &[u8],
    options: SubOptions,
    quoted: &Quoted<'_>,
    out: &mut Vec<u8>,
) -> Result<(), Damaged> {
    let mut writer = Writer {
        out,
        once: 0,
        all: 0,
        escape: options.escape,
    };
    let arabic = arabic_enabled();
    let special = |c: u8| c >= 128 || c == b'\\' || (c == b'&' && options.magic);
    let mut src = 0;
    while let Some(&first) = template.get(src) {
        if writer.keeps_case() && !special(first) {
            let rest = &template[src..];
            let mut len = rest.iter().position(|&c| special(c)).unwrap_or(rest.len());
            // The last ASCII character may start a cluster.
            if rest.get(len).is_some_and(|&c| c >= 128) {
                len -= 1;
            }
            if len != 0 {
                writer.out.extend_from_slice(&rest[..len]);
                src += len;
                continue;
            }
        }
        src += 1;
        let next = template.get(src).copied();
        let mut group = (first == b'&' && options.magic).then_some(0);
        if let (b'\\', Some(letter)) = (first, next) {
            match letter {
                b'&' if !options.magic => group = Some(0),
                b'0'..=b'9' => group = Some(usize::from(letter - b'0')),
                b'u' => writer.once = 1,
                b'U' => writer.all = 1,
                b'l' => writer.once = 2,
                b'L' => writer.all = 2,
                b'e' | b'E' => (writer.once, writer.all) = (0, 0),
                _ => {}
            }
            if group.is_some() {
                src += 1;
            } else if b"uUlLeE".contains(&letter) {
                src += 1;
                continue;
            }
        }
        if let Some(n) = group {
            quoted.append(n, &mut writer)?;
            continue;
        }
        // A special key is three bytes that no case change may touch.
        if first == 0x80
            && let Some(key) = template.get(src..src + 2)
        {
            writer.out.push(first);
            writer.out.extend_from_slice(key);
            src += 2;
            continue;
        }
        let c = match (first, next) {
            (b'\\', Some(letter)) => {
                src += 1;
                match letter {
                    b'r' => 13,
                    b'n' => 10,
                    b't' => 9,
                    b'b' => 8,
                    _ => {
                        if options.escape {
                            writer.out.push(b'\\');
                        }
                        i32::from(letter)
                    }
                }
            }
            _ => utf8::decode_with_length_slice(&template[src - 1..]).1,
        };
        writer.character(c);
        // The composing characters that follow keep their form.
        let rest = &template[src - 1..];
        let total = cluster_slice(rest, arabic);
        if let Some(composing) = rest.get(utf8::decode_with_length_slice(rest).0..total) {
            writer.out.extend_from_slice(composing);
        }
        src += total - 1;
    }
    Ok(())
}

/// Owned evaluated replacement text, edited in place without copying when coming from `\=`.
enum EvaluatedText {
    Heap(HeapSlice<u8, 1>),
    Owned(Vec<u8>),
}

impl EvaluatedText {
    #[inline]
    fn as_bytes_mut(&mut self) -> &mut [u8] {
        match self {
            Self::Heap(text) => text.as_mut_slice(),
            Self::Owned(bytes) => bytes.as_mut_slice(),
        }
    }
}

/// Appends what `evaluate` returns: owned bytes, or `None` for nothing.
/// `submatch()` reads the match of `submatch` meanwhile.
fn append_evaluated(
    submatch: super::SubMatch,
    evaluate: impl FnOnce() -> Option<EvaluatedText>,
    escape: bool,
    out: &mut Vec<u8>,
) {
    let linebreak = submatch.preserve_linebreak();
    let _submatch_guard = super::SubMatchGuard::enter(submatch);
    let Some(mut text) = ({
        let _nesting_guard = super::SubNestingGuard::enter();
        evaluate()
    }) else {
        return;
    };
    let bytes = text.as_bytes_mut();
    if normalize_eval_sub_bytes(bytes, linebreak) && escape {
        out.extend(super::escape_backslash_bytes(bytes, arabic_enabled()));
    } else {
        out.extend_from_slice(bytes);
    }
}

/// Whether a replacement can be made now. Reports why not.
fn may_substitute() -> bool {
    if super::sub_nesting_get() == 4 {
        super::semsg_str("E1290: substitute nesting too deep");
        return false;
    }
    true
}

/// The match a replacement is for.
pub enum Matched<'m> {
    /// In this string.
    Text(&'m mut Match, &'m CStr),
    /// In the current buffer of `count` lines, searched from line `first`.
    Lines {
        found: &'m mut MultiMatch,
        first: i32,
        count: i32,
    },
}

/// What goes in place of a match.
pub enum Replacement<'a> {
    /// A template, or an expression after `\=`.
    Source(&'a CStr),
    /// A callback evaluator for `substitute()`, invoked while the match's `SubMatch` is active.
    Callback(&'a mut dyn FnMut() -> Option<Vec<u8>>),
}

impl Replacement<'_> {
    /// Reborrows this replacement so it can be applied to successive matches in a loop.
    #[inline]
    pub(crate) fn reborrow(&mut self) -> Replacement<'_> {
        match self {
            Self::Source(source) => Replacement::Source(source),
            Self::Callback(callback) => Replacement::Callback(*callback),
        }
    }
}

/// Appends the replacement for `matched`, which holds its last match, to `out`. `false` after an
/// error, and for a match that was not in this text.
pub fn append_replacement(
    matched: Matched<'_>,
    replacement: Replacement<'_>,
    options: SubOptions,
    out: &mut Vec<u8>,
) -> bool {
    // An expression can compile patterns in another buffer, or make a replacement itself.
    let _submatch_buffer = super::SubmatchBufferGuard::enter();
    super::submatch_in_current_buffer();
    let _replacing = super::Replacing::enter(match &matched {
        Matched::Text(..) => None,
        Matched::Lines { first, .. } => Some(*first),
    });
    let quoted = match matched {
        Matched::Text(found, text) => {
            let length = text.count_bytes();
            let inside = |n| {
                found
                    .range(n)
                    .is_none_or(|(from, to)| from <= length && to <= length)
            };
            if !(0..10).all(inside) {
                return false;
            }
            Quoted::Text(TextMatch { found, text })
        }
        Matched::Lines {
            found,
            first,
            count,
        } => Quoted::Lines {
            found,
            first,
            count,
        },
    };
    if !may_substitute() {
        return false;
    }
    let build_submatch = || match &quoted {
        Quoted::Text(TextMatch { found, text }) => super::SubMatch::from_text(found, text),
        Quoted::Lines {
            found,
            first,
            count,
        } => super::SubMatch::from_lines(found, *first, count - first),
    };
    match replacement {
        Replacement::Source(source) if source.to_bytes().starts_with(b"\\=") => {
            let expr = CStr::from_bytes_with_nul(&source.to_bytes_with_nul()[2..])
                .expect("expression after `\\=` ends with NUL");
            append_evaluated(
                build_submatch(),
                || {
                    crate::upcalls::reovim_upcall_l4e_e_eval_to_string(expr, true, false)
                        .map(|text| EvaluatedText::Heap(text.into()))
                },
                options.escape,
                out,
            );
        }
        Replacement::Source(source) => {
            if append_template(source.to_bytes(), options, &quoted, out).is_err() {
                super::siemsg_str("E43: Damaged match string");
            }
        }
        Replacement::Callback(callback) => {
            let is_text = matches!(&quoted, Quoted::Text(_));
            append_evaluated(
                build_submatch(),
                || {
                    if is_text {
                        callback().map(EvaluatedText::Owned)
                    } else {
                        None
                    }
                },
                options.escape,
                out,
            );
        }
    }
    true
}

#[cfg(test)]
mod substitute_safe_tests {
    use super::*;

    #[test]
    fn case_transform_and_eval_sub_normalization() {
        let mut once = 1;
        assert_eq!(next_case_transform(&mut once, 2), CaseTransform::Upper);
        assert_eq!(once, 0);
        assert_eq!(next_case_transform(&mut once, 2), CaseTransform::Lower);
        assert_eq!(next_case_transform(&mut once, 0), CaseTransform::None);

        let mut buf = b"a\nb\\\nc\\d".to_vec();
        assert!(normalize_eval_sub_bytes(&mut buf, false));
        assert_eq!(&buf, b"a\rb\\\rc\\d");

        let mut plain = b"a\nb".to_vec();
        assert!(!normalize_eval_sub_bytes(&mut plain, true));
        assert_eq!(&plain, b"a\nb");
    }
}
