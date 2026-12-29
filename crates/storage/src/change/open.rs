//! Open-line composition retains Native cursor/options while owning split/comment decisions.
use super::retired;
use super::*;
use crate::undo::extmark::Extent;
use reovim_base::cells::{first_cells, screen_size_to};
use reovim_base::mbyte::{char_value, cluster_len, head_off, previous_start};
use reovim_base::window_cursor::{
    cursor, set_cursor, set_cursor_col, set_cursor_line, update_cursor,
};
use std::borrow::Cow;

/// The line that is split or that the new line goes next to, and what the new line begins with.
struct Work {
    line: Vec<u8>,
    /// Where `line` ends for the indent and the comment leader: at the cursor when it is split.
    head: usize,
    /// What is behind `head` goes to the new line.
    is_split: bool,
    leader: Option<Vec<u8>>,
    /// Bytes of the comment leader that the old line has, then of `leader`.
    lead_len: i32,
    new_column: i32,
    new_indent: i32,
    no_si: bool,
    truncate: bool,
    /// The first byte behind `head` that is not white, 0 without one.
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

fn current_indent(buf: LiveBuffer<'_>) -> i32 {
    memline::with_buf_line(buf, cursor().line, |line| buf.indent_cells(line))
}

/// A copy of the cursor line.
fn cursor_text() -> Vec<u8> {
    memline::line_text(&memline::ml_get_line_bytes(
        &mut super::curbuf_mut(),
        cursor().line,
    ))
    .to_vec()
}

fn smart(w: &mut Work, buf: LiveBuffer<'_>, dir: i32, flags: i32, second: i32, do_si: bool) {
    if flags & 0x40 != 0 {
        w.new_indent = second;
        return;
    }
    if buf.read(buf::AUTOINDENT) == 0 && !do_si {
        return;
    }
    let head = &w.line[..w.head];
    w.new_indent = buf.indent_cells(head);
    if w.new_indent == 0 && flags & 0x10 == 0 {
        w.new_indent = second;
    }
    if !w.truncate && do_si && !head.is_empty() && (!w.is_split || w.first_char != b'{') {
        let old = cursor();
        let mut text = Cow::Borrowed(head);
        let leader_length = |text: &[u8]| {
            if flags & 2 != 0 {
                leader::current_leader_length(text, false, true)
            } else {
                0
            }
        };
        let is_directive = |text: &[u8]| text.first() == Some(&b'#');
        if dir == retired::FORWARD {
            if is_directive(&text) && leader_length(&text) == 0 {
                while is_directive(&text) && cursor().line > 1 {
                    set_cursor_line(cursor().line - 1);
                    text = Cow::Owned(cursor_text());
                }
                w.new_indent = current_indent(buf);
            }
            if leader_length(&text) > 0 {
                let mut idx = skip_white_offset(&text);
                if text[idx..].starts_with(b"/*") {
                    idx += 1;
                }
                if text.get(idx) == Some(&b'*') {
                    idx += 1;
                    while idx < text.len() {
                        if text[idx] == b'/' && text[idx - 1] == b'*' {
                            set_cursor_col(idx as i32);
                            if let Some(matched) = crate::upcalls::reovim_upcall_l5e_find_match(0) {
                                set_cursor_line(matched.line);
                                w.new_indent = current_indent(buf);
                                break;
                            }
                            text = Cow::Owned(cursor_text());
                            idx = cursor().col as usize;
                        }
                        idx += 1;
                    }
                }
            } else {
                let (last, paren_col) = smart_forward_line_tail(&text);
                if let Some(col) = paren_col {
                    set_cursor_col(col as i32);
                    if let Some(matched) =
                        crate::upcalls::reovim_upcall_l5e_find_match(i32::from(b'('))
                    {
                        set_cursor_line(matched.line);
                        w.new_indent = current_indent(buf);
                        text = Cow::Owned(cursor_text());
                    }
                }
                if last == b'{' {
                    reovim_base::editor_globals::set_did_si(true);
                    w.no_si = true;
                } else if last != b';' && last != b'}' && retired::cin_is_cinword(&text) {
                    reovim_base::editor_globals::set_did_si(true);
                }
            }
        } else {
            if is_directive(&text) && leader_length(&text) == 0 {
                let mut backslash = false;
                while (is_directive(&text) || backslash) && cursor().line < buf.line_count() {
                    backslash = text.ends_with(b"\\");
                    set_cursor_line(cursor().line + 1);
                    text = Cow::Owned(cursor_text());
                }
                w.new_indent = if backslash { 0 } else { current_indent(buf) };
            }
            if text.get(skip_white_offset(&text)) == Some(&b'}') {
                reovim_base::editor_globals::set_did_si(true);
            } else {
                reovim_base::editor_globals::set_can_si_back(true);
            }
        }
        set_cursor(old);
    }
    if do_si {
        reovim_base::editor_globals::set_can_si(true);
    }
    reovim_base::editor_globals::set_did_ai(true);
}

/// Puts `with` at the right end of the comment leader, over as many screen cells as it takes, and
/// blanks what is left of it.
fn replace_leader_right(lead: &mut Vec<u8>, with: &[u8]) {
    let end = lead.iter().rposition(|&b| !white(b)).unwrap_or(0) + 1;
    let width = screen_size_to(with, with.len());
    let mut old = 0;
    let mut pos = end;
    while old < width && pos > 0 {
        pos = previous_start(lead, pos);
        old += first_cells(&lead[pos..]);
    }
    lead.splice(pos..end, with.iter().copied());
    while pos > 0 {
        pos -= 1;
        let mut length = head_off(lead, pos);
        if length > 1 {
            pos -= length;
            // Two spaces for a character that is two cells wide.
            if first_cells(&lead[pos..]) > 1 {
                lead[pos + 1] = b' ';
                length -= 1;
            }
            lead.drain(pos + 1..pos + 1 + length);
            lead[pos] = b' ';
        } else if !white(lead[pos]) {
            lead[pos] = b' ';
        }
    }
}

/// Puts `with` at the left end of the comment leader, over as many screen cells as it takes, and
/// blanks what is right of it.
fn replace_leader_left(lead: &mut Vec<u8>, with: &[u8]) {
    let mut pos = skip_white_offset(lead);
    let width = screen_size_to(with, with.len());
    let mut bytes = 0;
    while pos + bytes < lead.len() {
        let length = cluster_len(&lead[pos + bytes..]);
        if length == 0 || screen_size_to(&lead[pos..], bytes + length) > width {
            break;
        }
        bytes += length;
    }
    lead.splice(pos..pos + bytes, with.iter().copied());
    pos += with.len();
    while pos < lead.len() {
        if !white(lead[pos]) {
            // The character before a tab goes, the tab stays where it was.
            if lead.get(pos + 1) == Some(&b'\t') {
                lead.remove(pos);
            } else {
                let mut length = cluster_len(&lead[pos..]);
                if length > 1 {
                    if first_cells(&lead[pos..]) > 1 {
                        length -= 1;
                        lead[pos] = b' ';
                        pos += 1;
                    }
                    lead.drain(pos + 1..pos + length);
                }
                lead[pos] = b' ';
            }
        }
        pos += 1;
    }
}

#[allow(clippy::too_many_arguments)] // Mirrors the open-line option/state boundary.
fn comment(
    w: &mut Work,
    buf: LiveBuffer<'_>,
    dir: i32,
    flags: i32,
    do_si: bool,
    do_cindent: bool,
    did_comment: Option<&mut bool>,
) {
    let forward = dir == retired::FORWARD;
    reovim_base::editor_globals::set_end_comment_pending(0);
    if flags & 2 == 0 {
        w.lead_len = 0;
        return;
    }
    let saved = &w.line[..w.head];
    let comments = buf.read_cstr_bytes(buf::COMMENTS);
    let mut start = 0;
    let (mut lead_len, mut lead_flags) =
        leader::leader_length_bytes(saved, &comments, !forward, true);
    if lead_len == 0
        && buf.read(buf::CINDENT) != 0
        && do_cindent
        && forward
        && (!retired::has_format_option(retired::FO_NO_OPEN_COMS) || flags & 0x20 != 0)
    {
        start = retired::check_linecomment(saved);
        if start != i32::MAX {
            (lead_len, lead_flags) =
                leader::leader_length_bytes(&saved[start as usize..], &comments, false, true);
            if lead_len != 0 {
                lead_len += start;
                if let Some(flag) = did_comment {
                    *flag = true;
                }
            }
        }
    }
    w.lead_len = lead_len;
    if lead_len <= 0 {
        return;
    }
    let lead_flags = lead_flags.unwrap_or(0);
    let plan = analyze_comment_leader(
        &comments,
        lead_flags,
        saved,
        lead_len,
        forward,
        w.is_split,
        cursor().col,
    );
    w.lead_len = plan.lead_len;
    reovim_base::editor_globals::set_end_comment_pending(plan.end_comment_pending);
    let mut extra_space = plan.extra_space;
    if w.lead_len > 0 {
        let mut lead = saved[..w.lead_len as usize].to_vec();
        for b in &mut lead[..start.max(0).min(w.lead_len) as usize] {
            if !white(*b) {
                *b = b' ';
            }
        }
        if let Some(with) = &plan.replacement {
            let (alignment, offset) = parse_leader_alignment_and_offset(&comments[lead_flags..]);
            if alignment == b'r' {
                replace_leader_right(&mut lead, with);
            } else {
                replace_leader_left(&mut lead, with);
            }
            if buf.read(buf::AUTOINDENT) != 0 || do_si {
                w.new_indent = buf.indent_cells(&lead);
            }
            let trimmed;
            (trimmed, w.new_indent, extra_space) =
                adjust_leader_indent_and_trim(&lead, lead.len(), w.new_indent, offset, extra_space);
            lead.truncate(trimmed);
        }
        if extra_space {
            lead.push(b' ');
        }
        if w.new_indent != 0 || reovim_base::editor_globals::did_si() {
            lead.drain(..skip_white_offset(&lead));
        }
        w.lead_len = lead.len() as i32;
        w.new_column = w.lead_len;
        w.leader = Some(lead);
        reovim_base::editor_globals::set_did_si(false);
        reovim_base::editor_globals::set_can_si(false);
    } else if let Some(comment_end_off) = plan.comment_end_off
        && saved.get(comment_end_off..comment_end_off + 2) == Some(b"*/")
        && (buf.read(buf::AUTOINDENT) != 0 || do_si)
    {
        let old = cursor();
        set_cursor_col(comment_end_off as i32);
        if let Some(matched) = crate::upcalls::reovim_upcall_l5e_find_match(0) {
            set_cursor_line(matched.line);
            w.new_indent = current_indent(buf);
        }
        set_cursor(old);
    }
}

/// Opens a line below (`dir` is 1) or above the cursor line and moves the cursor there
/// (`open_line()`). `flags` are the `OPENLINE_` ones, `second` is the indent of a second line of a
/// paragraph; `did_comment` tells whether a comment leader was put in. False when it did not work.
pub fn open_line(dir: i32, flags: i32, second: i32, did_comment: Option<&mut bool>) -> bool {
    let curbuf = super::curbuf();
    let do_si = retired::may_do_si();
    let saved_pi = curbuf.read(buf::PRESERVEINDENT);
    let lnum = cursor().line;
    let mincol = cursor().col + 1;
    let line = cursor_text();
    // The cursor column belongs to no text when auto-format left the cursor on a line that is
    // gone (Virtual Replace mode): such a line is split at its end.
    let line_len = line.len();
    let split = super::column_in(line_len, cursor().col);
    let mut w = Work {
        head: line_len,
        line,
        is_split: false,
        leader: None,
        lead_len: 0,
        new_column: 0,
        new_indent: 0,
        no_si: false,
        truncate: false,
        first_char: 0,
    };
    // Virtual Replace mode: the text of the next line, that the new one takes the place of.
    let mut next = None;
    if reovim_base::live_state::mode_state() & MODE_VREPLACE_FLAG != 0 {
        let line = cursor().line;
        next = Some(if line < reovim_base::editor_globals::orig_line_count() {
            memline::line_text(&memline::ml_get_line_bytes(
                &mut super::curbuf_mut(),
                line + 1,
            ))
            .to_vec()
        } else {
            Vec::new()
        });
        retired::replace_push_nul();
        retired::replace_push_nul();
        retired::replace_push(&w.line[split..]);
        w.line.truncate(split);
        w.head = split;
    } else if reovim_base::live_state::mode_state() & MODE_INSERT != 0 {
        w.is_split = true;
        w.head = split;
        if do_si {
            let tail = &w.line[split..];
            w.first_char = tail.get(skip_white_offset(tail)).copied().unwrap_or(0);
        }
    }
    crate::undo::reovim_undo_clear_line(current());
    reovim_base::editor_globals::set_did_si(false);
    reovim_base::editor_globals::set_ai_col(0);
    w.truncate = dir == retired::FORWARD && reovim_base::editor_globals::did_ai();
    smart(&mut w, curbuf, dir, flags, second, do_si);
    let do_cindent = !reovim_base::live_state::paste()
        && (curbuf.read(buf::CINDENT) != 0 || curbuf.first_byte(buf::INDENTEXPR) != 0)
        && retired::open_cinkeys(dir, retired::linewhite(cursor().line))
        && flags & 64 == 0;
    comment(&mut w, curbuf, dir, flags, do_si, do_cindent, did_comment);
    let mut less_cols = 0;
    let mut less_off = 0;
    let mut moved: &[u8] = &[];
    if w.is_split {
        moved = &w.line[split..];
        if is_normal_replace(reovim_base::live_state::mode_state()) {
            retired::replace_push_nul();
        }
        if curbuf.read(buf::AUTOINDENT) != 0 || flags & 1 != 0 {
            while let [first, rest @ ..] = moved
                && white(*first)
                && !retired::utf_iscomposing_first(char_value(rest))
            {
                if is_normal_replace(reovim_base::live_state::mode_state()) {
                    retired::replace_push(&[*first]);
                }
                moved = rest;
                less_off += 1;
            }
        }
        less_cols = split as i32 + less_off;
    }
    let mut text = Vec::new();
    if w.lead_len > 0 {
        text = w.leader.clone().unwrap_or_default();
        if flags & 16 != 0 && second > 0 {
            let padding = (second - (w.new_indent + text.len() as i32)).max(0);
            text.resize(text.len() + padding as usize, b' ');
            less_cols -= padding;
            w.new_column += padding;
        }
        reovim_base::editor_globals::set_did_ai(true);
        less_cols -= w.lead_len;
    } else {
        reovim_base::editor_globals::set_end_comment_pending(0);
    }
    text.reserve_exact(moved.len() + 1);
    text.extend_from_slice(moved);
    reovim_base::editor_globals::set_curbuf_splice_pending(
        reovim_base::editor_globals::curbuf_splice_pending() + 1,
    );
    let old = cursor();
    let old_flags = reovim_base::live_state::command_modifiers();
    let result = 'edit: {
        if dir != retired::FORWARD {
            if reovim_base::live_state::current_buffer().is_some_and(|buffer| {
                buffer.has_type(reovim_base::typed_refs::BufferTypeKind::Prompt)
                    && buffer
                        .mark_position(reovim_base::buffer_marks::BufferMark::PROMPT)
                        .line
                        == cursor().line
            }) {
                let prompt = curbuf.read_cstr(buf::PROMPT_TEXT);
                let prefix = prompt.as_deref().unwrap_or(c"% ").to_bytes();
                let mut buffer = super::curbuf_mut();
                let without = memline::change_line_bytes(&mut buffer, cursor().line, |line| {
                    line.starts_with(prefix).then(|| {
                        line.copy_within(prefix.len().., 0);
                        memline::line_text(line).to_vec()
                    })
                });
                if let Some(without) = without.flatten() {
                    reovim_base::live_state::set_command_modifiers(
                        reovim_base::live_state::command_modifiers() | 2048,
                    );
                    memline::replace_current_line(cursor().line, &without);
                    text.splice(..0, prefix.iter().copied());
                }
            }
            set_cursor_line(cursor().line - 1);
        }
        let mut appended;
        if reovim_base::live_state::mode_state() & MODE_VREPLACE_FLAG == 0
            || old.line >= reovim_base::editor_globals::orig_line_count()
        {
            text.push(0);
            if !memline::append_current_terminated(cursor().line, &text) {
                break 'edit false;
            }
            retired::mark_adjust(cursor().line + 1, i32::MAX, 1, 0, 0);
            appended = true;
        } else {
            set_cursor_line(cursor().line + 1);
            if cursor().line
                >= reovim_base::editor_globals::INSSTART.get().line
                    + reovim_base::editor_globals::vr_lines_changed()
            {
                crate::undo::reovim_undo_save_cursor();
                reovim_base::editor_globals::set_vr_lines_changed(
                    reovim_base::editor_globals::vr_lines_changed() + 1,
                );
            }
            memline::replace_current_line(cursor().line, &text);
            views::changed_bytes(CurrentView::get(), cursor().line, 0);
            set_cursor_line(cursor().line - 1);
            appended = false;
        }
        reovim_base::editor_globals::set_inhibit_delete_count(
            reovim_base::editor_globals::inhibit_delete_count() + 1,
        );
        if w.new_indent != 0 || reovim_base::editor_globals::did_si() {
            set_cursor_line(cursor().line + 1);
            if reovim_base::editor_globals::did_si() {
                let sw = retired::get_sw_value(super::curbuf());
                if reovim_base::live_state::shiftround() {
                    w.new_indent -= w.new_indent % sw;
                }
                w.new_indent += sw;
            }
            if super::curbuf().read(buf::COPYINDENT) != 0 {
                retired::copy_indent(w.new_indent, &w.line);
                super::curbuf_mut().write(buf::PRESERVEINDENT, 1);
            } else {
                retired::set_indent(w.new_indent, 10);
            }
            less_cols -= cursor().col;
            reovim_base::editor_globals::set_ai_col(cursor().col);
            if is_normal_replace(reovim_base::live_state::mode_state()) {
                for _ in 0..cursor().col {
                    retired::replace_push_nul();
                }
            }
            w.new_column += cursor().col;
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
        set_cursor(old);
        if dir == retired::FORWARD {
            if w.truncate || reovim_base::live_state::mode_state() & MODE_INSERT != 0 {
                w.line.truncate(super::column_in(line_len, cursor().col));
                if w.truncate && flags & 4 == 0 {
                    w.line.truncate(trim_trailing_white_len(&w.line));
                }
                memline::replace_current_line(cursor().line, &w.line);
                let new_len = w.line.len() as i32;
                let mut removed = 0;
                if new_len < cursor().col {
                    retired::extmark_splice_cols(
                        &mut super::curbuf_mut(),
                        cursor().line - 1,
                        new_len,
                        cursor().col - new_len,
                        0,
                        1,
                    );
                    removed = cursor().col - new_len;
                }
                if appended {
                    let added = mincol - 1 + less_off - less_cols;
                    retired::extmark_splice(
                        &mut super::curbuf_mut(),
                        lnum - 1,
                        mincol - 1 - removed,
                        Extent::in_line(less_off),
                        Extent {
                            rows: 1,
                            cols: added,
                            bytes: (1 + added) as isize,
                        },
                        1,
                    );
                    views::reovim_change_lines(
                        current(),
                        cursor().line,
                        cursor().col,
                        cursor().line + 1,
                        1,
                        true,
                    );
                    appended = false;
                    if flags & 8 != 0 {
                        retired::mark_col_adjust(
                            cursor().line,
                            cursor().col + less_off,
                            1,
                            -less_cols,
                            0,
                        );
                    }
                } else {
                    views::changed_bytes(CurrentView::get(), cursor().line, cursor().col);
                }
            }
            set_cursor_line(old.line + 1);
        }
        if appended {
            let extra = memline::buf_line_len(super::curbuf_mut().as_ref(), cursor().line);
            retired::extmark_splice(
                &mut super::curbuf_mut(),
                cursor().line - 1,
                0,
                Extent::default(),
                Extent {
                    rows: 1,
                    cols: 0,
                    bytes: 1 + extra as isize,
                },
                1,
            );
            views::reovim_change_lines(current(), cursor().line, 0, cursor().line, 1, true);
        }
        reovim_base::editor_globals::set_curbuf_splice_pending(
            reovim_base::editor_globals::curbuf_splice_pending() - 1,
        );
        set_cursor_col(w.new_column);
        update_cursor(|pos| pos.extra = 0);
        let virtual_state = if reovim_base::live_state::mode_state() & MODE_VREPLACE_FLAG != 0 {
            reovim_base::live_state::replace_mode_state(MODE_INSERT)
        } else {
            0
        };
        if !reovim_base::live_state::paste() {
            if w.leader.is_none()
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
        if let Some(next) = &next {
            let cur_line = cursor().line;
            let text = cursor_text();
            memline::replace_current_line(cur_line, next);
            set_cursor_col(0);
            update_cursor(|pos| pos.extra = 0);
            insert_bytes(&text);
        }
        true
    };
    super::curbuf_mut().write(buf::PRESERVEINDENT, saved_pi);
    reovim_base::live_state::set_command_modifiers(old_flags);
    result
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
