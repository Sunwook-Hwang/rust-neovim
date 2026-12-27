//! Comment leaders borrow parsed option parts and preserve middle/end/nesting precedence.
use super::*;

#[inline]
fn white(c: u8) -> bool {
    c == b' ' || c == b'\t'
}

/// Copies one comma-separated option part from `input[offset..]` into `out`,
/// matching Neovim's `copy_option_part(..., ",")` + `skip_to_option_part` semantics
/// (leading `'.'`, `\,` escape, max 49 bytes + NUL, advancing past `,` and spaces).
/// Returns `(written_len, next_offset)`.
pub(super) fn copy_comment_part(input: &[u8], offset: usize, out: &mut [u8; 50]) -> (usize, usize) {
    let slice = &input[offset.min(input.len())..];
    let max = out.len() - 1;
    let mut len = 0usize;
    let mut pos = 0usize;
    if slice.first() == Some(&b'.') {
        if len < max {
            out[len] = b'.';
            len += 1;
        }
        pos += 1;
    }
    while pos < slice.len() && slice[pos] != b',' {
        if slice[pos] == b'\\' && pos + 1 < slice.len() && slice[pos + 1] == b',' {
            pos += 1;
        }
        if len < max {
            out[len] = slice[pos];
            len += 1;
        }
        pos += 1;
    }
    out[len] = 0;
    if slice.get(pos) == Some(&b',') {
        pos += 1;
    }
    while slice.get(pos) == Some(&b' ') {
        pos += 1;
    }
    (len, offset.min(input.len()) + pos)
}

#[inline]
fn split_option_part(part: &[u8]) -> Option<(&[u8], &[u8])> {
    let colon = part.iter().position(|&c| c == b':')?;
    Some((&part[..colon], &part[colon + 1..]))
}

#[inline]
fn trim_leading_white(bytes: &[u8]) -> &[u8] {
    let skip = bytes.iter().position(|&c| !white(c)).unwrap_or(bytes.len());
    &bytes[skip..]
}

/// Pure Safe Rust comment-leader length scanner operating on byte slices.
/// Returns `(leader_len, flag_offset_in_comments)`.
pub fn leader_length_bytes(
    line: &[u8],
    comments: &[u8],
    backward: bool,
    space: bool,
) -> (i32, Option<usize>) {
    let mut got = false;
    let mut buffer = [0u8; 50];
    let mut opt_end = 0usize;
    let mut middle = 0usize;
    let mut saved = 0usize;
    let mut flag_offset: Option<usize> = None;
    let mut result = 0i32;
    let mut i = line.iter().position(|&c| !white(c)).unwrap_or(line.len());

    while i < line.len() {
        let mut found = false;
        let mut list_off = 0usize;
        while list_off < comments.len() {
            if !got {
                flag_offset = Some(list_off);
            }
            let previous = list_off;
            let (part_len, next_off) = copy_comment_part(comments, list_off, &mut buffer);
            list_off = next_off;
            let Some((option, mut string)) = split_option_part(&buffer[..part_len]) else {
                opt_end = part_len;
                continue;
            };
            opt_end = option.len();
            if middle != 0 && !option.contains(&b'm') && !option.contains(&b'e') {
                break;
            }
            if got && !option.contains(&b'n') {
                continue;
            }
            if backward && option.contains(&b'O') {
                continue;
            }
            if string.first().copied().is_some_and(white) {
                if i == 0 || !white(line[i - 1]) {
                    continue;
                }
                string = trim_leading_white(string);
            }
            if !line[i..].starts_with(string) {
                continue;
            }
            let j = string.len();
            if option.contains(&b'b') && line.get(i + j).copied().is_some_and(|c| !white(c)) {
                continue;
            }
            if option.contains(&b'm') {
                if middle == 0 {
                    middle = j;
                    saved = previous;
                }
                continue;
            }
            if middle != 0 && j > middle {
                middle = 0;
            }
            if middle == 0 {
                i += j;
            }
            found = true;
            break;
        }
        if middle != 0 {
            if !got {
                flag_offset = Some(saved);
            }
            i += middle;
            found = true;
        }
        if !found {
            break;
        }
        result = i as i32;
        while i < line.len() && white(line[i]) {
            i += 1;
        }
        if space {
            result = i as i32;
        }
        got = true;
        if !buffer[..opt_end].contains(&b'n') {
            break;
        }
    }
    (result, flag_offset)
}

