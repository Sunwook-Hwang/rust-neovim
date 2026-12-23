//! Open-line composition retains Native cursor/options while owning split/comment decisions.
use super::retired;
use super::*;

/// `b_p_ci`: `'copyindent'`.
const BUF_COPYINDENT: FieldOffset<BufferTag, i32> = FieldOffset::new(10132);

struct Work {
    saved: *mut u8,
    extra: *mut u8,
    extra_len: i32,
    saved_char: u8,
    next: *mut u8,
    leader: *mut u8,
    leader_off: usize,
    allocated: Vec<u8>,
    lead_len: i32,
    new_column: i32,
    new_indent: i32,
    no_si: bool,
    truncate: bool,
    first_char: u8,
}

#[inline]
fn white(c: u8) -> bool {
    c == b' ' || c == b'\t'
}

#[inline]
fn skip_white_offset(bytes: &[u8]) -> usize {
    bytes.iter().position(|&c| !white(c)).unwrap_or(bytes.len())
}

#[inline]
fn trim_trailing_white_len(bytes: &[u8]) -> usize {
    let mut len = bytes.len();
    while len > 0 && white(bytes[len - 1]) {
        len -= 1;
    }
    len
}

#[inline]
fn is_normal_replace(state: i32) -> bool {
    state & MODE_REPLACE_FLAG != 0 && state & MODE_VREPLACE_FLAG == 0
}

/// Scans the end of a line for smartindent forward opening:
/// returns `(last_nonwhite_byte, closing_paren_col_if_any)`.
fn smart_forward_line_tail(line: &[u8]) -> (u8, Option<usize>) {
    if line.is_empty() {
        return (0, None);
    }
    let mut idx = line.len() - 1;
    while idx > 0 && white(line[idx]) {
        idx -= 1;
    }
    let last = line[idx];
    if last == b'{' || last == b';' {
        idx = idx.saturating_sub(1);
        while idx > 0 && white(line[idx]) {
            idx -= 1;
        }
    }
    let paren_col = (line[idx] == b')').then_some(idx);
    (last, paren_col)
}

/// Parses alignment (`b'r'` / `b'l'` / `0`) and signed integer offset from comment-option flags.
fn parse_leader_alignment_and_offset(flags: &[u8]) -> (u8, i32) {
    let mut alignment = 0u8;
    let mut offset = 0i32;
    let mut i = 0usize;
    while i < flags.len() && flags[i] != b':' {
        let b = flags[i];
        if b == b'r' || b == b'l' {
            alignment = b;
            i += 1;
        } else if b.is_ascii_digit() || b == b'-' {
            let neg = b == b'-';
            if neg {
                i += 1;
            }
            let mut val = 0i64;
            while i < flags.len() && flags[i].is_ascii_digit() {
                val = val
                    .saturating_mul(10)
                    .saturating_add(i64::from(flags[i] - b'0'));
                i += 1;
            }
            let signed = if neg { -val } else { val };
            offset = signed.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        } else {
            i += 1;
        }
    }
    (alignment, offset)
}

#[derive(Debug, PartialEq, Eq)]
struct CommentLeaderPlan {
    lead_len: i32,
    replacement: Option<Vec<u8>>,
    comment_end_off: Option<usize>,
    extra_space: bool,
    end_comment_pending: i32,
}

