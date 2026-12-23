//! Ex autocmd, fold, digraph, tag and path-search controllers.
use super::ranges::cur_window as window;
use super::{
    arguments::check_nextcmd_offset,
    ex_docmd_retired::feature_native as native,
    ranges::Exarg,
    services::{error_buffer, error_capacity, format_single_string_into},
};
use crate::value::mbyte::Position;
use core::{ffi::CStr, ptr, slice};
use native::id;
use reovim_features::ex_command::ExCommand;

/// Pure Safe Rust mapping from an Ex tag command name (`tag`, `tjump`, `tselect`,
/// `tprevious`, `tnext`, `tfirst`, `tlast`, `ltag`, etc.) to `do_tag()` action code.
fn tag_command_kind(name: &[u8]) -> i32 {
    if name.first() == Some(&b'l') {
        return 11;
    }
    match name.get(1).copied().unwrap_or(0) {
        b'j' => 9,
        b's' => 7,
        b'p' | b'N' => 4,
        b'n' => 3,
        b'o' => 2,
        b'f' | b'r' => 5,
        b'l' => 6,
        _ => 1,
    }
}

/// Pure Safe Rust mapping from an Ex include/define search command name (`isearch`,
/// `dsearch`, `ilist`, `dlist`, `ijump`, `djump`, `isplit`, `dsplit`, `psearch`) to
/// `find_pattern_in_path()` action code.
fn findpat_action(command: &[u8]) -> i32 {
    match command.get(2).copied().unwrap_or(0) {
        b'e' => {
            if command.first() == Some(&b'p') {
                2
            } else {
                1
            }
        }
        b'i' => 4,
        b'u' => 2,
        _ => 3,
    }
}

fn skip_ascii_ws(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|&b| !matches!(b, b' ' | b'\t'))
        .unwrap_or(bytes.len())
}

/// Parses an optional `[count][/...]` prefix from `:isearch` / `:dsearch` arguments,
/// returning `(count, arg_offset, whole_word)`.
fn parse_findpat_prefix(arg: &[u8]) -> (i32, usize, bool) {
    let mut count = 1;
    let mut offset = 0;
    if arg.first().is_some_and(u8::is_ascii_digit) {
        let (parsed, consumed) = reovim_base::text::getdigits_i32_bytes(arg, false, 0);
        count = parsed;
        offset = consumed + skip_ascii_ws(&arg[consumed..]);
    }
    let mut whole = true;
    if arg.get(offset) == Some(&b'/') {
        whole = false;
        offset += 1;
    }
    (count, offset, whole)
}

#[derive(Debug, PartialEq, Eq)]
enum FindpatTail {
    TrailingChars { arg_offset: usize },
    NextCmd(Option<usize>),
}

/// Classifies the tail after the closing `/` of `:isearch` / `:dsearch` as either
/// trailing garbage (`E488`) or an optional `|nextcmd` offset.
fn classify_findpat_tail(tail: &[u8]) -> FindpatTail {
    let ws = skip_ascii_ws(tail);
    let after_ws = &tail[ws..];
    let first = after_ws.first().copied().unwrap_or(0);
    if !reovim_base::text::ends_excmd_byte(i32::from(first)) {
        FindpatTail::TrailingChars { arg_offset: ws }
    } else {
        FindpatTail::NextCmd(check_nextcmd_offset(after_ws).map(|off| ws + off))
    }
}

fn fold_pos(line: i32) -> Position {
    Position {
        line,
        col: 1,
        extra: 0,
    }
}

fn preview_height() -> i32 {
    // SAFETY: `'previewheight'` global (`p_pvh`) is initialized on the editor main thread.
    unsafe { *super::navigation::preview_height() as i32 }
}

fn name(e: &Exarg) -> &'static [u8] {
    let name = super::ex_docmd_retired::CMDNAMES.0[e.cmdidx as usize].name;
    // SAFETY: The generated command table stores static NUL-terminated names.
    unsafe { CStr::from_ptr(name.cast()) }.to_bytes()
}

fn tag_command(ex: &Exarg, cmd_name: &[u8]) {
    let command = tag_command_kind(cmd_name);
    let count = if ex.addr_count > 0 { ex.line2 } else { 1 };
    reovim_features::upcall_exports::reovim_upcall_feat_tag_do_tag(
        ex.arg, command, count, ex.forceit, true,
    );
}