/// Pure Safe Rust scanner for the last comment leader offset in `line`.
/// Returns `(last_leader_offset_or_neg1, flag_offset_in_comments)`.
fn last_leader_bytes(line: &[u8], comments: &[u8]) -> (i32, Option<usize>) {
    let mut result = -1i32;
    let mut lower = 0i32;
    let mut buffer = [0u8; 50];
    let mut flag_offset: Option<usize> = None;
    let mut i = line.len() as i32;

    loop {
        i -= 1;
        if i < lower {
            break;
        }
        let ui = i as usize;
        let mut found = false;
        let mut opt_end = 0usize;
        let mut leader_range = 0..0;
        let mut matched_flags = 0usize;
        let mut list_off = 0usize;

        while list_off < comments.len() {
            let previous = list_off;
            let (part_len, next_off) = copy_comment_part(comments, list_off, &mut buffer);
            list_off = next_off;
            let Some((option, mut string)) = split_option_part(&buffer[..part_len]) else {
                continue;
            };
            let raw_leader_start = option.len() + 1;
            let raw_leader_end = part_len;
            if string.first().copied().is_some_and(white) {
                if ui == 0 || !white(line[ui - 1]) {
                    continue;
                }
                string = trim_leading_white(string);
            }
            if !line[ui..].starts_with(string) {
                continue;
            }
            let j = string.len();
            if option.contains(&b'b') && line.get(ui + j).copied().is_some_and(|c| !white(c)) {
                continue;
            }
            if option.contains(&b'm') && !line[..ui].iter().all(|&c| white(c)) {
                continue;
            }
            found = true;
            opt_end = option.len();
            leader_range = raw_leader_start..raw_leader_end;
            flag_offset = Some(previous);
            matched_flags = previous;
            break;
        }

        if found {
            result = i;
            if buffer[..opt_end].contains(&b'n') {
                continue;
            }
            lower = i;
            let first = trim_leading_white(&buffer[leader_range]);
            let len1 = first.len() as i32;
            let mut other = [0u8; 50];
            let mut list_off = 0usize;
            while list_off < comments.len() {
                let previous = list_off;
                let (part_len, next_off) = copy_comment_part(comments, list_off, &mut other);
                list_off = next_off;
                if previous == matched_flags {
                    continue;
                }
                let Some((_, raw_string)) = split_option_part(&other[..part_len]) else {
                    continue;
                };
                let bytes = trim_leading_white(raw_string);
                let len2 = bytes.len() as i32;
                if len2 == 0 {
                    continue;
                }
                let mut offset = len2.min(i);
                while offset > 0 && offset + len1 > len2 {
                    offset -= 1;
                    let n = (len2 - offset) as usize;
                    if first.get(..n) == Some(&bytes[offset as usize..]) {
                        lower = lower.min(i - offset);
                    }
                }
            }
        }
    }
    (result, flag_offset)
}

/// The comment leader that a line has under the current buffer's 'comments'.
pub struct CommentLeader {
    /// Bytes up to the end of the leader; 0 without one. Of the last leader in a line: its place,
    /// or -1.
    pub offset: i32,
    /// What 'comments' says from the flags of the matching part on.
    pub flags: Option<Vec<u8>>,
}
impl CommentLeader {
    fn new((offset, flags): (i32, Option<usize>), comments: &[u8]) -> Self {
        let flags = flags.map(|at| comments[at..].to_vec());
        Self { offset, flags }
    }
    /// The leader at the start of `line`: C `get_leader_len()`.
    pub fn of(line: &[u8], backward: bool, space: bool) -> Self {
        let comments = super::curbuf().read_cstr_bytes(buf::COMMENTS);
        Self::new(
            leader_length_bytes(line, &comments, backward, space),
            &comments,
        )
    }
    /// The last leader in `line`: C `get_last_leader_offset()`.
    pub fn last_of(line: &[u8]) -> Self {
        let comments = super::curbuf().read_cstr_bytes(buf::COMMENTS);
        Self::new(last_leader_bytes(line, &comments), &comments)
    }
}
/// Bytes of the comment leader at the start of `line`, with the space after it when `space`.
pub fn current_leader_length(line: &[u8], backward: bool, space: bool) -> i32 {
    let comments = super::curbuf().read_cstr_bytes(buf::COMMENTS);
    leader_length_bytes(line, &comments, backward, space).0
}