fn analyze_comment_leader(
    comments: &[u8],
    lead_flags_off: usize,
    saved: &[u8],
    mut lead_len: i32,
    forward: bool,
    has_extra: bool,
    cursor_col: i32,
) -> CommentLeaderPlan {
    let mut replacement: Option<Vec<u8>> = None;
    let mut middle = [0u8; 50];
    let mut ending = [0u8; 50];
    let mut comment_end_off: Option<usize> = None;
    let mut extra_space = false;
    let mut blank = false;
    let mut end_comment_pending = 0i32;
    let mut p = lead_flags_off;

    while p < comments.len() && comments[p] != b':' {
        let flag = comments[p];
        if flag == b'b' {
            blank = true;
            p += 1;
            continue;
        }
        if flag == b's' || flag == b'm' {
            if flag == b's' {
                if !forward {
                    lead_len = 0;
                    break;
                }
                let (_, next) = leader::copy_comment_part(comments, p, &mut middle);
                p = next;
                blank = false;
            }
            while p < comments.len() && !(p > 0 && comments[p - 1] == b':') {
                if comments[p] == b'b' {
                    blank = true;
                }
                p += 1;
            }
            let (middle_len, next) = leader::copy_comment_part(comments, p, &mut middle);
            p = next;
            while p < comments.len() && !(p > 0 && comments[p - 1] == b':') {
                if comments[p] == b'x' {
                    end_comment_pending = -1;
                }
                p += 1;
            }
            let (n, _) = leader::copy_comment_part(comments, p, &mut ending);
            if end_comment_pending == -1 && n > 0 {
                end_comment_pending = i32::from(ending[n - 1]);
            }
            if forward {
                let end_pat_len = ending[..n].iter().position(|&c| c == 0).unwrap_or(n);
                let end_pat = &ending[..end_pat_len];
                let search_start = (lead_len as usize).min(saved.len());
                for pos in search_start..saved.len() {
                    if saved[pos..].starts_with(end_pat) {
                        comment_end_off = Some(pos);
                        lead_len = 0;
                        break;
                    }
                }
            }
            if lead_len > 0 {
                if flag == b's' {
                    replacement = Some(middle[..middle_len].to_vec());
                }
                if !white(saved[lead_len as usize - 1])
                    && ((has_extra && cursor_col == lead_len)
                        || (!has_extra && saved.get(lead_len as usize).is_none())
                        || blank)
                {
                    extra_space = true;
                }
            }
            break;
        }
        if flag == b'e' {
            if forward {
                comment_end_off = Some(skip_white_offset(saved));
                lead_len = 0;
                break;
            }
            while p > 0 && comments[p] != b',' {
                p -= 1;
            }
            let mut rep_start = p;
            while rep_start > 0 && comments[rep_start - 1] != b':' {
                rep_start -= 1;
            }
            replacement = Some(comments[rep_start..p].to_vec());
            extra_space = true;
            let mut end = p;
            while end < comments.len() && comments[end] != b':' {
                if comments[end] == b'x' {
                    end_comment_pending = -1;
                }
                end += 1;
            }
            if end_comment_pending == -1 {
                while end < comments.len() && comments[end] != b',' {
                    end += 1;
                }
                if end > 0 {
                    end_comment_pending = i32::from(comments[end - 1]);
                }
            }
            break;
        }
        if flag == b'f' {
            if !forward {
                lead_len = 0;
            } else {
                replacement = Some(Vec::new());
            }
            break;
        }
        p += 1;
    }

    CommentLeaderPlan {
        lead_len,
        replacement,
        comment_end_off,
        extra_space,
        end_comment_pending,
    }
}

fn adjust_leader_indent_and_trim(
    leader: &[u8],
    mut lead_len: usize,
    mut new_indent: i32,
    mut offset: i32,
    mut extra_space: bool,
) -> (usize, i32, bool) {
    if new_indent + offset < 0 {
        offset = -new_indent;
        new_indent = 0;
    } else {
        new_indent += offset;
    }
    let after_white = skip_white_offset(&leader[..lead_len]);
    let has_tab_after_white = leader[after_white..lead_len].contains(&b'\t');
    while offset > 0 && lead_len > 0 && leader[lead_len - 1] == b' ' {
        if has_tab_after_white {
            break;
        }
        lead_len -= 1;
        offset -= 1;
    }
    if lead_len > 0 && white(leader[lead_len - 1]) {
        extra_space = false;
    }
    (lead_len, new_indent, extra_space)
}

fn indentation(buf: LiveBuffer<'_>, text: *mut u8) -> i32 {
    // SAFETY: Caller guarantees `text` is NUL-terminated and `buf` is live.
    unsafe { retired::size_ts(text, buf.read(buf::TABSTOP_VALUE), buf.read(buf::TABSTOPS)) }
}

fn current_indent(buf: LiveBuffer<'_>) -> i32 {
    // SAFETY: Current cursor line is valid in `buf`.
    unsafe { indentation(buf, memline::reovim_ml_get((*cursor()).line)) }
}