pub(crate) fn reovim_ex_autocmd(e: &mut ExCommand<'_>) {
    if reovim_base::editor_globals::secure() != 0 {
        reovim_base::editor_globals::set_secure(2);
        e.set_error(c"E12: Command not allowed in secure mode in current dir or tag search");
    } else if e.cmdidx == id(0) {
        // SAFETY: `arg` is the NUL-terminated argument of the live command.
        unsafe { super::ex_docmd_retired::do_autocmd(e.as_mut_ptr().cast(), e.arg, e.forceit) };
    } else {
        // SAFETY: `arg` is the NUL-terminated argument of the live command.
        unsafe { super::ex_docmd_retired::do_augroup(e.arg, e.forceit != 0) };
    }
}

pub(crate) fn reovim_ex_doautocmd(e: &mut ExCommand<'_>) {
    let mut did = false;
    // SAFETY: Ex command dispatch passes a live `Exarg*` with a NUL-terminated `arg` on the editor main thread.
    unsafe {
        let arg = e.arg;
        let arg_bytes = CStr::from_ptr(arg.cast()).to_bytes();
        let (arg_ptr, modeline) =
            if let Some(offset) = reovim_base::text::strip_nomodeline_prefix(arg_bytes) {
                (arg.add(offset), false)
            } else {
                (arg, true)
            };
        crate::command::ex_docmd_retired::do_doautocmd(arg_ptr, false, &raw mut did);
        if modeline && did {
            crate::value::window::frame::direct::do_modelines(0);
        }
    }
}

pub(crate) fn reovim_ex_fold(e: &mut ExCommand<'_>) {
    if super::ex_docmd_retired::foldManualAllowed(true) == 0 {
        return;
    }
    let (line1, line2) = (e.line1, e.line2);
    super::ex_docmd_retired::foldCreate(window(), fold_pos(line1), fold_pos(line2));
}

pub(crate) fn reovim_ex_foldopen(e: &mut ExCommand<'_>) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    let (line1, line2, cmdidx, forceit) = (e.line1, e.line2, e.cmdidx, e.forceit);
    super::ex_docmd_retired::opFoldRange(
        fold_pos(line1),
        fold_pos(line2),
        i32::from(cmdidx == id(1)),
        forceit,
        false,
    );
}

pub(crate) fn reovim_ex_folddo(e: &mut ExCommand<'_>) {
    let want_folded = e.cmdidx == id(2);
    let win = window();
    for line in e.line1..=e.line2 {
        if super::ex_docmd_retired::hasFolding(win, line, ptr::null_mut(), ptr::null_mut())
            == want_folded
        {
            // SAFETY: The range checks keep `line` inside the current buffer.
            unsafe { super::ex_docmd_retired::ml_setmarked(line) };
        }
    }
    // SAFETY: `arg` is the NUL-terminated argument of the live command.
    unsafe { super::ex_docmd_retired::global_exe(e.arg) };
    // SAFETY: The current buffer is live.
    unsafe { super::ex_docmd_retired::ml_clearmarked() };
}

pub(crate) fn reovim_ex_digraphs(e: &mut ExCommand<'_>) {
    if !e.arg().is_empty() {
        // SAFETY: `arg` is the NUL-terminated argument of the live command.
        unsafe { super::ex_docmd_retired::putdigraph(e.arg) };
    } else {
        // SAFETY: Prints the initialized main-thread digraph table.
        unsafe { super::ex_docmd_retired::listdigraphs(e.forceit != 0) };
    }
}

pub(crate) fn reovim_ex_tag(e: &mut ExCommand<'_>) {
    tag_command(e, name(e));
}

pub(crate) fn reovim_ex_stag(e: &mut ExCommand<'_>) {
    reovim_base::editor_globals::set_postponed_split(-1);

    // SAFETY: The main-thread command modifiers are initialized.
    let (flags, tab) = unsafe { (*super::navigation::split(), *native::split_tab()) };
    reovim_base::editor_globals::set_postponed_split_flags(flags);
    reovim_base::editor_globals::set_postponed_split_tab(tab);
    tag_command(e, name(e).get(1..).unwrap_or_default());
    reovim_base::editor_globals::set_postponed_split_flags(0);

    reovim_base::editor_globals::set_postponed_split_tab(0);
}

pub(crate) fn reovim_ex_ptag(e: &mut ExCommand<'_>) {
    reovim_base::editor_globals::set_g_do_tagpreview(preview_height());
    tag_command(e, name(e).get(1..).unwrap_or_default());
}