/// # Safety
/// Line/options are terminated; flags, when non-NULL, receives a borrowed pointer into the live comments option.
pub unsafe extern "C" fn reovim_change_leader_length(
    line: *mut u8,
    flags: *mut *mut u8,
    backward: bool,
    space: bool,
) -> i32 {
    // SAFETY: Caller guarantees `line` and the current buffer's `comments` option are NUL-terminated.
    unsafe {
        let line_bytes = CStr::from_ptr(line.cast()).to_bytes();
        let comments_ptr = super::curbuf().text_ptr(buf::COMMENTS);
        let comments_bytes = CStr::from_ptr(comments_ptr.cast()).to_bytes();
        let (result, flag_off) = leader_length_bytes(line_bytes, comments_bytes, backward, space);
        if let (Some(off), false) = (flag_off, flags.is_null()) {
            *flags = comments_ptr.add(off);
        }
        result
    }
}

/// # Safety
/// Line/comments option obey Native validation. flags receives only an option-owned pointer, never a local part.
pub unsafe extern "C" fn reovim_change_last_leader(line: *mut u8, flags: *mut *mut u8) -> i32 {
    // SAFETY: Caller guarantees `line` and the current buffer's `comments` option are NUL-terminated.
    unsafe {
        let line_bytes = CStr::from_ptr(line.cast()).to_bytes();
        let comments_ptr = super::curbuf().text_ptr(buf::COMMENTS);
        let comments_bytes = CStr::from_ptr(comments_ptr.cast()).to_bytes();
        let (result, flag_off) = last_leader_bytes(line_bytes, comments_bytes);
        if let (Some(off), false) = (flag_off, flags.is_null()) {
            *flags = comments_ptr.add(off);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_comment_part_handles_escapes_and_commas() {
        let mut buf = [0u8; 50];
        let (len, next) = copy_comment_part(b"s1:/*,mb:*,ex:*/", 0, &mut buf);
        assert_eq!(&buf[..len], b"s1:/*");
        assert_eq!(next, 6);

        let (len2, next2) = copy_comment_part(b"b:a\\,b,://", 0, &mut buf);
        assert_eq!(&buf[..len2], b"b:a,b");
        assert_eq!(next2, 7);
    }

    #[test]
    fn leader_length_handles_nesting_middle_and_blank_flags() {
        let comments = b"s1:/*,mb:*,ex:*/,://,n:>";
        assert_eq!(
            leader_length_bytes(b"  // hello", comments, false, true),
            (5, Some(17))
        );
        assert_eq!(
            leader_length_bytes(b"  // hello", comments, false, false),
            (4, Some(17))
        );
        assert_eq!(
            leader_length_bytes(b"  > > nested", comments, false, true),
            (6, Some(21))
        );
        // `mb:*` requires trailing blank; `*x` does not match, `* x` does.
        assert_eq!(leader_length_bytes(b" *x", comments, false, true).0, 0);
        assert_eq!(
            leader_length_bytes(b" * x", comments, false, true),
            (3, Some(6))
        );
        // `O` flag skips backward leader detection.
        assert_eq!(leader_length_bytes(b"// skip", b"O://", true, true).0, 0);
        assert_eq!(leader_length_bytes(b"// keep", b"O://", false, true).0, 3);
    }

    #[test]
    fn last_leader_finds_rightmost_and_respects_middle_start_of_line() {
        let comments = b"s1:/*,mb:*,ex:*/,://,n:>";
        assert_eq!(last_leader_bytes(b"  // foo", comments), (2, Some(17)));
        assert_eq!(last_leader_bytes(b"a // b // c", comments), (7, Some(17)));
        assert_eq!(last_leader_bytes(b"  * mid", comments), (2, Some(6)));
        // Middle leader only matches when preceded solely by whitespace.
        assert_eq!(last_leader_bytes(b"x * notmid", comments).0, -1);
    }
}