fn smart(w: &mut Work, buf: LiveBuffer<'_>, dir: i32, flags: i32, second: i32, do_si: bool) {
    // SAFETY: Caller guarantees `w.saved`, `buf`, and cursor remain live across edit helpers.
    unsafe {
        let forward = dir == retired::FORWARD;
        if flags & 0x40 != 0 {
            w.new_indent = second;
            return;
        }
        if buf.read(buf::AUTOINDENT) == 0 && !do_si {
            return;
        }
        w.new_indent = indentation(buf, w.saved);
        if w.new_indent == 0 && flags & 0x10 == 0 {
            w.new_indent = second;
        }
        if !w.truncate && do_si && *w.saved != 0 && (w.extra.is_null() || w.first_char != b'{') {
            let old = *cursor();
            let mut text = w.saved;
            let mut length = if flags & 2 != 0 {
                leader::reovim_change_leader_length(text, ptr::null_mut(), false, true)
            } else {
                0
            };
            if forward {
                if length == 0 && *text == b'#' {
                    while *text == b'#' && (*cursor()).line > 1 {
                        (*cursor()).line -= 1;
                        text = memline::reovim_ml_get((*cursor()).line);
                    }
                    w.new_indent = current_indent(buf);
                }
                length = if flags & 2 != 0 {
                    leader::reovim_change_leader_length(text, ptr::null_mut(), false, true)
                } else {
                    0
                };
                if length > 0 {
                    let mut text_bytes = CStr::from_ptr(text.cast()).to_bytes();
                    let mut idx = skip_white_offset(text_bytes);
                    if text_bytes.get(idx) == Some(&b'/') && text_bytes.get(idx + 1) == Some(&b'*')
                    {
                        idx += 1;
                    }
                    if text_bytes.get(idx) == Some(&b'*') {
                        idx += 1;
                        while idx < text_bytes.len() {
                            if text_bytes[idx] == b'/' && text_bytes[idx - 1] == b'*' {
                                (*cursor()).col = idx as i32;
                                let matched = retired::native_edit_findmatch(0);
                                if !matched.is_null() {
                                    (*cursor()).line = (*matched).line;
                                    w.new_indent = current_indent(buf);
                                    break;
                                }
                                text = memline::reovim_ml_get((*cursor()).line);
                                text_bytes = CStr::from_ptr(text.cast()).to_bytes();
                                idx = (*cursor()).col as usize;
                            }
                            idx += 1;
                        }
                    }
                } else {
                    let line_bytes = CStr::from_ptr(text.cast()).to_bytes();
                    let (last, paren_col) = smart_forward_line_tail(line_bytes);
                    if let Some(col) = paren_col {
                        (*cursor()).col = col as i32;
                        let matched = retired::native_edit_findmatch(i32::from(b'('));
                        if !matched.is_null() {
                            (*cursor()).line = (*matched).line;
                            w.new_indent = current_indent(buf);
                            text = memline::reovim_ml_get((*cursor()).line);
                        }
                    }
                    if last == b'{' {
                        reovim_base::editor_globals::set_did_si(true);
                        w.no_si = true;
                    } else if last != b';' && last != b'}' && retired::cin_is_cinword(text) {
                        reovim_base::editor_globals::set_did_si(true);
                    }
                }
            } else {
                if length == 0 && *text == b'#' {
                    let mut backslash = false;
                    while (*text == b'#' || backslash) && (*cursor()).line < buf.line_count() {
                        let line_bytes = CStr::from_ptr(text.cast()).to_bytes();
                        backslash = line_bytes.ends_with(b"\\");
                        (*cursor()).line += 1;
                        text = memline::reovim_ml_get((*cursor()).line);
                    }
                    w.new_indent = if backslash { 0 } else { current_indent(buf) };
                }
                let line_bytes = CStr::from_ptr(text.cast()).to_bytes();
                if line_bytes.get(skip_white_offset(line_bytes)) == Some(&b'}') {
                    reovim_base::editor_globals::set_did_si(true);
                } else {
                    reovim_base::editor_globals::set_can_si_back(true);
                }
            }
            *cursor() = old;
        }
        if do_si {
            reovim_base::editor_globals::set_can_si(true);
        }
        reovim_base::editor_globals::set_did_ai(true);
    }
}