pub(crate) fn reovim_ex_findpat(e: &mut ExCommand<'_>) {
    // SAFETY: Reads the initialized main-thread 'magic' option.
    let magic = i32::from(unsafe { crate::options::magic_isset() });
    let action = findpat_action(name(e));
    let (count, offset, whole) = parse_findpat_prefix(e.arg());
    e.advance_arg(offset);
    if !whole {
        // SAFETY: `arg` is NUL-terminated, and `skip_regexp` returns a position inside it.
        let pattern_len = unsafe {
            super::ex_docmd_retired::skip_regexp(e.arg, i32::from(b'/'), magic).offset_from(e.arg)
        } as usize;
        if pattern_len < e.arg().len() {
            let tail = e.split_arg_at(pattern_len);
            match classify_findpat_tail(tail) {
                FindpatTail::TrailingChars { arg_offset } => {
                    trailing_chars_error(&tail[arg_offset..]);
                    e.set_error_ptr(error_buffer());
                }
                FindpatTail::NextCmd(offset) => e.set_next_after_split(offset),
            }
        }
    }
    if e.skip == 0 {
        native::find(
            e.arg,
            0,
            e.arg().len(),
            whole,
            e.forceit == 0,
            if e.cmd().first() == Some(&b'd') { 2 } else { 1 },
            count,
            action,
            e.line1,
            e.line2,
            e.forceit != 0,
            false,
        );
    }
}

fn trailing_chars_error(text: &[u8]) {
    // SAFETY: The shared Ex error buffer holds `error_capacity()` bytes on the main thread.
    let out = unsafe { slice::from_raw_parts_mut(error_buffer(), error_capacity()) };
    format_single_string_into(out, b"E488: Trailing characters: %s", Some(text));
}

pub(crate) fn reovim_ex_psearch(e: &mut ExCommand<'_>) {
    reovim_base::editor_globals::set_g_do_tagpreview(preview_height());
    reovim_ex_findpat(e);
    reovim_base::editor_globals::set_g_do_tagpreview(0);
}

pub(crate) fn reovim_ex_checkpath(e: &mut ExCommand<'_>) {
    let forceit = e.forceit != 0;
    native::find(
        ptr::null_mut(),
        0,
        0,
        false,
        false,
        3,
        1,
        if forceit { 4 } else { 1 },
        1,
        i32::MAX,
        forceit,
        false,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_command_kind_classifies_all_tag_commands_safely() {
        assert_eq!(tag_command_kind(b"ltag"), 11);
        assert_eq!(tag_command_kind(b"tjump"), 9);
        assert_eq!(tag_command_kind(b"tselect"), 7);
        assert_eq!(tag_command_kind(b"tprevious"), 4);
        assert_eq!(tag_command_kind(b"tNext"), 4);
        assert_eq!(tag_command_kind(b"tnext"), 3);
        assert_eq!(tag_command_kind(b"pop"), 2);
        assert_eq!(tag_command_kind(b"tfirst"), 5);
        assert_eq!(tag_command_kind(b"trewind"), 5);
        assert_eq!(tag_command_kind(b"tlast"), 6);
        assert_eq!(tag_command_kind(b"tag"), 1);
        assert_eq!(tag_command_kind(b""), 1);
    }

    #[test]
    fn findpat_action_classifies_search_list_jump_and_split() {
        assert_eq!(findpat_action(b"isearch"), 1);
        assert_eq!(findpat_action(b"psearch"), 2);
        assert_eq!(findpat_action(b"ilist"), 4);
        assert_eq!(findpat_action(b"ijump"), 2);
        assert_eq!(findpat_action(b"isplit"), 3);
        assert_eq!(findpat_action(b""), 3);
    }

    #[test]
    fn parse_findpat_prefix_handles_count_whitespace_and_slash() {
        assert_eq!(parse_findpat_prefix(b""), (1, 0, true));
        assert_eq!(parse_findpat_prefix(b"foo"), (1, 0, true));
        assert_eq!(parse_findpat_prefix(b"/pat/"), (1, 1, false));
        assert_eq!(parse_findpat_prefix(b"3foo"), (3, 1, true));
        assert_eq!(parse_findpat_prefix(b"12  \t/pat/"), (12, 6, false));
    }

    #[test]
    fn classify_findpat_tail_distinguishes_trailing_chars_and_nextcmd() {
        assert_eq!(classify_findpat_tail(b""), FindpatTail::NextCmd(None));
        assert_eq!(classify_findpat_tail(b"  \t"), FindpatTail::NextCmd(None));
        assert_eq!(
            classify_findpat_tail(b" \" comment"),
            FindpatTail::NextCmd(None)
        );
        assert_eq!(
            classify_findpat_tail(b"  | echo 1"),
            FindpatTail::NextCmd(Some(3))
        );
        assert_eq!(
            classify_findpat_tail(b"  foo"),
            FindpatTail::TrailingChars { arg_offset: 2 }
        );
    }
}