#[allow(clippy::too_many_arguments)] // Mirrors the open-line option/state boundary.
fn comment(
    w: &mut Work,
    buf: LiveBuffer<'_>,
    dir: i32,
    flags: i32,
    second: i32,
    do_si: bool,
    do_cindent: bool,
    did_comment: Option<&mut bool>,
) {
    // SAFETY: Caller guarantees `w.saved`, `buf`, and comments option remain live.
    unsafe {
        let forward = dir == retired::FORWARD;
        reovim_base::editor_globals::set_end_comment_pending(0);
        let mut lead_flags = ptr::null_mut();
        let mut start = 0;
        w.lead_len = if flags & 2 != 0 {
            leader::reovim_change_leader_length(w.saved, &mut lead_flags, !forward, true)
        } else {
            0
        };
        if flags & 2 != 0
            && w.lead_len == 0
            && buf.read(buf::CINDENT) != 0
            && do_cindent
            && forward
            && (!retired::has_format_option(retired::FO_NO_OPEN_COMS) || flags & 0x20 != 0)
        {
            start = retired::check_linecomment(w.saved);
            if start != i32::MAX {
                w.lead_len = leader::reovim_change_leader_length(
                    w.saved.add(start as usize),
                    &mut lead_flags,
                    false,
                    true,
                );
                if w.lead_len != 0 {
                    w.lead_len += start;
                    if let Some(flag) = did_comment {
                        *flag = true;
                    }
                }
            }
        }
        if w.lead_len <= 0 {
            return;
        }
        let comments_ptr = buf.read(buf::COMMENTS);
        let comments_bytes = CStr::from_ptr(comments_ptr.cast()).to_bytes();
        let lead_flags_off = lead_flags.offset_from(comments_ptr).max(0) as usize;
        let saved_bytes = CStr::from_ptr(w.saved.cast()).to_bytes();
        let plan = analyze_comment_leader(
            comments_bytes,
            lead_flags_off,
            saved_bytes,
            w.lead_len,
            forward,
            !w.extra.is_null(),
            (*cursor()).col,
        );
        w.lead_len = plan.lead_len;
        reovim_base::editor_globals::set_end_comment_pending(plan.end_comment_pending);
        let mut extra_space = plan.extra_space;

        if w.lead_len > 0 {
            let replacement_len = plan.replacement.as_ref().map_or(0, Vec::len) as i32;
            let bytes = w.lead_len
                + replacement_len
                + i32::from(extra_space)
                + w.extra_len
                + second.max(0)
                + 1;
            assert!(bytes >= 0);
            let lead_len = w.lead_len as usize;
            w.allocated = vec![0u8; bytes as usize];
            w.allocated[..lead_len].copy_from_slice(&saved_bytes[..lead_len]);
            w.allocated[lead_len] = 0;
            for b in &mut w.allocated[..start.max(0).min(w.lead_len) as usize] {
                if !white(*b) {
                    *b = b' ';
                }
            }
            if let Some(ref rep_bytes) = plan.replacement {
                let (alignment, offset) =
                    parse_leader_alignment_and_offset(&comments_bytes[lead_flags_off..]);
                if alignment == b'r' {
                    let mut idx = w.lead_len as usize - 1;
                    while idx > 0 && white(w.allocated[idx]) {
                        idx -= 1;
                    }
                    let end = idx + 1;
                    let width = if replacement_len > 0 {
                        retired::vim_strnsize(rep_bytes.as_ptr().cast_mut(), replacement_len)
                    } else {
                        0
                    };
                    let mut old = 0;
                    let mut pos = end;
                    while old < width && pos > 0 {
                        let base = w.allocated.as_mut_ptr();
                        let prev = retired::mb_prevptr(base, base.add(pos));
                        pos = prev.offset_from(base) as usize;
                        old += retired::ptr2cells(w.allocated[pos..].as_ptr());
                    }
                    let delta = replacement_len - (end - pos) as i32;
                    if delta != 0 {
                        let cur_len = w.lead_len as usize;
                        let dst = (end as isize + delta as isize) as usize;
                        w.allocated.copy_within(end..cur_len, dst);
                    }
                    w.lead_len += delta;
                    if replacement_len > 0 {
                        w.allocated[pos..pos + replacement_len as usize].copy_from_slice(rep_bytes);
                    }
                    if pos + replacement_len as usize > w.lead_len as usize {
                        w.allocated[pos + replacement_len as usize] = 0;
                    }
                    while pos > 0 {
                        pos -= 1;
                        let base = w.allocated.as_mut_ptr();
                        let mut length = retired::utf_head_off(base, base.add(pos));
                        if length > 1 {
                            pos -= length as usize;
                            if retired::ptr2cells(w.allocated[pos..].as_ptr()) > 1 {
                                w.allocated[pos + 1] = b' ';
                                length -= 1;
                            }
                            let src = pos + length as usize + 1;
                            let cur_len = w.lead_len as usize;
                            w.allocated.copy_within(src..cur_len, pos + 1);
                            w.lead_len -= length;
                            w.allocated[pos] = b' ';
                        } else if !white(w.allocated[pos]) {
                            w.allocated[pos] = b' ';
                        }
                    }
                } else {
                    let mut pos = skip_white_offset(&w.allocated[..w.lead_len as usize]);
                    let width = if replacement_len > 0 {
                        retired::vim_strnsize(rep_bytes.as_ptr().cast_mut(), replacement_len)
                    } else {
                        0
                    };
                    let mut bytes = 0;
                    while bytes < w.lead_len && w.allocated[pos + bytes as usize] != 0 {
                        let length =
                            retired::utfc_ptr2len(w.allocated[pos + bytes as usize..].as_ptr());
                        if retired::vim_strnsize(w.allocated[pos..].as_ptr(), bytes + length)
                            > width
                        {
                            break;
                        }
                        bytes += length;
                    }
                    if bytes != replacement_len {
                        let cur_len = w.lead_len as usize;
                        let src = pos + bytes as usize;
                        w.allocated
                            .copy_within(src..cur_len, pos + replacement_len as usize);
                        w.lead_len += replacement_len - bytes;
                    }
                    if replacement_len > 0 {
                        w.allocated[pos..pos + replacement_len as usize].copy_from_slice(rep_bytes);
                    }
                    pos += replacement_len as usize;
                    while pos < w.lead_len as usize {
                        if !white(w.allocated[pos]) {
                            if pos + 1 < w.lead_len as usize && w.allocated[pos + 1] == b'\t' {
                                let old_len = w.lead_len as usize;
                                w.lead_len -= 1;
                                w.allocated.copy_within(pos + 1..=old_len, pos);
                            } else {
                                let mut length = retired::utfc_ptr2len(w.allocated[pos..].as_ptr());
                                if length > 1 {
                                    if retired::ptr2cells(w.allocated[pos..].as_ptr()) > 1 {
                                        length -= 1;
                                        w.allocated[pos] = b' ';
                                        pos += 1;
                                    }
                                    let old_len = w.lead_len as usize;
                                    let src = pos + length as usize;
                                    w.allocated.copy_within(src..=old_len, pos + 1);
                                    w.lead_len -= length - 1;
                                }
                                w.allocated[pos] = b' ';
                            }
                        }
                        pos += 1;
                    }
                    w.allocated[pos] = 0;
                }
                if buf.read(buf::AUTOINDENT) != 0 || do_si {
                    w.new_indent = indentation(buf, w.allocated.as_ptr().cast_mut());
                }
                let (trimmed_len, adjusted_indent, next_extra_space) =
                    adjust_leader_indent_and_trim(
                        &w.allocated[..w.lead_len.max(0) as usize],
                        w.lead_len.max(0) as usize,
                        w.new_indent,
                        offset,
                        extra_space,
                    );
                w.lead_len = trimmed_len as i32;
                w.new_indent = adjusted_indent;
                extra_space = next_extra_space;
                w.allocated[w.lead_len as usize] = 0;
            }
            if extra_space {
                let n = w.lead_len as usize;
                w.allocated[n] = b' ';
                w.lead_len += 1;
                w.allocated[n + 1] = 0;
            }
            w.new_column = w.lead_len;
            let mut leader_off = 0usize;
            if w.new_indent != 0 || reovim_base::editor_globals::did_si() {
                let skip = skip_white_offset(&w.allocated[..w.lead_len.max(0) as usize]);
                w.lead_len -= skip as i32;
                w.new_column -= skip as i32;
                leader_off = skip;
            }
            w.leader_off = leader_off;
            w.leader = w.allocated.as_mut_ptr().add(leader_off);
            reovim_base::editor_globals::set_did_si(false);
            reovim_base::editor_globals::set_can_si(false);
        } else if let Some(comment_end_off) = plan.comment_end_off
            && saved_bytes.get(comment_end_off..comment_end_off + 2) == Some(b"*/")
            && (buf.read(buf::AUTOINDENT) != 0 || do_si)
        {
            let old = *cursor();
            (*cursor()).col = comment_end_off as i32;
            let matched = retired::native_edit_findmatch(0);
            if !matched.is_null() {
                (*cursor()).line = (*matched).line;
                w.new_indent = current_indent(buf);
            }
            *cursor() = old;
        }
    }
}

fn save_line(line: i32) -> *mut u8 {
    // SAFETY: Caller guarantees `line` is a valid 1-based line in the current buffer.
    unsafe {
        let text = memline::reovim_ml_get(line);
        let len = memline::reovim_ml_get_length(current(), line) as usize;
        let copy = allocation::reovim_xmalloc(len + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text, copy, len);
        *copy.add(len) = 0;
        copy
    }
}

/// # Safety
/// Native cursor, options, replace stack and buffer hosts remain live across ordered edit callbacks.
pub unsafe extern "C-unwind" fn reovim_change_open_line(
    dir: i32,
    flags: i32,
    second: i32,
    did_comment: *mut bool,
) -> bool {
    // SAFETY: Main-thread cursor, buffer, options, and replace stack remain live across open-line callbacks.
    unsafe {
        let curbuf = super::curbuf();
        let do_si = retired::may_do_si();
        let saved_pi = curbuf.read(buf::PRESERVEINDENT);
        let lnum = (*cursor()).line;
        let mincol = (*cursor()).col + 1;
        let mut w = Work {
            saved: save_line(lnum),
            extra: ptr::null_mut(),
            extra_len: 0,
            saved_char: 0,
            next: ptr::null_mut(),
            leader: ptr::null_mut(),
            leader_off: 0,
            allocated: Vec::new(),
            lead_len: 0,
            new_column: 0,
            new_indent: 0,
            no_si: false,
            truncate: false,
            first_char: 0,
        };
        // The cursor column belongs to no text when auto-format left the cursor on a line that is
        // gone (Virtual Replace mode): such a line is split at its end.
        let saved_len = string_len(w.saved);
        let split = super::column_in(saved_len, (*cursor()).col);
        if reovim_base::live_state::mode_state() & MODE_VREPLACE_FLAG != 0 {
            w.next = if (*cursor()).line < reovim_base::editor_globals::orig_line_count() {
                save_line((*cursor()).line + 1)
            } else {
                let p = allocation::reovim_xmalloc(1).cast::<u8>();
                *p = 0;
                p
            };
            retired::replace_push_nul();
            retired::replace_push_nul();
            let tail = w.saved.add(split);
            retired::replace_push(tail, string_len(tail));
            *tail = 0;
        }
        if reovim_base::live_state::mode_state() & MODE_INSERT != 0
            && reovim_base::live_state::mode_state() & MODE_VREPLACE_FLAG == 0
        {
            w.extra = w.saved.add(split);
            if do_si {
                let extra_bytes = CStr::from_ptr(w.extra.cast()).to_bytes();
                w.first_char = extra_bytes
                    .get(skip_white_offset(extra_bytes))
                    .copied()
                    .unwrap_or(0);
            }
            w.extra_len = string_len(w.extra) as i32;
            w.saved_char = *w.extra;
            *w.extra = 0;
        }
        crate::undo::reovim_undo_clear_line(current());
        reovim_base::editor_globals::set_did_si(false);
        reovim_base::editor_globals::set_ai_col(0);
        w.truncate = dir == retired::FORWARD && reovim_base::editor_globals::did_ai();
        smart(&mut w, curbuf, dir, flags, second, do_si);
        let do_cindent = !reovim_base::live_state::paste()
            && (curbuf.read(buf::CINDENT) != 0 || *curbuf.read(buf::INDENTEXPR) != 0)
            && retired::open_cinkeys(dir, retired::linewhite((*cursor()).line))
            && flags & 64 == 0;
        let did_comment_ref = (!did_comment.is_null()).then(|| &mut *did_comment);
        comment(
            &mut w,
            curbuf,
            dir,
            flags,
            second,
            do_si,
            do_cindent,
            did_comment_ref,
        );
        let mut less_cols = 0;
        let mut less_off = 0;
        if !w.extra.is_null() {
            *w.extra = w.saved_char;
            if is_normal_replace(reovim_base::live_state::mode_state()) {
                retired::replace_push_nul();
            }
            if curbuf.read(buf::AUTOINDENT) != 0 || flags & 1 != 0 {
                while white(*w.extra)
                    && !retired::utf_iscomposing_first(crate::utf8::reovim_utf_ptr2char(
                        w.extra.add(1),
                    ))
                {
                    if is_normal_replace(reovim_base::live_state::mode_state()) {
                        retired::replace_push(w.extra, 1);
                    }
                    w.extra = w.extra.add(1);
                    less_off += 1;
                }
            }
            less_cols = w.extra.offset_from(w.saved) as i32;
        } else {
            w.extra = c"".as_ptr().cast_mut().cast();
        }
        if w.lead_len > 0 {
            let leader_slice = &w.allocated[w.leader_off..];
            let mut len = leader_slice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(leader_slice.len());
            if flags & 16 != 0 && second > 0 {
                let padding = second - (w.new_indent + len as i32);
                for _ in 0..padding {
                    w.allocated[w.leader_off + len] = b' ';
                    len += 1;
                    less_cols -= 1;
                    w.new_column += 1;
                }
            }
            let extra_bytes = CStr::from_ptr(w.extra.cast()).to_bytes_with_nul();
            let dst = w.leader_off + len;
            w.allocated[dst..dst + extra_bytes.len()].copy_from_slice(extra_bytes);
            w.leader = w.allocated.as_mut_ptr().add(w.leader_off);
            w.extra = w.leader;
            reovim_base::editor_globals::set_did_ai(true);
            less_cols -= w.lead_len;
        } else {
            reovim_base::editor_globals::set_end_comment_pending(0);
        }
        reovim_base::editor_globals::set_curbuf_splice_pending(
            reovim_base::editor_globals::curbuf_splice_pending() + 1,
        );
        let old = *cursor();
        let old_flags = reovim_base::live_state::command_modifiers();
        let mut prompt_moved: Vec<u8> = Vec::new();
        let result = 'edit: {
            if dir != retired::FORWARD {
                let b = current();
                if retired::buffer_type(b, 4)
                    && (*cursor()).line
                        == (*BufferRef::from_raw_unchecked(b)
                            .field(buf::PROMPT_MARK)
                            .cast::<abi_types::Mark>())
                        .position
                        .line
                {
                    let text = memline::reovim_ml_get((*cursor()).line);
                    let prompt = retired::prompt_text();
                    let len = string_len(prompt);
                    let bytes = CStr::from_ptr(text.cast()).to_bytes();
                    let prefix = CStr::from_ptr(prompt.cast()).to_bytes();
                    if bytes.starts_with(prefix) {
                        ptr::copy(text.add(len), text, string_len(text.add(len)) + 1);
                        reovim_base::live_state::set_command_modifiers(
                            reovim_base::live_state::command_modifiers() | 2048,
                        );
                        memline::reovim_ml_replace_current((*cursor()).line, text, true);
                        let extra_bytes = CStr::from_ptr(w.extra.cast()).to_bytes();
                        prompt_moved.clear();
                        prompt_moved.reserve(prefix.len() + extra_bytes.len() + 1);
                        prompt_moved.extend_from_slice(prefix);
                        prompt_moved.extend_from_slice(extra_bytes);
                        prompt_moved.push(0);
                        w.extra = prompt_moved.as_mut_ptr();
                    }
                }
                (*cursor()).line -= 1;
            }
            let mut appended;
            if reovim_base::live_state::mode_state() & MODE_VREPLACE_FLAG == 0
                || old.line >= reovim_base::editor_globals::orig_line_count()
            {
                if memline::reovim_ml_append_current((*cursor()).line, w.extra, 0, 0) == 0 {
                    break 'edit false;
                }
                retired::mark_adjust((*cursor()).line + 1, i32::MAX, 1, 0, 0);
                appended = true;
            } else {
                (*cursor()).line += 1;
                if (*cursor()).line
                    >= reovim_base::editor_globals::INSSTART.get().line
                        + reovim_base::editor_globals::vr_lines_changed()
                {
                    crate::undo::reovim_undo_save_cursor();
                    reovim_base::editor_globals::set_vr_lines_changed(
                        reovim_base::editor_globals::vr_lines_changed() + 1,
                    );
                }
                memline::reovim_ml_replace_current((*cursor()).line, w.extra, true);
                views::reovim_change_bytes((*cursor()).line, 0);
                (*cursor()).line -= 1;
                appended = false;
            }
            reovim_base::editor_globals::set_inhibit_delete_count(
                reovim_base::editor_globals::inhibit_delete_count() + 1,
            );
            if w.new_indent != 0 || reovim_base::editor_globals::did_si() {
                (*cursor()).line += 1;
                if reovim_base::editor_globals::did_si() {
                    let sw = retired::get_sw_value(current());
                    if reovim_base::live_state::shiftround() {
                        w.new_indent -= w.new_indent % sw;
                    }
                    w.new_indent += sw;
                }
                if super::curbuf().read(BUF_COPYINDENT) != 0 {
                    retired::copy_indent(w.new_indent, w.saved);
                    super::curbuf_mut().write(buf::PRESERVEINDENT, 1);
                } else {
                    retired::set_indent(w.new_indent, 10);
                }
                less_cols -= (*cursor()).col;
                reovim_base::editor_globals::set_ai_col((*cursor()).col);
                if is_normal_replace(reovim_base::live_state::mode_state()) {
                    for _ in 0..(*cursor()).col {
                        retired::replace_push_nul();
                    }
                }
                w.new_column += (*cursor()).col;
                if w.no_si {
                    reovim_base::editor_globals::set_did_si(false);
                }
            }
            reovim_base::editor_globals::set_inhibit_delete_count(
                reovim_base::editor_globals::inhibit_delete_count() - 1,
            );
            if is_normal_replace(reovim_base::live_state::mode_state()) {
                while w.lead_len > 0 {
                    retired::replace_push_nul();
                    w.lead_len -= 1;
                }
                w.lead_len -= 1;
            }
            *cursor() = old;
            if dir == retired::FORWARD {
                if w.truncate || reovim_base::live_state::mode_state() & MODE_INSERT != 0 {
                    let col = super::column_in(saved_len, (*cursor()).col);
                    *w.saved.add(col) = 0;
                    if w.truncate && flags & 4 == 0 {
                        let prefix = core::slice::from_raw_parts(w.saved, col);
                        let len = trim_trailing_white_len(prefix);
                        *w.saved.add(len) = 0;
                    }
                    memline::reovim_ml_replace_current((*cursor()).line, w.saved, false);
                    let new_len = string_len(w.saved) as i32;
                    let mut removed = 0;
                    if new_len < (*cursor()).col {
                        retired::extmark_splice_cols(
                            current(),
                            (*cursor()).line - 1,
                            new_len,
                            (*cursor()).col - new_len,
                            0,
                            1,
                        );
                        removed = (*cursor()).col - new_len;
                    }
                    w.saved = ptr::null_mut();
                    if appended {
                        let added = mincol - 1 + less_off - less_cols;
                        retired::extmark_splice(
                            current(),
                            lnum - 1,
                            mincol - 1 - removed,
                            0,
                            less_off,
                            less_off as isize,
                            1,
                            added,
                            (1 + added) as isize,
                            1,
                        );
                        views::reovim_change_lines(
                            current(),
                            (*cursor()).line,
                            (*cursor()).col,
                            (*cursor()).line + 1,
                            1,
                            true,
                        );
                        appended = false;
                        if flags & 8 != 0 {
                            retired::mark_col_adjust(
                                (*cursor()).line,
                                (*cursor()).col + less_off,
                                1,
                                -less_cols,
                                0,
                            );
                        }
                    } else {
                        views::reovim_change_bytes((*cursor()).line, (*cursor()).col);
                    }
                }
                (*cursor()).line = old.line + 1;
            }
            if appended {
                let extra = memline::reovim_ml_get_length(current(), (*cursor()).line);
                retired::extmark_splice(
                    current(),
                    (*cursor()).line - 1,
                    0,
                    0,
                    0,
                    0,
                    1,
                    0,
                    1 + extra as isize,
                    1,
                );
                views::reovim_change_lines(
                    current(),
                    (*cursor()).line,
                    0,
                    (*cursor()).line,
                    1,
                    true,
                );
            }
            reovim_base::editor_globals::set_curbuf_splice_pending(
                reovim_base::editor_globals::curbuf_splice_pending() - 1,
            );
            (*cursor()).col = w.new_column;
            (*cursor()).extra = 0;
            let virtual_state = if reovim_base::live_state::mode_state() & MODE_VREPLACE_FLAG != 0 {
                reovim_base::live_state::replace_mode_state(MODE_INSERT)
            } else {
                0
            };
            if !reovim_base::live_state::paste() {
                if w.leader.is_null()
                    && !retired::use_indentexpr_for_lisp()
                    && curbuf.read(buf::LISP) != 0
                    && curbuf.read(buf::AUTOINDENT) != 0
                {
                    retired::open_lisp_indent();
                    reovim_base::editor_globals::set_ai_col(retired::getwhitecols_curline() as i32);
                } else if do_cindent
                    || (curbuf.read(buf::AUTOINDENT) != 0 && retired::use_indentexpr_for_lisp())
                {
                    retired::do_c_expr_indent();
                    reovim_base::editor_globals::set_ai_col(retired::getwhitecols_curline() as i32);
                }
            }
            if virtual_state != 0 {
                reovim_base::live_state::replace_mode_state(virtual_state);
            }
            if reovim_base::live_state::mode_state() & MODE_VREPLACE_FLAG != 0 {
                let cur_line = (*cursor()).line;
                let raw_text = memline::reovim_ml_get(cur_line);
                let raw_len = memline::reovim_ml_get_length(current(), cur_line) as usize;
                let mut text = Vec::with_capacity(raw_len + 1);
                text.extend_from_slice(core::slice::from_raw_parts(raw_text, raw_len));
                text.push(0);
                memline::reovim_ml_replace_current(cur_line, w.next, false);
                (*cursor()).col = 0;
                (*cursor()).extra = 0;
                reovim_change_insert_string_bytes(text.as_mut_ptr());
                w.next = ptr::null_mut();
            }
            true
        };
        super::curbuf_mut().write(buf::PRESERVEINDENT, saved_pi);
        allocation::reovim_xfree(w.saved.cast());
        allocation::reovim_xfree(w.next.cast());
        reovim_base::live_state::set_command_modifiers(old_flags);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smart_forward_line_tail_finds_last_and_paren() {
        assert_eq!(smart_forward_line_tail(b""), (0, None));
        assert_eq!(smart_forward_line_tail(b"if (cond) {  "), (b'{', Some(8)));
        assert_eq!(smart_forward_line_tail(b"foo(bar); \t"), (b';', Some(7)));
        assert_eq!(smart_forward_line_tail(b"return x  "), (b'x', None));
    }

    #[test]
    fn parse_alignment_and_offset_handles_signed_digits() {
        assert_eq!(parse_leader_alignment_and_offset(b"s1:/*"), (0, 1));
        assert_eq!(parse_leader_alignment_and_offset(b"sr-2:/*"), (b'r', -2));
        assert_eq!(parse_leader_alignment_and_offset(b"ml10:*"), (b'l', 10));
    }

    #[test]
    fn analyze_comment_leader_handles_start_middle_end_and_first() {
        let comments = b"s1:/*,mb:*,ex:*/,f:-";
        // Forward from `/* hello` transitions to middle `*` with `end_comment_pending = '/'`.
        let plan = analyze_comment_leader(comments, 0, b"/* hello", 3, true, false, 0);
        assert_eq!(plan.lead_len, 3);
        assert_eq!(plan.replacement.as_deref(), Some(&b"*"[..]));
        assert_eq!(plan.end_comment_pending, i32::from(b'/'));
        assert!(plan.comment_end_off.is_none());

        // Forward from `/* closed */` detects closing `*/` and clears lead_len.
        let closed = analyze_comment_leader(comments, 0, b"/* closed */", 3, true, false, 0);
        assert_eq!(closed.lead_len, 0);
        assert_eq!(closed.comment_end_off, Some(10));

        // First-line-only `f:-` produces empty replacement forward and disables backward.
        let first_fwd = analyze_comment_leader(comments, 17, b"- item", 2, true, false, 0);
        assert_eq!(first_fwd.lead_len, 2);
        assert_eq!(first_fwd.replacement.as_deref(), Some(&b""[..]));
        let first_bwd = analyze_comment_leader(comments, 17, b"- item", 2, false, false, 0);
        assert_eq!(first_bwd.lead_len, 0);
    }

    #[test]
    fn adjust_leader_indent_and_trim_clamps_and_trims_spaces() {
        assert_eq!(
            adjust_leader_indent_and_trim(b"  *  ", 5, 2, 1, true),
            (4, 3, false)
        );
        assert_eq!(
            adjust_leader_indent_and_trim(b"  *", 3, 1, -5, true),
            (3, 0, true)
        );
    }
}
