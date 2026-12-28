//! Completion context parsing and display borrow the native expansion state.
pub mod builtins;
pub mod command_line;
pub mod ex_getln_retired;
pub mod retired;
use crate::options::{GivenValue, OptionKind, field, ids};
use crate::safe_facade::{DictRef, ListRef, TypvalKind, TypvalMut, TypvalRef};
use crate::unicode::{CHARTAB, CharTable};
use crate::value::TypedPayload;
use crate::value::event::EventScope;
use crate::value::ex_command::ExCommand;
use crate::value::window::host::{
    curbuf_live, curbuf_live_mut, curwin_live, curwin_live_mut, lastwin_live, windows_live_iter,
};
use command_line::{CommandColor, CommandLine, entered_c_string};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::arena::WindowId;
use reovim_base::buffer_store::BufferNumber;
use reovim_base::command_text::EnteredText;
use reovim_base::command_window;
use reovim_base::expand::{self, Expand};
use reovim_base::found_names::{FoundNames, NameMatches};
use reovim_base::menu_items::MenuItems;
use reovim_base::option_text::OptionText;
use reovim_base::paths;
use reovim_state::typed_refs::{LiveBuffer, LiveBufferMut, LiveWindow, LiveWindowMut, buf, win};
use std::borrow::Cow;
use std::cell::RefCell;
use std::ffi::CString;
use std::rc::Rc;

#[inline]
fn empty_garray() -> crate::garray::GArray {
    crate::garray::GArray {
        len: 0,
        maxlen: 0,
        itemsize: 0,
        growsize: 0,
        data: ptr::null_mut(),
    }
}

pub(crate) fn reovim_cmdline_fuzzy_completion_supported(xp: &Expand) -> bool {
    let current = xp.context.get();
    !crate::options::host::fuzzy_blocked_contexts().contains(&current)
        && reovim_base::editor_globals::WOP_FLAGS.intersects(crate::options::WILDOPTION_FUZZY)
}
fn fuzzy_complete(text: &CStr) -> bool {
    reovim_base::editor_globals::WOP_FLAGS.intersects(crate::options::WILDOPTION_FUZZY)
        && !text.is_empty()
}
fn skip_wildmenu_char(xp: &Expand, text: &[u8]) -> usize {
    let current = xp.context.get();
    let menu = current == expand::MENUS || current == expand::MENUNAMES;
    let first = text.first().copied().unwrap_or(0);
    let second = text.get(1).copied().unwrap_or(0);
    let third = text.get(2).copied().unwrap_or(0);
    if (first == b'\\'
        && reovim_base::text::rem_backslash(&[first, second])
        && current != expand::HELP
        && current != expand::PATTERN_IN_BUF)
        || (menu && (first == b'\t' || (first == b'\\' && second != 0)))
    {
        if xp.shell.get()
            && crate::options::retired::csh_like_shell() != 0
            && second == b'\\'
            && third == b'!'
        {
            return 2;
        }
        return 1;
    }
    0
}
fn wildmenu_match_len(xp: &Expand, mut text: &[u8]) -> i32 {
    let current = xp.context.get();
    if (current == expand::MENUS || current == expand::MENUNAMES)
        && crate::options::host::menu_separator(text)
    {
        return 1;
    }
    let mut width = 0;
    while !text.is_empty() {
        let skip = skip_wildmenu_char(xp, text);
        text = text.get(skip..).unwrap_or_default();
        if text.is_empty() {
            break;
        }
        let size = reovim_base::mbyte::cluster_len(text).max(1);
        let step = size.min(text.len());
        width += crate::value::mbyte::first_cells(&text[..step]);
        text = &text[step..];
    }
    width
}
/// Where the last part of the path `text` starts. A separator at the end belongs to that part,
/// except when `eager`.
fn tail_start(text: &[u8], eager: bool) -> usize {
    let (mut tail, mut at, mut separator) = (0, 0, false);
    while let Some(&byte) = text.get(at) {
        if byte == b'/' {
            if eager {
                tail = at + 1;
            } else {
                separator = true;
            }
        } else if separator {
            tail = at;
            separator = false;
        }
        at += cluster_length(&text[at..]);
    }
    tail
}
/// The part of the match `name` that is shown: all of it, or its last path component.
fn shown_name(name: &CStr, tail: bool) -> &CStr {
    if tail {
        cstr_tail(name, tail_start(name.to_bytes(), false))
    } else {
        name
    }
}
pub(crate) fn reovim_expand_showtail(xp: &Expand) -> bool {
    let current = xp.context.get();
    if current != expand::FILES && current != expand::SHELLCMD && current != expand::DIRECTORIES {
        return false;
    }
    let Some(pattern) = xp.pattern() else {
        return false;
    };
    let text = pattern.to_bytes();
    let tail = crate::paths::native::path_tail_slice(text);
    let prefix_len = text.len() - tail.len();
    if prefix_len == 0 {
        return false;
    }
    let mut at = 0;
    while at < prefix_len {
        let first = text[at];
        let second = text.get(at + 1).copied().unwrap_or(0);
        if first == b'\\' && reovim_base::text::rem_backslash(&[first, second]) {
            at += 2;
        } else if matches!(first, b'*' | b'?' | b'[') {
            return false;
        } else {
            at += 1;
        }
    }
    true
}
pub(crate) fn reovim_get_filetypecmd_arg(_xp: &reovim_base::expand::Expand, index: i32) -> *mut u8 {
    if index < 0 {
        return ptr::null_mut();
    }
    let all = [
        c"indent".as_ptr(),
        c"plugin".as_ptr(),
        c"on".as_ptr(),
        c"off".as_ptr(),
    ];
    let entries: &[*const core::ffi::c_char] =
        match crate::completion::retired::completion_selector(0) {
            0 => &all,
            1 => &all[1..],
            2 => &[all[0], all[2], all[3]],
            3 => &all[2..],
            _ => return ptr::null_mut(),
        };
    entries
        .get(index as usize)
        .copied()
        .unwrap_or(ptr::null())
        .cast_mut()
        .cast()
}

pub(crate) fn reovim_get_breakadd_arg(_xp: &reovim_base::expand::Expand, index: i32) -> *mut u8 {
    if !(0..=3).contains(&index) {
        return ptr::null_mut();
    }
    let values = [
        c"expr".as_ptr(),
        c"file".as_ptr(),
        c"func".as_ptr(),
        c"here".as_ptr(),
    ];
    let selector = crate::completion::retired::completion_selector(1);
    let position = if selector == 0 {
        index
    } else if (selector == 1 && index <= 2) || (selector != 1 && index <= 1) {
        index + 1
    } else {
        return ptr::null_mut();
    };
    values[position as usize].cast_mut().cast()
}

pub(crate) extern "C" fn reovim_map_wildopts_to_ewflags(options: i32) -> i32 {
    let mut flags = 1;
    for (option, flag) in [
        (1, 4),
        (0x10, 8),
        (0x20, 0x10),
        (0x40, 0x20),
        (0x800, 0x200),
        (0x200, 0x1000),
    ] {
        if options & option != 0 {
            flags |= flag;
        }
    }
    flags
}

/// The rest of `text` from byte `offset` on.
fn cstr_tail(text: &CStr, offset: usize) -> &CStr {
    CStr::from_bytes_with_nul(&text.to_bytes_with_nul()[offset..])
        .expect("a CStr suffix holds exactly its terminating NUL")
}

/// Offset of the first byte after the `/pattern/flags` at the start of `text`, if it is complete.
fn skip_vimgrep_pattern(text: &CStr) -> Option<usize> {
    crate::upcalls_l4_eval::reovim_upcall_l4e_vimgrep_pattern(text, false).map(|found| found.next)
}

/// Bytes in the first character of `text` with the characters that combine with it.
#[inline]
fn cluster_length(text: &[u8]) -> usize {
    match text {
        [] => 0,
        [a, rest @ ..] if *a < 0x80 && rest.first().is_none_or(|b| *b < 0x80) => 1,
        _ => crate::grapheme::cluster_len_slice::<false>(
            text,
            reovim_base::live_state::arabic_shaping(),
            |a, b, state| reovim_base::utf8proc::grapheme_break_stateful(a, b, Some(state)),
        ),
    }
}

/// Skips leading ASCII spaces and tabs in `input`, returning the index of the first non-blank byte.
fn skip_ascii_blanks(input: &[u8], mut index: usize) -> usize {
    while index < input.len() && matches!(input[index], b' ' | b'\t') {
        index += 1;
    }
    index
}

/// Parses `:filetype` completion arguments into `(pattern_offset, selector)`.
pub(crate) fn parse_filetype_cmd_context(input: &[u8]) -> (usize, i32) {
    let mut index = skip_ascii_blanks(input, 0);
    if index >= input.len() {
        return (0, 0);
    }
    let mut value = 0;
    loop {
        if input[index..].starts_with(b"plugin") {
            value |= 1;
            index = skip_ascii_blanks(input, index + 6);
        } else if input[index..].starts_with(b"indent") {
            value |= 2;
            index = skip_ascii_blanks(input, index + 6);
        } else {
            break;
        }
    }
    let selector = match value & 3 {
        3 => 3,
        1 => 2,
        2 => 1,
        _ => 0,
    };
    (index, selector)
}

/// Completion context resolved from a `:breakadd` / `:breakdel` argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BreakaddContext {
    Default,
    Nothing,
    Files,
    UserFunc,
    Expression,
}

/// Parses `:breakadd` / `:breakdel` arguments into `(context, pattern_offset)`.
pub(crate) fn parse_breakadd_cmd_context(input: &[u8]) -> (BreakaddContext, usize) {
    let mut index = skip_ascii_blanks(input, 0);
    if index >= input.len() {
        return (BreakaddContext::Default, 0);
    }
    let sub = &input[index..];
    if sub.starts_with(b"file ") || sub.starts_with(b"func ") {
        let is_file = sub.starts_with(b"file");
        index = skip_ascii_blanks(input, index + 4);
        if index < input.len() && input[index].is_ascii_digit() {
            while index < input.len() && input[index].is_ascii_digit() {
                index += 1;
            }
            if index >= input.len() || input[index] != b' ' {
                return (BreakaddContext::Nothing, 0);
            }
            index = skip_ascii_blanks(input, index);
        }
        let kind = if is_file {
            BreakaddContext::Files
        } else {
            BreakaddContext::UserFunc
        };
        (kind, index)
    } else if sub.starts_with(b"expr ") {
        (
            BreakaddContext::Expression,
            skip_ascii_blanks(input, index + 5),
        )
    } else {
        (BreakaddContext::Default, 0)
    }
}

pub(crate) fn reovim_set_context_in_filetype_cmd(xp: &Expand, argument: &CStr) {
    let (offset, selector) = parse_filetype_cmd_context(argument.to_bytes());
    crate::completion::retired::set_completion_selector(0, selector);
    xp.complete(expand::FILETYPECMD, argument, offset);
}
pub(crate) fn reovim_set_context_in_breakadd_cmd(xp: &Expand, argument: &CStr, command: i32) {
    xp.complete(expand::BREAKPOINT, argument, 0);
    let [breakadd, breakdel] = crate::options::retired::COMPLETION_COMMANDS;
    let selector = if command == breakadd {
        0
    } else if command == breakdel {
        1
    } else {
        2
    };
    crate::completion::retired::set_completion_selector(1, selector);
    match parse_breakadd_cmd_context(argument.to_bytes()) {
        (BreakaddContext::Default, _) => {}
        (BreakaddContext::Nothing, _) => xp.context.set(expand::NOTHING),
        (BreakaddContext::Files, offset) => xp.complete(expand::FILES, argument, offset),
        (BreakaddContext::UserFunc, offset) => xp.complete(expand::USER_FUNC, argument, offset),
        (BreakaddContext::Expression, offset) => xp.complete(expand::EXPRESSION, argument, offset),
    }
}

/// `argument` is the text after the "++" of `:edit ++ff=unix`.
fn set_context_in_argopt(xp: &Expand, argument: &CStr) {
    let value = argument.to_bytes().iter().position(|&c| c == b'=');
    xp.complete(expand::ARGOPT, argument, value.map_or(0, |index| index + 1));
}
/// Completion context resolved from a `:language` argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LangCmdContext {
    Language,
    Locales(usize),
    Nothing,
}

/// Parses `:language` arguments into a `LangCmdContext`.
pub(crate) fn parse_lang_cmd_context(input: &[u8]) -> LangCmdContext {
    let Some(end) = input.iter().position(|&b| matches!(b, b' ' | b'\t')) else {
        return LangCmdContext::Language;
    };
    let prefix = &input[..end];
    if [b"messages".as_slice(), b"ctype", b"time", b"collate"]
        .iter()
        .any(|word| word.starts_with(prefix))
    {
        LangCmdContext::Locales(skip_ascii_blanks(input, end))
    } else {
        LangCmdContext::Nothing
    }
}

/// Completion context resolved from an `:unlet` argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UnletCmdContext {
    pub is_env: bool,
    pub offset: usize,
}

/// Parses `:unlet` arguments to locate the variable/env-var pattern.
pub(crate) fn parse_unlet_cmd_context(input: &[u8]) -> UnletCmdContext {
    let start = input.iter().rposition(|&b| b == b' ').map_or(0, |i| i + 1);
    if input.get(start) == Some(&b'$') {
        UnletCmdContext {
            is_env: true,
            offset: start + 1,
        }
    } else {
        UnletCmdContext {
            is_env: false,
            offset: start,
        }
    }
}

/// Returns the byte offset immediately after a `:global`/`:vglobal` delimited pattern.
pub(crate) fn find_cmd_after_global_offset(input: &[u8]) -> Option<usize> {
    let &delimiter = input.first()?;
    let mut index = 1;
    while index < input.len() && input[index] != delimiter {
        if input[index] == b'\\' && index + 1 < input.len() {
            index += 1;
        }
        index += 1;
    }
    (index < input.len()).then_some(index + 1)
}

fn set_context_in_lang_cmd(xp: &Expand, argument: &CStr) {
    match parse_lang_cmd_context(argument.to_bytes()) {
        LangCmdContext::Language => xp.complete(expand::LANGUAGE, argument, 0),
        LangCmdContext::Locales(offset) => xp.complete(expand::LOCALES, argument, offset),
        LangCmdContext::Nothing => xp.context.set(expand::NOTHING),
    }
}
fn set_context_in_unlet_cmd(xp: &Expand, argument: &CStr) {
    let parsed = parse_unlet_cmd_context(argument.to_bytes());
    let context = if parsed.is_env {
        expand::ENV_VARS
    } else {
        expand::USER_VARS
    };
    xp.complete(context, argument, parsed.offset);
}
/// Parses `:scriptnames` arguments, returning `None` when a leading digit selects a script ID.
pub(crate) fn parse_scriptnames_arg(input: &[u8]) -> Option<usize> {
    let offset = skip_ascii_blanks(input, 0);
    if input.get(offset).is_some_and(u8::is_ascii_digit) {
        None
    } else {
        Some(offset)
    }
}

/// Result of parsing a `:isearch`/`:dsearch`/`:ilist`/`:dlist` argument tail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IsearchCmdAfter {
    Incomplete,
    ResetContext,
    NextCommand(usize),
}

/// Parses `:isearch`-family arguments to find any chained command after `/pattern/`.
pub(crate) fn parse_cmd_after_isearch(input: &[u8]) -> IsearchCmdAfter {
    let mut index = input.iter().take_while(|b| b.is_ascii_digit()).count();
    index = skip_ascii_blanks(input, index);
    if input.get(index) != Some(&b'/') {
        return IsearchCmdAfter::Incomplete;
    }
    index += 1;
    while index < input.len() && input[index] != b'/' {
        if input[index] == b'\\' && index + 1 < input.len() {
            index += 1;
        }
        index += 1;
    }
    if index >= input.len() {
        return IsearchCmdAfter::Incomplete;
    }
    let after = skip_ascii_blanks(input, index + 1);
    if matches!(input.get(after), Some(b'|' | b'"' | b'\n')) {
        IsearchCmdAfter::NextCommand(after)
    } else {
        IsearchCmdAfter::ResetContext
    }
}

/// Finds the offset of the next chained command (`|`, `"`, `#`) after an optional delimited replacement.
pub(crate) fn find_cmd_after_delimited_rhs_offset(input: &[u8], delimiter: u8) -> Option<usize> {
    let mut index = 0;
    if delimiter != 0 && input.first() == Some(&delimiter) {
        index += 1;
        while index < input.len() && input[index] != delimiter {
            if input[index] == b'\\' && index + 1 < input.len() {
                index += 1;
            }
            index += 1;
        }
        if index < input.len() {
            index += 1;
        }
    }
    while index < input.len() && !matches!(input[index], b'|' | b'"' | b'#') {
        index += 1;
    }
    (index < input.len()).then_some(index)
}

fn set_context_in_scriptnames_cmd(xp: &Expand, argument: &CStr) {
    match parse_scriptnames_arg(argument.to_bytes()) {
        Some(offset) => xp.complete(expand::SCRIPTNAMES, argument, offset),
        // A script number completes to nothing.
        None => xp.complete(expand::NOTHING, argument, argument.count_bytes()),
    }
}
/// Offset of the command that follows an `:isearch`-family pattern.
fn find_cmd_after_isearch_cmd(xp: &Expand, argument: &CStr) -> Option<usize> {
    match parse_cmd_after_isearch(argument.to_bytes()) {
        IsearchCmdAfter::Incomplete => None,
        IsearchCmdAfter::ResetContext => {
            xp.context.set(expand::NOTHING);
            None
        }
        IsearchCmdAfter::NextCommand(offset) => Some(offset),
    }
}
/// Offset of the first byte after a pattern that `delimiter` ends, or of the end of `text`.
fn skip_pattern(text: &CStr, delimiter: u8) -> usize {
    // As in C, a delimiter that is no `char` value stops at the end only.
    let delimiter = if delimiter.is_ascii() { delimiter } else { 0 };
    let magic = crate::options::reovim_magic_isset();
    crate::regex::split_pattern(text.to_bytes(), delimiter, magic).end
}
/// Offset of the command that follows `:s/pattern/replacement/`.
fn find_cmd_after_substitute_cmd(argument: &CStr) -> Option<usize> {
    let delimiter = argument.to_bytes().first().copied().unwrap_or(0);
    let mut start = 0;
    if delimiter != 0 {
        let pattern = cstr_tail(argument, 1);
        start = 1 + skip_pattern(pattern, delimiter);
    }
    find_cmd_after_delimited_rhs_offset(&argument.to_bytes()[start..], delimiter)
        .map(|offset| start + offset)
}
/// `name` with a backslash before each character that is in `special`.
fn escaped<'n>(name: Cow<'n, [u8]>, special: &[u8]) -> Cow<'n, [u8]> {
    if name.iter().any(|byte| special.contains(byte)) {
        let arabic = reovim_base::live_state::arabic_shaping();
        Cow::Owned(reovim_base::text_unicode::escape_chars(
            &name, special, b'\\', arabic,
        ))
    } else {
        name
    }
}
/// `name` as an argument of an Ex command that takes a file (`vim_strsave_fnameescape()`). `kind`:
/// 1 for a shell command, 2 for a buffer name.
pub fn escaped_file_name(name: Cow<'_, [u8]>, kind: i32) -> Cow<'_, [u8]> {
    let special: &[u8] = match kind {
        1 => b" \t\n*?[{`$\\%#'\"|!<>();&",
        2 => b" \t\n*?[`$\\%#'\"|!<",
        _ => b" \t\n*?[{`$\\%#'\"|!<",
    };
    let mut name = escaped(name, special);
    if kind == 1 && crate::options::retired::csh_like_shell() != 0 {
        name = escaped(name, b"!");
    }
    if matches!(name.first(), Some(b'>' | b'+')) || *name == *b"-" {
        name.to_mut().insert(0, b'\\');
    }
    name
}
/// Escapes the matches for the command line.
fn escape_matches(xp: &Expand, pattern: &CStr, found: &mut FoundNames) {
    let current = xp.context.get();
    if [
        expand::FILES,
        expand::FILES_IN_PATH,
        expand::SHELLCMD,
        expand::BUFFERS,
        expand::DIRECTORIES,
        expand::DIRS_IN_CDPATH,
    ]
    .contains(&current)
    {
        let kind = if xp.shell.get() {
            1
        } else if current == expand::BUFFERS {
            2
        } else {
            0
        };
        let special: &[u8] = match xp.backslash.replace(0) & (2 | 4) {
            0 => b"",
            2 => b" ",
            4 => b",",
            _ => b" ,",
        };
        // The name of a file that starts with "~" is not the home directory.
        let tilde = pattern.to_bytes().starts_with(b"\\~");
        found.rewrite(|name, text| {
            let name = escaped_file_name(escaped(Cow::Borrowed(name), special), kind);
            if tilde && name.first() == Some(&b'~') {
                text.push(b'\\');
            }
            text.extend_from_slice(&name);
        });
    } else if current == expand::TAGS {
        found.rewrite(|name, text| {
            text.extend_from_slice(&escaped(Cow::Borrowed(name), b"\\|\""));
        });
    }
}
fn change_matches(xp: &Expand, pattern: &CStr, found: &mut FoundNames, options: i32) {
    if options & 2 != 0 {
        tilde_replace(pattern, found);
    }
    if options & 0x80 != 0 {
        escape_matches(xp, pattern, found);
    }
}
/// The text that all names start with. A bell tells that they go on differently.
fn longest_match(xp: &Expand, found: &FoundNames, options: i32) -> CString {
    let Some(first) = found.get(0) else {
        return CString::default();
    };
    if found.len() == 1 {
        return first.to_owned();
    }
    let ignore_case = reovim_base::option_values::FILEIGNORECASE.get()
        && [
            expand::DIRECTORIES,
            expand::FILES,
            expand::SHELLCMD,
            expand::BUFFERS,
        ]
        .contains(&xp.context.get());
    let character = |name: &[u8], at: usize| {
        let text = name.get(at..).unwrap_or_default();
        let (_, character) = reovim_base::utf8::decode_with_length_slice(text);
        if ignore_case {
            crate::value::mbyte::reovim_mb_tolower(character)
        } else {
            character
        }
    };
    let first = first.to_bytes();
    let mut length = 0;
    while length < first.len() {
        let initial = character(first, length);
        if found.iter().any(|name| character(name, length) != initial) {
            if options & 8 == 0 {
                crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(524_288);
            }
            break;
        }
        length += cluster_length(&first[length..]);
    }
    CString::new(&first[..length]).expect("a C string holds no NUL")
}

/// Shortens the home directory in `files` to `~` when `pattern` starts with `~/`.
pub(crate) fn tilde_replace(pattern: &CStr, files: &mut FoundNames) {
    if pattern.to_bytes().starts_with(b"~/") {
        files.rewrite(|file, text| {
            let start = text.len();
            text.resize(start + file.len() + 3, 0);
            let length =
                crate::environment::home::home_replace_into(file, &mut text[start..], true);
            text.truncate(start + length);
        });
    }
}

fn special_char(line: &CommandLine) -> Option<(i8, bool)> {
    let character = line.special_char.get();
    (character != 0).then(|| (character, line.special_shift.get()))
}
pub(crate) fn reovim_text_locked() -> bool {
    reovim_base::editor_globals::cmdwin_type() != 0
        || crate::options::host::expression_map_locked()
        || reovim_base::live_state::textlock() != 0
}
pub(crate) fn reovim_allbuf_locked() -> bool {
    if reovim_base::editor_globals::allbuf_lock() > 0 {
        crate::message::emsg_cstr(crate::options::host::locked_all_buffer_error());
        true
    } else {
        false
    }
}
pub(crate) fn reovim_curbuf_locked() -> bool {
    if curbuf_live().is_some_and(|b| b.read(buf::READ_LOCK) > 0) {
        crate::message::emsg_cstr(crate::options::host::locked_buffer_error());
        true
    } else {
        reovim_allbuf_locked()
    }
}
pub(crate) fn reovim_text_or_buf_locked() -> bool {
    if reovim_text_locked() {
        crate::value::window::eval_retired::text_locked_msg();
        true
    } else {
        reovim_curbuf_locked()
    }
}
/// Lends the command line that is being entered to `read`; none outside command-line mode.
pub(crate) fn with_active_line<R>(read: impl FnOnce(&CommandLine) -> R) -> Option<R> {
    if reovim_base::live_state::mode_state() & crate::options::COMMAND_MODE == 0 {
        return None;
    }
    command_line::with_active(read)
}
pub(crate) extern "C" fn reovim_get_cmdline_type() -> i32 {
    with_active_line(|line| match line.first.get() {
        0 if line.from_input.get() => i32::from(b'@'),
        0 => i32::from(b'-'),
        character => character,
    })
    .unwrap_or(0)
}
/// The text being entered as an allocated C string; null when there is none or it is secret.
pub(crate) fn command_line_c_string() -> *mut u8 {
    if reovim_base::editor_globals::cmdline_star() > 0 {
        return ptr::null_mut();
    }
    with_active_line(CommandLine::text_as_c_string).unwrap_or(ptr::null_mut())
}
/// The column where the first character of `text`, `cells` wide, starts when `column` is next: a wide
/// one that does not fit in the row of `columns` goes to the next row.
#[inline]
fn correct_screencol(text: &[u8], cells: i32, column: i32, columns: i32) -> i32 {
    let wide = || {
        text.first().is_some_and(|&first| first >= 128)
            && cluster_length(text) > 1
            && crate::value::mbyte::first_cells(text) > 1
    };
    if cells > 1 && column % columns + cells > columns && wide() {
        column + 1
    } else {
        column
    }
}
/// The cells of the first character of `text`; it is shown as a star when `star` says so.
#[inline]
fn cells_of(text: &[u8], star: bool) -> i32 {
    if star {
        1
    } else {
        crate::value::mbyte::first_cells(text)
    }
}
/// The rest of the text of the command line from `position` on.
#[inline]
fn text_from(text: &[u8], position: i32) -> &[u8] {
    text.get(position.max(0) as usize..).unwrap_or_default()
}
/// The cells of the character of the text at `position`.
fn cells_at(line: &CommandLine, position: i32) -> i32 {
    let star = reovim_base::editor_globals::cmdline_star() > 0;
    cells_of(text_from(&line.text(), position), star)
}
pub(crate) fn reovim_cmd_screencol(line: &CommandLine, position: i32) -> i32 {
    let mut column = line.indent.get() + i32::from(line.first.get() != 0);
    let mut maximum = i32::MAX;
    if reovim_base::editor_globals::key_typed() {
        maximum = if let Some(window) = reovim_base::command_window::drawn_in() {
            window.view_width().wrapping_mul(window.view_height())
        } else {
            reovim_base::live_state::screen_columns()
                .wrapping_mul(reovim_base::live_state::screen_rows())
        };
        if maximum < 0 {
            maximum = i32::MAX;
        }
    }
    // The text is borrowed once: the width of one character runs nothing that changes it.
    let text = line.text();
    let star = reovim_base::editor_globals::cmdline_star() > 0;
    let columns = reovim_base::live_state::screen_columns();
    let mut rest = &text[..];
    let mut left = line.length.get().min(position);
    while left > 0 {
        let cells = cells_of(rest, star);
        column = correct_screencol(rest, cells, column, columns) + cells;
        if column >= maximum {
            column -= cells;
            break;
        }
        let size = cluster_length(rest).max(1);
        rest = rest.get(size..).unwrap_or_default();
        left -= size as i32;
    }
    column
}
pub(crate) fn reovim_compute_cmdrow() {
    let row = if reovim_base::editor_globals::exmode_active()
        || reovim_base::editor_globals::msg_scrolled() != 0
    {
        reovim_base::live_state::screen_rows() - 1
    } else {
        let window = core::iter::successors(lastwin_live(), |w| w.prev())
            .find(|w| !w.is_floating())
            .expect("at least one non-floating window");
        window.row()
            + window.height()
            + window.hsep()
            + window.status_height()
            + crate::value::window::reovim_global_stl_height()
    };
    reovim_base::editor_globals::set_cmdline_row(
        if row == reovim_base::live_state::screen_rows()
            && reovim_base::option_values::CMDHEIGHT.get() > 0
        {
            row - 1
        } else {
            row
        },
    );
    reovim_base::editor_globals::set_lines_left(reovim_base::editor_globals::cmdline_row());
}
pub(crate) fn reovim_cursorcmd(line: &CommandLine) {
    if reovim_base::editor_globals::cmd_silent() || crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) {
        return;
    }
    let column = line.screen_column.get();
    reovim_base::editor_globals::set_msg_row(
        (reovim_base::editor_globals::cmdline_row()
            + column / reovim_base::live_state::screen_columns())
        .min(reovim_base::live_state::screen_rows() - 1),
    );
    reovim_base::editor_globals::set_msg_col(column % reovim_base::live_state::screen_columns());
    crate::message::reovim_msg_cursor_goto(
        reovim_base::editor_globals::msg_row(),
        reovim_base::editor_globals::msg_col(),
    );
}
pub(crate) fn reovim_gotocmdline(clear: bool) {
    if crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) {
        return;
    }
    crate::value::window::eval_retired::msg_start();
    reovim_base::editor_globals::set_msg_col(0);
    if clear {
        crate::message::reovim_msg_clr_eos();
    }
    crate::message::reovim_msg_cursor_goto(reovim_base::editor_globals::cmdline_row(), 0);
}
pub(crate) fn reovim_draw_cmdline(line: &CommandLine, start: i32, length: i32) {
    if !line.is_active() || !reovim_color_cmdline(line) {
        return;
    }
    if crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) {
        line.special_char.set(0);
        line.redraw_state.set(2);
        return;
    }
    if reovim_base::editor_globals::cmdline_star() > 0 {
        let mut index = 0;
        while index < length {
            crate::message::reovim_msg_putchar(42);
            index += cluster_at(line, start + index);
        }
    } else {
        let count = line.colored.borrow().chunks.len();
        if count != 0 {
            for index in 0..count {
                let Some(chunk) = line.colored.borrow().chunks.get(index).copied() else {
                    break;
                };
                if chunk.end > start {
                    let first = chunk.start.max(start);
                    draw_command_part(line, first, chunk.end - first, chunk.highlight);
                }
            }
        } else {
            draw_command_part(line, start, length, 0);
        }
    }
}
/// Draws `length` bytes of the text from `start` on. Drawing runs no callback that could change the
/// line: with `ext_cmdline`, which `ext_messages` brings along, the line is not drawn here.
fn draw_command_part(line: &CommandLine, start: i32, length: i32, highlight: i32) {
    let text = line.text();
    let rest = text.get(start.max(0) as usize..).unwrap_or_default();
    let part = &rest[..rest.len().min(length.max(0) as usize)];
    crate::message::msg_outtrans_part(part, highlight, false, rest.is_empty());
}
/// Bytes from the start of the character of the text at `position` to `position`.
fn head_offset_at(line: &CommandLine, position: i32) -> i32 {
    crate::value::mbyte::utf_head_off_slice(&line.text(), position.max(0) as usize) as i32
}
/// Bytes in the character of the text at `position`, with the ones that combine with it.
fn cluster_at(line: &CommandLine, position: i32) -> i32 {
    let text = line.text();
    cluster_length(text.get(position.max(0) as usize..).unwrap_or_default()) as i32
}
/// `redrawcmd()` for the other crates, which do not hold the line.
pub(crate) fn reovim_redrawcmd() {
    redraw_command_line(&command_line::current());
}
pub(crate) fn redraw_command_line(line: &CommandLine) {
    if reovim_base::editor_globals::cmd_silent() {
        return;
    }
    if crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) {
        reovim_draw_cmdline(line, 0, line.length.get());
        return;
    }
    if !line.is_active() {
        crate::message::reovim_msg_cursor_goto(reovim_base::editor_globals::cmdline_row(), 0);
        crate::message::reovim_msg_clr_eos();
        return;
    }
    reovim_base::editor_globals::set_redrawing_cmdline(true);
    crate::message::reovim_sb_text_restart_cmdline();
    crate::value::window::eval_retired::msg_start();
    reovim_redrawcmdprompt();
    reovim_base::editor_globals::set_msg_no_more(true);
    reovim_draw_cmdline(line, 0, line.length.get());
    crate::message::reovim_msg_clr_eos();
    reovim_base::editor_globals::set_msg_no_more(false);
    line.screen_column
        .set(reovim_cmd_screencol(line, line.position.get()));
    if let Some((character, shift)) = special_char(line) {
        reovim_putcmdline(line, character, shift);
    }
    reovim_base::editor_globals::set_msg_scroll(0);
    reovim_base::editor_globals::set_skip_redraw(false);
    reovim_base::editor_globals::set_cmdline_was_last_drawn(true);
    reovim_base::editor_globals::set_redrawing_cmdline(false);
}
pub(crate) fn reovim_redrawcmdline() {
    if reovim_base::editor_globals::cmd_silent() {
        return;
    }
    reovim_base::editor_globals::set_need_wait_return(false);
    reovim_compute_cmdrow();
    let line = command_line::current();
    redraw_command_line(&line);
    reovim_cursorcmd(&line);
    crate::options::host::cursor_shape();
}
pub(crate) fn reovim_cmdline_ui_flush() {
    if !crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) {
        return;
    }
    let current = command_line::current();
    let mut level = current.level.get();
    let mut next = Some(current);
    while level > 0
        && let Some(line) = next
    {
        if line.level.get() == level {
            let redraw = line.redraw_state.get();
            line.redraw_state.set(0);
            if redraw == 2 {
                reovim_base::editor_globals::set_cmdline_was_last_drawn(true);
                reovim_ui_ext_cmdline_show(&line);
            } else if redraw == 1 && reovim_base::editor_globals::cmdline_was_last_drawn() {
                crate::upcalls_l6_ui::reovim_upcall_l6u_c_cmdline_pos(
                    i64::from(line.position.get()),
                    i64::from(line.level.get()),
                );
            }
            level -= 1;
        }
        next = line.previous.clone();
    }
}
pub(crate) fn reovim_cmdline_screen_cleared() {
    if !crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) {
        return;
    }
    let lines = crate::completion::ex_getln_retired::cmdline_block_lines();
    if !lines.is_empty() {
        send_cmdline_block_show(&lines);
    }
    let current = command_line::current();
    let mut level = current.level.get() - 1;
    let mut next = current.previous.clone();
    while level > 0
        && let Some(line) = next
    {
        if line.level.get() == level {
            if level != reovim_base::editor_globals::cmdwin_level() {
                line.redraw_state.set(2);
            }
            level -= 1;
        }
        next = line.previous.clone();
    }
    redraw_command_line(&command_line::current());
}
pub(crate) fn reovim_abandon_cmdline(line: &CommandLine) {
    line.clear_text();
    if reovim_base::editor_globals::msg_scrolled() == 0 {
        reovim_compute_cmdrow();
    }
    if !line.one_key.get() {
        crate::message::msg_cstr(c"", 0);
        reovim_base::editor_globals::set_redraw_cmdline(true);
    }
}
/// Replaces the text that is being entered, and puts the cursor at `position` or at the end.
/// False when nothing is being entered.
fn set_cmdline_text(text: &[u8], position: Option<usize>) -> bool {
    let length = text.len() as i32;
    let position = position.map_or(length, |at| at.min(text.len()) as i32);
    let written = with_active_line(|line| {
        line.grow(length + 1);
        line.replace_range(0..line.length.get(), text);
        line.position.set(position);
        line.replaced.set(true);
    });
    if written.is_none() {
        return false;
    }
    ex_getln_retired::set_new_position(position);
    redraw_command_line(&command_line::current());
    reovim_do_autocmd_cmdlinechanged(reovim_get_cmdline_type());
    true
}
/// The command line as it was before a completion changed it.
fn completed_line() -> CString {
    retired::with_original_line(|line| line.clone().unwrap_or_default())
}
/// Lends the matches of `xp` to `read`.
fn with_matches<R>(
    xp: &Expand,
    read: impl FnOnce(&mut dyn ExactSizeIterator<Item = &[u8]>) -> R,
) -> R {
    match xp.matches() {
        Some(found) => read(&mut found.texts()),
        None => read(&mut core::iter::empty()),
    }
}
fn active_completion_context() -> Option<(Rc<Expand>, i32)> {
    let xp = with_active_line(published_expansion)??;
    let mut current = xp.context.get();
    if current == expand::NOTHING {
        reovim_set_expand_context(&xp);
        current = xp.context.get();
        xp.context.set(expand::NOTHING);
    }
    Some((xp, current))
}
pub(crate) fn reovim_cmdline_paste_str(text: &CStr, literally: bool) {
    let bytes = text.to_bytes();
    if literally {
        reovim_put_on_cmdline(&command_line::current(), bytes, true);
        return;
    }
    let mut rest = bytes;
    while let Some(&control) = rest.first() {
        if control == 22 && rest.len() > 1 {
            rest = &rest[1..];
        }
        let (len, character) = reovim_base::utf8::decode_with_length_slice(rest);
        rest = &rest[len..];
        if control == 22
            || matches!(character, 27 | 3 | 13 | 10 | 12)
            || (character == 28 && rest.first() == Some(&14))
        {
            crate::options::host::stuff_character(22);
        }
        crate::options::host::stuff_character(character);
    }
}

fn option_hidden(index: i32) -> bool {
    index != -1 && crate::options::retired::get_option(index).is_hidden()
}
/// Finds the start offset of the last option token in `:set` arguments.
/// Returns `Err(input.len())` when the line ends with an unescaped space.
pub(crate) fn find_set_cmd_token_start(input: &[u8]) -> Result<usize, usize> {
    if input.is_empty() {
        return Err(0);
    }
    let last = input.len() - 1;
    if input[last] == b' ' && (last == 0 || input[last - 1] != b'\\') {
        return Err(input.len());
    }
    let mut pos = last;
    while pos > 0 {
        if input[pos] == b' ' {
            let mut before = pos;
            while before > 0 && input[before - 1] == b'\\' {
                before -= 1;
            }
            if (pos - before) & 1 == 0 {
                return Ok(pos + 1);
            }
        }
        pos -= 1;
    }
    Ok(0)
}

/// Finds the offset after the last unescaped separator (`' '`, `','`, `':'`) inside an option value.
pub(crate) fn find_set_value_tail_offset(
    pattern: &[u8],
    allow_space: bool,
    allow_comma: bool,
    allow_colon: bool,
) -> usize {
    let mut pos = pattern.len();
    while pos > 1 {
        pos -= 1;
        let ch = pattern[pos];
        if matches!(ch, b' ' | b',') || (ch == b':' && allow_colon) {
            let mut before = pos;
            while before > 0 && pattern[before - 1] == b'\\' {
                before -= 1;
            }
            let slashes = pos - before;
            if (ch == b' ' && allow_space && slashes < 3)
                || (ch == b',' && allow_comma && slashes < 2)
                || (ch == b':' && allow_colon)
            {
                return pos + 1;
            }
        }
    }
    0
}

/// Prefix modifier on a `:set` option token (`no` / `inv`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SetOptionPrefix {
    None,
    No,
    Inv,
}

/// Parsed option name target inside a `:set` left-hand side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SetOptionName {
    SpecialKey { end_offset: usize },
    TermCode([u8; 2]),
    Plain { len: usize },
}

/// Parsed `:set` assignment operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SetAssignOp {
    Assign,
    Append,
    Subtract,
}

/// Parsed `:set` left-hand side (`[no|inv]<name>[=|:|-=|+=|^=]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SetCmdLhs {
    pub prefix: SetOptionPrefix,
    pub name_offset: usize,
    pub name: SetOptionName,
    pub assign: Option<(SetAssignOp, usize)>,
}

/// Parses a `:set` token up to any assignment operator (`=`, `:`, `-=`, `+=`, `^=`).
/// Returns `None` if the option name itself is still incomplete (cursor is inside `<...>`, `t_X`, or name).
pub(crate) fn parse_set_cmd_lhs(token: &[u8]) -> Option<SetCmdLhs> {
    let (prefix, name_offset) = if token.starts_with(b"no") {
        (SetOptionPrefix::No, 2)
    } else if token.starts_with(b"inv") {
        (SetOptionPrefix::Inv, 3)
    } else {
        (SetOptionPrefix::None, 0)
    };
    let rest = &token[name_offset..];
    let (name, after_name) = if rest.starts_with(b"<") {
        let gt = rest.iter().position(|&b| b == b'>')?;
        (SetOptionName::SpecialKey { end_offset: gt }, gt + 1)
    } else if rest.starts_with(b"t_") {
        if rest.len() < 4 {
            return None;
        }
        (SetOptionName::TermCode([rest[2], rest[3]]), 4)
    } else {
        let len = rest
            .iter()
            .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'*'))
            .count();
        if len == rest.len() {
            return None;
        }
        (SetOptionName::Plain { len }, len)
    };
    let op_byte = rest.get(after_name).copied().unwrap_or(0);
    let assign = if matches!(op_byte, b'-' | b'+' | b'^') && rest.get(after_name + 1) == Some(&b'=')
    {
        let op = if op_byte == b'-' {
            SetAssignOp::Subtract
        } else {
            SetAssignOp::Append
        };
        Some((op, name_offset + after_name + 2))
    } else if matches!(op_byte, b'=' | b':') {
        Some((SetAssignOp::Assign, name_offset + after_name + 1))
    } else {
        None
    };
    Some(SetCmdLhs {
        prefix,
        name_offset,
        name,
        assign,
    })
}

pub(crate) fn reovim_set_context_in_set_cmd(xp: &Expand, argument: &CStr, option_flags: i32) {
    let text = argument.to_bytes();
    let state = reovim_base::options_consts::option_completion_state();
    state.flags.set(option_flags);
    xp.context.set(expand::SETTINGS);
    let token = match find_set_cmd_token_start(text) {
        Err(offset) => {
            xp.set_pattern(argument, offset);
            return;
        }
        Ok(offset) => offset,
    };
    let Some(lhs) = parse_set_cmd_lhs(&text[token..]) else {
        let prefix_offset = if text[token..].starts_with(b"no") {
            xp.context.set(expand::BOOL_SETTINGS);
            xp.prefix.set(expand::PREFIX_NO);
            2
        } else if text[token..].starts_with(b"inv") {
            xp.context.set(expand::BOOL_SETTINGS);
            xp.prefix.set(expand::PREFIX_INV);
            3
        } else {
            0
        };
        xp.set_pattern(argument, token + prefix_offset);
        return;
    };
    match lhs.prefix {
        SetOptionPrefix::No => {
            xp.context.set(expand::BOOL_SETTINGS);
            xp.prefix.set(expand::PREFIX_NO);
        }
        SetOptionPrefix::Inv => {
            xp.context.set(expand::BOOL_SETTINGS);
            xp.prefix.set(expand::PREFIX_INV);
        }
        SetOptionPrefix::None => {}
    }
    let name = token + lhs.name_offset;
    xp.set_pattern(argument, name);
    let mut flags = 0;
    let mut index = 0;
    let terminal;
    match lhs.name {
        SetOptionName::SpecialKey { .. } => {
            let key = reovim_base::keycodes::get_special_key_code(
                text.get(name + 1..).unwrap_or_default(),
            );
            if key == 0 {
                xp.context.set(expand::NOTHING);
                return;
            }
            terminal = true;
            let [first, second, ..] = key.wrapping_neg().to_le_bytes();
            state.name.set([b't', b'_', first, second]);
        }
        SetOptionName::TermCode([b0, b1]) => {
            terminal = true;
            state.name.set([b't', b'_', b0, b1]);
        }
        SetOptionName::Plain { len } => {
            index = crate::options::lookup::find(&text[name..name + len]);
            if index == -1 || option_hidden(index) {
                xp.context.set(expand::NOTHING);
                return;
            }
            let option = crate::options::retired::get_option(index);
            flags = option.flags();
            if option.kind() == OptionKind::Boolean {
                xp.context.set(expand::NOTHING);
                return;
            }
            terminal = false;
        }
    }
    state.append.set(false);
    let Some((assign_op, value_offset)) = lhs.assign else {
        xp.context.set(expand::UNSUCCESSFUL);
        return;
    };
    if lhs.prefix != SetOptionPrefix::None {
        xp.context.set(expand::UNSUCCESSFUL);
        return;
    }
    let subtract = assign_op == SetAssignOp::Subtract;
    state.append.set(assign_op == SetAssignOp::Append);
    let mut value = token + value_offset;
    state.index.set(if terminal { -1 } else { index });
    xp.set_pattern(argument, value);
    state.start_column.set(xp.start_in_command() as i32);
    match index {
        ids::K_OPT_SYNTAX => {
            xp.context.set(expand::OWNSYNTAX);
            return;
        }
        ids::K_OPT_FILETYPE => {
            xp.context.set(expand::FILETYPE);
            return;
        }
        ids::K_OPT_KEYMAP => {
            xp.context.set(expand::KEYMAP);
            return;
        }
        _ => {}
    }
    // A terminal option has no row.
    let option = (!terminal).then(|| crate::options::retired::get_option(index));
    let has_values = option.is_some_and(|option| option.expand.is_some());
    if subtract {
        xp.context.set(expand::SETTING_SUBTRACT);
        return;
    }
    if has_values {
        xp.context.set(expand::STRING_SETTING);
    } else if value == text.len() {
        xp.context.set(expand::OLD_SETTING);
        return;
    } else {
        xp.context.set(expand::NOTHING);
    }
    if option.is_none_or(|option| option.kind() == OptionKind::Number) {
        return;
    }
    if flags & 1 != 0 {
        let directory = matches!(
            index,
            ids::K_OPT_BACKUPDIR
                | ids::K_OPT_DIRECTORY
                | ids::K_OPT_PATH
                | ids::K_OPT_PACKPATH
                | ids::K_OPT_RUNTIMEPATH
                | ids::K_OPT_CDPATH
                | ids::K_OPT_VIEWDIR
        );
        xp.context.set(if directory {
            expand::DIRECTORIES
        } else {
            expand::FILES
        });
        xp.backslash.set(
            if matches!(index, ids::K_OPT_PATH | ids::K_OPT_CDPATH | ids::K_OPT_TAGS) {
                2
            } else {
                1
            },
        );
        if flags & (1 << 10) != 0 {
            xp.backslash.set(xp.backslash.get() | 4);
        }
    }
    if flags & (1 | (1 << 10) | (1 << 25)) != 0 {
        value += find_set_value_tail_offset(
            &text[value..],
            xp.backslash.get() & 2 != 0,
            flags & (1 << 10) != 0,
            flags & (1 << 25) != 0,
        );
        xp.set_pattern(argument, value);
    }
    if flags & (1 << 13) != 0 {
        value = text.len();
        xp.set_pattern(argument, value);
    }
    if index == ids::K_OPT_SPELLSUGGEST {
        if text[value..].starts_with(b"file:") {
            xp.set_pattern(argument, value + 5);
        } else if has_values {
            xp.context.set(expand::STRING_SETTING);
        }
    }
}

struct LuaNameCache {
    health_names: Vec<CString>,
    health_generation: u32,
    lsp_names: Vec<CString>,
    lsp_generation: u32,
    lsp_line: Vec<u8>,
}

impl LuaNameCache {
    const fn new() -> Self {
        Self {
            health_names: Vec::new(),
            health_generation: 0,
            lsp_names: Vec::new(),
            lsp_generation: 0,
            lsp_line: Vec::new(),
        }
    }
}

thread_local! {
    /// The popup menu of command-line completion, `None` while there is none. A menu can have
    /// no entries: an external UI is shown an empty one, which must be removed like any other.
    static CMDLINE_PUM: RefCell<Option<Rc<MenuItems>>> = const { RefCell::new(None) };
    static LUA_NAME_CACHE: RefCell<LuaNameCache> = const { RefCell::new(LuaNameCache::new()) };
}

/// Pure Safe Rust comparator for completion match byte slices (`<...>` sorts last when `function_sort`).
pub(crate) fn compare_completion_bytes(
    left: &[u8],
    right: &[u8],
    function_sort: bool,
) -> core::cmp::Ordering {
    if function_sort {
        match (left.first() == Some(&b'<'), right.first() == Some(&b'<')) {
            (false, true) => return core::cmp::Ordering::Less,
            (true, false) => return core::cmp::Ordering::Greater,
            _ => {}
        }
    }
    left.cmp(right)
}

/// Pure Safe Rust comparator for fuzzy match metadata.
pub(crate) fn compare_fuzzy_meta(
    a_special: bool,
    a_score: i32,
    a_index: i32,
    b_special: bool,
    b_score: i32,
    b_index: i32,
    function_sort: bool,
) -> core::cmp::Ordering {
    if function_sort && a_special != b_special {
        return a_special.cmp(&b_special);
    }
    b_score.cmp(&a_score).then_with(|| a_index.cmp(&b_index))
}

/// Puts `found` in the order of `ranks`: of each name whether it sorts last, and its score.
fn arrange_by_score(found: &mut FoundNames, ranks: &[(bool, i32)], function_sort: bool) {
    let mut order: Vec<usize> = (0..found.len()).collect();
    order.sort_unstable_by(|&left, &right| {
        let ((left_last, left_score), (right_last, right_score)) = (ranks[left], ranks[right]);
        compare_fuzzy_meta(
            left_last,
            left_score,
            left as i32,
            right_last,
            right_score,
            right as i32,
            function_sort,
        )
    });
    found.arrange(order);
}

/// The options that match, by their full or short name; scored against `fuzzy` when that is given.
fn expand_settings(
    bool_only: bool,
    fuzzy: Option<&CStr>,
    is_match: &mut NameMatches<'_>,
) -> FoundNames {
    let mut found = FoundNames::with_room(32);
    let mut ranks = Vec::new();
    let mut look_at = |name: &CStr, short: Option<&CStr>| {
        if let Some(pattern) = fuzzy {
            let score = crate::upcalls_l4_display::reovim_upcall_l4d_fuzzy_score(
                name.to_bytes(),
                pattern.to_bytes(),
            );
            let Some(score) = score else { return };
            ranks.push((false, score));
        } else if !is_match(name) && !short.is_some_and(&mut *is_match) {
            return;
        }
        found.push(name.to_bytes());
    };
    if !bool_only {
        look_at(c"all", None);
    }
    for index in 0..crate::options::OPTION_COUNT as i32 {
        let option = crate::options::retired::get_option(index);
        if !option_hidden(index) && (!bool_only || option.kind() == OptionKind::Boolean) {
            look_at(option.name, option.short_name);
        }
    }
    if fuzzy.is_some() {
        arrange_by_score(&mut found, &ranks, false);
    }
    found
}
/// The names of `getter` that match, in the order they are shown. With fuzzy completion they are
/// scored against `pattern`; else `matches` decides.
pub fn expand_generic(
    pattern: &CStr,
    xp: &Expand,
    matches: &mut NameMatches<'_>,
    getter: &dyn Fn(&Expand, i32) -> *mut u8,
    escaped: bool,
) -> FoundNames {
    named(pattern, xp, getter, escaped, |name, all| {
        // SAFETY: a getter gives a C string that stays until the next name is asked for.
        let name = unsafe { CStr::from_ptr(name.cast()) };
        (!name.is_empty() && (all || matches(name))).then_some(name)
    })
}
/// `expand_generic`, with a test that takes the C string a getter gave and gives it back when it
/// is not empty and matches, or when all names are wanted. A test that looks at the name before
/// its length saves the length of every other name.
fn named<'n>(
    pattern: &CStr,
    xp: &Expand,
    getter: impl Fn(&Expand, i32) -> *mut u8,
    escaped: bool,
    mut test: impl FnMut(*const u8, bool) -> Option<&'n CStr>,
) -> FoundNames {
    let fuzzy = fuzzy_complete(pattern);
    let current = xp.context.get();
    let function_sort =
        [expand::EXPRESSION, expand::FUNCTIONS, expand::USER_FUNC].contains(&current);
    let has_pattern = xp.pattern_head()[0] != 0;
    let mut found = FoundNames::with_room(32);
    // Of each found name: whether it sorts last, and its score.
    let mut ranks: Vec<(bool, i32)> = Vec::new();
    for index in 0.. {
        let name = getter(xp, index);
        if name.is_null() {
            break;
        }
        let Some(name) = test(name, fuzzy || !has_pattern) else {
            continue;
        };
        let bytes = name.to_bytes();
        if fuzzy {
            let score = if has_pattern {
                crate::upcalls_l4_display::reovim_upcall_l4d_fuzzy_score(bytes, pattern.to_bytes())
            } else {
                Some(0)
            };
            let Some(score) = score else {
                continue;
            };
            ranks.push((bytes[0] == b'<', score));
        }
        if escaped {
            found.push_escaped(bytes, b" \t\\.");
        } else {
            found.push(bytes);
        }
        // A menu name that ends in 1 has a submenu.
        if current == expand::MENUNAMES
            && let Some(last) = found.last_mut().and_then(<[u8]>::last_mut)
            && *last == 1
        {
            *last = b'.';
        }
    }
    if found.is_empty() {
        return found;
    }
    if fuzzy {
        arrange_by_score(&mut found, &ranks, function_sort);
    } else if ![
        expand::MENUNAMES,
        expand::STRING_SETTING,
        expand::MENUS,
        expand::SCRIPTNAMES,
        expand::ARGOPT,
    ]
    .contains(&current)
    {
        found.sort_by(|left, right| compare_completion_bytes(left, right, function_sort));
    }
    crate::options::host::reset_highlight_expansion();
    found
}

pub(crate) fn reovim_cmdline_pum_create(
    line: &CommandLine,
    xp: &Expand,
    found: Rc<FoundNames>,
    show_tail: bool,
    no_select: bool,
) {
    let names = found
        .names()
        .map(|name| shown_name(name, show_tail).to_bytes());
    CMDLINE_PUM.set(Some(Rc::new(MenuItems::plain(names))));
    let mut position = xp.start().unwrap_or(0);
    if show_tail {
        position += tail_start(line.text().get(position..).unwrap_or_default(), no_select);
    }
    let position = position as i32;
    let column = if crate::upcalls_l6_ui::reovim_upcall_l6u_has(0)
        && reovim_base::command_window::drawn_in().is_none()
    {
        position
    } else {
        reovim_cmd_screencol(line, position)
    };
    crate::completion::retired::set_compl_column(column);
}
fn cmdline_pum_exists() -> bool {
    CMDLINE_PUM.with_borrow(Option::is_some)
}
pub(crate) fn reovim_cmdline_pum_display(changed: bool) {
    // The borrow ends before the call: a UI callback may come back here.
    let items = CMDLINE_PUM.with_borrow(|menu| menu.clone().unwrap_or_default());
    crate::upcalls_l6_grid::reovim_upcall_l6g_pum_display(
        items,
        crate::completion::retired::compl_selected(),
        changed,
        crate::completion::retired::compl_column(),
    );
}
pub(crate) fn reovim_cmdline_pum_active() -> bool {
    crate::options::host::popup_visible() && cmdline_pum_exists()
}
pub(crate) fn reovim_cmdline_pum_remove(defer: bool) {
    crate::options::host::popup_undisplay(!defer);
    CMDLINE_PUM.set(None);
}
pub(crate) fn reovim_get_next_or_prev_match(mode: i32, xp: &Expand) -> Option<CString> {
    let found = xp.matches().filter(|found| !found.is_empty())?;
    let count = found.len() as i32;
    let original = xp.original();
    let mut index = xp.selected.get();
    match mode {
        5 => {
            if index == -1 {
                index = count;
            }
            index -= 1;
        }
        4 => index += 1,
        11 | 12 => {
            let mut height = crate::options::host::popup_height();
            if height > 3 {
                height -= 2;
            }
            if mode == 11 {
                index = if index == 0 {
                    -1
                } else if index < 0 {
                    count - 1
                } else {
                    (index - height).max(0)
                };
            } else {
                index = if index == count - 1 {
                    -1
                } else if index < 0 {
                    0
                } else {
                    (index + height).min(count - 1)
                };
            }
        }
        _ => {
            let want = reovim_base::editor_globals::PUM_WANT.get();
            debug_assert!(want.active);
            index = want.item;
        }
    }
    if index < 0 || index >= count {
        index = if original.is_some() {
            -1
        } else if index < 0 {
            count - 1
        } else {
            0
        };
    }
    if reovim_base::option_values::WILDMENU.get() {
        let show_tail = crate::completion::retired::show_tail();
        if cmdline_pum_exists() {
            crate::completion::retired::set_compl_selected(index);
            reovim_cmdline_pum_display(false);
        } else if crate::options::host::completion_use_popup(true) {
            reovim_cmdline_pum_create(
                &command_line::current(),
                xp,
                Rc::clone(&found),
                show_tail,
                false,
            );
            crate::completion::retired::set_compl_selected(index);
            crate::options::host::popup_clear();
            reovim_cmdline_pum_display(true);
        } else {
            reovim_redraw_wildmenu(xp, &found, index, show_tail);
        }
    }
    xp.selected.set(index);
    if index == -1 {
        original.as_deref().cloned()
    } else {
        found.get(index as usize).map(CStr::to_owned)
    }
}
/// Finds what `pattern` completes to. The result is the first match, unless there are several and
/// `mode` asks for one that is free of doubt.
fn start_completion(mode: i32, xp: &Expand, pattern: &CStr, options: i32) -> Option<CString> {
    // While the search runs, and after one that failed, the list is there and empty.
    xp.set_matches(FoundNames::default());
    let mut found = expand_from_context(xp, pattern, options)?;
    if found.is_empty() {
        if options & 0x40 == 0 {
            crate::message::semsg_fmt(
                c"E480: No match: %s",
                &[crate::message::FormatArg::Str(pattern)],
            );
        }
        return None;
    }
    change_matches(xp, pattern, &mut found, options);
    let mut result = None;
    if !matches!(mode, 6..=8) {
        let mut non_suffix = found.len();
        let current = xp.context.get();
        if (current == expand::FILES || current == expand::DIRECTORIES) && found.len() > 1 {
            // The matches with a 'suffixes' suffix are at the end.
            let suffixes = reovim_base::option_values::SUFFIXES.read();
            non_suffix = found
                .iter()
                .take(2)
                .filter(|name| crate::paths::native::has_listed_suffix(name, suffixes.to_bytes()))
                .count();
        }
        if non_suffix != 1 {
            if options & 0x40 == 0 {
                crate::message::emsg_cstr(c"E77: Too many file names");
            } else if options & 8 == 0 {
                crate::options::host::completion_beep_flush();
            }
        }
        if non_suffix == 1 || mode != 2 {
            result = found.get(0).map(CStr::to_owned);
        }
    }
    xp.set_matches(found);
    result
}
/// Does one step of the completion `xp`, which `mode` (`WILD_*`) names. `original` is the text that
/// the match replaces. The result is the text for the command line, or none.
pub(crate) fn expand_one(
    xp: &Expand,
    pattern: &CStr,
    original: Option<CString>,
    options: i32,
    mode: i32,
) -> Option<CString> {
    if matches!(mode, 4 | 5 | 11 | 12 | 13) {
        return reovim_get_next_or_prev_match(mode, xp);
    }
    let mut result = match (mode, usize::try_from(xp.selected.get())) {
        (10, Ok(index)) => xp
            .matches()
            .and_then(|found| found.get(index).map(CStr::to_owned)),
        (9 | 10, _) => Some(xp.original().as_deref().cloned().unwrap_or_default()),
        _ => None,
    };
    if xp.file_count() != -1 && !matches!(mode, 6 | 7) {
        xp.clear_matches();
        if cmdline_pum_exists() {
            reovim_cmdline_pum_remove(false);
        }
    }
    xp.selected.set(if options & 0x4000 != 0 { -1 } else { 0 });
    if mode == 1 {
        return None;
    }
    if xp.file_count() == -1 && !matches!(mode, 10 | 9) {
        xp.set_original(original);
        result = start_completion(mode, xp, pattern, options);
    }
    if let Some(found) = xp.matches().filter(|found| !found.is_empty()) {
        if mode == 7 {
            result = Some(longest_match(xp, &found, options));
            xp.selected.set(-1);
        }
        if mode == 6 && !reovim_base::editor_globals::got_int() {
            let prefix: &[u8] = match xp.prefix.get() {
                1 => b"no",
                2 => b"inv",
                _ => b"",
            };
            let separator = if options & 4 != 0 { b'\n' } else { b' ' };
            let names: Vec<&[u8]> = found.texts().collect();
            result =
                CString::from_vec_with_nul(join_matches_with_prefix(&names, prefix, separator))
                    .ok();
        }
    }
    if matches!(mode, 2 | 6) {
        xp.clear_matches();
    }
    result
}
/// What `pattern` expands to in a completion that nothing else takes part in: the text that
/// `mode` asks for.
pub(crate) fn expand_text(
    context: i32,
    pattern: &CStr,
    options: i32,
    mode: i32,
) -> Option<CString> {
    expand_one(&Expand::of(context), pattern, None, options, mode)
}
/// The files that `pattern` matches, or `None` when the search fails. `flags`: the `EW_` ones.
pub fn expand_files(pattern: &CStr, flags: i32) -> Option<FoundNames> {
    crate::paths::native::gen_expand_wildcards(&[pattern], flags)
}

/// The directory that `pattern` stands for, or `None` when it stands for none or for more than one.
pub fn expand_directory(pattern: &CStr) -> Option<std::ffi::CString> {
    // `WILD_LIST_NOTFOUND | WILD_SILENT` and `WILD_EXPAND_FREE`.
    expand_text(expand::DIRECTORIES, pattern, 1 | 64, 2)
}
/// Calls `receive` once with everything `pattern` matches in a completion of its own.
pub(crate) fn expand_matches(
    context: i32,
    pattern: &CStr,
    options: i32,
    receive: &mut crate::upcalls_features::ReceiveMatches<'_>,
) {
    let xp = Expand::of(context);
    expand_one(&xp, pattern, None, options, 8);
    with_matches(&xp, receive);
}
/// Finds what `text` completes to at byte `column` (`set_cmd_context()` without the command line).
pub fn set_text_context(xp: &Expand, text: &CStr, column: usize) {
    let seen = xp.begin(text.to_bytes(), column);
    set_command_context(xp, &seen);
    xp.column.set(column as i32);
}
/// What the last command in `seen` completes to.
fn set_command_context(xp: &Expand, seen: &CStr) {
    let mut start = Some(0);
    while let Some(offset) = start {
        start = set_one_cmd_context(xp, cstr_tail(seen, offset)).map(|next| offset + next);
    }
}
/// The context of the command line at its cursor. `use_line`: the line may be an expression or the
/// answer to `input()`, not a command.
fn set_line_context(xp: &Expand, line: &CommandLine, use_line: bool) {
    let position = line.position.get();
    let seen = xp.begin(&line.text(), position as usize);
    // The range parser of `:s` and the like reads the command line itself, up to its NUL.
    let after = line.replace_byte(position, 0);
    if use_line && line.first.get() == 61 {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_set_context_for_expr(
            xp,
            &seen,
            crate::value::window::COMMAND_SIZE,
        );
    } else if use_line && line.from_input.get() {
        set_input_context(xp, line);
        if xp.context.get() == expand::SHELLCMDLINE {
            let mut current = expand::SHELLCMDLINE;
            set_context_for_wildcard_arg(xp, &seen, false, &mut current);
        }
    } else {
        set_command_context(xp, &seen);
    }
    xp.column.set(position);
    line.replace_byte(position, after);
}
/// The completion that `input()` asked for, with the whole line as its pattern.
fn set_input_context(xp: &Expand, line: &CommandLine) {
    xp.context.set(line.input_context.get());
    xp.set_start(0);
    xp.set_argument(line.input_argument.borrow().as_deref());
}
pub(crate) fn reovim_set_expand_context(xp: &Expand) {
    let line = command_line::current();
    let character = line.first.get();
    if matches!(character, 47 | 63) && crate::completion::retired::may_expand_pattern() {
        xp.context.set(expand::PATTERN_IN_BUF);
        xp.search_direction
            .set(if character == 47 { 1 } else { -1 });
        let position = line.position.get() as usize;
        xp.begin(&line.text(), position);
        xp.set_start(0);
        xp.pattern_length.set(position);
        reovim_base::editor_globals::set_search_first_line(0);
        return;
    }
    if !matches!(character, 58 | 62 | 61) && !line.from_input.get() {
        xp.context.set(expand::NOTHING);
        return;
    }
    set_line_context(xp, &line, true);
}
/// What the pattern of `xp`, up to byte `column` of its text, completes to; the context as an error
/// when that has nothing to complete.
pub fn expand_command_line(xp: &Expand, column: usize) -> Result<FoundNames, i32> {
    let current = xp.context.get();
    if current == crate::options::EXPAND_UNSUCCESSFUL {
        crate::options::host::completion_beep_flush();
        return Err(current);
    }
    let Some(pattern) = xp.pattern().filter(|_| current != expand::NOTHING) else {
        return Err(expand::NOTHING);
    };
    let length = column.saturating_sub(xp.start().unwrap_or(0));
    xp.pattern_length.set(length);
    let options = 0x10
        | 0x40
        | if reovim_base::option_values::WILDIGNORECASE.get() {
            0x100
        } else {
            0
        };
    let found = if reovim_cmdline_fuzzy_completion_supported(xp) {
        expand_from_context(xp, &pattern, options)
    } else {
        let typed = &pattern.to_bytes()[..length.min(pattern.count_bytes())];
        expand_from_context(xp, &starred(typed, current), options)
    };
    Ok(found.unwrap_or_default())
}
/// The pattern that finds everything starting with `text`.
fn starred(text: &[u8], context: i32) -> CString {
    CString::from_vec_with_nul(star_pattern(text, context)).expect("the text holds no NUL")
}

pub(crate) fn reovim_cmdline_del(line: &CommandLine, from: i32) {
    line.replace_range(from..line.position.get(), &[]);
    line.position.set(from);
}
pub(crate) fn reovim_wildmenu_translate_key(
    line: &CommandLine,
    mut key: i32,
    xp: &Expand,
    listed: bool,
) -> i32 {
    if reovim_cmdline_pum_active()
        || listed
        || reovim_base::editor_globals::wild_menu_showing() != 0
    {
        if key == crate::value::window::KEY_LEFT {
            key = 16;
        } else if key == crate::value::window::KEY_RIGHT {
            key = 14;
        }
    }
    let position = line.position.get();
    if xp.context.get() == expand::MENUNAMES
        && position > 1
        && line.byte(position - 1) == b'.'
        && line.byte(position - 2) != b'\\'
        && (matches!(key, 10 | 13) || key == crate::options::MENU_KEY_ENTER)
    {
        key = crate::value::window::KEY_DOWN;
    }
    key
}
/// Finds the start offset to delete up to when pressing `<Up>` in wildmenu menu-name completion.
pub(crate) fn find_menunames_up_delete_offset(prefix: &[u8]) -> Option<usize> {
    let mut found = false;
    for index in (1..prefix.len()).rev() {
        if prefix[index] == b' ' && prefix[index - 1] != b'\\' {
            return Some(index + 1);
        }
        if prefix[index] == b'.' && prefix[index - 1] != b'\\' {
            if found {
                return Some(index + 1);
            }
            found = true;
        }
    }
    None
}

pub(crate) fn reovim_wildmenu_process_key_menunames(
    line: &CommandLine,
    mut key: i32,
    xp: &Expand,
) -> i32 {
    let position = line.position.get();
    if key == crate::value::window::KEY_DOWN && position > 0 && line.byte(position - 1) == b'.' {
        key = reovim_base::option_values::WILDCHAR.get() as i32;
        reovim_base::editor_globals::set_key_typed(true);
    } else if key == crate::value::window::KEY_UP {
        let pattern_offset = xp.start().unwrap_or(0);
        let start = {
            let text = line.text();
            find_menunames_up_delete_offset(&text[..text.len().min(pattern_offset)])
        };
        if let Some(start) = start {
            reovim_cmdline_del(line, start as i32);
        }
        key = reovim_base::option_values::WILDCHAR.get() as i32;
        reovim_base::editor_globals::set_key_typed(true);
        xp.context.set(expand::NOTHING);
    }
    key
}
/// Finds the deletion offset when pressing `<Down>` on a `../` prefix in wildmenu file completion.
pub(crate) fn find_wildmenu_parent_down_del_offset(
    line: &[u8],
    pattern_start: usize,
    pos: usize,
) -> Option<usize> {
    let mut index = pos as isize;
    let start = pattern_start as isize;
    let mut found = false;
    loop {
        index -= 1;
        if index <= start {
            break;
        }
        let idx = index as usize;
        index -= crate::value::mbyte::utf_head_off_slice(line, idx) as isize;
        if line.get(index as usize) == Some(&b'/') {
            found = true;
            break;
        }
    }
    if found && index >= 2 {
        let idx = index as usize;
        if line.get(idx - 1) == Some(&b'.')
            && line.get(idx - 2) == Some(&b'.')
            && ((idx >= 3 && line.get(idx - 3) == Some(&b'/')) || idx == pattern_start + 2)
        {
            return Some(idx - 2);
        }
    }
    None
}

/// Action to apply when pressing `<Up>` in wildmenu filename completion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WildmenuUpAction {
    PutParent(usize),
    DeleteTo(usize),
    None,
}

/// Computes the edit action for `<Up>` in wildmenu filename completion.
pub(crate) fn wildmenu_up_action(
    line: &[u8],
    pattern_start: usize,
    pos: usize,
) -> WildmenuUpAction {
    let mut found = false;
    let mut index = pos as isize - 1;
    let mut start = pattern_start as isize;
    loop {
        index -= 1;
        if index <= start {
            break;
        }
        let idx = index as usize;
        index -= crate::value::mbyte::utf_head_off_slice(line, idx) as isize;
        if line.get(index as usize) == Some(&b'/') {
            if found {
                start = index + 1;
                break;
            }
            found = true;
        }
    }
    if !found {
        index = start;
    } else if usize::try_from(index)
        .ok()
        .and_then(|i| line.get(i..))
        .is_some_and(|tail| tail.starts_with(b"/../"))
    {
        index += 4;
    } else if index == start
        && usize::try_from(index)
            .ok()
            .and_then(|i| line.get(i..))
            .is_some_and(|tail| tail.starts_with(b"../"))
    {
        index += 3;
    } else {
        index = 0;
    }
    if index > 0 {
        WildmenuUpAction::PutParent(index as usize)
    } else if (pos as isize) > start {
        WildmenuUpAction::DeleteTo(start as usize)
    } else {
        WildmenuUpAction::None
    }
}

pub(crate) fn reovim_wildmenu_process_key_filenames(
    line: &CommandLine,
    mut key: i32,
    xp: &Expand,
) -> i32 {
    let position = line.position.get();
    let start = xp.start().unwrap_or(0);
    if key == crate::value::window::KEY_DOWN
        && position > 0
        && line.byte(position - 1) == b'/'
        && (position < 3 || line.byte(position - 2) != b'.' || line.byte(position - 3) != b'.')
    {
        key = reovim_base::option_values::WILDCHAR.get() as i32;
        reovim_base::editor_globals::set_key_typed(true);
    } else if key == crate::value::window::KEY_DOWN
        && line
            .text()
            .get(start..)
            .is_some_and(|pattern| pattern.starts_with(b"../"))
    {
        let del_offset = {
            let text = line.text();
            find_wildmenu_parent_down_del_offset(&text, start, position.max(0) as usize)
        };
        if let Some(del_offset) = del_offset {
            reovim_cmdline_del(line, del_offset as i32);
            key = reovim_base::option_values::WILDCHAR.get() as i32;
            reovim_base::editor_globals::set_key_typed(true);
        }
    } else if key == crate::value::window::KEY_UP {
        let action = {
            let text = line.text();
            wildmenu_up_action(&text, start, position.max(0) as usize)
        };
        match action {
            WildmenuUpAction::PutParent(offset) => {
                reovim_cmdline_del(line, offset as i32);
                reovim_put_on_cmdline(line, b"../", false);
            }
            WildmenuUpAction::DeleteTo(offset) => {
                reovim_cmdline_del(line, offset as i32);
            }
            WildmenuUpAction::None => {}
        }
        key = reovim_base::option_values::WILDCHAR.get() as i32;
        reovim_base::editor_globals::set_key_typed(true);
    }
    key
}
pub(crate) fn reovim_wildmenu_process_key(line: &CommandLine, key: i32, xp: &Expand) -> i32 {
    let current = xp.context.get();
    if current == expand::MENUNAMES {
        return reovim_wildmenu_process_key_menunames(line, key, xp);
    }
    if [expand::FILES, expand::DIRECTORIES, expand::SHELLCMD].contains(&current) {
        return reovim_wildmenu_process_key_filenames(line, key, xp);
    }
    key
}
pub(crate) fn reovim_wildmenu_cleanup(line: &CommandLine) {
    if !reovim_base::option_values::WILDMENU.get()
        || reovim_base::editor_globals::wild_menu_showing() == 0
    {
        return;
    }
    let typed = reovim_base::editor_globals::key_typed();
    let disabled = reovim_base::editor_globals::redrawing_disabled();
    if line.from_input.get() {
        reovim_base::editor_globals::set_redrawing_disabled(0);
    }
    crate::options::host::no_search_highlight(true);
    if reovim_base::editor_globals::wild_menu_showing() == 2 {
        reovim_base::editor_globals::adjust_cmdline_row(-1);
        redraw_command_line(line);
        reovim_base::editor_globals::set_wild_menu_showing(0);
    } else if reovim_base::editor_globals::save_p_ls() != -1 {
        reovim_base::option_values::LASTSTATUS.set(reovim_base::editor_globals::save_p_ls() as i64);
        reovim_base::option_values::WINMINHEIGHT
            .set(reovim_base::editor_globals::save_p_wmh() as i64);
        crate::value::window::reovim_last_status(false);
        crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
        redraw_command_line(line);
        reovim_base::editor_globals::set_save_p_ls(-1);
        reovim_base::editor_globals::set_wild_menu_showing(0);
    } else {
        crate::upcalls_l6_screen::reovim_upcall_l6s_win_redraw_last_status();
        reovim_base::editor_globals::set_wild_menu_showing(0);
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_statuslines();
    }
    reovim_base::editor_globals::set_key_typed(typed);
    if line.from_input.get() {
        reovim_base::editor_globals::set_redrawing_disabled(disabled);
    }
}
/// Joins completion matches with `separator` and per-entry `prefix` into a NUL-terminated buffer.
pub(crate) fn join_matches_with_prefix(items: &[&[u8]], prefix: &[u8], separator: u8) -> Vec<u8> {
    let sep_count = items.len().saturating_sub(1);
    let total = items.iter().map(|s| s.len()).sum::<usize>() + (prefix.len() + 1) * sep_count + 1;
    let mut out = Vec::with_capacity(total);
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            out.push(separator);
            out.extend_from_slice(prefix);
        }
        out.extend_from_slice(item);
    }
    out.push(0);
    out
}

/// Converts a non-file completion pattern into an anchored NUL-terminated regex pattern.
pub(crate) fn build_regex_star_pattern(
    source: &[u8],
    buffer_ctx: bool,
    custom_ctx: bool,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(source.len() + 2);
    out.push(b'^');
    let mut index = 0;
    while index < source.len() {
        if !custom_ctx && source[index] == b'\\' {
            index += 1;
            if index == source.len() {
                break;
            }
        }
        match source[index] {
            b'*' => out.push(b'.'),
            b'~' => out.push(b'\\'),
            b'?' => {
                out.push(b'.');
                index += 1;
                continue;
            }
            b'.' if buffer_ctx => out.push(b'\\'),
            b'\\' if custom_ctx => out.push(b'\\'),
            _ => {}
        }
        out.push(source[index]);
        index += 1;
    }
    out.push(0);
    out
}

/// Appends `*` (or trims trailing `$`) on a file completion pattern based on path tail and escapes.
pub(crate) fn finalize_file_star_pattern(source: &[u8], tail_offset: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(source.len() + 2);
    out.extend_from_slice(source);
    let tail = &out[tail_offset.min(out.len())..];
    let mut star = out.last() == Some(&b'*');
    for &byte in out.iter().rev().skip(1) {
        if byte != b'\\' {
            break;
        }
        star = !star;
    }
    let tilde_only_head = out.first() == Some(&b'~') && tail_offset == 0;
    if !tilde_only_head && !star && !tail.contains(&b'$') && !out.contains(&b'`') {
        out.push(b'*');
    } else if out.last() == Some(&b'$') {
        out.pop();
    }
    out.push(0);
    out
}

/// The pattern that finds everything starting with `text`, with its final NUL.
pub fn star_pattern(text: &[u8], context: i32) -> Vec<u8> {
    let mut plain = text.to_vec();
    plain.push(0);
    if matches!(
        context,
        expand::FILES
            | expand::FILES_IN_PATH
            | expand::SHELLCMD
            | expand::DIRECTORIES
            | expand::DIRS_IN_CDPATH
    ) {
        let letter = |byte: u8| byte.is_ascii_alphabetic();
        let tail = paths::tail_start_offset(text, paths::HOST_PATH_FLAGS, letter);
        return finalize_file_star_pattern(text, tail);
    }
    let tags = matches!(context, expand::TAGS | expand::TAGS_LISTFILES);
    if crate::options::host::star_literal_contexts().contains(&context)
        || (tags && text.first() == Some(&b'/'))
    {
        return plain;
    }
    build_regex_star_pattern(
        text,
        context == expand::BUFFERS,
        matches!(context, expand::USER_DEFINED | expand::USER_LIST),
    )
}
/// Returns `true` when `pattern` is a non-empty `~user` prefix with no path separator.
pub(crate) fn is_tilde_user_pattern(pattern: &[u8]) -> bool {
    pattern.starts_with(b"~") && pattern.len() > 1 && !pattern[1..].contains(&b'/')
}

// Completes a file name, shell command, environment variable or user name: the last word of
// `argument`. `shell` when a shell gets the argument (`:!`, `:terminal`, a filter), which
// SHELLCMDLINE in `completion` says too.
pub(crate) fn set_context_for_wildcard_arg(
    xp: &Expand,
    argument: &CStr,
    shell: bool,
    completion: &mut i32,
) {
    let text = argument.to_bytes();
    let character = |at: usize| reovim_base::mbyte::char_value(&text[at..]);
    let start = text
        .iter()
        .take_while(|&&byte| matches!(byte, b' ' | b'\t'))
        .count();
    let (mut pattern, mut at) = (start, start);
    let (mut quoted, mut word) = (false, None);
    while at < text.len() {
        match character(at) {
            92 if at + 1 < text.len() => at += 1,
            96 => {
                if !quoted {
                    pattern = at;
                    word = Some(at + 1);
                }
                quoted = !quoted;
            }
            124 | 10 | 34 | 32 | 9 => {
                let mut length = 0;
                while at < text.len() {
                    let value = character(at);
                    if value == 96
                        || crate::upcalls_l4_eval::reovim_upcall_l4e_x_isfilec_or_wc(value)
                    {
                        break;
                    }
                    length = cluster_length(&text[at..]);
                    at += length;
                }
                if quoted {
                    word = Some(at);
                } else {
                    pattern = at;
                }
                at -= length;
            }
            _ => {}
        }
        at += cluster_length(&text[at..]);
    }
    if quoted && let Some(word) = word {
        pattern = word;
    }
    let mut context = expand::FILES;
    if shell || *completion == expand::SHELLCMDLINE {
        xp.shell.set(true);
        if pattern == start {
            context = expand::SHELLCMD;
        }
    }
    if let [b'$', name @ ..] = &text[pattern..]
        && name
            .iter()
            .all(|&b| CHARTAB.has(b.into(), CharTable::IDENT, false))
    {
        context = expand::ENV_VARS;
        pattern += 1;
        if *completion != expand::USER_DEFINED && *completion != expand::USER_LIST {
            *completion = expand::ENV_VARS;
        }
    }
    if is_tilde_user_pattern(&text[pattern..])
        && crate::environment::users::match_user(&argument[pattern + 1..]) >= 1
    {
        context = expand::USER;
        pattern += 1;
    }
    xp.complete(context, argument, pattern);
}

/// Calls the function of a user completion through `call`; `None` when there is nothing to complete.
fn call_user_expand_func<R>(
    call: impl FnOnce(&CStr, &mut [crate::value::Value]) -> Option<R>,
    xp: &Expand,
) -> Option<R> {
    let name = xp.argument().filter(|name| !name.is_empty())?;
    // Shared, not borrowed: the function may ask for the completion again with getcmdcompltype().
    let (line, pattern) = (xp.text()?, xp.pattern()?);
    let length = xp.pattern_length.get();
    let mut pattern_buf = Vec::with_capacity(length + 1);
    pattern_buf.extend_from_slice(&pattern.to_bytes()[..length.min(pattern.count_bytes())]);
    pattern_buf.push(0);
    let mut arguments = [
        crate::value::Value::new(TypedPayload::Text(pattern_buf.as_mut_ptr())),
        crate::value::Value::new(TypedPayload::Text(line.as_ptr().cast_mut().cast())),
        crate::value::Value::new(TypedPayload::Number(xp.column.get() as i64)),
        crate::value::Value::new(TypedPayload::Unknown),
    ];
    let _script = reovim_base::editor_globals::CURRENT_SCRIPT.enter(xp.script_context.get());
    call(&name, &mut arguments)
}
/// Splits user-defined completion output on `\n`, ignoring a single trailing `\n` and empty input.
pub(crate) fn split_user_defined_lines(raw: &[u8]) -> impl Iterator<Item = &[u8]> {
    let trimmed = if raw.is_empty() {
        raw
    } else {
        raw.strip_suffix(b"\n").unwrap_or(raw)
    };
    trimmed
        .split(|&b| b == b'\n')
        .filter(move |_| !raw.is_empty())
}

/// What the user's function gives, a name on each line, of which those are taken that match.
fn expand_user_defined(
    xp: &Expand,
    pattern: &CStr,
    is_match: &mut NameMatches<'_>,
) -> Option<FoundNames> {
    let fuzzy = fuzzy_complete(pattern);
    let text = call_user_expand_func(
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_call_func_retstr,
        xp,
    )?;
    let has_pattern = xp.pattern_head()[0] != 0;
    let mut found = FoundNames::default();
    let mut ranks = Vec::new();
    let mut line = Vec::new();
    for name in split_user_defined_lines(text.to_bytes()) {
        if fuzzy {
            let score = if has_pattern {
                crate::upcalls_l4_display::reovim_upcall_l4d_fuzzy_score(name, pattern.to_bytes())
            } else {
                Some(0)
            };
            let Some(score) = score else { continue };
            ranks.push((name.first() == Some(&b'<'), score));
        } else if has_pattern {
            line.clear();
            line.extend_from_slice(name);
            line.push(0);
            if !CStr::from_bytes_until_nul(&line).is_ok_and(&mut *is_match) {
                continue;
            }
        }
        found.push(name);
    }
    if fuzzy {
        arrange_by_score(&mut found, &ranks, false);
    }
    Some(found)
}
fn user_list_names(list: &crate::value::List) -> FoundNames {
    let mut found = FoundNames::default();
    for text in ListRef::from_ref(list)
        .iter()
        .filter_map(|item| item.as_nonnull_str_bytes())
    {
        found.push(text);
    }
    found
}
fn expand_user_list(xp: &Expand) -> Option<FoundNames> {
    call_user_expand_func(
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_call_func_retlist,
        xp,
    )
    .map(|list| user_list_names(&list))
}
fn expand_user_lua(xp: &Expand) -> Option<FoundNames> {
    let mut value = crate::value::Value::new(TypedPayload::Unknown);
    crate::upcalls::reovim_lua_user_expand(xp, &mut value);
    let names = value.as_list().map(user_list_names);
    value.clear();
    names
}
fn cached_name(names: &[CString], index: i32) -> *mut u8 {
    usize::try_from(index)
        .ok()
        .and_then(|index| names.get(index))
        .map_or(ptr::null_mut(), |name| name.as_ptr().cast_mut().cast())
}
/// The names the Lua code `source` gives for `argument`; an error is dropped.
fn lua_names(source: &CStr, argument: Option<&CStr>) -> Vec<CString> {
    use crate::script::{
        Call, Keep, api_object,
        api_own::OwnedError,
        api_value::{ApiValue, array_items, string_bytes, truncate_at_nul},
    };
    let argument = argument.map(api_object::text);
    let mut error = OwnedError::default();
    let result = Call::new(argument.as_slice(), Keep::First).chunk(source.to_bytes(), error.slot());
    let Some(ApiValue::Array(names)) = ApiValue::decode(result.get()) else {
        return Vec::new();
    };
    array_items(names)
        .iter()
        .map_while(|item| match ApiValue::decode(item)? {
            ApiValue::String(name) => CString::new(truncate_at_nul(string_bytes(name))).ok(),
            _ => None,
        })
        .collect()
}
fn reovim_get_healthcheck_names(_xp: &Expand, index: i32) -> *mut u8 {
    let generation = crate::options::host::prompt_generation();
    let needs_refresh = LUA_NAME_CACHE
        .with_borrow(|c| c.health_generation != generation || c.health_generation == 0);
    if needs_refresh {
        let names = lua_names(c"return vim.health._complete()", None);
        LUA_NAME_CACHE.with_borrow_mut(|c| {
            c.health_generation = generation;
            c.health_names = names;
        });
    }
    LUA_NAME_CACHE.with_borrow(|c| cached_name(&c.health_names, index))
}
fn reovim_get_lsp_arg(xp: &Expand, index: i32) -> *mut u8 {
    let text = xp.text();
    let line = text.as_deref().map_or(c"", |text| text);
    let generation = crate::options::host::prompt_generation();
    let needs_refresh = LUA_NAME_CACHE.with_borrow(|c| {
        c.lsp_generation != generation
            || c.lsp_line.is_empty()
            || c.lsp_line.as_slice() != line.to_bytes()
    });
    if needs_refresh {
        let names = lua_names(
            c"return require'vim._core.ex_cmd'.lsp_complete(...)",
            Some(line),
        );
        LUA_NAME_CACHE.with_borrow_mut(|c| {
            c.lsp_line.clear();
            c.lsp_line.extend_from_slice(line.to_bytes());
            c.lsp_generation = generation;
            c.lsp_names = names;
        });
    }
    LUA_NAME_CACHE.with_borrow(|c| cached_name(&c.lsp_names, index))
}

/// Offset of the command that `:filter /pattern/` runs.
fn set_context_in_filter_cmd(xp: &Expand, argument: &CStr) -> Option<usize> {
    let bytes = argument.to_bytes();
    let end = if bytes.is_empty() {
        None
    } else {
        skip_vimgrep_pattern(argument)
    };
    let Some(end) = end.filter(|&end| end < bytes.len()) else {
        xp.context.set(expand::NOTHING);
        return None;
    };
    Some(skip_ascii_blanks(bytes, end))
}
/// Offset of the command that follows `:match Group /pattern/`.
fn set_context_in_match_cmd(xp: &Expand, argument: &CStr) -> Option<usize> {
    let bytes = argument.to_bytes();
    let mut position = 0;
    if !matches!(bytes.first(), Some(b'|' | b'"' | b'\n')) {
        ArgumentParser::Echohl.run(xp, argument);
        let group_end = bytes
            .iter()
            .position(|b| matches!(b, b' ' | b'\t'))
            .unwrap_or(bytes.len());
        position = skip_ascii_blanks(bytes, group_end);
        if let Some(&delimiter) = bytes.get(position) {
            xp.context.set(expand::NOTHING);
            position += 1;
            position += skip_pattern(cstr_tail(argument, position), delimiter);
        }
    }
    let rest = &bytes[position..];
    rest.iter()
        .position(|b| matches!(b, b'|' | b'\n'))
        .map(|next| position + next + 1)
}
/// Unescapes wildmenu backslashes in place inside `buf`, returning the updated byte length.
pub(crate) fn unescape_wild_backslashes_in_place(buf: &mut [u8], backslash: i32) -> usize {
    let mut len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let mut index = 0;
    while index < len {
        if buf[index] == b'\\' {
            let rest = &buf[index..len];
            let remove = if backslash & 2 != 0 && rest.starts_with(b"\\\\\\ ") {
                3
            } else if backslash & 1 != 0 && rest.starts_with(b"\\ ") {
                1
            } else if backslash & 4 != 0 && rest.starts_with(b"\\\\,") {
                2
            } else {
                0
            };
            if remove != 0 {
                let end = (len + 1).min(buf.len());
                buf.copy_within(index + remove..end, index);
                len -= remove;
            }
        }
        index += 1;
    }
    len
}

fn expand_files_and_directories(
    xp: &Expand,
    pattern: &CStr,
    mut flags: i32,
    options: i32,
) -> Option<FoundNames> {
    let mut text = pattern.to_bytes_with_nul().to_vec();
    let backslash = xp.backslash.get();
    if backslash != 0 {
        unescape_wild_backslashes_in_place(&mut text, backslash);
    }
    let Ok(pattern) = CStr::from_bytes_until_nul(&text) else {
        return None;
    };
    let current = xp.context.get();
    if current == crate::options::COMPLETION_FIND_CONTEXT {
        return crate::options::retired::expand_findfunc(pattern);
    }
    if current == expand::FILES {
        flags |= 2;
    } else if current == expand::FILES_IN_PATH {
        flags |= 2 | 0x80;
    } else if current == expand::DIRS_IN_CDPATH {
        flags = (flags | 1 | 0x20000) & !2;
    } else {
        flags = (flags | 1) & !2;
    }
    if options & 0x100 != 0 {
        flags |= 0x100;
    }
    crate::paths::native::expand_wildcards_eval(pattern, flags)
}
/// Adds the files that `file` matches in each directory of `path`; only directories when
/// `directories`.
pub(crate) fn globpath(
    path: &[u8],
    file: &[u8],
    found: &mut FoundNames,
    options: i32,
    directories: bool,
) {
    let xp = Expand::empty();
    xp.context.set(if directories {
        expand::DIRECTORIES
    } else {
        expand::FILES
    });
    let options = options | 0x40;
    let capacity = crate::options::PATH_CAPACITY;
    for directory in reovim_base::text::option_parts(path).at_most(capacity - 1) {
        let mut pattern = directory.into_owned();
        if pattern.last().is_some_and(|&byte| byte != b'/') {
            pattern.push(b'/');
        }
        pattern.extend_from_slice(file);
        if pattern.len() < capacity {
            let pattern = CString::new(pattern).expect("C strings hold no NUL");
            if let Some(mut names) = expand_from_context(&xp, &pattern, options) {
                change_matches(&xp, &pattern, &mut names, options);
                found.append(names);
            }
        }
    }
}

fn copy_substring_from_pos(
    start: crate::value::mbyte::Position,
    end: crate::value::mbyte::Position,
) -> Option<(Vec<u8>, crate::value::mbyte::Position)> {
    if start.line > end.line || (start.line == end.line && start.col >= end.col) {
        return None;
    }
    let buf = curbuf_live()?;
    let exact =
        reovim_base::editor_globals::WOP_FLAGS.intersects(crate::options::COMPLETION_EXACT_TEXT);
    let single = start.line == end.line;
    let mut text = Vec::<u8>::new();
    crate::storage::memline::with_buf_text(buf, start.line, |first| {
        let col = (start.col as usize).min(first.len());
        let tail = &first[col..];
        let first_length = if single {
            ((end.col - start.col) as usize).min(tail.len())
        } else {
            tail.len()
        };
        text.extend_from_slice(&tail[..first_length]);
    });
    if !single {
        text.extend_from_slice(if exact { b"\\n" } else { b"\n" });
        for lnum in start.line + 1..end.line {
            crate::storage::memline::with_buf_text(buf, lnum, |value| {
                text.extend_from_slice(value);
            });
            text.extend_from_slice(if exact { b"\\n" } else { b"\n" });
        }
    }
    let last_length = crate::storage::memline::with_buf_text(buf, end.line, |last| {
        let column = (end.col as usize).min(last.len());
        let word_end = column
            + crate::upcalls_l5_input::reovim_upcall_l5i_compl_find_word_end(&last[column..]);
        let offset = if single { column } else { 0 };
        let capped = word_end.min(last.len());
        if offset <= capped {
            text.extend_from_slice(&last[offset..capped]);
        }
        word_end
    });
    Some((
        text,
        crate::value::mbyte::Position {
            line: end.line,
            col: last_length as i32,
            extra: 0,
        },
    ))
}
fn is_regex_match(pattern: &CStr, text: &CStr) -> bool {
    if pattern.to_bytes() == text.to_bytes() {
        return true;
    }
    reovim_base::editor_globals::add_emsg_off(1);
    reovim_base::editor_globals::add_msg_silent(1);
    let compiled = crate::regex::Match::compile(pattern, 3);
    reovim_base::editor_globals::add_emsg_off(-1);
    reovim_base::editor_globals::add_msg_silent(-1);
    let Some(mut expression) = compiled else {
        return false;
    };
    expression.ic = reovim_base::option_values::IGNORECASE.get();
    if reovim_base::option_values::IGNORECASE.get() && reovim_base::option_values::SMARTCASE.get() {
        expression.ic = !crate::search::patterns::pat_has_uppercase(pattern);
    }
    reovim_base::editor_globals::add_emsg_off(1);
    reovim_base::editor_globals::add_msg_silent(1);
    let matched = expression.find_newlines(text, 0);
    reovim_base::editor_globals::add_emsg_off(-1);
    reovim_base::editor_globals::add_msg_silent(-1);
    matched
}
fn concat_pattern_with_buffer_match(
    pattern: &[u8],
    end: crate::value::mbyte::Position,
    lowercase: bool,
) -> Vec<u8> {
    let mut result = Vec::with_capacity(pattern.len());
    result.extend_from_slice(pattern);
    let Some(buf) = curbuf_live() else {
        return result;
    };
    let suffix = crate::storage::memline::with_buf_text(buf, end.line, |line| {
        let col = (end.col as usize).min(line.len());
        let tail = &line[col..];
        let suffix_length =
            crate::upcalls_l5_input::reovim_upcall_l5i_compl_find_word_end(tail).min(tail.len());
        tail[..suffix_length].to_vec()
    });
    if !suffix.is_empty() {
        if lowercase {
            let mut lower =
                crate::upcalls_l4_eval::reovim_upcall_l4e_t_strcase_save(&suffix, false);
            lower.truncate(suffix.len());
            result.extend_from_slice(&lower);
        } else {
            result.extend_from_slice(&suffix);
        }
    }
    result
}

/// One entry of generic completion: where the names of a context come from.
pub struct GenericCompletion {
    pub context: i32,
    pub callback: crate::options::OptionGetter,
    pub ignore_case: bool,
    pub escaped: bool,
}
impl GenericCompletion {
    /// The names that `callback` lists complete `context`.
    pub const fn new(
        context: i32,
        callback: crate::options::OptionGetter,
        ignore_case: bool,
        escaped: bool,
    ) -> Self {
        Self {
            context,
            callback,
            ignore_case,
            escaped,
        }
    }
}

fn expand_from_context(xp: &Expand, pattern: &CStr, options: i32) -> Option<FoundNames> {
    let flags = reovim_map_wildopts_to_ewflags(options);
    let fuzzy = fuzzy_complete(pattern) && reovim_cmdline_fuzzy_completion_supported(xp);
    let current = xp.context.get();
    if [
        expand::FILES,
        expand::DIRECTORIES,
        expand::FILES_IN_PATH,
        crate::options::COMPLETION_FIND_CONTEXT,
        expand::DIRS_IN_CDPATH,
    ]
    .contains(&current)
    {
        return expand_files_and_directories(xp, pattern, flags, options);
    }
    if current == expand::HELP {
        let subject = pattern.to_bytes();
        let subject = if subject.is_empty() { b"help" } else { subject };
        let names = crate::tag::help::HelpTags::find(subject, false).into_completion();
        let mut found = FoundNames::with_room(names.len());
        for name in &names {
            found.push(name.to_bytes());
        }
        return Some(found);
    }
    if current == expand::SHELLCMD {
        return Some(expand_shell_command(pattern, flags));
    }
    if current == expand::OLD_SETTING {
        return Some(crate::options::expand_old_setting());
    }
    let special = crate::options::host::completion_special_contexts();
    if current == expand::BUFFERS || current == special[0] {
        return crate::value::window::expand_buffer_names(
            pattern,
            options | if current == special[0] { 0x2000 } else { 0 },
        );
    }
    if current == expand::TAGS || current == expand::TAGS_LISTFILES {
        return crate::tag::results::expand_tags(current == expand::TAGS, pattern);
    }
    let directories: &[&CStr] = if current == special[1] {
        &[c"colors"]
    } else if current == special[2] {
        &[c"compiler"]
    } else if current == expand::OWNSYNTAX {
        &[c"syntax"]
    } else if current == expand::FILETYPE {
        &[c"syntax", c"indent", c"ftplugin"]
    } else if current == expand::KEYMAP {
        &[c"keymap"]
    } else {
        &[]
    };
    if !directories.is_empty() {
        let flags = if current == special[1] { 0x18 } else { 0 };
        return crate::upcalls_l4_eval::reovim_upcall_l4e_expand_rt_dir(
            pattern,
            flags,
            directories,
        );
    }
    if current == expand::USER_LIST {
        return expand_user_list(xp);
    }
    if current == special[3] {
        return expand_user_lua(xp);
    }
    if current == special[4] {
        return crate::upcalls_l4_eval::reovim_upcall_l4e_expand_packadd_dir(pattern);
    }
    if current == special[5] {
        return crate::upcalls_l4_eval::reovim_upcall_l4e_expand_runtime_cmd(pattern);
    }
    if current == expand::PATTERN_IN_BUF {
        return expand_pattern_in_buffer(pattern, xp.search_direction.get());
    }
    if current == special[6] {
        return crate::upcalls::reovim_lua_expand_get_matches();
    }
    let script_function;
    let pattern = match pattern.to_bytes().strip_prefix(b"^s:") {
        Some(name) if current == expand::USER_FUNC => {
            script_function =
                CString::new([b"^<SNR>\\d\\+_", name].concat()).expect("C strings hold no NUL");
            script_function.as_c_str()
        }
        _ => pattern,
    };
    let mut expression = crate::regex::Match::default();
    if !fuzzy {
        expression =
            crate::regex::Match::compile(pattern, i32::from(crate::options::reovim_magic_isset()))?;
        expression.ic = crate::search::patterns::ignorecase_opt(
            pattern,
            i32::from(reovim_base::option_values::IGNORECASE.get()),
            i32::from(reovim_base::option_values::SMARTCASE.get()),
        ) != 0;
    }
    let current = xp.context.get();
    if current == special[7] {
        crate::options::host::completion_mappings(fuzzy.then_some(pattern), &mut |name| {
            expression.is_match(name)
        })
    } else if let Some(entry) = crate::completion::retired::generic_completion(current) {
        if entry.ignore_case {
            expression.ic = true;
        }
        Some(named(
            pattern,
            xp,
            entry.callback,
            entry.escaped,
            |name, all| {
                // SAFETY: a getter gives a NUL-terminated C string valid until the next call.
                let first = unsafe { *name };
                if first == 0 || !all && expression.excludes_start(first) {
                    return None;
                }
                // SAFETY: non-empty NUL-terminated C string returned by `entry.callback`.
                let name = unsafe { CStr::from_ptr(name.cast()) };
                (all || expression.is_match(name)).then_some(name)
            },
        ))
    } else {
        let mut is_match = |name: &CStr| expression.is_match(name);
        if current == expand::SETTINGS || current == expand::BOOL_SETTINGS {
            Some(expand_settings(
                current == expand::BOOL_SETTINGS,
                fuzzy.then_some(pattern),
                &mut is_match,
            ))
        } else if current == expand::USER_DEFINED {
            expand_user_defined(xp, pattern, &mut is_match)
        } else if current == expand::SETTING_SUBTRACT {
            crate::options::expand_setting_subtract(xp, &mut is_match)
        } else if current == expand::STRING_SETTING {
            crate::options::expand_string_setting(xp, &mut is_match)
        } else if current == expand::ARGOPT {
            crate::upcalls_l4_eval::reovim_upcall_l4e_expand_argopt(pattern, xp, &mut is_match)
        } else {
            None
        }
    }
}

/// Pure Safe Rust helper: unescapes `"\ "` sequences in a shell command completion pattern.
fn unescape_shellcmd_spaces(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        if input[i] == b'\\' && input.get(i + 1) == Some(&b' ') {
            out.push(b' ');
            i += 2;
        } else {
            out.push(input[i]);
            i += 1;
        }
    }
    out
}

/// Pure Safe Rust helper: joins a PATH directory entry and pattern into a NUL-terminated
/// wildcard buffer (bounded by `max_cap`), returning `(nul_terminated_buf, prefix_len)`.
fn build_shellcmd_dir_pattern(
    dir: &[u8],
    pattern: &[u8],
    max_cap: usize,
) -> Option<(Vec<u8>, usize)> {
    let needs_sep = !dir.is_empty() && !dir.ends_with(b"/");
    let prefix_len = dir.len() + usize::from(needs_sep);
    if prefix_len + pattern.len() >= max_cap {
        return None;
    }
    let mut out = Vec::with_capacity(prefix_len + pattern.len() + 1);
    out.extend_from_slice(dir);
    if needs_sep {
        out.push(b'/');
    }
    out.extend_from_slice(pattern);
    out.push(0);
    Some((out, prefix_len))
}

fn expand_pattern_in_buffer(pattern: &CStr, direction: i32) -> Option<FoundNames> {
    let exact =
        reovim_base::editor_globals::WOP_FLAGS.intersects(crate::options::COMPLETION_EXACT_TEXT);
    let has_range = reovim_base::editor_globals::search_first_line() != 0;
    if pattern.is_empty() {
        return None;
    }
    let length = pattern.count_bytes();
    let looked_for = pattern.to_bytes();
    let zero = crate::value::mbyte::Position {
        line: 0,
        col: 0,
        extra: 0,
    };
    let mut position = if has_range {
        crate::value::mbyte::Position {
            line: reovim_base::editor_globals::search_first_line(),
            ..zero
        }
    } else {
        crate::completion::retired::completion_search_origin()
    };
    let mut previous = zero;
    let mut end = zero;
    let flags = 0x10 | 0x80 | 0x800 | 0x08 | if has_range { 0x100 } else { 0 };
    let mut names = FoundNames::default();
    let mut seen: std::collections::HashSet<Vec<u8>> = std::collections::HashSet::new();
    let mut looped = false;
    let mut started = false;
    let to_cstr = |raw: &[u8]| {
        let nul = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        CString::new(&raw[..nul]).expect("cut at first NUL")
    };
    loop {
        reovim_base::editor_globals::add_emsg_off(1);
        reovim_base::editor_globals::add_msg_silent(1);
        let found = crate::search::patterns::searchit(
            crate::search::patterns::SearchQuery {
                win: None,
                buf: curbuf_live(),
                dir: direction,
                pat: looked_for,
                saved_len: length,
                count: 1,
                options: flags,
                pat_use: 2,
            },
            &mut position,
            Some(&mut end),
            None,
        );
        reovim_base::editor_globals::add_msg_silent(-1);
        reovim_base::editor_globals::add_emsg_off(-1);
        if found == 0 {
            break;
        }
        if has_range
            && (position.line < reovim_base::editor_globals::search_first_line()
                || position.line > reovim_base::editor_globals::search_last_line())
        {
            break;
        }
        if started
            && ((direction == 1 && (position.line, position.col) <= (previous.line, previous.col))
                || (direction == -1
                    && (previous.line, previous.col) <= (position.line, position.col)))
        {
            if looped {
                break;
            }
            looped = true;
        }
        started = true;
        previous = position;
        if crate::options::host::completion_character_available()
            || reovim_base::editor_globals::got_int()
        {
            if reovim_base::editor_globals::got_int() {
                crate::options::host::completion_peek_character();
                reovim_base::editor_globals::set_got_int(false);
            }
            return None;
        }
        if end.line > curbuf_live().map_or(0, LiveBuffer::line_count) {
            position = crate::value::mbyte::Position {
                line: 1,
                col: 0,
                extra: 0,
            };
            continue;
        }
        let Some((full_bytes, word_end)) = copy_substring_from_pos(position, end) else {
            break;
        };
        let value = if exact {
            full_bytes
        } else {
            let full_cstr = to_cstr(&full_bytes);
            let candidate = to_cstr(&concat_pattern_with_buffer_match(looked_for, end, false));
            if is_regex_match(&candidate, &full_cstr) {
                candidate.into_bytes()
            } else {
                let candidate = to_cstr(&concat_pattern_with_buffer_match(looked_for, end, true));
                if !is_regex_match(&candidate, &full_cstr) {
                    continue;
                }
                candidate.into_bytes()
            }
        };
        let new = seen.insert(value.clone());
        if new {
            names.push(&value);
        }
        if new && names.len() > 300 {
            break;
        }
        if has_range {
            position = word_end;
        }
    }
    Some(names)
}

fn expand_shell_command(pattern: &CStr, mut flags: i32) -> FoundNames {
    flags |= 2 | 0x40 | 0x2000;
    let pattern_bytes = unescape_shellcmd_spaces(pattern.to_bytes());
    let path = if pattern_bytes.starts_with(b"./") || pattern_bytes.starts_with(b"../") {
        b".".to_vec()
    } else if matches!(pattern_bytes.first(), Some(b'/' | b'~')) {
        Vec::new()
    } else {
        crate::environment::vim_getenv(c"PATH").unwrap_or_default()
    };
    let path_bytes = path.as_slice();
    let mut names = FoundNames::default();
    let mut seen: std::collections::HashSet<Vec<u8>> = std::collections::HashSet::new();
    let mut current_directory = false;
    let mut rest = path_bytes;
    loop {
        let dir = if rest.is_empty() {
            if current_directory {
                break;
            }
            current_directory = true;
            flags |= 1;
            &[][..]
        } else {
            let split = rest.iter().position(|&b| b == b':').unwrap_or(rest.len());
            let dir = &rest[..split];
            rest = if split < rest.len() {
                &rest[split + 1..]
            } else {
                &[]
            };
            if dir.is_empty() || dir == b"." {
                current_directory = true;
                flags |= 1;
            } else {
                flags &= !1;
            }
            dir
        };
        if let Some((buf, prefix_len)) =
            build_shellcmd_dir_pattern(dir, &pattern_bytes, crate::options::PATH_CAPACITY)
            && let Ok(pattern) = CStr::from_bytes_until_nul(&buf)
        {
            for name in crate::paths::native::expand_wildcards(&[pattern], flags)
                .unwrap_or_default()
                .iter()
            {
                if name.len() > prefix_len && seen.insert(name[prefix_len..].to_vec()) {
                    names.push(&name[prefix_len..]);
                }
            }
        }
    }
    names
}

pub(crate) fn reovim_putcmdline(line: &CommandLine, character: i8, shift: bool) {
    if reovim_base::editor_globals::cmd_silent() {
        return;
    }
    if !crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) {
        reovim_base::editor_globals::set_msg_no_more(true);
        crate::message::reovim_msg_putchar(character as i32);
        if shift {
            reovim_draw_cmdline(
                line,
                line.position.get(),
                line.length.get() - line.position.get(),
            );
        }
        reovim_base::editor_globals::set_msg_no_more(false);
    } else if line.redraw_state.get() != 2 {
        crate::completion::ex_getln_retired::c_reovim_cmdline_special_ui(
            character as i32,
            shift,
            line.level.get(),
        );
    }
    reovim_cursorcmd(line);
    line.special_char.set(character);
    line.special_shift.set(shift);
    crate::options::host::cursor_shape();
}
pub(crate) fn reovim_unputcmdline(line: &CommandLine) {
    if reovim_base::editor_globals::cmd_silent() {
        return;
    }
    reovim_base::editor_globals::set_msg_no_more(true);
    let position = line.position.get();
    if line.length.get() == position && !crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) {
        crate::message::reovim_msg_putchar(b' ' as i32);
    } else {
        reovim_draw_cmdline(line, position, cluster_at(line, position));
    }
    reovim_base::editor_globals::set_msg_no_more(false);
    reovim_cursorcmd(line);
    line.special_char.set(0);
    crate::options::host::cursor_shape();
}
pub(crate) fn reovim_put_on_cmdline(line: &CommandLine, added: &[u8], redraw: bool) {
    let mut length = added.len() as i32;
    line.grow(line.length.get() + length + 1);
    let position = line.position.get();
    let old_length = line.length.get();
    let mut end = position;
    if line.overstrike.get() {
        let mut characters = 0;
        let mut index = 0;
        while index < length {
            characters += 1;
            index += cluster_length(&added[index as usize..]).max(1) as i32;
        }
        while end < old_length && characters > 0 {
            characters -= 1;
            end += cluster_at(line, end).max(1);
        }
    }
    line.replace_range(position..end, added);
    if position > 0 && line.byte(position) >= 0x80 {
        let offset = head_offset_at(line, position);
        if offset != 0 {
            line.position.set(line.position.get() - offset);
            length += offset;
            line.screen_column
                .set(reovim_cmd_screencol(line, line.position.get()));
        }
    }
    if redraw && !reovim_base::editor_globals::cmd_silent() {
        reovim_base::editor_globals::set_msg_no_more(true);
        let row = reovim_base::editor_globals::cmdline_row();
        reovim_cursorcmd(line);
        reovim_draw_cmdline(
            line,
            line.position.get(),
            line.length.get() - line.position.get(),
        );
        if reovim_base::editor_globals::cmdline_row() != row || line.overstrike.get() {
            crate::message::reovim_msg_clr_eos();
        }
        reovim_base::editor_globals::set_msg_no_more(false);
    }
    let mut maximum = i32::MAX;
    if reovim_base::editor_globals::key_typed() {
        maximum = reovim_base::live_state::screen_columns()
            .wrapping_mul(reovim_base::live_state::screen_rows());
        if maximum < 0 {
            maximum = i32::MAX;
        }
    }
    let mut index = 0;
    let (mut position, mut column) = (line.position.get(), line.screen_column.get());
    {
        // Nothing in this block changes the text. The colouring of the line that was drawn may have
        // put a shorter one in place.
        let text = line.text();
        let star = reovim_base::editor_globals::cmdline_star() > 0;
        let columns = reovim_base::live_state::screen_columns();
        while index < length && position < line.length.get() {
            let rest = text_from(&text, position);
            let cells = cells_of(rest, star);
            column = correct_screencol(rest, cells, column, columns);
            if column + cells < maximum {
                column += cells;
            }
            let size = (cluster_length(rest).max(1) as i32).min(length - index);
            position += size;
            index += size;
        }
    }
    line.position.set(position);
    line.screen_column.set(column);
    if redraw {
        crate::options::host::cmdline_message_check();
    }
}
pub(crate) fn reovim_redrawcmdprompt() {
    if reovim_base::editor_globals::cmd_silent() {
        return;
    }
    let line = command_line::current();
    if crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) {
        line.redraw_state.set(2);
        return;
    }
    let first = line.first.get();
    if first != 0 {
        crate::message::reovim_msg_putchar(first);
    }
    let prompt = line.prompt.borrow().clone();
    if let Some(prompt) = prompt {
        crate::message::msg_puts_hl_bytes(prompt.to_bytes(), line.highlight.get(), false);
        line.indent.set(
            reovim_base::editor_globals::msg_col()
                + (reovim_base::editor_globals::msg_row()
                    - reovim_base::editor_globals::cmdline_row())
                    * reovim_base::live_state::screen_columns(),
        );
        if line.first.get() != 0 {
            line.indent.set(line.indent.get() - 1);
        }
    } else {
        for _ in 0..line.indent.get() {
            crate::message::reovim_msg_putchar(b' ' as i32);
        }
    }
}
/// Computes the abbreviation start offset after optional `'a,'b` range prefix.
pub(crate) fn abbr_check_start(line: &[u8]) -> i32 {
    let start = skip_ascii_blanks(line, 0);
    if line.len().saturating_sub(start) > 5
        && line[start] == b'\''
        && line[start + 2] == b','
        && line[start + 3] == b'\''
    {
        (start + 5) as i32
    } else {
        0
    }
}

/// Parses `'wildmode'` text into the 4-slot completion mode flag array.
pub(crate) fn parse_wildmode_flags(text: &[u8], values: &[u8; 5]) -> Option<[u8; 4]> {
    let mut flags = [0u8; 4];
    let mut slot = 0;
    let mut offset = 0;
    while offset < text.len() {
        let start = offset;
        while offset < text.len() && text[offset].is_ascii_alphabetic() {
            offset += 1;
        }
        if offset < text.len() && !matches!(text[offset], b',' | b':') {
            return None;
        }
        let index = match &text[start..offset] {
            b"longest" => 0,
            b"full" => 1,
            b"list" => 2,
            b"lastused" => 3,
            b"noselect" => 4,
            _ => return None,
        };
        flags[slot] |= values[index];
        if offset == text.len() {
            break;
        }
        if text[offset] == b',' {
            if slot == 3 {
                return None;
            }
            slot += 1;
        }
        offset += 1;
    }
    while slot < 3 {
        flags[slot + 1] = flags[slot];
        slot += 1;
    }
    Some(flags)
}

pub(crate) fn reovim_ccheck_abbr(line: &CommandLine, character: i32) -> i32 {
    if reovim_base::option_values::PASTE.get() || reovim_base::editor_globals::no_abbr() {
        return 0;
    }
    let slice = {
        let text = line.text();
        let length = line.length.get().max(0) as usize;
        text[..text.len().min(length)].to_vec()
    };
    let start = abbr_check_start(&slice);
    i32::from(crate::options::host::cmdline_check_abbreviation(
        character,
        &slice,
        line.position.get().max(0) as usize,
        start as usize,
    ))
}
thread_local! {
    /// What each part of 'wildmode' asks for (`wim_flags`).
    static WILDMODE_FLAGS: core::cell::Cell<[u8; 4]> = const { core::cell::Cell::new([0; 4]) };
}
pub(crate) fn reovim_check_opt_wim() -> i32 {
    let wildmode = reovim_base::option_values::WILDMODE.read();
    let text = wildmode.to_bytes();
    let values = crate::options::host::cmdline_wildmode_values();
    let Some(flags) = parse_wildmode_flags(text, values) else {
        return 0;
    };
    WILDMODE_FLAGS.set(flags);
    1
}

/// Scans the initial Ex command name token length at the start of `cmd`.
pub(crate) fn scan_ex_cmd_token_len(cmd: &[u8]) -> usize {
    let mut len = cmd
        .iter()
        .take_while(|b| b.is_ascii_alphabetic() || **b == b'*')
        .count();
    if cmd.first().is_some_and(u8::is_ascii_uppercase) {
        len += cmd[len..]
            .iter()
            .take_while(|b| b.is_ascii_alphanumeric() || **b == b'*')
            .count();
    }
    if cmd.starts_with(b"py") && len == 2 && cmd.get(2) == Some(&b'3') {
        len += 1;
        len += cmd[len..]
            .iter()
            .take_while(|b| b.is_ascii_alphabetic() || **b == b'*')
            .count();
    }
    if len == 0 && cmd.first().is_some_and(|b| b"@*!=><&~#".contains(b)) {
        len = 1;
    }
    len
}

/// The command at the start of a command line.
pub(crate) struct CommandName {
    /// Index in the command table, or the `CMD_USER` of a user command.
    index: i32,
    /// Offset of what follows the name.
    end: usize,
    /// The attributes (`ex_command` argument flags) and completion of a user command.
    user: Option<(u32, i32)>,
}
fn command_name(command: &CStr, xp: &Expand) -> Option<CommandName> {
    let [k_command, unknown, substitute] = *crate::options::host::completion_command_ids();
    let name = command.to_bytes();
    let upper = name.first().is_some_and(u8::is_ascii_uppercase);
    let fuzzy = fuzzy_complete(command);
    let mut end;
    let mut index;
    if !fuzzy
        && !reovim_base::option_values::IGNORECASE.get()
        && name.first() == Some(&b'k')
        && name.get(1) != Some(&b'e')
    {
        index = k_command;
        end = 1;
    } else {
        end = scan_ex_cmd_token_len(name);
        if end == 0 {
            xp.context.set(expand::UNSUCCESSFUL);
            return None;
        }
        index = crate::options::retired::excmd_get_cmdidx(name, end);
        if upper || (fuzzy && index != crate::options::BANG_COMMAND && end < name.len()) {
            end += name[end..]
                .iter()
                .take_while(|b| b.is_ascii_alphanumeric() || **b == b'*')
                .count();
        }
    }
    if end == name.len() && name[end - 1].is_ascii_alphanumeric() {
        return None;
    }
    let mut user = None;
    if index == unknown {
        if let [b's', b'c' | b'g' | b'r' | b'i' | b'I', ..] = name {
            index = substitute;
            end = 1;
        } else if upper
            && let Some((found, uc)) =
                crate::completion::user_context::find_user_command(&name[..end])
        {
            xp.lua_ref
                .set(uc.definition.completion_callback.as_ref().map_or(
                    crate::script::LUA_NOREF,
                    crate::script::LuaCallback::reference,
                ));
            xp.set_argument(uc.definition.completion_argument.as_deref());
            let mut defined = uc.context;
            defined.line +=
                crate::completion::user_context::usercmd_retired::reovim_usercmd_native_registry_sourcing();
            xp.script_context.set(defined);
            if let Some(length) = found.name_length {
                index = if found.buffer_local {
                    crate::completion::user_context::usercmd_retired::CMD_USER_BUF
                } else {
                    crate::completion::user_context::usercmd_retired::CMD_USER
                };
                end = length;
                user = Some((found.flags, uc.definition.completion));
            }
        }
    }
    if index == unknown {
        xp.context.set(expand::UNSUCCESSFUL);
        return None;
    }
    Some(CommandName { index, end, user })
}

fn reovim_showmatches_oneline(
    xp: &Expand,
    found: &FoundNames,
    lines: i32,
    row: i32,
    width: i32,
    tail: bool,
) {
    let mut home_name = [0u8; crate::options::PATH_CAPACITY];
    let mut previous_width = 999;
    for index in (row as usize..found.len()).step_by(lines as usize) {
        let current = xp.context.get();
        if current == expand::TAGS_LISTFILES {
            // The name of the tag, its kind and its file, with a NUL after each of the first two.
            let listed = found.added(index).unwrap_or_default();
            let name = &listed[..memchr::memchr(0, listed).unwrap_or(listed.len())];
            crate::message::msg_outtrans_bytes(
                name,
                crate::options::COMPLETION_DIRECTORY_HIGHLIGHT,
                false,
            );
            crate::message::reovim_msg_advance(width + 1);
            crate::message::msg_puts_bytes(
                listed
                    .get(name.len() + 1..name.len() + 2)
                    .unwrap_or_default(),
            );
            crate::message::reovim_msg_advance(width + 3);
            crate::message::msg_outtrans_long_bytes(
                listed.get(name.len() + 3..).unwrap_or_default(),
                crate::options::COMPLETION_DIRECTORY_HIGHLIGHT,
            );
            break;
        }
        for _ in 0..width - previous_width {
            crate::message::reovim_msg_putchar(b' ' as i32);
        }
        let match_name = found.get(index).unwrap_or_default();
        let mut directory = false;
        let text = if [expand::FILES, expand::SHELLCMD, expand::BUFFERS].contains(&current) {
            if xp.file_count() != -1 {
                let expanded = crate::environment::expand::expand_env_file_name(match_name);
                let halved = reovim_base::text::without_backslashes(&expanded);
                directory = crate::filesystem::os_isdir(
                    &std::ffi::CString::new(halved).unwrap_or_default(),
                );
            } else {
                directory = crate::filesystem::os_isdir(match_name);
            }
            if tail {
                shown_name(match_name, true).to_bytes()
            } else {
                let length = crate::environment::home_replace_into(
                    match_name.to_bytes(),
                    &mut home_name,
                    true,
                );
                &home_name[..length]
            }
        } else {
            shown_name(match_name, tail).to_bytes()
        };
        previous_width = crate::message::msg_outtrans_bytes(
            text,
            if directory {
                crate::options::COMPLETION_DIRECTORY_HIGHLIGHT
            } else {
                0
            },
            false,
        );
    }
    if reovim_base::editor_globals::msg_col() > 0 {
        crate::message::reovim_msg_clr_eos();
        crate::message::reovim_msg_putchar(b'\n' as i32);
    }
}
fn reovim_showmatches(xp: &Expand, display_menu: bool, display_list: bool, noselect: bool) -> i32 {
    let line = command_line::current();
    let (found, tail) = if let Some(found) = xp.matches() {
        (found, crate::completion::retired::show_tail())
    } else {
        reovim_set_expand_context(xp);
        if xp.context.get() == crate::options::host::completion_special_contexts()[6] {
            crate::upcalls::reovim_lua_expand_pat(xp);
        }
        match expand_command_line(xp, line.position.get() as usize) {
            Ok(found) => (Rc::new(found), reovim_expand_showtail(xp)),
            Err(context) => return context,
        }
    };
    if crate::options::host::completion_use_popup(display_menu && !display_list) {
        reovim_cmdline_pum_create(&line, xp, found, tail, noselect);
        crate::completion::retired::set_compl_selected(if noselect { -1 } else { 0 });
        crate::options::host::popup_clear();
        reovim_cmdline_pum_display(true);
        return -1;
    }
    if display_list {
        reovim_base::editor_globals::set_msg_didany(false);
        crate::value::window::eval_retired::msg_start();
        if !crate::value::window::eval_retired::reovim_buffer_messages_ui() {
            crate::message::reovim_msg_putchar(b'\n' as i32);
        }
        crate::options::host::completion_ui_flush();
        reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
        reovim_base::editor_globals::set_msg_didany(false);
        crate::message::reovim_msg_ext_set_kind(reovim_base::message_kind::MessageKind::Wildlist);
        crate::value::window::eval_retired::msg_start();
    }
    if reovim_base::editor_globals::got_int() {
        reovim_base::editor_globals::set_got_int(false);
    } else if display_menu && !display_list {
        reovim_redraw_wildmenu(xp, &found, if noselect { -1 } else { 0 }, tail);
    } else if display_list {
        let mut width = 0;
        let count = found.len() as i32;
        let mut home_name = [0u8; crate::options::PATH_CAPACITY];
        for match_name in found.names() {
            let current = xp.context.get();
            let text =
                if !tail && [expand::FILES, expand::SHELLCMD, expand::BUFFERS].contains(&current) {
                    let length = crate::environment::home_replace_into(
                        match_name.to_bytes(),
                        &mut home_name,
                        true,
                    );
                    &home_name[..length]
                } else {
                    shown_name(match_name, tail).to_bytes()
                };
            width = width.max(crate::value::mbyte::screen_size(text));
        }
        let rows = if xp.context.get() == expand::TAGS_LISTFILES {
            count
        } else {
            width += 2;
            let columns = ((reovim_base::live_state::screen_columns() + 2) / width).max(1);
            (count + columns - 1) / columns
        };
        if xp.context.get() == expand::TAGS_LISTFILES {
            crate::message::msg_puts_hl_bytes(
                b"tagname",
                crate::options::COMPLETION_TITLE_HIGHLIGHT,
                false,
            );
            crate::message::reovim_msg_clr_eos();
            crate::message::reovim_msg_advance(width - 3);
            crate::message::msg_puts_hl_bytes(
                b" kind file\n",
                crate::options::COMPLETION_TITLE_HIGHLIGHT,
                false,
            );
        }
        for row in 0..rows {
            reovim_showmatches_oneline(xp, &found, rows, row, width, tail);
            if reovim_base::editor_globals::got_int() {
                reovim_base::editor_globals::set_got_int(false);
                break;
            }
        }
        reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
    }
    -1
}

/// Returns `true` if `pattern` is empty after stripping trailing `\m`/`\M`/`\v`/`\V`/`\c`/`\C`/`\Z` modifiers
/// or consists only of a trailing empty branch (`\|` in magic=3 or `|` in magic=4).
pub(crate) fn is_empty_pattern_magic(pattern: &[u8], magic: i32) -> bool {
    let mut len = pattern.len();
    while len >= 2
        && pattern[len - 2] == b'\\'
        && pattern[len - 1] != 0
        && b"mMvVcCZ".contains(&pattern[len - 1])
    {
        len -= 2;
    }
    len == 0
        || (len > 1
            && pattern[len - 1] == b'|'
            && ((pattern[len - 2] == b'\\' && magic == 3)
                || (pattern[len - 2] != b'\\' && magic == 4)))
}

/// Incsearch command category parsed for `:substitute`/`:global`/`:vimgrep`/`:sort` preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IncsearchCmdKind {
    Substitute { magic_overruled: i32 },
    SortOrUniq,
    VimgrepOrGlobal { optional_delim: bool },
}

fn matches_cmd_prefix(name: &[u8], expected: &[u8], min_len: usize) -> bool {
    if min_len > expected.len() || min_len > name.len() {
        min_len == expected.len() + 1 && name == expected
    } else {
        name[..min_len] == expected[..min_len]
    }
}

/// Parses an incsearch-capable Ex command head into `(kind, pattern_arg_offset)`.
pub(crate) fn parse_incsearch_cmd(input: &[u8]) -> Option<(IncsearchCmdKind, usize)> {
    if let Some(&first) = input.first()
        && !b"sgvlu".contains(&first)
    {
        return None;
    }
    let cmd_len = input.iter().take_while(|b| b.is_ascii_alphabetic()).count();
    if skip_ascii_blanks(input, cmd_len) >= input.len() {
        return None;
    }
    if matches_cmd_prefix(input, b"substitute", cmd_len)
        || matches_cmd_prefix(input, b"smagic", cmd_len)
        || matches_cmd_prefix(input, b"snomagic", cmd_len.max(3))
        || matches_cmd_prefix(input, b"vglobal", cmd_len)
    {
        let magic_overruled = if input.starts_with(b"sm") {
            1
        } else if input.starts_with(b"sn") {
            2
        } else {
            0
        };
        Some((
            IncsearchCmdKind::Substitute { magic_overruled },
            skip_ascii_blanks(input, cmd_len),
        ))
    } else if matches_cmd_prefix(input, b"sort", cmd_len.max(3))
        || matches_cmd_prefix(input, b"uniq", cmd_len.max(3))
    {
        let mut pos = cmd_len;
        if input.get(pos) == Some(&b'!') {
            pos = skip_ascii_blanks(input, pos + 1);
        }
        loop {
            pos = skip_ascii_blanks(input, pos);
            if !input.get(pos).is_some_and(u8::is_ascii_alphabetic) {
                break;
            }
            pos += 1;
        }
        (pos < input.len()).then_some((IncsearchCmdKind::SortOrUniq, pos))
    } else if matches_cmd_prefix(input, b"vimgrep", cmd_len.max(3))
        || matches_cmd_prefix(input, b"vimgrepadd", cmd_len.max(8))
        || matches_cmd_prefix(input, b"lvimgrep", cmd_len.max(2))
        || matches_cmd_prefix(input, b"lvimgrepadd", cmd_len.max(9))
        || matches_cmd_prefix(input, b"global", cmd_len)
    {
        let mut pos = cmd_len;
        if input.get(pos) == Some(&b'!') {
            pos += 1;
            if skip_ascii_blanks(input, pos) >= input.len() {
                return None;
            }
        }
        let optional_delim = input.first() != Some(&b'g');
        Some((
            IncsearchCmdKind::VimgrepOrGlobal { optional_delim },
            skip_ascii_blanks(input, pos),
        ))
    } else {
        None
    }
}

fn is_empty_pattern(pattern: &[u8], delimiter: i32) -> bool {
    if pattern.is_empty() {
        return true;
    }
    let span = crate::regex::split_pattern(
        pattern,
        i8::try_from(delimiter).map_or(0, |delimiter| delimiter as u8),
        crate::options::reovim_magic_isset(),
    );
    is_empty_pattern_magic(pattern, span.magic)
}

fn parse_pattern_and_range(
    start: crate::value::mbyte::Position,
    delimiter: &mut i32,
    skip: &mut i32,
    length: &mut i32,
) -> bool {
    let line = command_line::current();
    *skip = 0;
    *length = line.length.get();
    reovim_base::editor_globals::set_search_first_line(0);
    reovim_base::editor_globals::set_search_last_line(i32::MAX);
    let mut ex = crate::value::abi_types::Exarg::new();
    (ex.line1, ex.line2) = (1, 1);
    ex.addr_type = crate::completion::ex_getln_retired::ADDR_LINES;
    // This runs for every key: most lines have no pattern and are only read here.
    let found = line.with_command(&mut ex, |command| {
        let length = command.cmd().len();
        // A range before the modifiers moves behind them, in the line itself.
        crate::upcalls_l4_eval::reovim_upcall_l4e_skip_modifiers(command);
        let text = command.cmd();
        let range = reovim_base::ex_scan::skip_ex_range(text).0;
        parse_incsearch_cmd(&text[range..]).map(|found| (length - text.len(), range, found))
    });
    let Some((range_at, range, (cmd_kind, arg_offset))) = found.flatten() else {
        return false;
    };
    let mut optional = false;
    match cmd_kind {
        IncsearchCmdKind::Substitute { magic_overruled } => {
            if magic_overruled != 0 {
                reovim_base::editor_globals::set_magic_overruled(magic_overruled);
            }
        }
        IncsearchCmdKind::SortOrUniq => {}
        IncsearchCmdKind::VimgrepOrGlobal { optional_delim } => {
            optional = optional_delim;
        }
    }
    let parsed = {
        let full_text = line.terminated_text();
        let bytes = full_text.to_bytes();
        let cmd_at = range_at + range;
        let is_substitute =
            bytes.get(cmd_at) == Some(&b's') && bytes.get(cmd_at + 1) != Some(&b'o');
        let mut pat_at = cmd_at + arg_offset;
        let first_byte = bytes.get(pat_at).copied().unwrap_or(0);
        let search_delimiter =
            if optional && CHARTAB.has(i32::from(first_byte), CharTable::IDENT, false) {
                b' ' as i32
            } else {
                pat_at = (pat_at + 1).min(bytes.len());
                i32::from(first_byte)
            };
        *delimiter = search_delimiter;
        let rest = bytes.get(pat_at..).unwrap_or_default();
        let span = crate::regex::split_pattern(
            rest,
            i8::try_from(search_delimiter).map_or(0, |delimiter| delimiter as u8),
            crate::options::reovim_magic_isset(),
        );
        let end_byte = rest.get(span.end).copied().unwrap_or(0);
        let last_pattern = span.end == 0 && i32::from(end_byte) == search_delimiter;
        if !last_pattern && (span.end == 0 || is_empty_pattern_magic(&rest[..span.end], span.magic))
        {
            None
        } else {
            Some((pat_at as i32, span.end as i32, is_substitute))
        }
    };
    let Some((pat_skip, pat_len, is_substitute)) = parsed else {
        return false;
    };
    *skip = pat_skip;
    *length = pat_len;
    let saved = {
        let mut win = curwin_live_mut().expect("curwin is non-null");
        let saved = win.read(win::CURSOR);
        win.write(win::CURSOR, start);
        saved
    };
    if range > 0 {
        // A search in the range may draw the command line, so it reads a copy.
        let typed = [&line.text()[range_at..], &[0]].concat();
        if let Some(mut command) = crate::ex_command::ExCommand::with_line(&mut ex, typed, 0) {
            // A wrong range counts as far as it is right.
            let _ = crate::upcalls_l4_eval::reovim_upcall_l4e_parse_address(&mut command, true);
        }
    }
    if ex.addr_count > 0 {
        reovim_base::editor_globals::set_search_first_line(ex.line1.min(ex.line2));
        reovim_base::editor_globals::set_search_last_line(ex.line1.max(ex.line2));
    } else if is_substitute {
        let row = curwin_live()
            .expect("curwin is non-null")
            .read(win::CURSOR)
            .line;
        reovim_base::editor_globals::set_search_first_line(row);
        reovim_base::editor_globals::set_search_last_line(row);
    }
    curwin_live_mut()
        .expect("curwin is non-null")
        .write(win::CURSOR, saved);
    true
}
fn do_incsearch_highlighting(
    first: i32,
    delimiter: &mut i32,
    state: &IncsearchState,
    skip: &mut i32,
    length: &mut i32,
) -> bool {
    *skip = 0;
    *length = command_line::current().length.get();
    if !reovim_base::option_values::INCSEARCH.get() || reovim_base::editor_globals::cmd_silent() {
        return false;
    }
    reovim_base::editor_globals::set_search_first_line(0);
    reovim_base::editor_globals::set_search_last_line(i32::MAX);
    if first == b'/' as i32 || first == b'?' as i32 {
        *delimiter = first;
        return true;
    }
    if first != b':' as i32 {
        return false;
    }
    reovim_base::editor_globals::add_emsg_off(1);
    let result = parse_pattern_and_range(state.search_start, delimiter, skip, length);
    reovim_base::editor_globals::add_emsg_off(-1);
    result
}
fn set_context_with_pattern(xp: &Expand) {
    let line = command_line::current();
    reovim_base::editor_globals::add_emsg_off(1);
    let mut skip = 0;
    let mut delimiter = 0;
    let mut length = 0;
    let valid = parse_pattern_and_range(
        crate::completion::retired::completion_search_origin(),
        &mut delimiter,
        &mut skip,
        &mut length,
    );
    reovim_base::editor_globals::add_emsg_off(-1);
    let position = line.position.get();
    if !valid || position <= skip || position > skip + length {
        return;
    }
    xp.set_start(skip as usize);
    xp.pattern_length.set((position - skip) as usize);
    xp.context.set(expand::PATTERN_IN_BUF);
    xp.search_direction.set(1);
}
/// Moves `position` from the start of the match to its end. True when that end is behind the last
/// line: the match then ends at the last column, which only the cursor of the window can tell.
fn set_search_match(position: &mut crate::value::mbyte::Position) -> bool {
    position.line += reovim_base::live_state::search_match_lines();
    position.col = reovim_base::live_state::search_match_endcol();
    let count = curbuf_live().expect("curbuf is non-null").line_count();
    let behind_the_end = position.line > count;
    if behind_the_end {
        position.line = count;
    }
    behind_the_end
}

fn finish_incsearch_highlighting(escaped: bool, state: &mut IncsearchState, update: bool) {
    if !state.did_incsearch {
        return;
    }
    state.did_incsearch = false;
    let saved = state.save_cursor;
    if escaped {
        curwin_live_mut()
            .expect("curwin is non-null")
            .write(win::CURSOR, saved);
    } else {
        let start = state.search_start;
        if (saved.line, saved.col, saved.extra) != (start.line, start.col, start.extra) {
            curwin_live_mut()
                .expect("curwin is non-null")
                .write(win::CURSOR, saved);
            crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark();
        }
        curwin_live_mut()
            .expect("curwin is non-null")
            .write(win::CURSOR, state.search_start);
    }
    if let Some(win) = curwin_live_mut() {
        state.old_viewstate.restore(win);
    }
    reovim_base::editor_globals::set_highlight_match(0);
    reovim_base::editor_globals::set_search_first_line(0);
    reovim_base::editor_globals::set_search_last_line(i32::MAX);
    reovim_base::editor_globals::set_magic_overruled(state.magic_overruled_save);
    crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(
        curwin_live().expect("curwin is non-null"),
    );
    crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_all();
    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(35);
    if update {
        crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
    }
}

fn may_do_incsearch_highlighting(first: i32, count: i32, state: &mut IncsearchState) {
    crate::search::patterns::reovim_save_last_search_pattern();
    let mut delimiter = 0;
    let mut skip = 0;
    let mut length = 0;
    if !do_incsearch_highlighting(first, &mut delimiter, state, &mut skip, &mut length) {
        crate::search::patterns::reovim_restore_last_search_pattern();
        finish_incsearch_highlighting(false, state, true);
        return;
    }
    if crate::options::host::completion_character_available() {
        crate::search::patterns::reovim_restore_last_search_pattern();
        state.incsearch_postponed = true;
        return;
    }
    state.incsearch_postponed = false;
    let line = command_line::current();
    let next = line.byte(skip + length);
    let last_pattern = length == 0 && skip > 0 && line.byte(skip - 1) == next;
    if length != 0 || last_pattern {
        crate::options::host::search_busy_start();
        crate::options::host::completion_ui_flush();
    }
    let first_line = reovim_base::editor_globals::search_first_line();
    let line_count = curbuf_live().expect("curbuf is non-null").line_count();
    {
        let mut win = curwin_live_mut().expect("curwin is non-null");
        if first_line == 0 {
            win.write(win::CURSOR, state.search_start);
        } else {
            let mut cursor = win.read(win::CURSOR);
            cursor.line = first_line.min(line_count);
            cursor.col = if first_line > line_count { i32::MAX } else { 0 };
            win.write(win::CURSOR, cursor);
        }
    }
    let mut found = 0;
    if length != 0 || last_pattern {
        let mut flags = 0x10 | 0x80 | 0x800;
        if !reovim_base::option_values::HLSEARCH.get() {
            flags |= 0x400;
        }
        if reovim_base::editor_globals::search_first_line() != 0 {
            flags |= 0x100;
        }
        let time = crate::profile_retired::profile_setlimit(500);
        let mut extra = crate::search::patterns::SearchArgs {
            stop_line: 0,
            time: Some(time),
            timed_out: 0,
            wrapped: 0,
        };
        // The search has the pattern for itself: the command line may change while it runs.
        let pattern = {
            let text = line.text();
            let slice = text
                .get(skip as usize..(skip + length) as usize)
                .unwrap_or_default();
            let nul = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
            CString::new(&slice[..nul]).expect("cut at first NUL")
        };
        reovim_base::editor_globals::add_emsg_off(1);
        found = crate::search::patterns::do_search(
            None,
            if first == b':' as i32 {
                b'/' as i32
            } else {
                first
            },
            delimiter,
            &pattern,
            count,
            flags,
            Some(&mut extra),
        );
        reovim_base::editor_globals::add_emsg_off(-1);
        let cursor = curwin_live().expect("curwin is non-null").read(win::CURSOR);
        if cursor.line < reovim_base::editor_globals::search_first_line()
            || cursor.line > reovim_base::editor_globals::search_last_line()
        {
            found = 0;
            curwin_live_mut()
                .expect("curwin is non-null")
                .write(win::CURSOR, state.search_start);
        }
        if reovim_base::editor_globals::got_int() {
            crate::options::host::completion_peek_character();
            reovim_base::editor_globals::set_got_int(false);
            found = 0;
        } else if crate::options::host::completion_character_available() {
            state.incsearch_postponed = true;
        }
        crate::options::host::search_busy_stop();
    } else {
        crate::options::host::no_search_highlight(true);
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(35);
    }
    reovim_base::editor_globals::set_highlight_match(i32::from(found != 0));
    if let Some(win) = curwin_live_mut() {
        state.old_viewstate.restore(win);
    }
    crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_cline_bef_curs(
        curwin_live().expect("curwin is non-null"),
    );
    crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(
        curwin_live().expect("curwin is non-null"),
    );
    let mut end = curwin_live().expect("curwin is non-null").read(win::CURSOR);
    if found != 0 {
        state.match_start = end;
        let mut cursor = end;
        let behind_the_end = set_search_match(&mut cursor);
        curwin_live_mut()
            .expect("curwin is non-null")
            .write(win::CURSOR, cursor);
        if behind_the_end {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_coladvance(
                curwin_live().expect("curwin is non-null"),
                i32::MAX,
            );
        }
        crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(
            curwin_live().expect("curwin is non-null"),
        );
        state.match_end = curwin_live().expect("curwin is non-null").read(win::CURSOR);
        curwin_live_mut()
            .expect("curwin is non-null")
            .write(win::CURSOR, end);
        end = state.match_end;
    }
    if !last_pattern {
        let empty = {
            let text = line.text();
            let slice = text
                .get(skip as usize..(skip + length) as usize)
                .unwrap_or_default();
            let nul = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
            is_empty_pattern(&slice[..nul], delimiter)
        };
        if empty && !reovim_base::editor_globals::no_hlsearch() {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(35);
            crate::options::host::no_search_highlight(true);
        }
    }
    crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(
        curwin_live().expect("curwin is non-null"),
    );
    if reovim_base::option_values::RULER.get()
        && let Some(mut win) = curwin_live_mut()
        && (win.as_ref().status_height() > 0
            || crate::value::window::reovim_global_stl_height() > 0)
    {
        win.set_redr_status(true);
    }
    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(
        crate::value::window::host::curwin(),
        35,
    );
    crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
    reovim_base::editor_globals::set_highlight_match(0);
    crate::search::patterns::reovim_restore_last_search_pattern();
    if line.byte(skip + length) != 0 {
        curwin_live_mut()
            .expect("curwin is non-null")
            .write(win::CURSOR, state.search_start);
    } else if found != 0 {
        let mut win = curwin_live_mut().expect("curwin is non-null");
        win.write(win::CURSOR, end);
        win.write(win::VALID_CURSOR, end);
    }
    crate::message::reovim_msg_starthere();
    reovim_redrawcmdline();
    state.did_incsearch = true;
}

fn may_add_char_to_search(first: i32, character: &mut i32, state: &IncsearchState) -> i32 {
    crate::search::patterns::reovim_save_last_search_pattern();
    let mut delimiter = 0;
    let mut skip = 0;
    let mut length = 0;
    if !do_incsearch_highlighting(first, &mut delimiter, state, &mut skip, &mut length) {
        crate::search::patterns::reovim_restore_last_search_pattern();
        return 0;
    }
    crate::search::patterns::reovim_restore_last_search_pattern();
    if state.did_incsearch {
        curwin_live_mut()
            .expect("curwin is non-null")
            .write(win::CURSOR, state.match_end);
        *character = crate::options::host::search_cursor_character();
        if *character != 0 {
            if reovim_base::option_values::IGNORECASE.get()
                && reovim_base::option_values::SMARTCASE.get()
            {
                let has_upper = {
                    let line = command_line::current();
                    let full = line.terminated_text();
                    let tail = cstr_tail(&full, (skip as usize).min(full.count_bytes()));
                    crate::search::patterns::pat_has_uppercase(tail)
                };
                if !has_upper {
                    *character = crate::value::mbyte::reovim_mb_tolower(*character);
                }
            }
            let special: &[u8] = if crate::options::reovim_magic_isset() {
                b"\\~^$.*["
            } else {
                b"\\^$"
            };
            if *character == delimiter
                || (*character >= 0 && *character <= 255 && special.contains(&(*character as u8)))
            {
                crate::options::host::stuff_character(*character);
                *character = b'\\' as i32;
            }
            // The composing characters behind the first one are typed too. A broken character may be
            // longer than what the line has left: the end of the line ends this.
            let cluster_at_cursor = || -> Option<i32> {
                let (win, buf) = crate::value::window::host::curwin_live()
                    .zip(crate::value::window::host::curbuf_live())?;
                let pos = win.read(win::CURSOR);
                crate::storage::memline::with_buf_text(buf, pos.line, |line| {
                    let rest = line.get(usize::try_from(pos.col).ok()?..)?;
                    (!rest.is_empty()).then(|| reovim_base::mbyte::cluster_len(rest) as i32)
                })
            };
            let saved = *character;
            while cluster_at_cursor().is_some_and(|length| {
                length != crate::text_unicode::reovim_text_charlen(*character)
            }) {
                {
                    let mut win = curwin_live_mut().expect("curwin is non-null");
                    let mut cursor = win.read(win::CURSOR);
                    cursor.col += crate::text_unicode::reovim_text_charlen(*character);
                    win.write(win::CURSOR, cursor);
                }
                if cluster_at_cursor().is_none() {
                    break;
                }
                *character = crate::options::host::search_cursor_character();
                crate::options::host::stuff_character(*character);
            }
            *character = saved;
            return 0;
        }
    }
    1
}

/// The script that `command` gives: its argument, or the lines of its here-document. `None` when
/// the command is only parsed or the here-document is wrong.
pub fn reovim_script_get(command: &mut ExCommand<'_>) -> Option<Vec<u8>> {
    let skip = command.skip != 0;
    let argument = command.arg();
    if !argument.starts_with(b"<<") || command.source().is_none() {
        return (!skip).then(|| argument.to_vec());
    }
    let list = crate::upcalls_l4_eval::reovim_upcall_l4e_v_heredoc(command, 2, true)?;
    if skip {
        return None;
    }
    let mut script = Vec::new();
    for line in list.iter().filter_map(|line| line.as_text()) {
        script.extend_from_slice(line.to_bytes());
        script.push(b'\n');
    }
    Some(script)
}
#[derive(Clone, Copy, Default)]
struct ViewState {
    curswant: i32,
    leftcol: i32,
    skipcol: i32,
    topline: i32,
    topfill: i32,
    botline: i32,
    empty_rows: i32,
}

impl ViewState {
    fn save(window: LiveWindow<'_>) -> Self {
        Self {
            curswant: window.read(win::CURSWANT),
            leftcol: window.read(win::LEFTCOL),
            skipcol: window.read(win::SKIPCOL),
            topline: window.read(win::TOPLINE),
            topfill: window.read(win::TOPFILL),
            botline: window.read(win::BOTLINE),
            empty_rows: window.read(win::EMPTY_ROWS),
        }
    }

    fn restore(self, mut window: LiveWindowMut<'_>) {
        window.write(win::CURSWANT, self.curswant);
        window.write(win::LEFTCOL, self.leftcol);
        window.write(win::SKIPCOL, self.skipcol);
        window.write(win::TOPLINE, self.topline);
        window.write(win::TOPFILL, self.topfill);
        window.write(win::BOTLINE, self.botline);
        window.write(win::EMPTY_ROWS, self.empty_rows);
    }
}

#[derive(Clone, Copy)]
struct IncsearchState {
    winid: i32,
    search_start: crate::value::mbyte::Position,
    save_cursor: crate::value::mbyte::Position,
    init_viewstate: ViewState,
    old_viewstate: ViewState,
    match_start: crate::value::mbyte::Position,
    match_end: crate::value::mbyte::Position,
    did_incsearch: bool,
    incsearch_postponed: bool,
    magic_overruled_save: i32,
}

impl IncsearchState {
    fn init() -> Self {
        let win = curwin_live().expect("curwin is non-null");
        let cursor = win.read(win::CURSOR);
        let view = ViewState::save(win);
        Self {
            winid: win.handle(),
            search_start: cursor,
            save_cursor: cursor,
            init_viewstate: view,
            old_viewstate: view,
            match_start: cursor,
            match_end: crate::value::mbyte::Position {
                line: 0,
                col: 0,
                extra: 0,
            },
            did_incsearch: false,
            incsearch_postponed: false,
            magic_overruled_save: reovim_base::editor_globals::magic_overruled(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LangmapSlot {
    InsertMode,
    SearchMode,
}

pub(super) struct CommandLineState {
    prev_cmdpos: i32,
    firstc: i32,
    key: i32,
    some_key_typed: bool,
    pum_defer_remove: bool,
    expansion: Rc<Expand>,
    typechar: i32,
    incsearch: IncsearchState,
    count: i32,
    ignore_drag_release: bool,
    im_buffer: Option<(BufferNumber, LangmapSlot)>,
    hiscnt: i32,
    save_hiscnt: i32,
    histype: i32,
    lookfor: Option<Vec<u8>>,
    gotesc: bool,
    indent: i32,
    did_wild_list: bool,
    wim_index: i32,
    did_history: bool,
    firstc_was_neg1: bool,
    did_leave_pre: bool,
    may_abbr: bool,
    save_msg_scroll: i32,
    save_state: i32,
    save_inccommand: CString,
}

/// The completion that `line` publishes for `getcmdcompltype()` and the like, if there is one.
fn published_expansion(line: &CommandLine) -> Option<Rc<Expand>> {
    line.expansion.borrow().clone()
}
pub(super) fn reovim_command_line_check(state: &mut CommandLineState) -> i32 {
    let current_line = command_line::current();
    let line = &*current_line;
    state.prev_cmdpos = line.position.get();
    reovim_base::editor_globals::set_redir_off(true);
    reovim_base::editor_globals::set_quit_more(false);
    reovim_base::editor_globals::set_did_emsg(0);
    if reovim_base::editor_globals::ex_normal_busy() == 0
        && crate::options::host::command_stuff_empty()
        && reovim_base::key_input::with(|keys| keys.typeahead.is_empty())
    {
        state.some_key_typed = true;
    }
    crate::options::host::command_safe_state(state.expansion.file_count() <= 0);
    line.remember_text();
    if state.key == crate::options::COMMAND_WILD_KEY && state.firstc != b'@' as i32 {
        state.pum_defer_remove = true;
    }
    reovim_cursorcmd(line);
    crate::options::host::cursor_shape();
    1
}
fn status_redraw_buf(buffer: Option<LiveBuffer<'_>>) {
    // SAFETY: `buffer` is a live `buf_T *` (or null) on the editor thread.
    unsafe {
        crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_buf(
            buffer.map_or(ptr::null_mut(), LiveBuffer::as_ptr),
        );
    }
}
fn reovim_command_line_toggle_langmap(state: &CommandLineState) {
    let valid_slot = state.im_buffer.filter(|(buf_num, _)| buf_num.is_live());
    if crate::options::host::command_language_mapping(b"", 0x20, false) {
        reovim_base::live_state::replace_mode_state(reovim_base::live_state::mode_state() ^ 0x20);
        if let Some((buf_num, slot)) = valid_slot
            && let Some(mut buf) = buf_num.get_mut()
        {
            let value = i64::from(reovim_base::live_state::mode_state() & 0x20 != 0);
            match slot {
                LangmapSlot::InsertMode => buf.write(buf::INSERT_MODE, value),
                LangmapSlot::SearchMode => buf.write(buf::SEARCH_MODE, value),
            }
        }
    }
    let curbuf = curbuf_live().expect("curbuf is non-null");
    if let Some((buf_num, slot)) = valid_slot {
        if buf_num.names(Some(curbuf)) && slot == LangmapSlot::InsertMode {
            reovim_base::option_values::IMINSERT.set(curbuf.read(buf::INSERT_MODE));
        } else {
            reovim_base::option_values::IMSEARCH.set(curbuf.read(buf::SEARCH_MODE));
        }
    }
    crate::options::host::cursor_shape();
    status_redraw_buf(Some(curbuf));
}
fn reovim_command_line_left_right_mouse(line: &CommandLine, state: &mut CommandLineState) {
    state.ignore_drag_release =
        crate::options::host::command_mouse_release_keys().contains(&state.key);
    line.screen_column
        .set(line.indent.get() + i32::from(line.first.get() != 0));
    // Nothing here changes the text.
    let text = line.text();
    let star = reovim_base::editor_globals::cmdline_star() > 0;
    let columns = reovim_base::live_state::screen_columns();
    let (mut position, mut column) = (0, line.screen_column.get());
    while position < line.length.get() {
        let rest = text_from(&text, position);
        let cells = cells_of(rest, star);
        if reovim_base::editor_globals::mouse_row()
            <= reovim_base::editor_globals::cmdline_row() + column / columns
            && reovim_base::editor_globals::mouse_col() < column % columns + cells
        {
            break;
        }
        column = correct_screencol(rest, cells, column, columns) + cells;
        position += cluster_length(rest).max(1) as i32;
    }
    line.position.set(position);
    line.screen_column.set(column);
}
fn reovim_may_trigger_cursormovedc(line: &CommandLine, state: &CommandLineState) {
    if line.position.get() != state.prev_cmdpos {
        let name = [state.typechar as u8, 0];
        let name = CStr::from_bytes_until_nul(&name).ok();
        crate::autocmd::fire(
            crate::autocmd::AutoEvent::current(crate::options::COMMAND_CURSOR_EVENT)
                .named(name)
                .file(name),
        );
        line.redraw_state.set(line.redraw_state.get().max(1));
    }
}
fn reovim_do_autocmd_cmdlinechanged(first: i32) {
    if !crate::options::host::command_has_event(crate::options::COMMAND_CHANGED_EVENT) {
        return;
    }
    let mut error = crate::script::api_own::OwnedError::default();
    let mut event = EventScope::enter();
    let name = [first as u8, 0];
    event.add_bytes(b"cmdtype", &name);
    event.add_number(
        b"cmdlevel",
        command_line::with_current(|line| line.level.get()).unwrap_or(0) as i64,
    );
    event.set_keys_readonly();
    let mut event = Some(event);
    crate::upcalls_l6_api::reovim_upcall_l6a_try_call(error.slot(), &mut || {
        let name = CStr::from_bytes_until_nul(&name).ok();
        crate::autocmd::fire(
            crate::autocmd::AutoEvent::current(crate::options::COMMAND_CHANGED_EVENT)
                .named(name)
                .file(name),
        );
        drop(event.take());
    });
    if error.has_error() {
        if !crate::value::window::eval_retired::reovim_buffer_messages_ui() {
            crate::message::reovim_msg_putchar(b'\n' as i32);
        }
        reovim_base::editor_globals::set_msg_scroll(1);
        crate::message::msg_puts_hl_bytes(
            error.message().map_or(&[][..], CStr::to_bytes),
            crate::options::COMMAND_ERROR_HIGHLIGHT,
            true,
        );
        drop(error);
        redraw_command_line(&command_line::current());
    }
}
fn reovim_command_line_changed(line: &CommandLine, state: &mut CommandLineState) -> i32 {
    let previous_preview = reovim_base::live_state::command_preview();
    if state.firstc == b':' as i32
        && reovim_base::editor_globals::CURRENT_SCRIPT.id() == 0
        && reovim_base::option_values::INCCOMMAND.first_byte() != 0
        && !reovim_base::editor_globals::exmode_active()
        && reovim_base::editor_globals::cmdline_star() == 0
        && crate::options::host::command_peek_any() == 0
        && reovim_cmdpreview_may_show(line)
    {
    } else {
        reovim_base::live_state::set_command_preview(false);
        if previous_preview {
            crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
        }
        if state.expansion.context.get() == expand::NOTHING
            && (reovim_base::editor_globals::key_typed()
                || crate::options::host::completion_peek_character() == 0)
        {
            may_do_incsearch_highlighting(state.firstc, state.count, &mut state.incsearch);
        }
    }
    if !line.replaced.get() && (line.position.get() != state.prev_cmdpos || line.text_changed()) {
        let first = state.firstc;
        reovim_do_autocmd_cmdlinechanged(if first > 0 { first } else { b'-' as i32 });
    }
    reovim_may_trigger_cursormovedc(line, state);
    if reovim_base::live_state::arabic_shaping()
        && !crate::upcalls_l6_ui::reovim_upcall_l6u_has(0)
        && crate::options::host::completion_peek_character() == 0
    {
        redraw_command_line(line);
    }
    1
}
fn reovim_command_line_not_changed(line: &CommandLine, state: &mut CommandLineState) -> i32 {
    reovim_may_trigger_cursormovedc(line, state);
    state.prev_cmdpos = line.position.get();
    if !state.incsearch.incsearch_postponed {
        return 1;
    }
    reovim_command_line_changed(line, state)
}

struct PreviewUndo {
    synced: bool,
    oldhead: Option<reovim_base::arena::UndoStepId>,
    newhead: Option<reovim_base::arena::UndoStepId>,
    curhead: Option<reovim_base::arena::UndoStepId>,
    numhead: i32,
    seq_last: i32,
    save_nr_last: i32,
    seq_cur: i32,
    time_cur: i64,
    save_nr_cur: i32,
    line_ptr: Option<OptionText>,
    line_lnum: i32,
    line_colnr: i32,
}

impl PreviewUndo {
    fn save(mut buf: LiveBufferMut<'_>) -> Self {
        let r = buf.as_ref();
        let synced = r.read(buf::UNDO_SYNCED);
        let oldhead = r.read(buf::U_OLDHEAD);
        let newhead = r.read(buf::U_NEWHEAD);
        let curhead = r.read(buf::U_CURHEAD);
        let numhead = r.read(buf::U_NUMHEAD);
        let seq_last = r.read(buf::U_SEQ_LAST);
        let save_nr_last = r.read(buf::U_SAVE_NR_LAST);
        let seq_cur = r.read(buf::U_SEQ_CUR);
        let time_cur = r.read(buf::U_TIME_CUR);
        let save_nr_cur = r.read(buf::U_SAVE_NR_CUR);
        let line_lnum = r.read(buf::U_LINE_LNUM);
        let line_colnr = r.read(buf::U_LINE_COLNR);
        let line_ptr = buf.replace_text(buf::U_LINE_PTR, None);
        Self {
            synced,
            oldhead,
            newhead,
            curhead,
            numhead,
            seq_last,
            save_nr_last,
            seq_cur,
            time_cur,
            save_nr_cur,
            line_ptr,
            line_lnum,
            line_colnr,
        }
    }

    fn restore(self, mut buf: LiveBufferMut<'_>) {
        buf.write(buf::U_OLDHEAD, self.oldhead);
        buf.write(buf::U_NEWHEAD, self.newhead);
        buf.write(buf::U_CURHEAD, self.curhead);
        buf.write(buf::U_NUMHEAD, self.numhead);
        buf.write(buf::U_SEQ_LAST, self.seq_last);
        buf.write(buf::U_SAVE_NR_LAST, self.save_nr_last);
        buf.write(buf::U_SEQ_CUR, self.seq_cur);
        buf.write(buf::U_TIME_CUR, self.time_cur);
        buf.write(buf::U_SAVE_NR_CUR, self.save_nr_cur);
        buf.set_text(buf::U_LINE_PTR, self.line_ptr);
        buf.write(buf::U_LINE_LNUM, self.line_lnum);
        buf.write(buf::U_LINE_COLNR, self.line_colnr);
        // Restoring synchronized state is conditional on the restored current head.
        if buf.as_ref().read(buf::U_CURHEAD).is_none() {
            buf.write(buf::UNDO_SYNCED, self.synced);
        }
    }
}

struct PreviewBufInfo {
    buffer: BufferNumber,
    modifiable: i32,
    undolevels: i64,
    changed: i32,
    op_start: crate::value::mbyte::Position,
    op_end: crate::value::mbyte::Position,
    changedtick: i64,
    undo: PreviewUndo,
}

struct PreviewWinInfo {
    window: WindowId,
    cursor: crate::value::mbyte::Position,
    view: ViewState,
    cursorline: i32,
    cursorcolumn: i32,
}

struct PreviewState {
    buffers: Vec<PreviewBufInfo>,
    windows: Vec<PreviewWinInfo>,
    hlsearch: bool,
    cmdmod_flags: i32,
    cmdmod_split: i32,
    cmdmod_tab: i32,
    win_sizes: crate::garray::GArray,
}

fn borrowed_api_string(slice: &[u8]) -> crate::decoration::ApiString {
    crate::decoration::ApiString {
        data: slice.as_ptr().cast_mut(),
        size: slice.len(),
    }
}
/// A chunk of the command line for the UI: attribute, text, highlight group.
fn command_content_item(
    arena: &mut crate::script::api_object::UiArena,
    attribute: i32,
    text: crate::decoration::ApiString,
    highlight: i32,
) -> crate::decoration::ApiObject {
    use crate::decoration::{ApiData, ApiObject};
    let number = |n: i32| ApiObject {
        kind: 2,
        data: ApiData { integer: n.into() },
    };
    let item = [number(attribute), text.into(), number(highlight)];
    crate::script::api_build::arena_array_of(Some(arena), &item).into()
}
fn reovim_ui_ext_cmdline_show(line: &CommandLine) {
    use crate::script::api_build::{Slots, arena_bytes};
    let mut arena = crate::script::api_object::UiArena::new();
    let chunks = line.colored.borrow().chunks.clone();
    let text_bytes = line.text().to_vec();
    let prompt_bytes = line
        .prompt
        .borrow()
        .as_deref()
        .map_or_else(Vec::new, |p| p.to_bytes().to_vec());
    let mut content;
    if reovim_base::editor_globals::cmdline_star() != 0 {
        content = Slots::objects(Some(&mut arena), 1);
        let length = {
            let current = command_line::current();
            let text = current.terminated_text();
            reovim_base::mbyte::cluster_count(text.to_bytes())
        };
        let masked = arena_bytes(Some(&mut arena), &vec![b'*'; length]);
        content.push(command_content_item(&mut arena, 0, masked, 0));
    } else if !chunks.is_empty() {
        content = Slots::objects(Some(&mut arena), chunks.len());
        for chunk in &chunks {
            let attribute = if chunk.highlight == 0 {
                0
            } else {
                crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_id2attr(chunk.highlight)
            };
            assert!(chunk.end >= chunk.start);
            let start = (chunk.start as usize).min(text_bytes.len());
            let end = (chunk.end as usize).min(text_bytes.len());
            let text = borrowed_api_string(&text_bytes[start..end]);
            content.push(command_content_item(
                &mut arena,
                attribute,
                text,
                chunk.highlight,
            ));
        }
    } else {
        content = Slots::objects(Some(&mut arena), 1);
        let nul = text_bytes
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(text_bytes.len());
        content.push(command_content_item(
            &mut arena,
            0,
            borrowed_api_string(&text_bytes[..nul]),
            0,
        ));
    }
    let first_byte = line.first.get() as u8;
    let first_arr = [first_byte];
    let first_slice = if first_byte != 0 {
        &first_arr[..]
    } else {
        &[][..]
    };
    // SAFETY: `content`, `text_bytes`, `first_slice`, and `prompt_bytes` stay alive across the call.
    unsafe {
        crate::options::retired::ui_call_cmdline_show(
            content.into_array(),
            line.position.get() as i64,
            borrowed_api_string(first_slice),
            borrowed_api_string(&prompt_bytes),
            line.indent.get() as i64,
            line.level.get() as i64,
            line.highlight.get() as i64,
        );
    }
    if let Some((character, shift)) = special_char(line) {
        crate::completion::ex_getln_retired::c_reovim_cmdline_special_ui(
            character as i32,
            shift,
            line.level.get(),
        );
    }
}

fn reovim_cmdline_paste(register: i32, literally: bool, remove_carriage_return: bool) -> bool {
    if !matches!(register, 6 | 16 | 23 | 1 | 12)
        && !crate::options::host::cmdline_valid_register(register, false)
    {
        return false;
    }
    crate::options::host::cmdline_paste_breakcheck();
    if reovim_base::editor_globals::got_int() {
        return false;
    }
    let mut argument = ptr::null_mut();
    let mut allocated = false;
    let lock = reovim_base::live_state::TextLock::enter();
    // SAFETY: `argument` and `allocated` are valid out-parameters for `get_spec_reg`.
    let special = unsafe {
        crate::options::host::cmdline_special_register(
            register,
            &mut argument,
            &mut allocated,
            true,
        )
    };
    drop(lock);
    if !special {
        return crate::options::host::cmdline_register_paste(
            register,
            literally,
            remove_carriage_return,
        );
    }
    if argument.is_null() {
        return false;
    }
    // SAFETY: `cmdline_special_register` returned a valid NUL-terminated C string.
    let arg_cstr = unsafe { CStr::from_ptr(argument.cast()) };
    let arg_bytes = arg_cstr.to_bytes();
    let mut skip = 0usize;
    if reovim_base::option_values::INCSEARCH.get() && register == 23 {
        let line = command_line::current();
        let text = line.text();
        let end = (line.position.get().max(0) as usize).min(text.len());
        let mut word = end;
        while word > 0 {
            let start = word - (reovim_base::mbyte::head_off(&text[..end], word - 1) + 1);
            if !crate::options::retired::vim_iswordc(reovim_base::mbyte::char_value(
                &text[start..end],
            )) {
                break;
            }
            word = start;
        }
        let length = end - word;
        let word_slice = &text[word..end];
        let same = if reovim_base::option_values::IGNORECASE.get() {
            crate::options::host::cmdline_compare_insensitive(word_slice, arg_bytes, length) == 0
        } else {
            command_prefix_equal(word_slice, arg_bytes, length)
        };
        if same {
            skip = length.min(arg_bytes.len());
        }
    }
    reovim_cmdline_paste_str(cstr_tail(arg_cstr, skip), literally);
    if allocated {
        // SAFETY: `allocated` means `cmdline_special_register` transferred heap ownership to us.
        unsafe { crate::allocation::xfree(argument.cast()) };
    }
    true
}

fn command_prefix_equal(left: &[u8], right: &[u8], length: usize) -> bool {
    let n_left = left.len().min(length);
    let n_right = right.len().min(length);
    n_left == n_right && left[..n_left] == right[..n_right]
}
fn reovim_command_line_next_histidx(state: &mut CommandLineState, next_match: bool) {
    let kind = state.histype;
    let start = state.save_hiscnt;
    let key = state.key;
    let history_keys = crate::options::host::cmdline_history_keys();
    // <Up> and <Down> look for a line that starts with the typed text.
    let prefix = if key == history_keys[0] || key == history_keys[1] {
        state.lookfor.as_deref()
    } else {
        None
    };
    state.hiscnt =
        crate::options::host::cmdline_history_step(kind, state.hiscnt, start, prefix, next_match);
}
/// Rewrites unescaped search history delimiters from `old_sep` to `new_sep`, escaping unescaped `new_sep`.
pub(crate) fn rewrite_search_history_delimiters(text: &[u8], old_sep: u8, new_sep: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() + 1);
    for (index, &character) in text.iter().enumerate() {
        let escaped = index > 0 && text[index - 1] == b'\\';
        if character == old_sep && !escaped {
            out.push(new_sep);
        } else {
            if character == new_sep && !escaped {
                out.push(b'\\');
            }
            out.push(character);
        }
    }
    out.push(0);
    out
}

fn reovim_command_line_browse_history(line: &CommandLine, state: &mut CommandLineState) -> i32 {
    let kind = state.histype;
    if kind == -1 || crate::options::host::cmdline_history_length() == 0 || state.firstc == 0 {
        return 1;
    }
    state.save_hiscnt = state.hiscnt;
    if state.lookfor.is_none() {
        let position = line.position.get().max(0) as usize;
        let saved = {
            let text = line.text();
            let prefix = &text[..text.len().min(position)];
            let nul = prefix.iter().position(|&b| b == 0).unwrap_or(prefix.len());
            prefix[..nul].to_vec()
        };
        state.lookfor = Some(saved);
    }
    let key = state.key;
    let next = key == 14 || crate::options::host::cmdline_history_keys()[1..].contains(&key);
    reovim_command_line_next_histidx(state, next);
    let index = state.hiscnt;
    if index == state.save_hiscnt {
        crate::options::host::completion_beep_flush();
        return 1;
    }
    line.clear_text();
    state.expansion.context.set(expand::NOTHING);
    let from_history = if index == crate::options::host::cmdline_history_length() {
        None
    } else {
        crate::options::host::cmdline_history_line(kind, index)
    };
    let old = state.lookfor.as_deref().unwrap_or(&[]);
    let (text, separator) = from_history
        .as_ref()
        .map_or((old, None), |(text, separator)| {
            (text.to_bytes(), Some(*separator))
        });
    let first = state.firstc;
    if let Some(separator) =
        separator.filter(|&separator| kind == 1 && i32::from(separator) != first)
    {
        let rewritten = rewrite_search_history_delimiters(text, separator, first as u8);
        let final_length = rewritten.len() - 1;
        line.set_text(&rewritten[..final_length]);
        line.position.set(final_length as i32);
    } else {
        line.set_text(text);
        line.position.set(text.len() as i32);
    }
    redraw_command_line(line);
    2
}

fn reovim_command_line_insert_reg(line: &CommandLine, state: &mut CommandLineState) -> i32 {
    let saved = crate::completion::ex_getln_retired::new_position();
    reovim_putcmdline(line, b'"' as i8, true);
    let keys = reovim_base::live_state::UnmappedKeys::enter();
    let mut key = crate::options::host::cmdline_plain_character();
    state.key = key;
    if key == 15 {
        key = 18;
    }
    if key == 18 {
        state.key = crate::options::host::cmdline_plain_character();
    }
    drop(keys);
    crate::completion::ex_getln_retired::set_new_position(-1);
    if state.key == b'=' as i32 {
        if line.first.get() == b'=' as i32 || reovim_base::editor_globals::cmdline_star() > 0 {
            crate::options::host::completion_beep_flush();
            state.key = 27;
        } else {
            state.key = crate::options::host::cmdline_expression_register();
        }
    }
    let mut literally = false;
    let register = state.key;
    if register != 27 {
        literally = key == 18
            || register == b'*' as i32
            || register == b'+' as i32
            || (0..=127).contains(&register) && (register as u8).is_ascii_alphanumeric();
        reovim_cmdline_paste(register, literally, false);
        if crate::options::retired::aborting() {
            state.gotesc = true;
            return 3;
        }
        reovim_base::editor_globals::set_key_typed(false);
        let new_pos = crate::completion::ex_getln_retired::new_position();
        if new_pos >= 0 {
            line.position.set(line.length.get().min(new_pos));
        }
    }
    crate::completion::ex_getln_retired::set_new_position(saved);
    line.special_char.set(0);
    redraw_command_line(line);
    if literally { 2 } else { 1 }
}
fn reovim_command_line_handle_ctrl_bsl(line: &CommandLine, state: &mut CommandLineState) -> i32 {
    let keys = reovim_base::live_state::UnmappedKeys::enter();
    let key = crate::options::host::cmdline_plain_character();
    state.key = key;
    drop(keys);
    if key != 14
        && key != 7
        && (key != b'e' as i32
            || (line.first.get() == b'=' as i32 && reovim_base::editor_globals::key_typed())
            || reovim_base::editor_globals::cmdline_star() > 0)
    {
        crate::options::host::cmdline_unget_character(key);
        return 4;
    }
    if key == b'e' as i32 {
        let position = line.position.get();
        crate::completion::ex_getln_retired::set_new_position(if position == line.length.get() {
            99999
        } else {
            position
        });
        let expression = crate::options::host::cmdline_expression_register();
        state.key = expression;
        if expression == b'=' as i32 {
            let lock = reovim_base::live_state::TextLock::enter();
            let text = crate::options::host::cmdline_expression_line();
            drop(lock);
            // SAFETY: `cmdline_expression_line` returns an owned NUL-terminated heap string or NULL.
            if let Some(expr) = unsafe { crate::allocation::HeapText::from_raw(text) } {
                let expr_bytes = expr.to_bytes();
                let length = expr_bytes.len();
                line.grow(length as i32 + 1);
                line.replace_range(0..line.length.get(), expr_bytes);
                line.position
                    .set((length as i32).min(crate::completion::ex_getln_retired::new_position()));
                reovim_base::editor_globals::set_key_typed(false);
                redraw_command_line(line);
                return 2;
            }
        }
        crate::options::host::completion_beep_flush();
        reovim_base::editor_globals::set_got_int(false);
        reovim_base::editor_globals::set_did_emsg(0);
        reovim_base::editor_globals::set_emsg_on_display(false);
        redraw_command_line(line);
        return 1;
    }
    state.gotesc = true;
    3
}

/// Steps backward by one UTF-8 character/grapheme cluster inside `buf` starting from byte offset `pos`.
pub(crate) fn command_previous_char_offset(buf: &[u8], pos: usize) -> usize {
    if pos == 0 || pos > buf.len() {
        return pos;
    }
    let prev = pos - 1;
    prev.saturating_sub(crate::value::mbyte::utf_head_off_slice(buf, prev))
}

fn reovim_command_line_erase_chars(line: &CommandLine, state: &mut CommandLineState) -> i32 {
    let delete_keys = crate::options::host::cmdline_delete_keys();
    let delete = delete_keys[0];
    if state.key == delete_keys[1] {
        state.key = delete;
    }
    if state.key == delete && line.position.get() != line.length.get() {
        line.position.set(line.position.get() + 1);
    }
    if state.key == delete {
        let advance = {
            let text = line.text();
            reovim_base::mbyte::next_off(&text, line.position.get().max(0) as usize) as i32
        };
        line.position.set(line.position.get() + advance);
    }
    if line.position.get() > 0 {
        let previous = line.position.get();
        let offset = {
            let text = line.text();
            let mut offset = command_previous_char_offset(&text, previous as usize);
            if state.key == 23 {
                while offset > 0 && matches!(text.get(offset), Some(9..=13 | 32)) {
                    offset = command_previous_char_offset(&text, offset);
                }
                let class = crate::value::mbyte::class(text.get(offset..).unwrap_or_default());
                while offset > 0
                    && crate::value::mbyte::class(text.get(offset..).unwrap_or_default()) == class
                {
                    offset = command_previous_char_offset(&text, offset);
                }
                if crate::value::mbyte::class(text.get(offset..).unwrap_or_default()) != class {
                    offset +=
                        reovim_base::mbyte::cluster_len(text.get(offset..).unwrap_or_default());
                }
            }
            offset
        };
        line.position.set(offset as i32);
        line.replace_range(line.position.get()..previous, &[]);
        if line.length.get() == 0 {
            state.incsearch.search_start = state.incsearch.save_cursor;
            state.incsearch.old_viewstate = state.incsearch.init_viewstate;
        }
        redraw_command_line(line);
    } else if line.length.get() == 0
        && state.key != 23
        && line.prompt.borrow().is_none()
        && state.indent == 0
    {
        if reovim_base::editor_globals::exmode_active() || line.first.get() == b'>' as i32 {
            return 1;
        }
        line.clear_text();
        if !reovim_base::editor_globals::cmd_silent()
            && !crate::upcalls_l6_ui::reovim_upcall_l6u_has(0)
        {
            reovim_base::editor_globals::set_msg_col(0);
            crate::message::reovim_msg_putchar(b' ' as i32);
        }
        state.incsearch.search_start = state.incsearch.save_cursor;
        reovim_base::editor_globals::set_redraw_cmdline(true);
        return 3;
    }
    2
}
fn reovim_command_line_end_wildmenu(
    line: &CommandLine,
    state: &mut CommandLineState,
    key_is_wild: bool,
    key: i32,
) {
    if reovim_cmdline_pum_active() {
        if key != -1 {
            let deleting = crate::options::host::cmdline_delete_keys().contains(&key)
                || matches!(key, 8 | 23 | 21);
            state.pum_defer_remove = state.pum_defer_remove
                && !key_is_wild
                && !matches!(key, 9 | 32)
                && (crate::options::retired::vim_isprintc(key) || deleting);
        }
        reovim_cmdline_pum_remove(key != -1 && state.pum_defer_remove);
    }
    let xp = &*state.expansion;
    if xp.file_count() != -1 {
        expand_one(xp, c"", None, 0, 1);
    }
    state.did_wild_list = false;
    let history_keys = crate::options::host::cmdline_history_keys();
    if !reovim_base::option_values::WILDMENU.get()
        || (key != history_keys[0] && key != history_keys[1])
    {
        xp.context.set(expand::NOTHING);
    }
    state.wim_index = 0;
    reovim_wildmenu_cleanup(line);
}

fn reovim_nextwild(xp: &Expand, mode: i32, options: i32, escape: bool) -> i32 {
    let current_line = command_line::current();
    let line = &*current_line;
    let triggered = options & 0x10000 != 0;
    let navigating = matches!(mode, 4 | 5 | 11 | 12 | 13);
    let special = crate::options::host::completion_special_contexts();
    if xp.file_count() == -1 {
        crate::completion::retired::set_completion_search_origin(xp.pre_incsearch_position.get());
        if line.from_input.get()
            && line.input_context.get() == crate::options::COMPLETION_COMMAND_CONTEXT
        {
            set_line_context(xp, line, false);
        } else {
            crate::completion::retired::set_may_expand_pattern(options & 0x8000 != 0);
            reovim_set_expand_context(xp);
            crate::completion::retired::set_may_expand_pattern(false);
        }
        if xp.context.get() == special[6] {
            crate::upcalls::reovim_lua_expand_pat(xp);
        }
        crate::completion::retired::set_show_tail(reovim_expand_showtail(xp));
    }
    let current = xp.context.get();
    if current == crate::options::EXPAND_UNSUCCESSFUL {
        crate::options::host::completion_beep_flush();
        return 1;
    }
    if current == expand::NOTHING {
        return 0;
    }
    // Script code that runs from here on may put another, shorter line in place of this one, and may
    // have done so since an earlier match was found.
    let start = xp.start().unwrap_or(0);
    let position = line.position.get() as usize;
    let typed_length = position.saturating_sub(start);
    xp.pattern_length.set(typed_length);
    if triggered
        && current == crate::options::COMPLETION_COMMAND_CONTEXT
        && xp.pattern_length.get() == 0
    {
        return 0;
    }
    if !reovim_base::editor_globals::cmd_silent()
        && !triggered
        && !navigating
        && !crate::upcalls_l6_ui::reovim_upcall_l6u_has(0)
        && !crate::upcalls_l6_ui::reovim_upcall_l6u_has(3)
    {
        crate::message::msg_puts_bytes(b"...");
        crate::options::host::completion_ui_flush();
    }
    let selected = if navigating {
        expand_one(xp, c"", None, 0, mode)
    } else {
        // The text up to the cursor or its first NUL.
        let typed = line
            .text()
            .get(start..position)
            .unwrap_or_default()
            .split(|&byte| byte == 0)
            .next()
            .unwrap_or_default()
            .to_vec();
        let original = CString::new(typed.as_slice()).expect("cut at the first NUL");
        let starred =
            if reovim_cmdline_fuzzy_completion_supported(xp) || current == expand::PATTERN_IN_BUF {
                None
            } else {
                Some(starred(&typed, current))
            };
        let flags = options
            | 0x02
            | 0x10
            | 0x40
            | if escape { 0x80 } else { 0 }
            | if reovim_base::option_values::WILDIGNORECASE.get() {
                0x100
            } else {
                0
            };
        let pattern = starred.unwrap_or_else(|| original.clone());
        expand_one(xp, &pattern, Some(original), flags, mode).filter(|result| {
            // The longest match is not taken when it is shorter than what comes before a wildcard.
            let line = line.text();
            let mut typed = line.iter().skip(start).take(typed_length);
            mode != 7
                || result.count_bytes()
                    >= typed
                        .position(|b| matches!(b, b'*' | b'?'))
                        .unwrap_or(typed_length)
        })
    };
    if !navigating {
        let orig = {
            let text = line.text();
            text.split(|&byte| byte == 0)
                .next()
                .and_then(|text| CString::new(text).ok())
        };
        retired::with_original_line(|original| *original = orig);
    }
    if let Some(selected) = selected
        .as_deref()
        .filter(|_| !reovim_base::editor_globals::got_int() && options & 0x4000 == 0)
    {
        let new_length =
            line.length.get() + selected.count_bytes() as i32 - xp.pattern_length.get() as i32;
        if new_length + 4 > line.capacity() {
            line.grow(new_length + 4);
        }
        line.put_match(start, xp.pattern_length.get(), selected.to_bytes());
    }
    redraw_command_line(line);
    reovim_cursorcmd(line);
    if xp.context.get() == special[7] && selected.is_none() {
        return 0;
    }
    if xp.file_count() <= 0 && selected.is_none() {
        crate::options::host::completion_beep_flush();
    } else if xp.file_count() == 1 && options & 0x4000 == 0 && !navigating {
        expand_one(xp, c"", None, 0, 1);
    }
    1
}

fn reovim_command_line_wildchar_complete(state: &mut CommandLineState) -> i32 {
    let current_line = command_line::current();
    let line = &*current_line;
    let mut options = 0x08;
    let escape = state.firstc != b'@' as i32;
    let key = state.key;
    let clear_if_empty = key == crate::options::COMMAND_WILD_KEY;
    let values = crate::options::host::cmdline_wildmode_values();
    let noselect =
        reovim_base::option_values::WILDMENU.get() && WILDMODE_FLAGS.get()[0] & values[4] != 0;
    let xp = &*state.expansion;
    if WILDMODE_FLAGS.get()[state.wim_index as usize] & values[3] != 0 {
        options |= 0x1000;
    }
    let result;
    if xp.file_count() > 0 {
        let active = WILDMODE_FLAGS.get()[state.wim_index as usize];
        if xp.file_count() > 1 && !state.did_wild_list && active & values[2] != 0 {
            reovim_showmatches(xp, false, true, noselect);
            redraw_command_line(line);
            state.did_wild_list = true;
        }
        result = if active & values[0] != 0 {
            reovim_nextwild(xp, 7, options, escape)
        } else if active & values[1] != 0 {
            reovim_nextwild(xp, 4, options, escape)
        } else {
            1
        };
    } else {
        let longest = WILDMODE_FLAGS.get()[0] & values[0] != 0;
        let list = WILDMODE_FLAGS.get()[0] & values[2] != 0;
        let full = WILDMODE_FLAGS.get()[0] & values[1] != 0;
        state.wim_index = 0;
        if key == reovim_base::option_values::WILDCHAR.get() as i32
            || key == reovim_base::option_values::WILDCHARM.get() as i32
            || key == crate::options::COMMAND_WILD_KEY
            || key == 26
        {
            options |= 0x8000;
            if key == crate::options::COMMAND_WILD_KEY {
                options |= 0x10000;
            }
            xp.pre_incsearch_position.set(state.incsearch.search_start);
        }
        let before = line.position.get();
        result = if longest {
            reovim_nextwild(xp, 7, options, escape)
        } else {
            if noselect || list {
                options |= 0x4000;
            }
            reovim_nextwild(xp, 3, options, escape)
        };
        if clear_if_empty && xp.file_count() <= 0 {
            crate::options::host::cmdline_popup_check_clear();
        }
        if reovim_base::editor_globals::got_int() {
            crate::options::host::completion_peek_character();
            reovim_base::editor_globals::set_got_int(false);
            expand_one(xp, c"", None, 0, 1);
            xp.context.set(expand::NOTHING);
            return 2;
        }
        if result == 1 && xp.file_count() > if noselect { 0 } else { 1 } {
            if longest {
                let found = line.position.get() != before;
                if list || (reovim_base::option_values::WILDMENU.get() && full) {
                    reovim_showmatches(xp, reovim_base::option_values::WILDMENU.get(), list, true);
                } else if !found {
                    let list_next = WILDMODE_FLAGS.get()[1] & values[2] != 0;
                    let full_next = WILDMODE_FLAGS.get()[1] & values[1] != 0;
                    let noselect_next = WILDMODE_FLAGS.get()[1] & values[4] != 0;
                    if list_next
                        || (reovim_base::option_values::WILDMENU.get()
                            && (full_next || noselect_next))
                    {
                        if full_next && !noselect_next {
                            reovim_nextwild(xp, 4, options, escape);
                        } else {
                            reovim_showmatches(
                                xp,
                                reovim_base::option_values::WILDMENU.get(),
                                list_next,
                                noselect_next,
                            );
                        }
                        if list_next {
                            state.did_wild_list = true;
                        }
                    }
                }
            } else if list || (reovim_base::option_values::WILDMENU.get() && (full || noselect)) {
                reovim_showmatches(
                    xp,
                    reovim_base::option_values::WILDMENU.get(),
                    list,
                    noselect,
                );
            } else {
                crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(524288);
            }
            redraw_command_line(line);
            if list {
                state.did_wild_list = true;
            }
        } else if xp.file_count() == -1 {
            xp.context.set(expand::NOTHING);
        }
    }
    if state.wim_index < 3 {
        state.wim_index += 1;
    }
    if state.key == 27 {
        state.gotesc = true;
    }
    if result == 1 { 2 } else { 1 }
}

fn reovim_cmdpreview_open_buf() -> Option<BufferNumber> {
    let number = crate::completion::ex_getln_retired::cmdpreview_bufnr();
    let mut buffer = if number != 0 {
        crate::value::window::reovim_buflist_findnr(number)
    } else {
        ptr::null_mut()
    };
    if buffer.is_null() {
        let mut error = crate::script::api_own::OwnedError::default();
        // SAFETY: `error.slot()` is a valid out-parameter for `nvim_create_buf`.
        let created =
            unsafe { crate::options::host::cmdpreview_create_buffer(false, true, error.slot()) };
        if error.has_error() {
            return None;
        }
        buffer = crate::value::window::reovim_buflist_findnr(created as i32);
    }
    let preview = LiveBuffer::find(buffer)?;
    if Some(preview) == curbuf_live() {
        return None;
    }
    let mut save = crate::value::abi_types::AutoCommandSave::default();
    crate::autocmd::context::aucmd_prepbuf(&mut save, preview);
    let renamed = crate::options::host::cmdpreview_rename_buffer(c"[Preview]");
    crate::autocmd::context::aucmd_restbuf(&mut save);
    if renamed == 0 {
        return None;
    }
    crate::autocmd::context::aucmd_prepbuf(&mut save, preview);
    crate::value::window::reovim_buf_clear();
    {
        let mut current = curbuf_live_mut().expect("curbuf is non-null");
        current.write(buf::MODIFIABLE, 1);
        current.write(buf::UNDOLEVELS, -1);
        current.write(buf::TEXTWIDTH, 0);
    }
    crate::autocmd::context::aucmd_restbuf(&mut save);
    let buf_num = BufferNumber::of(preview);
    crate::completion::ex_getln_retired::set_cmdpreview_bufnr(preview.number());
    Some(buf_num)
}
fn reovim_cmdpreview_open_win(buffer: BufferNumber) -> Option<WindowId> {
    let saved = curwin_live().and_then(LiveWindow::id);
    if crate::value::window::reovim_win_split(
        reovim_base::option_values::CMDWINHEIGHT.get() as i32,
        crate::value::window::SPLIT_BOTTOM,
    ) == 0
    {
        return None;
    }
    let preview = curwin_live().and_then(LiveWindow::id);
    let mut error = crate::script::api_own::OwnedError::default();
    let buf_num = buffer.get().map_or(0, LiveBuffer::number);
    let mut result = 0;
    crate::upcalls_l6_api::reovim_upcall_l6a_try_call(error.slot(), &mut || {
        result = crate::value::window::reovim_do_buffer_ext(
            crate::options::CMDPREVIEW_GOTO_BUFFER,
            crate::options::CMDPREVIEW_FIRST_BUFFER,
            1,
            buf_num,
            0,
        );
    });
    if error.has_error() || result == 0 {
        return None;
    }
    if let Some(mut current) = curwin_live_mut() {
        current.write(win::CURSORLINE, 0);
        current.write(win::CURSORCOLUMN, 0);
        current.write(win::SPELL, 0);
        current.write(win::FOLDENABLE, 0);
    }
    crate::value::window::win_enter_ext(
        saved.and_then(WindowId::live),
        crate::options::CMDPREVIEW_ENTER_FLAGS,
    );
    preview
}
fn reovim_cmdpreview_close_win() {
    let number = crate::completion::ex_getln_retired::cmdpreview_bufnr();
    let buffer = if number != 0 {
        crate::value::window::reovim_buflist_findnr(number)
    } else {
        ptr::null_mut()
    };
    if let Some(live) = LiveBuffer::find(buffer) {
        crate::value::window::close_windows(Some(live), false);
    }
}

fn cmdmod_set_preview_flags(clear_split: bool) {
    use reovim_base::globals_retired::{CMDMOD_FLAGS, CMDMOD_SPLIT, CMDMOD_TAB, cmdmod};
    if clear_split {
        cmdmod.set_int(CMDMOD_SPLIT, 0);
    }
    cmdmod.set_int(CMDMOD_TAB, 0);
    cmdmod.set_int(
        CMDMOD_FLAGS,
        cmdmod.int(CMDMOD_FLAGS) | crate::options::CMDPREVIEW_NO_SWAP,
    );
}

fn reovim_cmdpreview_prepare() -> PreviewState {
    let mut buffers = Vec::new();
    let mut windows = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let preview_bufnr = crate::completion::ex_getln_retired::cmdpreview_bufnr();
    for window in windows_live_iter() {
        let Some(buffer) = window.buffer() else {
            continue;
        };
        if buffer.number() != preview_bufnr {
            let buffer_ptr = buffer.as_ptr();
            if seen.insert(buffer.number()) {
                let buf_num = BufferNumber::of(buffer);
                let modifiable = buffer.modifiable();
                let undolevels = buffer.read(buf::UNDOLEVELS);
                let changed = buffer.changed();
                let op_start = buffer.read(buf::OP_START);
                let op_end = buffer.read(buf::OP_END);
                let changedtick = buffer.read(buf::CHANGEDTICK);
                let undo = PreviewUndo::save(
                    LiveBufferMut::find(buffer_ptr).expect("live window buffer is valid"),
                );
                buffers.push(PreviewBufInfo {
                    buffer: buf_num,
                    modifiable,
                    undolevels,
                    changed,
                    op_start,
                    op_end,
                    changedtick,
                    undo,
                });
                crate::storage::undo::reovim_undo_clear(buffer_ptr);
                if let Some(mut buf_mut) = LiveBufferMut::find(buffer_ptr) {
                    buf_mut.write(buf::UNDOLEVELS, i32::MAX as i64);
                }
            }
            if let Some(win_id) = window.id() {
                windows.push(PreviewWinInfo {
                    window: win_id,
                    cursor: window.read(win::CURSOR),
                    view: ViewState::save(window),
                    cursorline: window.read(win::CURSORLINE),
                    cursorcolumn: window.read(win::CURSORCOLUMN),
                });
            }
            if let Some(mut win_mut) = LiveWindowMut::find(window.as_ptr()) {
                win_mut.write(win::CURSORLINE, 0);
                win_mut.write(win::CURSORCOLUMN, 0);
            }
        }
    }
    let hlsearch = reovim_base::option_values::HLSEARCH.get();
    let cmdmod_flags =
        reovim_base::globals_retired::cmdmod.int(reovim_base::globals_retired::CMDMOD_FLAGS);
    let cmdmod_split =
        reovim_base::globals_retired::cmdmod.int(reovim_base::globals_retired::CMDMOD_SPLIT);
    let cmdmod_tab =
        reovim_base::globals_retired::cmdmod.int(reovim_base::globals_retired::CMDMOD_TAB);
    let mut win_sizes = empty_garray();
    crate::value::window::win_size_save(Some(&mut win_sizes));
    crate::options::host::cmdpreview_save_search();
    reovim_base::option_values::HLSEARCH.set(false);
    cmdmod_set_preview_flags(true);
    crate::options::host::undo_sync(true);
    PreviewState {
        buffers,
        windows,
        hlsearch,
        cmdmod_flags,
        cmdmod_split,
        cmdmod_tab,
        win_sizes,
    }
}
fn reovim_cmdpreview_restore_state(mut info: PreviewState) {
    let preview_ns = crate::completion::ex_getln_retired::cmdpreview_ns() as u32;
    for saved in info.buffers {
        let Some(live_buf) = saved.buffer.get() else {
            continue;
        };
        let buffer_ptr = live_buf.as_ptr();
        if let Some(mut buf_mut) = saved.buffer.get_mut() {
            buf_mut.write(buf::CHANGED, saved.changed);
        }
        // SAFETY: `buffer_ptr` is a live `buf_T *` on the editor thread.
        unsafe {
            crate::options::host::cmdpreview_clear_marks(
                buffer_ptr,
                preview_ns,
                0,
                0,
                i32::MAX,
                i32::MAX,
            );
        }
        if live_buf.read(buf::U_SEQ_CUR) != saved.undo.seq_cur {
            let count = crate::storage::undo::sequences_back(live_buf).len() as i32;
            let mut context = crate::value::abi_types::AutoCommandSave::default();
            crate::autocmd::context::aucmd_prepbuf(&mut context, live_buf);
            if curbuf_live().is_some_and(|b| !b.read(buf::UNDO_SYNCED)) {
                crate::options::host::undo_sync(true);
            }
            if !crate::storage::undo::replay::undo_forget(count, false) {
                std::process::abort();
            }
            crate::autocmd::context::aucmd_restbuf(&mut context);
        }
        crate::storage::undo::reovim_undo_block_free(buffer_ptr);
        if let Some(buf_mut) = saved.buffer.get_mut() {
            saved.undo.restore(buf_mut);
        }
        let old_tick = saved.buffer.get().map_or(0, |b| b.read(buf::CHANGEDTICK));
        if saved.changedtick != old_tick {
            crate::value::window::buf_set_changedtick(saved.buffer.get_mut(), saved.changedtick);
        }
        if let Some(mut buf_mut) = saved.buffer.get_mut() {
            buf_mut.write(buf::OP_START, saved.op_start);
            buf_mut.write(buf::OP_END, saved.op_end);
            buf_mut.write(buf::UNDOLEVELS, saved.undolevels);
            buf_mut.write(buf::MODIFIABLE, saved.modifiable);
        }
    }
    for saved in info.windows {
        if let Some(mut win_mut) = saved.window.live_mut() {
            win_mut.write(win::CURSOR, saved.cursor);
            saved.view.restore(win_mut);
        }
        if let Some(mut win_mut) = saved.window.live_mut() {
            win_mut.write(win::CURSORLINE, saved.cursorline);
            win_mut.write(win::CURSORCOLUMN, saved.cursorcolumn);
            crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(win_mut.as_ref());
        }
    }
    reovim_base::globals_retired::cmdmod.set_int(
        reovim_base::globals_retired::CMDMOD_FLAGS,
        info.cmdmod_flags,
    );
    reovim_base::globals_retired::cmdmod.set_int(
        reovim_base::globals_retired::CMDMOD_SPLIT,
        info.cmdmod_split,
    );
    reovim_base::globals_retired::cmdmod
        .set_int(reovim_base::globals_retired::CMDMOD_TAB, info.cmdmod_tab);
    reovim_base::option_values::HLSEARCH.set(info.hlsearch);
    crate::options::host::cmdpreview_restore_search();
    crate::value::window::win_size_restore(Some(&mut info.win_sizes));
    // SAFETY: `info.win_sizes` is a valid local `GArray` populated by `win_size_save`.
    unsafe { crate::garray::reovim_ga_clear(&mut info.win_sizes) };
}

fn reovim_cmdpreview_may_show(line: &CommandLine) -> bool {
    let mut command = crate::value::abi_types::Exarg::new();
    command.set_line(line.text().to_vec(), 0, None);
    reovim_base::editor_globals::add_emsg_off(1);
    let parsed = crate::upcalls_l4_eval::reovim_upcall_l4e_parse_cmdline(
        &mut crate::ex_command::ExCommand::new(&mut command, None, None),
    );
    reovim_base::editor_globals::add_emsg_off(-1);
    let Some(parsed) = parsed else {
        return false;
    };
    let flags = command.argt;
    if flags & crate::options::CMDPREVIEW_PREVIEW_FLAG == 0 {
        crate::options::retired::undo_cmdmod(parsed);
        return false;
    }
    reovim_cursorcmd(line);
    reovim_cmdline_ui_flush();
    if flags & crate::options::CMDPREVIEW_RANGE_FLAG != 0 && command.line1 > command.line2 {
        core::mem::swap(&mut command.line1, &mut command.line2);
    }
    let mut split = reovim_base::option_values::INCCOMMAND.first_byte() == b's';
    let mut buffer = None;
    let mut window = None;
    reovim_base::editor_globals::adjust_emsg_silent(1);
    reovim_base::editor_globals::add_msg_silent(1);
    crate::options::host::cmdpreview_block_events();
    let saved = reovim_cmdpreview_prepare();
    if split {
        buffer = reovim_cmdpreview_open_buf();
        if buffer.is_none() {
            crate::options::set_direct(
                crate::options::CMDPREVIEW_OPTION_INDEX,
                GivenValue::Text(c"nosplit"),
                0,
                crate::options::NO_SCRIPT_ID,
            );
            split = false;
        }
    }
    if crate::completion::ex_getln_retired::cmdpreview_ns() == 0 {
        // SAFETY: Empty `ApiString` creates an anonymous namespace.
        let ns = unsafe {
            crate::options::host::cmdpreview_create_namespace(crate::decoration::ApiString {
                data: ptr::null_mut(),
                size: 0,
            }) as i32
        };
        crate::completion::ex_getln_retired::set_cmdpreview_ns(ns);
    }
    reovim_base::live_state::set_command_preview(true);
    let mut error = crate::script::api_own::OwnedError::default();
    let mut preview = 0;
    let mut parsed = Some(parsed);
    crate::upcalls_l6_api::reovim_upcall_l6a_try_call(error.slot(), &mut || {
        if let Some(parsed) = parsed.take() {
            preview = crate::options::retired::execute_cmd(
                &mut crate::ex_command::ExCommand::new(&mut command, None, None),
                parsed,
                true,
            );
        }
    });
    if error.has_error() {
        preview = 0;
    }
    if split
        && preview == 2
        && let Some(buf_num) = buffer
    {
        window = reovim_cmdpreview_open_win(buf_num);
        if window.is_none() {
            preview = 1;
        }
    }
    if preview != 0 {
        let disabled = reovim_base::editor_globals::redrawing_disabled();
        reovim_base::editor_globals::set_redrawing_disabled(0);
        crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
        reovim_base::editor_globals::set_redrawing_disabled(disabled);
    }
    if split && preview == 2 && window.is_some() {
        reovim_cmdpreview_close_win();
    }
    reovim_cmdpreview_restore_state(saved);
    crate::options::host::cmdpreview_unblock_events();
    reovim_base::editor_globals::add_msg_silent(-1);
    reovim_base::editor_globals::adjust_emsg_silent(-1);
    reovim_redrawcmdline();
    preview != 0
}

pub(crate) fn reovim_getcmdline_prompt(
    first: i32,
    prompt: Option<&CStr>,
    highlight: i32,
    expand: i32,
    argument: Option<&CStr>,
    callback: crate::value::Callback,
    keys: expand::PromptKeys<'_>,
) -> Option<crate::allocation::HeapText> {
    let saved_column = reovim_base::editor_globals::msg_col();
    let outer = command_line::begin();
    let line = command_line::current();
    line.prompt_id
        .set(crate::completion::ex_getln_retired::next_prompt_id());
    line.prompt.replace(prompt.map(CStr::to_owned));
    line.highlight.set(highlight);
    line.input_context.set(expand);
    line.input_argument.replace(argument.map(CStr::to_owned));
    line.from_input.set(first == b'@' as i32);
    line.highlight_callback
        .replace(Some(std::rc::Rc::new(callback)));
    line.one_key.set(keys.one_key);
    line.mouse_used
        .set(keys.mouse_used.is_some().then_some(false));
    let silent = reovim_base::editor_globals::cmd_silent();
    let message_silent = reovim_base::editor_globals::msg_silent();
    reovim_base::editor_globals::set_msg_silent(0);
    reovim_base::editor_globals::set_cmd_silent(false);
    let result = reovim_command_line_enter(first, 1, 0, false)
        .map(|text| crate::allocation::HeapText::copy_of(text.bytes()));
    line.redraw_state.set(0);
    // The prompt owns its callback: give the reference back before the outer line returns.
    if let Some(cb) = line.highlight_callback.take()
        && let Ok(mut cb) = std::rc::Rc::try_unwrap(cb)
    {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(&mut cb);
    }
    if let Some(used) = keys.mouse_used
        && line.mouse_used.get() == Some(true)
    {
        *used = true;
    }
    if let Some(outer) = outer {
        command_line::end(line, outer);
    }
    reovim_base::editor_globals::set_msg_silent(message_silent);
    reovim_base::editor_globals::set_cmd_silent(silent);
    if command_line::current().is_active() {
        reovim_base::editor_globals::set_msg_col(saved_column);
    }
    result
}

fn build_cmdline_block_line(
    arena: &mut crate::script::api_object::UiArena,
    text: &[u8],
) -> crate::decoration::ApiArray {
    use crate::decoration::{ApiData, ApiObject};
    use crate::script::api_build::{Slots, arena_bytes};
    let mut item = Slots::objects(Some(arena), 3);
    item.push(ApiObject {
        kind: 2,
        data: ApiData { integer: 0 },
    });
    item.push(arena_bytes(Some(arena), text).into());
    item.push(ApiObject {
        kind: 2,
        data: ApiData { integer: 0 },
    });
    let mut content = Slots::objects(Some(arena), 1);
    content.push(ApiObject {
        kind: 5,
        data: ApiData {
            array: item.into_array(),
        },
    });
    content.into_array()
}

fn send_cmdline_block_show(lines: &[Vec<u8>]) {
    use crate::decoration::{ApiData, ApiObject};
    use crate::script::api_build::Slots;
    let mut arena = crate::script::api_object::UiArena::new();
    let mut block = Slots::objects(Some(&mut arena), lines.len());
    for line in lines {
        let content = build_cmdline_block_line(&mut arena, line);
        block.push(ApiObject {
            kind: 5,
            data: ApiData { array: content },
        });
    }
    // SAFETY: `block` lives in `arena` for the duration of the synchronous UI broadcast.
    unsafe { crate::options::retired::ui_call_cmdline_block_show(block.into_array()) };
}

pub(crate) fn reovim_ui_ext_cmdline_block_append(indent: usize, line: &[u8]) {
    let mut full = Vec::with_capacity(indent + line.len());
    full.resize(indent, b' ');
    full.extend_from_slice(line);
    let count = crate::completion::ex_getln_retired::append_cmdline_block(full.clone());
    if count > 1 {
        let mut arena = crate::script::api_object::UiArena::new();
        let content = build_cmdline_block_line(&mut arena, &full);
        // SAFETY: `content` lives in `arena` for the duration of the synchronous UI broadcast.
        unsafe { crate::options::retired::ui_call_cmdline_block_append(content) };
    } else {
        send_cmdline_block_show(&[full]);
    }
}

fn command_color_push(chunks: &mut Vec<CommandColor>, start: i32, end: i32, highlight: i32) {
    chunks.push(CommandColor {
        start,
        end,
        highlight,
    });
}
pub(crate) fn reovim_color_expr_cmdline(line: &CommandLine) -> Vec<CommandColor> {
    let spans = {
        let text = line.terminated_text();
        crate::upcalls_l4_eval::reovim_upcall_l4e_expression_highlights(
            text.to_bytes(),
            crate::options::CMDLINE_EXPRESSION_FLAGS,
        )
    };
    let mut output = Vec::with_capacity(spans.len());
    let mut previous = 0;
    for (start, end, group) in spans {
        assert!(start < i32::MAX as usize);
        assert!(end < i32::MAX as usize);
        if start != previous {
            command_color_push(&mut output, previous as i32, start as i32, 0);
        }
        let highlight = crate::upcalls_l4_display::reovim_upcall_l4d_hg_lookup(group.to_bytes());
        command_color_push(&mut output, start as i32, end as i32, highlight);
        previous = end;
    }
    let length = line.length.get();
    if previous < length as usize {
        command_color_push(&mut output, previous as i32, length, 0);
    }
    output
}

#[allow(clippy::too_many_arguments)] // Native diagnostic formatter requires these independent arguments.
fn command_color_error(
    kind: i32,
    index: i32,
    start: i64,
    end: i64,
    previous: i64,
    length: i32,
    message: crate::message::FormatArg<'_>,
) {
    reovim_base::editor_globals::set_msg_scroll(1);
    crate::message::reovim_msg_putchar(10);
    use crate::message::FormatArg::{Signed, Str};
    const HLF_E: i32 = 6;
    let (format, args): (&core::ffi::CStr, &[crate::message::FormatArg]) = match kind {
        0 => (c"%s", &[Str(c"E5400: Callback should return list")]),
        1 => (
            c"E5401: List item %i is not a List",
            &[Signed(index.into())],
        ),
        2 => (
            c"E5402: List item %i has incorrect length: %d /= 3",
            &[Signed(index.into()), Signed(length.into())],
        ),
        3 => (
            c"E5403: Chunk %i start %lld not in range [%lld, %i)",
            &[
                Signed(index.into()),
                Signed(start),
                Signed(previous),
                Signed(length.into()),
            ],
        ),
        4 => (
            c"E5404: Chunk %i end %lld not in range (%lld, %i]",
            &[
                Signed(index.into()),
                Signed(end),
                Signed(start),
                Signed(length.into()),
            ],
        ),
        5 => (
            c"E5405: Chunk %i start %lld splits multibyte character",
            &[Signed(index.into()), Signed(start)],
        ),
        6 => (
            c"E5406: Chunk %i end %lld splits multibyte character",
            &[Signed(index.into()), Signed(end)],
        ),
        7 => (c"E5407: Callback has thrown an exception: %s", &[message]),
        8 => (
            c"E5408: Unable to get g:Nvim_color_cmdline callback: %s",
            &[message],
        ),
        _ => (c"E685: Internal error: %s", &[message]),
    };
    crate::message::smsg_fmt(HLF_E, format, args);
}
fn reovim_color_cmdline(line: &CommandLine) -> bool {
    use crate::value::{Callback, TypedPayload, Value};
    let prompt = line.prompt_id.get();
    {
        let text = line.terminated_text();
        let text_bytes = text.to_bytes();
        let mut colored = line.colored.borrow_mut();
        if colored.prompt == prompt
            && colored
                .text
                .as_deref()
                .is_some_and(|cached| cached == text_bytes)
        {
            return true;
        }
        colored.chunks.clear();
        if !line.is_active() || text_bytes.is_empty() {
            colored.text = None;
            return true;
        }
    }
    let mut chunks = Vec::new();
    let mut value = Value::new(TypedPayload::Unknown);
    // From g:Nvim_color_cmdline: released below, unlike the callback of the prompt.
    let mut global = Callback::None;
    let mut error = crate::script::api_own::OwnedError::default();
    let mut error_kind = 9;
    let mut failed = false;
    'work: {
        if prompt != crate::options::host::cmdline_color_previous_prompt() {
            crate::options::host::set_cmdline_color_previous_errors(0);
            crate::options::host::set_cmdline_color_previous_prompt(prompt);
        } else if crate::options::host::cmdline_color_previous_errors()
            >= crate::options::host::cmdline_color_error_limit()
        {
            break 'work;
        }
        let line_callback = line.highlight_callback.borrow().clone();
        let callback = if let Some(ref cb) = line_callback
            && !cb.is_none()
        {
            assert!(line.from_input.get());
            &**cb
        } else if line.first.get() == 58 {
            error_kind = 8;
            let mut found = None;
            crate::upcalls_l6_api::reovim_upcall_l6a_try_call(error.slot(), &mut || {
                // SAFETY: Global dictionary handle is valid for the editor thread.
                let dict = unsafe {
                    crate::options::host::cmdline_color_global_dictionary()
                        .ptr()
                        .as_mut()
                };
                found = dict.map_or(Some(Callback::None), |dictionary| {
                    dictionary.callback(b"Nvim_color_cmdline")
                });
            });
            let ok = found.is_some();
            global = found.unwrap_or_default();
            if error.has_error() || !ok {
                failed = true;
                break 'work;
            }
            &global
        } else {
            if line.first.get() == 61 {
                chunks = reovim_color_expr_cmdline(line);
            }
            &global
        };
        if callback.is_none() {
            break 'work;
        }
        let mut arg_bytes = {
            let text = line.text();
            let len = line.length.get().max(0) as usize;
            let mut buf = text[..text.len().min(len)].to_vec();
            buf.push(0);
            buf
        };
        let arg = Value::new(TypedPayload::Text(arg_bytes.as_mut_ptr()));
        crate::completion::ex_getln_retired::set_color_interrupted(false);
        error_kind = 7;
        let mut ok = false;
        crate::upcalls_l6_api::reovim_upcall_l6a_try_call(error.slot(), &mut || {
            let column = reovim_base::editor_globals::msg_col();
            reovim_base::editor_globals::add_msg_silent(1);
            ok = crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_call(
                callback,
                &mut [arg, crate::value::Value::unknown()],
                &mut value,
            );
            reovim_base::editor_globals::add_msg_silent(-1);
            reovim_base::editor_globals::set_msg_col(column);
            if reovim_base::editor_globals::got_int() {
                crate::completion::ex_getln_retired::set_color_interrupted(true);
            }
        });
        drop(arg_bytes);
        if error.has_error() || !ok {
            failed = true;
            break 'work;
        }
        let value_ref = TypvalRef::from_ref(&value);
        if value_ref.kind() != TypvalKind::List {
            command_color_error(0, 0, 0, 0, 0, 0, crate::message::FormatArg::Null);
            failed = true;
            break 'work;
        }
        let Some(list_ref) = value.as_list().map(ListRef::from_ref) else {
            break 'work;
        };
        let utf8_lengths = crate::options::host::cmdline_color_utf8_lengths();
        let mut previous = 0i64;
        for (idx, item) in list_ref.iter().enumerate() {
            let index = idx as i32;
            if item.kind() != TypvalKind::List {
                command_color_error(1, index, 0, 0, 0, 0, crate::message::FormatArg::Null);
                failed = true;
                break 'work;
            }
            let chunk_ref = item.as_list();
            let count = chunk_ref.map_or(0, |c| c.len());
            if count != 3 {
                command_color_error(2, index, 0, 0, 0, count, crate::message::FormatArg::Null);
                failed = true;
                break 'work;
            }
            let mut chunk_iter = chunk_ref.expect("count == 3 implies non-null chunk").iter();
            let (Some(first_tv), Some(second_tv), Some(third_tv)) =
                (chunk_iter.next(), chunk_iter.next(), chunk_iter.next())
            else {
                failed = true;
                break 'work;
            };
            let Some(start) = first_tv.get_number_checked() else {
                failed = true;
                break 'work;
            };
            let length = line.length.get();
            if !(previous <= start && start < length as i64) {
                command_color_error(
                    3,
                    index,
                    start,
                    0,
                    previous,
                    length,
                    crate::message::FormatArg::Null,
                );
                failed = true;
                break 'work;
            }
            if utf8_lengths[usize::from(line.byte(start as i32))] == 0 {
                command_color_error(5, index, start, 0, 0, 0, crate::message::FormatArg::Null);
                failed = true;
                break 'work;
            }
            if start != previous {
                command_color_push(&mut chunks, previous as i32, start as i32, 0);
            }
            let Some(end) = second_tv.get_number_checked() else {
                failed = true;
                break 'work;
            };
            if !(start < end && end <= length as i64) {
                command_color_error(
                    4,
                    index,
                    start,
                    end,
                    0,
                    length,
                    crate::message::FormatArg::Null,
                );
                failed = true;
                break 'work;
            }
            if end < length as i64 && utf8_lengths[usize::from(line.byte(end as i32))] == 0 {
                command_color_error(6, index, 0, end, 0, 0, crate::message::FormatArg::Null);
                failed = true;
                break 'work;
            }
            previous = end;
            let mut number = [0u8; 65];
            let Some(group) = third_tv.to_cstr(&mut number) else {
                failed = true;
                break 'work;
            };
            let highlight =
                crate::upcalls_l4_display::reovim_upcall_l4d_hg_lookup(group.to_bytes());
            command_color_push(&mut chunks, start as i32, end as i32, highlight);
        }
        let length = line.length.get();
        if previous < length as i64 {
            command_color_push(&mut chunks, previous as i32, length, 0);
        }
        crate::options::host::set_cmdline_color_previous_errors(0);
        break 'work;
    }
    if failed {
        if error.has_error() {
            command_color_error(
                error_kind,
                0,
                0,
                0,
                0,
                0,
                crate::message::FormatArg::Str(error.message().unwrap_or(c"")),
            );
            error = crate::script::api_own::OwnedError::default();
        }
        crate::options::host::set_cmdline_color_previous_errors(
            crate::options::host::cmdline_color_previous_errors() + 1,
        );
        line.colored.borrow_mut().chunks.clear();
        reovim_redrawcmdline();
    }
    assert!(!error.has_error());
    crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(&mut global);
    // The next key colours the line again: keep the buffer of the last text.
    let mut text = line.colored.borrow_mut().text.take().unwrap_or_default();
    line.read_into(&mut text);
    {
        let mut colored = line.colored.borrow_mut();
        colored.prompt = line.prompt_id.get();
        colored.text = Some(text);
        if !failed {
            colored.chunks = chunks;
        }
    }
    TypvalMut::from_mut(&mut value).clear();
    !failed
}

fn step_position(pos: &mut crate::value::mbyte::Position, forward: bool) {
    // SAFETY: `pos` is a valid mutable `Position` on the editor thread.
    unsafe {
        if forward {
            crate::options::host::cmdline_position_increase(pos);
        } else {
            crate::options::host::cmdline_position_decrease(pos);
        }
    }
}

fn may_do_command_line_next_incsearch(
    first: i32,
    count: i32,
    state: &mut IncsearchState,
    next: bool,
) -> i32 {
    crate::search::patterns::reovim_save_last_search_pattern();
    let mut skip = 0;
    let mut length = 0;
    let mut delimiter = 0;
    if !do_incsearch_highlighting(first, &mut delimiter, state, &mut skip, &mut length) {
        crate::search::patterns::reovim_restore_last_search_pattern();
        return 1;
    }
    let line = command_line::current();
    if length == 0 && line.byte(skip) == 0 {
        crate::search::patterns::reovim_restore_last_search_pattern();
        return 0;
    }
    crate::options::host::search_busy_start();
    crate::options::host::completion_ui_flush();
    let mut pattern = if delimiter == i32::from(line.byte(skip)) {
        let Some(last) = crate::search::patterns::state::remembered_pattern(false).text else {
            crate::search::patterns::reovim_restore_last_search_pattern();
            return 0;
        };
        last.bytes().to_vec()
    } else {
        let text = line.text();
        let rest = text.get(skip as usize..).unwrap_or_default();
        rest[..rest.len().min(length as usize)].to_vec()
    };
    // The closing delimiter is no part of the pattern; an escaped one is, without its backslash.
    if pattern.len() > 2 && pattern.last() == Some(&(first as u8)) {
        pattern.pop();
        if let Some(last) = pattern.last_mut()
            && *last == b'\\'
        {
            *last = first as u8;
        }
    }
    let mut position = if next {
        state.match_end
    } else {
        state.match_start
    };
    let mut flags = 0x80;
    if next {
        if (state.match_start.line, state.match_start.col)
            < (state.match_end.line, state.match_end.col)
        {
            step_position(&mut position, false);
        }
        flags += 0x1000;
    }
    if !reovim_base::option_values::HLSEARCH.get() {
        flags += 0x400;
    }
    reovim_base::editor_globals::add_emsg_off(1);
    let found = crate::search::patterns::searchit(
        crate::search::patterns::SearchQuery {
            win: curwin_live(),
            buf: curbuf_live(),
            dir: if next { 1 } else { -1 },
            pat: &pattern,
            saved_len: pattern.len(),
            count,
            options: flags,
            pat_use: 0,
        },
        &mut position,
        None,
        None,
    );
    reovim_base::editor_globals::add_emsg_off(-1);
    crate::options::host::search_busy_stop();
    if found != 0 {
        state.search_start = state.match_start;
        state.match_end = position;
        state.match_start = position;
        if !next && first != b'?' as i32 {
            state.search_start = position;
            step_position(&mut state.search_start, false);
        } else if next && first == b'?' as i32 {
            state.search_start = position;
            step_position(&mut state.search_start, true);
        }
        if (position.line, position.col) < (state.search_start.line, state.search_start.col) && next
        {
            state.search_start = position;
            step_position(&mut state.search_start, first == b'?' as i32);
        }
        set_search_match(&mut state.match_end);
        curwin_live_mut()
            .expect("curwin is non-null")
            .write(win::CURSOR, state.match_start);
        let win = curwin_live().expect("curwin is non-null");
        crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_cline_bef_curs(win);
        crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(win);
        crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(win);
        reovim_base::editor_globals::set_highlight_match(1);
        state.old_viewstate = ViewState::save(curwin_live().expect("curwin is non-null"));
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(
            crate::value::window::host::curwin(),
            40,
        );
        crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
        reovim_base::editor_globals::set_highlight_match(0);
        reovim_redrawcmdline();
        curwin_live_mut()
            .expect("curwin is non-null")
            .write(win::CURSOR, state.match_end);
    } else {
        crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(64);
    }
    crate::search::patterns::reovim_restore_last_search_pattern();
    0
}

/// Counts leading command separators/whitespace (` `, `\t`, `:`, `|`).
pub(crate) fn skip_leading_cmd_chars(input: &[u8]) -> usize {
    input
        .iter()
        .take_while(|b| matches!(b, b' ' | b'\t' | b':' | b'|'))
        .count()
}

/// Finds the byte offset immediately after the last unescaped space or tab in `buf`.
pub(crate) fn find_last_unescaped_blank_offset(buf: &[u8]) -> usize {
    let mut last_start = 0;
    let mut i = 0;
    while i < buf.len() {
        if matches!(buf[i], b' ' | b'\t') {
            last_start = i + 1;
            i += 1;
        } else if buf[i] == b'\\' && i + 1 < buf.len() && buf[i + 1] < 0x80 {
            i += 2;
        } else {
            i += 1;
        }
    }
    last_start
}

/// Finds what the end of the command at the start of `line` completes to. The result is the offset
/// of the next command on the line that is still to be looked at.
fn set_one_cmd_context(xp: &Expand, line: &CStr) -> Option<usize> {
    use crate::completion::user_context::usercmd_retired as excmd;
    let text = line.to_bytes();
    xp.reset();
    xp.set_command(line);
    let start = skip_leading_cmd_chars(text);
    xp.complete(expand::COMMANDS, line, start);
    // Only a comment, or nothing at all, can end the search before and after the range.
    match text.get(start) {
        None => return None,
        Some(b'"') => {
            xp.context.set(expand::NOTHING);
            return None;
        }
        Some(_) => {}
    }
    let (range, incomplete) = reovim_base::ex_scan::skip_ex_range(&text[start..]);
    if incomplete {
        xp.context.set(expand::NOTHING);
    }
    let command = start + range;
    xp.set_pattern(line, command);
    match text.get(command) {
        None => return None,
        Some(b'"') => {
            xp.context.set(expand::NOTHING);
            return None;
        }
        Some(b'|' | b'\n') => return Some(command + 1),
        Some(_) => {}
    }
    let name = command_name(cstr_tail(line, command), xp)?;
    xp.context.set(expand::NOTHING);
    let index = name.index;
    let mut at = command + name.end;
    let force = text.get(at) == Some(&b'!');
    if force {
        at += 1;
    }
    let (flags, mut user_context) = name.user.unwrap_or_else(|| {
        (
            crate::options::retired::excmd_get_argt(index),
            expand::NOTHING,
        )
    });
    let mut argument = skip_ascii_blanks(text, at);
    if flags & excmd::EX_ARGOPT != 0 {
        while text[argument..].starts_with(b"++") {
            let option = argument + 2;
            let is_blank = |byte: &u8| matches!(byte, 9..=13 | b' ');
            let Some(length) = text[option..].iter().position(is_blank) else {
                set_context_in_argopt(xp, cstr_tail(line, option));
                return None;
            };
            argument = skip_ascii_blanks(text, option + length);
        }
    }
    let mut filter = false;
    match index {
        excmd::CMD_write | excmd::CMD_update => {
            if text[argument..].starts_with(b">") {
                let appends = text[argument..].starts_with(b">>");
                argument = skip_ascii_blanks(text, argument + 1 + usize::from(appends));
            } else if index == excmd::CMD_write && text[argument..].starts_with(b"!") {
                argument += 1;
                filter = true;
            }
        }
        excmd::CMD_read => {
            filter = force;
            if text[argument..].starts_with(b"!") {
                argument += 1;
                filter = true;
            }
        }
        excmd::CMD_lshift | excmd::CMD_rshift => {
            let repeated = text[argument..]
                .iter()
                .take_while(|&&byte| byte == text[command])
                .count();
            argument = skip_ascii_blanks(text, argument + repeated);
        }
        _ => {}
    }
    if flags & excmd::EX_CMDARG != 0 && !filter && text[argument..].starts_with(b"+") {
        let end = argument + reovim_base::ex_scan::skip_argument(&text[argument..]);
        if end == text.len() {
            return Some(argument + 1);
        }
        argument = skip_ascii_blanks(text, end);
    }
    if flags & excmd::EX_TRLBAR != 0 && !filter {
        let quote_is_comment = flags & excmd::EX_NOTRLCOM == 0;
        at = argument;
        if index == excmd::CMD_redir && text[at..].starts_with(b"@\"") {
            at += 2;
        }
        while let Some(&byte) = text.get(at) {
            match byte {
                // CTRL-V takes the next character literally.
                22 => at += 1,
                b'|' | b'\n' if !text[..at].ends_with(b"\\") => return Some(at + 1),
                b'"' if quote_is_comment && !text[..at].ends_with(b"\\") => return None,
                _ => {}
            }
            at += 1;
        }
    }
    if flags & excmd::EX_EXTRA == 0
        && text
            .get(argument)
            .is_some_and(|byte| !matches!(byte, b'|' | b'"'))
    {
        return None;
    }
    xp.set_pattern(line, find_last_unescaped_blank_offset(text));
    let command = cstr_tail(line, command);
    let argument_text = cstr_tail(line, argument);
    if flags & excmd::EX_XFILE != 0 {
        let shell = filter
            || index == crate::options::BANG_COMMAND
            || index == crate::options::TERMINAL_COMMAND;
        set_context_for_wildcard_arg(xp, argument_text, shell, &mut user_context);
    }
    set_context_by_cmdname(
        command,
        index,
        xp,
        argument_text,
        flags,
        user_context,
        force,
    )
    .map(|next| argument + next)
}

fn wildmenu_shown_match(found: &FoundNames, index: i32, tail: bool) -> &CStr {
    let name = found.get(index as usize).unwrap_or_default();
    shown_name(name, tail)
}
fn wildmenu_grid_puts(col: i32, text: &[u8], attr: i32) {
    debug_assert!(text.last() == Some(&0));
    // SAFETY: `text` is a NUL-terminated buffer live across the synchronous grid draw.
    unsafe {
        crate::options::host::completion_grid_puts(col, text.as_ptr(), -1, attr);
    }
}
fn reovim_redraw_wildmenu(xp: &Expand, found: &FoundNames, mut selected: i32, tail: bool) {
    if found.is_empty() {
        return;
    }
    let count = found.len() as i32;
    let mut buffer = Vec::with_capacity(
        reovim_base::live_state::screen_columns().max(0) as usize
            * crate::options::COMPLETION_MAX_CHARACTER_BYTES
            + 1,
    );
    let mut first = crate::options::host::completion_first_match();
    let mut highlight = true;
    let mut selected_start = None;
    let mut selected_end = None;
    let mut selected_column = 0;
    if selected == -1 {
        selected = 0;
        highlight = false;
    }
    let mut cells =
        wildmenu_match_len(xp, wildmenu_shown_match(found, selected, tail).to_bytes()) + 3;
    let mut add_left = false;
    if selected == 0 {
        first = 0;
    } else if selected < first {
        first = selected;
        add_left = true;
    } else {
        for index in first..selected {
            cells +=
                wildmenu_match_len(xp, wildmenu_shown_match(found, index, tail).to_bytes()) + 2;
        }
        if first > 0 {
            cells += 2;
        }
        if cells > reovim_base::live_state::screen_columns() {
            first = selected;
            cells = 2;
            let mut index = selected;
            while index < count {
                cells +=
                    wildmenu_match_len(xp, wildmenu_shown_match(found, index, tail).to_bytes()) + 2;
                if cells >= reovim_base::live_state::screen_columns() {
                    break;
                }
                index += 1;
            }
            if index == count {
                add_left = true;
            }
        }
    }
    if add_left {
        while first > 0 {
            cells +=
                wildmenu_match_len(xp, wildmenu_shown_match(found, first - 1, tail).to_bytes()) + 2;
            if cells >= reovim_base::live_state::screen_columns() {
                break;
            }
            first -= 1;
        }
    }
    crate::options::host::set_completion_first_match(first);
    let mut group = 0;
    let window = curwin_live().expect("a current window");
    let fill = crate::upcalls_l6_grid::reovim_upcall_l6g_stl_fillchar_status(&mut group, window);
    let attribute = window.group_attribute(group);
    if first != 0 {
        buffer.extend_from_slice(b"< ");
    }
    cells = buffer.len() as i32;
    let mut index = first;
    while cells + wildmenu_match_len(xp, wildmenu_shown_match(found, index, tail).to_bytes()) + 2
        < reovim_base::live_state::screen_columns()
    {
        if index == selected {
            selected_start = Some(buffer.len());
            selected_column = cells;
        }
        let mut text = wildmenu_shown_match(found, index, tail).to_bytes();
        let context_value = xp.context.get();
        if (context_value == expand::MENUS || context_value == expand::MENUNAMES)
            && crate::options::host::menu_separator(text)
        {
            let mut translated = [0; 11];
            crate::upcalls_l4_eval::reovim_upcall_l4e_t_transchar(i32::from(b'|'), &mut translated);
            let shown = reovim_base::hashtab::cstr_prefix(&translated).0;
            buffer.extend_from_slice(shown);
            cells += shown.len() as i32;
        } else {
            while !text.is_empty() {
                let skip = skip_wildmenu_char(xp, text);
                text = text.get(skip..).unwrap_or_default();
                if text.is_empty() {
                    break;
                }
                let size = reovim_base::mbyte::cluster_len(text).max(1);
                let step = size.min(text.len());
                cells += crate::value::mbyte::first_cells(&text[..step]);
                if size > 1 {
                    buffer.extend_from_slice(&text[..step]);
                    text = &text[step..];
                } else {
                    let translated = crate::message::translated(
                        i32::from(text[0]),
                        true,
                        reovim_base::typed_refs::buffer_file_format(
                            crate::value::window::host::curbuf_live(),
                        ),
                    );
                    let shown = reovim_base::hashtab::cstr_prefix(&translated).0;
                    buffer.extend_from_slice(shown);
                    text = &text[1..];
                }
            }
        }
        if index == selected {
            selected_end = Some(buffer.len());
        }
        buffer.extend_from_slice(b"  ");
        cells += 2;
        index += 1;
        if index == count {
            break;
        }
    }
    if index != count {
        buffer.push(b'>');
        cells += 1;
    }
    buffer.push(0);
    let mut row = reovim_base::editor_globals::cmdline_row() - 1;
    if row >= 0 {
        if reovim_base::editor_globals::wild_menu_showing() == 0 {
            if reovim_base::editor_globals::msg_scrolled() > 0 {
                if reovim_base::editor_globals::cmdline_row()
                    == reovim_base::live_state::screen_rows() - 1
                {
                    crate::message::reovim_msg_scroll_up(false, false);
                    reovim_base::editor_globals::adjust_msg_scrolled(1);
                } else {
                    reovim_base::editor_globals::adjust_cmdline_row(1);
                    row += 1;
                }
                reovim_base::editor_globals::set_wild_menu_showing(2);
            } else {
                if lastwin_live().is_some_and(|w| w.status_height() == 0)
                    && crate::value::window::reovim_global_stl_height() == 0
                {
                    reovim_base::editor_globals::set_save_p_ls(
                        reovim_base::option_values::LASTSTATUS.get() as i32,
                    );
                    reovim_base::editor_globals::set_save_p_wmh(
                        reovim_base::option_values::WINMINHEIGHT.get() as i32,
                    );
                    reovim_base::option_values::LASTSTATUS.set(2);
                    reovim_base::option_values::WINMINHEIGHT.set(0);
                    crate::value::window::reovim_last_status(false);
                }
                reovim_base::editor_globals::set_wild_menu_showing(1);
            }
        }
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_start(
            if reovim_base::editor_globals::wild_menu_showing() == 2 {
                reovim_base::screen_grid::message_view()
            } else {
                reovim_base::screen_grid::default_view()
            },
            row,
        );
        wildmenu_grid_puts(0, &buffer, attribute);
        if let (Some(start), Some(end)) = (selected_start, selected_end)
            && highlight
        {
            buffer[end] = 0;
            // SAFETY: Highlight group constant lookup on the editor thread.
            let selected_attribute = unsafe {
                crate::upcalls_l6_grid::reovim_upcall_l6g_stl_global_attribute(
                    crate::options::COMPLETION_SELECTED_HIGHLIGHT,
                )
            };
            wildmenu_grid_puts(selected_column, &buffer[start..=end], selected_attribute);
        }
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_fill(
            cells,
            reovim_base::live_state::screen_columns(),
            fill,
            attribute,
        );
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_flush();
    }
    crate::upcalls_l6_screen::reovim_upcall_l6s_win_redraw_last_status();
}

// Small public adapters are migrated support, excluded from new body counts.
/// A line that the user types after `prompt`; none when it was left.
pub fn typed_line(prompt: i32, indent: i32) -> Option<reovim_base::line_source::SourceLine> {
    reovim_command_line_enter(prompt, 0, indent, true)
        .map(|text| reovim_base::line_source::SourceLine::copy_of(text.bytes()))
}
/// A line of the `:` prompt; none when it was left.
pub(crate) fn ex_prompt_line(
    prompt: i32,
    indent: i32,
) -> Option<reovim_base::line_source::SourceLine> {
    if reovim_base::editor_globals::exec_from_reg()
        && crate::options::host::completion_peek_character() == b':' as i32
    {
        crate::options::host::cmdline_get_character();
    }
    reovim_command_line_enter(prompt, 1, indent, true)
        .map(|text| reovim_base::line_source::SourceLine::copy_of(text.bytes()))
}

/// `input()` and `inputdialog()`: asks for a line and returns it, as a String with no text when there is
/// none. The prompt runs script code, which can change the options, so their texts are copies.
pub(crate) fn reovim_get_user_input(
    arguments: &mut [crate::value::Value],
    dialog: bool,
    secret: bool,
) -> crate::value::Value {
    use crate::value::{Callback, DICT, Value};
    let mut answer = Value::new(TypedPayload::Text(ptr::null_mut()));
    if reovim_base::live_state::command_preview() {
        return answer;
    }
    let mut number = [0u8; 65];
    let initial;
    let mut completion = None;
    let mut cancel = None;
    let mut callback = Callback::None;
    let has_options = arguments[0].kind == DICT;
    let prompt = if has_options {
        if arguments.len() > 1 {
            crate::message::emsg_cstr(c"E5050: {opts} must be the only argument");
            return answer;
        }
        let options = arguments[0].as_dict();
        // `Err` after an error message, `Ok(None)` without such an option.
        let mut option = |name: &[u8]| match options.and_then(|options| options.find_item(name)) {
            Some(item) => item
                .value
                .text(&mut number)
                .map(|text| Some(text.to_owned()))
                .ok_or(()),
            None => Ok(None),
        };
        let Ok(prompt) = option(b"prompt") else {
            return answer;
        };
        let Ok(default) = option(b"default") else {
            return answer;
        };
        initial = default.unwrap_or_default();
        let Ok(kind) = option(b"completion") else {
            return answer;
        };
        completion = kind;
        if let Some(options) = arguments[0].as_dict_mut() {
            let Some(highlight) = options.callback(b"highlight") else {
                return answer;
            };
            callback = highlight;
        }
        prompt.unwrap_or_default()
    } else {
        let mut texts = [None, None, None];
        for (argument, text) in arguments.iter().zip(&mut texts) {
            let Some(argument) = argument.text(&mut number) else {
                return answer;
            };
            *text = Some(argument.to_owned());
        }
        let [prompt, default, third] = texts;
        initial = default.unwrap_or_default();
        if dialog {
            cancel = third;
        } else {
            completion = third;
        }
        prompt.unwrap_or_default()
    };
    let mut kind = expand::NOTHING;
    let mut function = None;
    if let Some(completion) = &completion {
        let text = completion.to_bytes();
        let Some(parsed) = attributes::parse_completion(text, text.len()) else {
            return answer;
        };
        kind = parsed.kind;
        function = parsed.argument;
    }
    let mut last_line = prompt.as_c_str();
    if !crate::upcalls_l6_ui::reovim_upcall_l6u_has(0)
        && let Some(end) = prompt.to_bytes().iter().rposition(|&byte| byte == b'\n')
    {
        // Only the last line is part of the command line: the ones before it are a message.
        last_line = &prompt.as_c_str()[end + 1..];
        crate::value::window::eval_retired::msg_start();
        crate::message::reovim_msg_clr_eos();
        crate::message::msg_puts_hl_bytes(
            &prompt.to_bytes()[..=end],
            crate::options::retired::get_echo_hl_id(),
            false,
        );
        reovim_base::editor_globals::set_msg_didout(false);
        crate::message::reovim_msg_starthere();
    }
    reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
    reovim_base::key_input::with(|keys| keys.stuff_special(initial.to_bytes()));
    let busy = reovim_base::editor_globals::ex_normal_busy();
    reovim_base::editor_globals::set_ex_normal_busy(0);
    let line = reovim_getcmdline_prompt(
        if secret { 0 } else { i32::from(b'@') },
        Some(last_line),
        crate::options::retired::get_echo_hl_id(),
        kind,
        function.as_deref(),
        callback,
        expand::PromptKeys::default(),
    );
    reovim_base::editor_globals::set_ex_normal_busy(busy);
    if let Some(line) = line {
        answer.set_payload(TypedPayload::Text(line.into_raw()));
    } else if let Some(text) = &cancel {
        answer.set_payload(TypedPayload::Text(
            crate::allocation::HeapText::from(text.as_c_str()).into_raw(),
        ));
    } else if has_options
        && let Some(item) = arguments[0]
            .as_dict()
            .and_then(|options| options.find_item(b"cancelreturn"))
    {
        item.value.clone_into(&mut answer);
    }
    reovim_base::editor_globals::set_need_wait_return(false);
    reovim_base::editor_globals::set_msg_didout(false);
    answer
}

// Script-name lookup remains migrated support rather than a new logic body.
fn reovim_get_scriptnames_arg(_xp: &Expand, index: i32) -> *mut u8 {
    std::thread_local! {
        /// The name that was asked for last.
        static SHOWN: core::cell::RefCell<Vec<u8>> = const { core::cell::RefCell::new(Vec::new()) };
    }
    let Some(script) = crate::value::script_table::find(index.saturating_add(1)) else {
        return ptr::null_mut();
    };
    let mut shown = crate::environment::home::shown_buffer_name(
        None,
        script.name.as_deref(),
        crate::options::PATH_CAPACITY,
    );
    shown.push(0);
    let start = shown.as_mut_ptr();
    SHOWN.set(shown);
    start
}

pub use crate::value::abi_types::CommandContextRule;

// One original dispatch body. Immutable rule entries do not count as ported functions.
/// Sets what the argument of `command`, whose number is `index`, completes to. The result is the
/// offset in `argument` of the next command that is still to be looked at.
fn set_context_by_cmdname(
    command: &CStr,
    index: i32,
    xp: &Expand,
    argument: &CStr,
    flags: u32,
    context: i32,
    force: bool,
) -> Option<usize> {
    if crate::options::retired::COMPLETION_CONTEXT_USER_COMMANDS.contains(&index) {
        use crate::completion::user_context::{self, usercmd_retired as user};
        if flags & user::EX_XFILE != 0 {
            return None;
        }
        match context {
            expand::NOTHING => {}
            expand::MENUS => return ArgumentParser::Menu { command, force }.run(xp, argument),
            expand::MAPPINGS => {
                let map = ArgumentParser::Map {
                    command: c"map",
                    force,
                    is_abbreviation: false,
                    is_unmap: false,
                    index: user::CMD_map,
                };
                return map.run(xp, argument);
            }
            expand::COMMANDS => return Some(0),
            _ => xp.complete(
                context,
                argument,
                user_context::last_user_cmdarg_offset(argument.to_bytes(), cluster_length),
            ),
        }
        return None;
    }
    let rules = &crate::options::retired::COMPLETION_CONTEXT_RULES;
    let rule = usize::try_from(index)
        .ok()
        .and_then(|index| rules.get(index))?;
    match rule.action {
        0 => {}                                      // NONE
        1 => xp.complete(rule.context, argument, 0), // SET_PATTERN
        2 => xp.context.set(rule.context),           // CONTEXT_ONLY
        3 if xp.context.get() == expand::FILES => {
            // FIND
            xp.context.set(if findfunc_is_set() {
                expand::FINDFUNC
            } else {
                expand::FILES_IN_PATH
            });
        }
        4 if xp.context.get() == expand::FILES => xp.context.set(expand::DIRS_IN_CDPATH), // CD
        3 | 4 => {}
        5 => return Some(0),                                 // RETURN
        6 => return set_context_in_filter_cmd(xp, argument), // FILTER
        7 => return set_context_in_match_cmd(xp, argument),  // MATCH
        8 => {
            // USER_COMMAND
            return crate::completion::user_context::set_context_in_user_cmd(xp, argument);
        }
        9 | 10 => {
            // GLOBAL, SUBSTITUTE
            let found = if rule.action == 9 {
                find_cmd_after_global_offset(argument.to_bytes())
            } else {
                find_cmd_after_substitute_cmd(argument)
            };
            if found.is_none() && crate::completion::retired::may_expand_pattern() {
                set_context_with_pattern(xp);
            }
            return found;
        }
        11 => return find_cmd_after_isearch_cmd(xp, argument), // ISEARCH
        13 => reovim_set_context_in_set_cmd(xp, argument, rule.context), // SET
        14 => {
            // TAG
            let listfiles = reovim_base::editor_globals::WOP_FLAGS
                .intersects(crate::options::COMPLETION_TAGFILE_FLAG);
            let context = if listfiles {
                expand::TAGS_LISTFILES
            } else {
                expand::TAGS
            };
            xp.complete(context, argument, 0);
        }
        17 => set_context_in_unlet_cmd(xp, argument), // UNLET
        21 => {
            // LAST_ARGUMENT
            let space = argument.to_bytes().iter().rposition(|&byte| byte == b' ');
            xp.complete(rule.context, argument, space.map_or(0, |space| space + 1));
        }
        25 => set_context_in_lang_cmd(xp, argument), // LANGUAGE
        27 => reovim_set_context_in_breakadd_cmd(xp, argument, index), // BREAK
        28 => set_context_in_scriptnames_cmd(xp, argument), // SCRIPT
        29 => reovim_set_context_in_filetype_cmd(xp, argument), // FILETYPE
        action => {
            let parser = match action {
                12 => ArgumentParser::Autocmd {
                    event_group: rule.context != 0,
                },
                15 => ArgumentParser::Syntax,
                16 => ArgumentParser::Expression { index },
                18 => ArgumentParser::Echohl,
                19 => ArgumentParser::Highlight,
                20 => ArgumentParser::Sign,
                22 => ArgumentParser::Map {
                    command,
                    force,
                    is_abbreviation: rule.context & 2 != 0,
                    is_unmap: rule.context & 1 != 0,
                    index,
                },
                23 => ArgumentParser::Menu { command, force },
                24 => ArgumentParser::Runtime,
                26 => ArgumentParser::Profile,
                _ => unreachable!("immutable command completion action"),
            };
            return parser.run(xp, argument);
        }
    }
    None
}
/// Whether 'findfunc' names a function in the current buffer.
pub fn findfunc_is_set() -> bool {
    reovim_base::option_values::FINDFUNC.first_byte() != 0
        || crate::value::window::host::curbuf_live().is_some_and(|buffer| {
            !buffer
                .read_cstr_bytes(reovim_base::typed_refs::buf::FIND_FUNCTION)
                .is_empty()
        })
}
/// The command arguments that another part of the editor parses.
#[derive(Clone, Copy)]
enum ArgumentParser<'a> {
    Autocmd {
        event_group: bool,
    },
    Syntax,
    Echohl,
    Expression {
        index: i32,
    },
    Highlight,
    Sign,
    Map {
        command: &'a CStr,
        force: bool,
        is_abbreviation: bool,
        is_unmap: bool,
        index: i32,
    },
    Menu {
        command: &'a CStr,
        force: bool,
    },
    Runtime,
    Profile,
}
impl ArgumentParser<'_> {
    /// Sets the context of `argument`. The result is the offset in it of the next command.
    fn run(self, xp: &Expand, argument: &CStr) -> Option<usize> {
        match self {
            Self::Autocmd { event_group } => {
                return crate::autocmd::retired::set_context_in_autocmd(xp, argument, event_group);
            }
            Self::Syntax => {
                crate::upcalls_l6_ui::reovim_upcall_l6u_syn_set_context_syntax(xp, argument);
            }
            Self::Echohl => {
                crate::upcalls_l6_ui::reovim_upcall_l6u_syn_set_context_echohl(xp, argument);
            }
            Self::Expression { index } => {
                crate::upcalls_l4_eval::reovim_upcall_l4e_e_set_context_for_expr(
                    xp, argument, index,
                );
            }
            Self::Highlight => {
                crate::upcalls_l4_display::reovim_upcall_l4d_hg_set_context_cmd(xp, argument);
            }
            Self::Sign => crate::options::host::completion_sign_context(xp, argument),
            Self::Map {
                command,
                force,
                is_abbreviation,
                is_unmap,
                index,
            } => crate::options::host::completion_map_context(
                xp,
                command,
                argument,
                force,
                is_abbreviation,
                is_unmap,
                index,
            ),
            Self::Menu { command, force } => {
                crate::upcalls_l6_ui::reovim_upcall_l6u_menu_set_context(
                    xp, command, argument, force,
                );
            }
            Self::Runtime => {
                crate::options::retired::set_context_in_runtime_cmd(xp, argument);
            }
            Self::Profile => crate::profile_retired::set_context_in_profile_cmd(xp, argument),
        }
        None
    }
}

/// Swaps paired directional keys when editing in right-to-left command mode.
pub(crate) fn swap_rtl_key(key: i32, pairs: &[[i32; 2]]) -> i32 {
    for &[a, b] in pairs {
        if key == a {
            return b;
        }
        if key == b {
            return a;
        }
    }
    key
}

pub(super) fn reovim_command_line_execute(state: &mut CommandLineState, key: i32) -> i32 {
    let _script = (!crate::completion::ex_getln_retired::only_edits(key))
        .then(reovim_base::own_work::Script::runs);
    let current_line = command_line::current();
    let line = &*current_line;
    let keys = crate::options::host::cmdline_execute_keys();
    if keys[..2].contains(&key) {
        return -1;
    }
    let display_tick = curwin_live().map_or(0, |w| w.read(win::DISPLAY_TICK));
    let xp = Rc::clone(&state.expansion);
    state.key = key;
    if line.replaced.get() && xp.file_count() > 0 {
        reovim_command_line_end_wildmenu(line, state, false, -1);
    }
    line.replaced.set(false);
    if key == crate::options::COMMAND_WILD_KEY && state.did_history {
        state.did_history = false;
        return 1;
    }
    if keys[2..5].contains(&key) {
        if key == keys[2] {
            crate::options::host::cmdline_handle_event();
        } else if key == keys[3] {
            crate::completion::ex_getln_retired::c_reovim_cmdline_execute_command();
        } else {
            crate::options::host::cmdline_execute_lua(false, false);
        }
        if state.incsearch.winid != curwin_live().map_or(0, LiveWindow::handle) {
            state.incsearch = IncsearchState::init();
        }
        if curwin_live().map_or(0, |w| w.read(win::DISPLAY_TICK)) > display_tick
            && state.incsearch.did_incsearch
        {
            may_do_incsearch_highlighting(state.firstc, state.count, &mut state.incsearch);
        }
        if line.replaced.get() {
            reovim_command_line_changed(line, state);
        }
        if reovim_base::editor_globals::PUM_WANT.get().active {
            if reovim_cmdline_pum_active() {
                let escape = state.firstc != b'@' as i32;
                reovim_nextwild(&xp, 13, 0, escape);
                if reovim_base::editor_globals::PUM_WANT.get().finish {
                    reovim_nextwild(&xp, 10, 0x08, escape);
                    reovim_command_line_end_wildmenu(line, state, false, state.key);
                }
            }
            reovim_base::editor_globals::PUM_WANT.clear_active();
        }
        if !reovim_base::editor_globals::cmdline_was_last_drawn() {
            reovim_redrawcmdline();
        }
        return 1;
    }
    if reovim_base::editor_globals::key_typed() {
        state.some_key_typed = true;
        if reovim_base::editor_globals::cmdmsg_rl() && !reovim_base::editor_globals::key_stuffed() {
            state.key = swap_rtl_key(state.key, keys[5..11].as_chunks::<2>().0);
        }
    }
    let mut key = state.key;
    if key == 3
        && state.firstc != b'@' as i32
        && (!state.firstc_was_neg1 || reovim_base::editor_globals::exmode_active())
        && reovim_base::editor_globals::global_busy() == 0
    {
        reovim_base::editor_globals::set_got_int(false);
    }
    if state.lookfor.is_some()
        && !keys[11..19].contains(&key)
        && !keys[5..7].contains(&key)
        && (xp.file_count() > 0 || !matches!(key, 16 | 14))
    {
        state.lookfor = None;
    }
    if key != reovim_base::option_values::WILDCHAR.get() as i32
        && key == keys[19]
        && xp.file_count() > 0
    {
        key = 16;
        state.key = key;
    }
    if reovim_base::option_values::WILDMENU.get() {
        key = reovim_wildmenu_translate_key(line, key, &xp, state.did_wild_list);
        state.key = key;
    }
    let key_is_wild = (key == reovim_base::option_values::WILDCHAR.get() as i32
        && reovim_base::editor_globals::key_typed())
        || key == reovim_base::option_values::WILDCHARM.get() as i32;
    let mut wild_type = 0;
    if (reovim_cmdline_pum_active()
        || reovim_base::editor_globals::wild_menu_showing() != 0
        || state.did_wild_list)
        && !key_is_wild
        && xp.file_count() > 0
        && matches!(key, 5 | 25)
    {
        wild_type = if key == 5 { 9 } else { 10 };
        reovim_nextwild(&xp, wild_type, 0x08, state.firstc != b'@' as i32);
    }
    let wildmode_values = crate::options::host::cmdline_wildmode_values();
    key = state.key;
    if (reovim_base::editor_globals::key_typed()
        && (matches!(key, 10 | 13 | 27) || key == keys[21]))
        || key == 3
    {
        crate::completion::ex_getln_retired::c_reovim_cmdline_leave_pre(key, state.typechar);
        state.did_leave_pre = true;
        if matches!(state.key, 27 | 3) && WILDMODE_FLAGS.get()[0] & wildmode_values[2] != 0 {
            crate::options::host::no_search_highlight(true);
        }
    }
    key = state.key;
    let end_wildmenu = !key_is_wild
        && !matches!(key, 26 | 14 | 16 | 1 | 12)
        && (!reovim_cmdline_pum_active() || !keys[15..19].contains(&key));
    if end_wildmenu {
        reovim_command_line_end_wildmenu(line, state, key_is_wild, key);
    }
    if reovim_base::option_values::WILDMENU.get() {
        state.key = reovim_wildmenu_process_key(line, state.key, &xp);
    }
    if state.key == 28 {
        match reovim_command_line_handle_ctrl_bsl(line, state) {
            2 => return reovim_command_line_changed(line, state),
            1 => return reovim_command_line_not_changed(line, state),
            3 => return 0,
            _ => {
                state.key = 28;
            }
        }
    }
    key = state.key;
    if key == reovim_base::editor_globals::cedit_key() || key == keys[20] {
        if (key == keys[20] || reovim_base::editor_globals::ex_normal_busy() == 0)
            && !reovim_base::editor_globals::got_int()
        {
            state.key = reovim_open_cmdwin();
            state.some_key_typed = true;
        }
    } else {
        state.key = crate::options::host::cmdline_digraph(key);
    }
    key = state.key;
    if matches!(key, 10 | 13)
        || key == keys[21]
        || (key == 27
            && (!reovim_base::editor_globals::key_typed()
                || reovim_base::option_values::CPOPTIONS
                    .has_flag(crate::options::host::cmdline_escape_option())))
    {
        let position = line.position.get();
        if reovim_base::editor_globals::exmode_active()
            && key != 27
            && position == line.length.get()
            && position > 0
            && line.byte(position - 1) == b'\\'
        {
            if key == keys[21] {
                state.key = 10;
            }
        } else {
            state.gotesc = false;
            if reovim_ccheck_abbr(
                line,
                key.wrapping_add(crate::options::CMDLINE_ABBREVIATION_OFFSET),
            ) != 0
            {
                return reovim_command_line_changed(line, state);
            }
            if !reovim_base::editor_globals::cmd_silent() {
                if !crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) {
                    crate::message::reovim_msg_cursor_goto(
                        reovim_base::editor_globals::msg_row(),
                        0,
                    );
                }
                crate::options::host::completion_ui_flush();
            }
            return 0;
        }
    }
    key = state.key;
    if (key == reovim_base::option_values::WILDCHAR.get() as i32
        && !state.gotesc
        && reovim_base::editor_globals::key_typed())
        || key == reovim_base::option_values::WILDCHARM.get() as i32
        || key == crate::options::COMMAND_WILD_KEY
        || key == 26
    {
        if key == crate::options::COMMAND_WILD_KEY {
            reovim_base::editor_globals::adjust_emsg_silent(1);
        }
        let result = reovim_command_line_wildchar_complete(state);
        if state.key == crate::options::COMMAND_WILD_KEY {
            reovim_base::editor_globals::adjust_emsg_silent(-1);
        }
        if result == 2 {
            return reovim_command_line_changed(line, state);
        }
        if state.key == crate::options::COMMAND_WILD_KEY {
            return reovim_command_line_not_changed(line, state);
        }
    }
    state.gotesc = false;
    if state.key == keys[19]
        && reovim_base::editor_globals::key_typed()
        && reovim_nextwild(&xp, 3, 0, state.firstc != b'@' as i32) == 1
    {
        let wim = WILDMODE_FLAGS.get()[state.wim_index as usize];
        if xp.file_count() > 1
            && ((!state.did_wild_list && wim & wildmode_values[2] != 0)
                || reovim_base::option_values::WILDMENU.get())
        {
            reovim_showmatches(
                &xp,
                reovim_base::option_values::WILDMENU.get(),
                wim & wildmode_values[2] != 0,
                WILDMODE_FLAGS.get()[0] & wildmode_values[4] != 0,
            );
        }
        let escape = state.firstc != b'@' as i32;
        reovim_nextwild(&xp, 5, 0, escape);
        reovim_nextwild(&xp, 5, 0, escape);
        return reovim_command_line_changed(line, state);
    }
    key = state.key;
    if key == 0 || key == keys[22] {
        state.key = 10;
    }
    state.may_abbr = true;
    if matches!(wild_type, 9 | 10) {
        if state.incsearch.winid != curwin_live().map_or(0, LiveWindow::handle) {
            state.incsearch = IncsearchState::init();
        }
        if reovim_base::editor_globals::key_typed()
            || crate::options::host::completion_peek_character() == 0
        {
            may_do_incsearch_highlighting(state.firstc, state.count, &mut state.incsearch);
        }
        return reovim_command_line_not_changed(line, state);
    }
    reovim_command_line_handle_key(line, state)
}

pub use crate::value::abi_types::CommandKeyRule;

fn reovim_command_line_handle_key(line: &CommandLine, state: &mut CommandLineState) -> i32 {
    let xp = Rc::clone(&state.expansion);
    let key = state.key;
    if !(line.one_key.get() && !matches!(key, 27 | 3)) {
        let rules = crate::options::host::cmdline_key_rules();
        let action = rules
            .iter()
            .find(|rule| rule.key == key)
            .map_or(0, |rule| rule.action);
        let keys = crate::options::host::cmdline_execute_keys();
        match action {
            1 => {
                // Delete characters.
                return match reovim_command_line_erase_chars(line, state) {
                    1 => reovim_command_line_not_changed(line, state),
                    3 => 0,
                    _ => reovim_command_line_changed(line, state),
                };
            }
            2 => {
                // Toggle insert/overwrite.
                line.overstrike.set(!line.overstrike.get());
                crate::options::host::cursor_shape();
                crate::options::host::cmdline_mode_changed();
                status_redraw_buf(curbuf_live());
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_statuslines();
                return reovim_command_line_not_changed(line, state);
            }
            3 => {
                reovim_command_line_toggle_langmap(state);
                return reovim_command_line_not_changed(line, state);
            }
            4 => {
                // Delete everything before the cursor.
                let position = line.position.get();
                line.replace_range(0..position, &[]);
                line.position.set(0);
                if line.length.get() == 0 {
                    state.incsearch.search_start = state.incsearch.save_cursor;
                }
                redraw_command_line(line);
                return reovim_command_line_changed(line, state);
            }
            5 => {
                if (reovim_base::editor_globals::exmode_active()
                    && (reovim_base::editor_globals::ex_normal_busy() == 0
                        || !reovim_base::key_input::with(|keys| keys.typeahead.is_empty())))
                    || (crate::completion::ex_getln_retired::color_interrupted() && key == 3)
                {
                    crate::completion::ex_getln_retired::set_color_interrupted(false);
                    return reovim_command_line_not_changed(line, state);
                }
                state.gotesc = true;
                return 0;
            }
            6 => {
                return match reovim_command_line_insert_reg(line, state) {
                    3 => 0,
                    2 => reovim_command_line_changed(line, state),
                    _ => reovim_command_line_not_changed(line, state),
                };
            }
            7 => {
                if reovim_showmatches(
                    &xp,
                    false,
                    true,
                    WILDMODE_FLAGS.get()[0] & crate::options::host::cmdline_wildmode_values()[4]
                        != 0,
                ) != expand::NOTHING
                {
                    redraw_command_line(line);
                    return 1;
                }
            }
            8 => {
                // Move right by grapheme, optionally to the next word.
                loop {
                    let position = line.position.get();
                    if position >= line.length.get() {
                        break;
                    }
                    let cells = cells_at(line, position);
                    if reovim_base::editor_globals::key_typed()
                        && line.screen_column.get().wrapping_add(cells)
                            >= reovim_base::live_state::screen_columns()
                                .wrapping_mul(reovim_base::live_state::screen_rows())
                    {
                        break;
                    }
                    line.screen_column.set(line.screen_column.get() + cells);
                    line.position
                        .set(line.position.get() + cluster_at(line, position));
                    if !(key == keys[7]
                        || key == keys[9]
                        || reovim_base::editor_globals::mod_mask() & 6 != 0)
                        || line.byte(line.position.get()) == b' '
                    {
                        break;
                    }
                }
                line.screen_column
                    .set(reovim_cmd_screencol(line, line.position.get()));
                return reovim_command_line_not_changed(line, state);
            }
            9 => {
                // Move left without splitting UTF-8 characters.
                if line.position.get() == 0 {
                    return reovim_command_line_not_changed(line, state);
                }
                loop {
                    let position = line.position.get() - 1;
                    let position = position - head_offset_at(line, position);
                    line.position.set(position);
                    line.screen_column
                        .set(line.screen_column.get() - cells_at(line, position));
                    if position <= 0
                        || !(key == keys[8]
                            || key == keys[10]
                            || reovim_base::editor_globals::mod_mask() & 6 != 0)
                        || line.byte(position - 1) == b' '
                    {
                        break;
                    }
                }
                line.screen_column
                    .set(reovim_cmd_screencol(line, line.position.get()));
                if let Some((character, shift)) = special_char(line) {
                    reovim_putcmdline(line, character, shift);
                }
                return reovim_command_line_not_changed(line, state);
            }
            10 => {
                return reovim_command_line_not_changed(line, state);
            }
            11 => {
                reovim_cmdline_paste(
                    if crate::upcalls_l4_eval::reovim_upcall_l4e_e_eval_has_provider(
                        c"clipboard",
                        false,
                    ) {
                        b'*' as i32
                    } else {
                        0
                    },
                    true,
                    true,
                );
                redraw_command_line(line);
                return reovim_command_line_changed(line, state);
            }
            12..=14 => {
                if action == 12 && state.ignore_drag_release {
                    return reovim_command_line_not_changed(line, state);
                }
                if action != 14
                    && line.mouse_used.get().is_some()
                    && reovim_base::editor_globals::mouse_row()
                        < reovim_base::editor_globals::cmdline_row()
                {
                    line.mouse_used.set(Some(true));
                    return 0;
                }
                reovim_command_line_left_right_mouse(line, state);
                return reovim_command_line_not_changed(line, state);
            }
            15 => {
                line.position.set(0);
                line.screen_column
                    .set(line.indent.get() + i32::from(line.first.get() != 0));
                return reovim_command_line_not_changed(line, state);
            }
            16 => {
                line.position.set(line.length.get());
                line.screen_column
                    .set(reovim_cmd_screencol(line, line.position.get()));
                return reovim_command_line_not_changed(line, state);
            }
            17 => {
                if reovim_cmdline_pum_active() {
                    reovim_cmdline_pum_remove(false);
                    reovim_wildmenu_cleanup(line);
                }
                if reovim_nextwild(&xp, 6, 0, state.firstc != b'@' as i32) != 0 {
                    xp.context.set(expand::NOTHING);
                    state.did_wild_list = false;
                    return reovim_command_line_changed(line, state);
                }
            }
            18 => {
                if may_add_char_to_search(state.firstc, &mut state.key, &state.incsearch) == 1 {
                    return reovim_command_line_not_changed(line, state);
                }
                if reovim_nextwild(&xp, 7, 0, state.firstc != b'@' as i32) != 0 {
                    return reovim_command_line_changed(line, state);
                }
            }
            19 | 20 => {
                if action == 19 && xp.file_count() > 0 {
                    if reovim_nextwild(
                        &xp,
                        if key == 16 { 5 } else { 4 },
                        0,
                        state.firstc != b'@' as i32,
                    ) != 0
                    {
                        return reovim_command_line_changed(line, state);
                    }
                } else if reovim_cmdline_pum_active() && keys[15..19].contains(&key) {
                    let mode = if key == keys[15] || key == keys[17] {
                        12
                    } else {
                        11
                    };
                    if reovim_nextwild(&xp, mode, 0, state.firstc != b'@' as i32) != 0 {
                        return reovim_command_line_changed(line, state);
                    }
                } else {
                    return match reovim_command_line_browse_history(line, state) {
                        2 => {
                            state.did_history = true;
                            reovim_command_line_changed(line, state)
                        }
                        3 => 0,
                        _ => reovim_command_line_not_changed(line, state),
                    };
                }
            }
            21 => {
                if may_do_command_line_next_incsearch(
                    state.firstc,
                    state.count,
                    &mut state.incsearch,
                    key == 7,
                ) == 0
                {
                    return reovim_command_line_not_changed(line, state);
                }
            }
            22 => {
                state.ignore_drag_release = true;
                reovim_putcmdline(line, b'^' as i8, true);
                let character = crate::upcalls_l5_input::reovim_upcall_l5i_edit_get_literal(
                    reovim_base::editor_globals::mod_mask() & 2 != 0,
                );
                state.key = character;
                state.may_abbr = false;
                line.special_char.set(0);
                if crate::value::mbyte::retired::utf_iscomposing_first(character)
                    && !reovim_base::editor_globals::cmd_silent()
                {
                    if crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) {
                        reovim_unputcmdline(line);
                    } else {
                        reovim_draw_cmdline(
                            line,
                            line.position.get(),
                            line.length.get() - line.position.get(),
                        );
                        crate::message::reovim_msg_putchar(b' ' as i32);
                        reovim_cursorcmd(line);
                    }
                }
            }
            23 => {
                state.ignore_drag_release = true;
                reovim_putcmdline(line, b'?' as i8, true);
                let character = crate::options::host::cmdline_get_digraph(true);
                state.key = character;
                line.special_char.set(0);
                if character == 0 {
                    redraw_command_line(line);
                    return reovim_command_line_not_changed(line, state);
                }
            }
            24 => {
                if reovim_base::option_values::ALLOWREVINS.get() {
                    return reovim_command_line_not_changed(line, state);
                }
            }
            25 => {
                if line.mouse_used.get().is_some() {
                    line.replace_byte(0, 0);
                    return 0;
                }
                if state.key >= 0 {
                    reovim_base::editor_globals::set_mod_mask(0);
                }
            }
            _ => {
                if state.key >= 0 {
                    reovim_base::editor_globals::set_mod_mask(0);
                }
            }
        }
        let key = state.key;
        if state.may_abbr
            && (key < 0 || !crate::options::retired::vim_iswordc(key))
            && (reovim_ccheck_abbr(
                line,
                if key >= 0x100 {
                    key.wrapping_add(crate::options::CMDLINE_ABBREVIATION_OFFSET)
                } else {
                    key
                },
            ) != 0
                || key == 29)
        {
            return reovim_command_line_changed(line, state);
        }
    }
    let key = state.key;
    if key < 0 || reovim_base::editor_globals::mod_mask() != 0 {
        let special =
            reovim_base::keycodes::special_key_name(key, reovim_base::editor_globals::mod_mask());
        reovim_put_on_cmdline(line, &special, true);
    } else {
        let mut typed = [0; crate::options::COMPLETION_MAX_CHARACTER_BYTES + 1];
        let length = reovim_base::unicode::char2bytes_slice(key, &mut typed);
        reovim_put_on_cmdline(line, &typed[..length], true);
    }
    if line.one_key.get() {
        0
    } else {
        reovim_command_line_changed(line, state)
    }
}

// Shared event dictionary construction is support code, excluded from original-function counts.
fn command_prompt_event(
    state: &mut CommandLineState,
    event: i32,
    name: &[u8; 2],
    leaving: bool,
    error: &mut crate::script::api_own::OwnedError,
) {
    let mut v_event = EventScope::enter();
    v_event.add_bytes(b"cmdtype", name);
    v_event.add_number(b"cmdlevel", command_line::current().level.get() as i64);
    v_event.set_keys_readonly();
    if leaving {
        v_event.add_bool(b"abort", state.gotesc);
        crate::options::host::cmdline_set_variable_character(state.key);
    }
    let mut v_event = Some(v_event);
    crate::upcalls_l6_api::reovim_upcall_l6a_try_call(error.slot(), &mut || {
        let name = CStr::from_bytes_until_nul(name).ok();
        crate::autocmd::fire(
            crate::autocmd::AutoEvent::current(event)
                .named(name)
                .file(name),
        );
        // An event that is not left is over here; `abort` is read before the other one is.
        if !leaving {
            v_event = None;
        }
    });
    if v_event.is_some_and(|event| event.number(b"abort").unwrap_or(0) != 0) {
        state.gotesc = true;
    }
}

/// Enters a command line starting with `first`, returning the entered text or `None` when cancelled.
pub fn command_line_enter(
    first: i32,
    count: i32,
    indent: i32,
    clear_line: bool,
) -> Option<EnteredText> {
    reovim_command_line_enter(first, count, indent, clear_line)
}

pub(crate) fn reovim_command_line_enter(
    first: i32,
    count: i32,
    indent: i32,
    clear_line: bool,
) -> Option<EnteredText> {
    let level = crate::options::host::cmdline_level() + 1;
    crate::options::host::set_cmdline_level(level);
    let previous_preview = reovim_base::live_state::command_preview();
    reovim_base::live_state::set_command_preview(false);
    let expansion = Rc::new(Expand::empty());
    let mut state = CommandLineState {
        prev_cmdpos: -1,
        firstc: first,
        key: 0,
        some_key_typed: false,
        pum_defer_remove: false,
        expansion: Rc::clone(&expansion),
        typechar: 0,
        incsearch: IncsearchState::init(),
        count,
        ignore_drag_release: true,
        im_buffer: None,
        hiscnt: 0,
        save_hiscnt: 0,
        histype: 0,
        lookfor: None,
        gotesc: false,
        indent,
        did_wild_list: false,
        wim_index: 0,
        did_history: false,
        firstc_was_neg1: false,
        did_leave_pre: false,
        may_abbr: false,
        save_msg_scroll: reovim_base::editor_globals::msg_scroll(),
        save_state: reovim_base::live_state::mode_state(),
        save_inccommand: reovim_base::option_values::INCCOMMAND.read().to_owned(),
    };
    let outer = if clear_line {
        command_line::begin()
    } else {
        None
    };
    let line = command_line::current();
    assert!(!line.is_active());
    if first == -1 {
        state.firstc = 0;
        state.firstc_was_neg1 = true;
    }
    let first = state.firstc;
    boundary::init_line(first, indent, &line);
    line.prompt_id
        .set(crate::completion::ex_getln_retired::next_prompt_id());
    line.level.set(level);
    if level == 50 {
        crate::message::emsg_cstr(crate::options::host::cmdline_recursion_error());
    } else {
        line.expansion.replace(Some(Rc::clone(&expansion)));
        retired::with_original_line(Option::take);
        let rtl = curwin_live().is_some_and(|w| {
            w.read(win::RIGHTLEFT) != 0 && w.read_cstr_bytes(win::RLCMD).first() == Some(&b's')
        });
        reovim_base::editor_globals::set_cmdmsg_rl(rtl && matches!(first, 47 | 63));
        crate::message::reovim_msg_grid_validate();
        reovim_base::editor_globals::set_redir_off(true);
        if !reovim_base::editor_globals::cmd_silent() {
            reovim_gotocmdline(true);
            reovim_redrawcmdprompt();
            line.screen_column
                .set(line.indent.get() + i32::from(line.first.get() != 0));
        }
        expansion.context.set(expand::NOTHING);
        expansion.backslash.set(0);
        if !crate::options::host::cmdline_shell_backslashes() {
            expansion.shell.set(false);
        }
        if line.from_input.get() {
            expansion.begin(&line.text(), line.position.get() as usize);
            set_input_context(&expansion, &line);
        }
        reovim_base::editor_globals::set_msg_scroll(0);
        reovim_base::live_state::replace_mode_state(crate::options::COMMAND_MODE);
        let constants = crate::options::host::cmdline_enter_constants();
        if matches!(first, 47 | 63 | 64) {
            let buffer = curbuf_live().expect("curbuf is non-null");
            let slot = if buffer.read(buf::SEARCH_MODE) == constants[2] as i64 {
                LangmapSlot::InsertMode
            } else {
                LangmapSlot::SearchMode
            };
            let input_mode = match slot {
                LangmapSlot::InsertMode => buffer.read(buf::INSERT_MODE),
                LangmapSlot::SearchMode => buffer.read(buf::SEARCH_MODE),
            };
            state.im_buffer = Some((BufferNumber::of(buffer), slot));
            if input_mode == constants[3] as i64 {
                reovim_base::live_state::replace_mode_state(
                    reovim_base::live_state::mode_state() | 0x20,
                );
            }
        }
        crate::options::host::set_mouse();
        let typechar = if first > 0 { first } else { b'-' as i32 };
        state.typechar = typechar;
        let name = [typechar as u8, 0];
        let mut error = crate::script::api_own::OwnedError::default();
        if crate::options::host::command_has_event(crate::options::CMDLINE_ENTER_EVENT) {
            command_prompt_event(
                &mut state,
                crate::options::CMDLINE_ENTER_EVENT,
                &name,
                false,
                &mut error,
            );
            if error.has_error() {
                if !crate::value::window::eval_retired::reovim_buffer_messages_ui() {
                    crate::message::reovim_msg_putchar(10);
                }
                reovim_base::editor_globals::set_msg_scroll(1);
                crate::message::msg_puts_hl_bytes(
                    error.message().map_or(&[][..], CStr::to_bytes),
                    crate::options::COMMAND_ERROR_HIGHLIGHT,
                    true,
                );
                error = crate::script::api_own::OwnedError::default();
                redraw_command_line(&line);
            }
        }
        crate::options::host::cmdline_mode_changed();
        crate::options::host::cmdline_history_initialize();
        state.hiscnt = crate::options::host::cmdline_history_length();
        state.histype = crate::options::host::cmdline_history_type(first);
        crate::options::host::cmdline_digraph(-1);
        if reovim_base::editor_globals::did_emsg() != 0 {
            redraw_command_line(&line);
        }
        if !reovim_base::editor_globals::cmd_silent()
            && !reovim_base::editor_globals::exmode_active()
        {
            let mut found = false;
            for window in windows_live_iter() {
                if reovim_base::option_values::STATUSLINE.first_byte() != 0
                    || !window.read_cstr_bytes(win::STATUSLINE).is_empty()
                    || reovim_base::option_values::WINBAR.first_byte() != 0
                    || !window.read_cstr_bytes(win::WINBAR).is_empty()
                {
                    if let Some(mut win_mut) = LiveWindowMut::find(window.as_ptr()) {
                        win_mut.set_redr_status(true);
                    }
                    found = true;
                }
            }
            if reovim_base::option_values::TABLINE.first_byte() != 0 {
                reovim_base::editor_globals::set_redraw_tabline(true);
                found = true;
            }
            if crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_custom_title_later() {
                found = true;
            }
            if found {
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_statuslines();
            }
        }
        reovim_base::editor_globals::set_did_emsg(0);
        reovim_base::editor_globals::set_got_int(false);
        crate::completion::ex_getln_retired::enter_command_line_mode(&mut state);
        if !state.did_leave_pre {
            crate::completion::ex_getln_retired::c_reovim_cmdline_leave_pre(
                state.key,
                state.typechar,
            );
        }
        if crate::options::host::command_has_event(crate::options::CMDLINE_LEAVE_EVENT) {
            command_prompt_event(
                &mut state,
                crate::options::CMDLINE_LEAVE_EVENT,
                &name,
                true,
                &mut error,
            );
        }
        reovim_base::editor_globals::set_cmdmsg_rl(false);
        if reovim_cmdline_pum_active() {
            reovim_cmdline_pum_remove(false);
        } else {
            crate::options::host::cmdline_popup_check_clear();
        }
        reovim_wildmenu_cleanup(&line);
        state.did_wild_list = false;
        state.wim_index = 0;
        expansion.clear_matches();
        line.expansion.replace(None);
        retired::with_original_line(Option::take);
        finish_incsearch_highlighting(state.gotesc, &mut state.incsearch, false);
        if line.is_active() {
            let history = state.histype;
            let length = line.length.get();
            if history != constants[0]
                && length != 0
                && first != 0
                && (state.some_key_typed || history == constants[1])
            {
                let terminated = line.terminated_text().to_owned();
                crate::options::host::cmdline_history_add(
                    history,
                    &terminated,
                    length as usize,
                    true,
                    if history == constants[1] {
                        first as u8
                    } else {
                        0
                    },
                );
                if first == b':' as i32 {
                    let text = line.text()[..length as usize]
                        .split(|&byte| byte == 0)
                        .next()
                        .and_then(|text| CString::new(text).ok());
                    reovim_base::editor_globals::NEW_LAST_CMDLINE.replace(text);
                }
            }
            if state.gotesc {
                reovim_abandon_cmdline(&line);
            }
        }
        crate::options::host::cmdline_message_check();
        if reovim_base::option_values::CMDHEIGHT.get() == 0
            && !crate::value::window::eval_retired::reovim_buffer_messages_ui()
        {
            crate::upcalls_l6_screen::reovim_upcall_l6s_set_must_redraw(10);
        }
        reovim_base::editor_globals::set_msg_scroll(state.save_msg_scroll);
        reovim_base::editor_globals::set_redir_off(false);
        if error.has_error() {
            if !crate::value::window::eval_retired::reovim_buffer_messages_ui() {
                crate::message::reovim_msg_putchar(10);
            }
            crate::message::emsg_cstr(error.message().unwrap_or(c""));
            reovim_base::editor_globals::set_did_emsg(0);
            error = crate::script::api_own::OwnedError::default();
        }
        if state.some_key_typed && !error.has_error() {
            reovim_base::editor_globals::set_need_wait_return(false);
        }
        crate::options::set_direct(
            crate::options::CMDPREVIEW_OPTION_INDEX,
            GivenValue::Text(&state.save_inccommand),
            0,
            crate::options::CMDLINE_NO_SCRIPT_ID,
        );
        reovim_base::live_state::replace_mode_state(state.save_state);
        if reovim_base::live_state::command_preview() != previous_preview {
            reovim_base::live_state::set_command_preview(previous_preview);
            crate::options::host::all_redraw(35);
        }
        crate::options::host::cmdline_mode_changed();
        crate::options::host::set_mouse();
        crate::message::reovim_sb_text_end_cmdline();
    }
    line.colored.take();
    if crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) {
        if reovim_base::editor_globals::exmode_active() && line.is_active() {
            let block_line = line.terminated_text().to_bytes().to_vec();
            reovim_ui_ext_cmdline_block_append(0, &block_line);
        }
        crate::options::host::cmdline_ui_hide(state.gotesc);
    }
    if !reovim_base::editor_globals::cmd_silent() {
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_custom_title_later();
        crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_all();
    }
    crate::options::host::set_cmdline_level(crate::options::host::cmdline_level() - 1);
    let result = line.take_text();
    if let Some(outer) = outer {
        command_line::end(line, outer);
    }
    result
}

// Shared reset is support code; it is not another original port.
fn command_window_reset(clear_buffer: bool) {
    reovim_base::editor_globals::set_cmdwin_type(0);
    reovim_base::editor_globals::set_cmdwin_level(0);
    command_window::set_open(command_window::CommandWindow::default());
    if clear_buffer {
        command_window::set_buffer(reovim_base::buffer_store::BufferNumber::NONE);
    }
}

fn reovim_open_cmdwin() -> i32 {
    use crate::value::window;
    let old_window = curwin_live().and_then(LiveWindow::id);
    let restart = reovim_base::editor_globals::restart_edit();
    let previous_state = reovim_base::live_state::mode_state();
    let previous_exmode = reovim_base::editor_globals::exmode_active();
    let previous_rtl = reovim_base::editor_globals::cmdmsg_rl();
    let keys = crate::options::host::cmdline_execute_keys();
    if reovim_text_or_buf_locked()
        || reovim_base::editor_globals::cmdwin_type() != 0
        || reovim_base::editor_globals::cmdline_star() > 0
    {
        crate::options::host::completion_beep_flush();
        return keys[0];
    }
    let old_buffer = BufferNumber::of_opt(curbuf_live());
    let mut sizes = empty_garray();
    window::win_size_save(Some(&mut sizes));
    crate::options::host::cmdwin_hide_popup(true);
    cmdmod_set_preview_flags(false);
    let free_sizes = |sizes: &mut crate::garray::GArray| {
        // SAFETY: `sizes` is a local `GArray` populated by `win_size_save`.
        unsafe { crate::garray::reovim_ga_clear(sizes) };
    };
    if window::reovim_win_split(
        reovim_base::option_values::CMDWINHEIGHT.get() as i32,
        crate::value::window::SPLIT_BOTTOM,
    ) == 0
    {
        crate::options::host::completion_beep_flush();
        free_sizes(&mut sizes);
        return keys[0];
    }
    // A window of this tab page, `None` once it is closed.
    let listed = |window: Option<WindowId>| {
        window
            .and_then(WindowId::live)
            .filter(|window| crate::options::host::cmdwin_valid_window(window.as_ptr()))
    };
    let old_window_live = || listed(old_window).filter(|window| old_buffer.names(window.buffer()));
    if old_window_live().is_none() || curwin_live().and_then(LiveWindow::id) == old_window {
        crate::options::host::completion_beep_flush();
        free_sizes(&mut sizes);
        return 3;
    }
    reovim_base::editor_globals::set_got_int(false);
    reovim_base::editor_globals::set_cmdwin_type(reovim_get_cmdline_type());
    reovim_base::editor_globals::set_cmdwin_level(command_line::current().level.get());
    let cmdwin = curwin_live().and_then(LiveWindow::id);
    command_window::set_open(command_window::CommandWindow {
        window: cmdwin,
        old: old_window,
    });
    let new_status = window::buf_open_scratch(0, None);
    let opened = listed(cmdwin);
    if new_status == 0 || opened.is_none() || curwin_live() != opened || old_window_live().is_none()
    {
        let scratch = if new_status == 1 {
            BufferNumber::of_opt(curbuf_live())
        } else {
            BufferNumber::NONE
        };
        if let Some(opened) =
            opened.filter(|opened| !crate::options::host::cmdwin_last_window(opened.as_ptr()))
        {
            window::win_close(Some(opened), true, false);
        }
        if let Some(scratch) = scratch.get().filter(|&b| Some(b) != curbuf_live()) {
            window::close_buffer(
                None,
                BufferNumber::of(scratch).get_mut(),
                crate::value::window::WIPE_ACTION,
                false,
                false,
            );
        }
        command_window_reset(false);
        crate::options::host::completion_beep_flush();
        free_sizes(&mut sizes);
        return 3;
    }
    command_window::set_buffer(BufferNumber::of_opt(curbuf_live()));
    let constants = crate::options::host::cmdwin_constants();
    crate::options::set_value_or_report(constants[0], GivenValue::Text(c"wipe"), 2);
    curbuf_live_mut()
        .expect("curbuf is non-null")
        .write(buf::MODIFIABLE, 1);
    if let Some(mut curwin) = curwin_live_mut() {
        curwin.write(win::FOLDENABLE, 0);
        curwin.write(
            win::RIGHTLEFT,
            i32::from(reovim_base::editor_globals::cmdmsg_rl()),
        );
    }
    reovim_base::editor_globals::set_cmdmsg_rl(false);
    {
        let mut curbuf = curbuf_live_mut().expect("curbuf is non-null");
        let lock = curbuf.as_ref().read(buf::READ_LOCK);
        curbuf.write(buf::READ_LOCK, lock + 1);
    }
    reovim_base::editor_globals::set_need_wait_return(false);
    let history =
        crate::options::host::cmdline_history_type(reovim_base::editor_globals::cmdwin_type());
    if history == constants[2] || history == constants[3] {
        if reovim_base::option_values::WILDCHAR.get() == 9 {
            crate::options::host::cmdwin_add_mapping(b"<Tab>", b"<C-X><C-V>", constants[6], true);
            crate::options::host::cmdwin_add_mapping(b"<Tab>", b"a<C-X><C-V>", constants[7], true);
        }
        crate::options::set_value_or_report(constants[1], GivenValue::Text(c"vim"), 2);
    }
    {
        let mut curbuf = curbuf_live_mut().expect("curbuf is non-null");
        let lock = curbuf.as_ref().read(buf::READ_LOCK);
        curbuf.write(buf::READ_LOCK, lock - 1);
        curbuf.write(buf::TEXTWIDTH, 0);
    }
    crate::options::host::cmdline_history_initialize();
    if crate::options::host::cmdline_history_length() > 0
        && history != crate::options::host::cmdline_enter_constants()[0]
    {
        let newest = crate::options::host::cmdline_history_newest(history);
        let mut index = newest;
        if index >= 0 {
            let mut line = 0;
            loop {
                index += 1;
                if index == crate::options::host::cmdline_history_length() {
                    index = 0;
                }
                if let Some((text, _)) = crate::options::host::cmdline_history_line(history, index)
                {
                    crate::options::host::cmdwin_append_line(line, &text);
                    line += 1;
                }
                if index == newest {
                    break;
                }
            }
        }
    }
    let lines = curbuf_live().expect("curbuf is non-null").line_count();
    // A copy: whoever listens to the buffer can change the command line.
    let text = command_line::current().terminated_text().to_owned();
    crate::options::host::cmdwin_replace_line(lines, &text);
    {
        let mut curwin = curwin_live_mut().expect("curwin is non-null");
        let mut cursor = curwin.read(win::CURSOR);
        cursor.line = lines;
        cursor.col = command_line::current().position.get();
        curwin.write(win::CURSOR, cursor);
    }
    crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_line_abv_curs();
    crate::upcalls_l5_cursor::reovim_upcall_l5c_invalidate_botline_win(
        curwin_live().expect("curwin is non-null"),
    );
    crate::options::host::cmdline_ui_hide(false);
    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(
        crate::value::window::host::curwin(),
        35,
    );
    reovim_base::editor_globals::set_exmode_active(false);
    reovim_base::live_state::replace_mode_state(constants[7]);
    crate::options::host::set_mouse();
    crate::upcalls_l5_input::reovim_upcall_l5i_nm_clear_showcmd();
    reovim_base::editor_globals::set_cmdwin_result(0);
    crate::completion::ex_getln_retired::c_reovim_cmdwin_trigger_event(
        reovim_base::editor_globals::cmdwin_type(),
        true,
    );
    if reovim_base::editor_globals::restart_edit() != 0 {
        crate::options::host::stuff_character(keys[1]);
    }
    let disabled = reovim_base::editor_globals::redrawing_disabled();
    reovim_base::editor_globals::set_redrawing_disabled(0);
    let batch = crate::options::host::cmdwin_save_batch();
    crate::options::host::cmdwin_normal_enter(true, false);
    reovim_base::editor_globals::set_redrawing_disabled(disabled);
    crate::options::host::cmdwin_restore_batch(batch);
    let typed = reovim_base::editor_globals::key_typed();
    crate::completion::ex_getln_retired::c_reovim_cmdwin_trigger_event(
        reovim_base::editor_globals::cmdwin_type(),
        false,
    );
    reovim_base::editor_globals::set_key_typed(typed);
    command_window_reset(true);
    reovim_base::editor_globals::set_exmode_active(previous_exmode);
    if old_window_live().is_none() {
        reovim_base::editor_globals::set_cmdwin_result(3);
        crate::message::emsg_cstr(crate::options::host::cmdwin_changed_error());
    } else {
        if crate::options::retired::aborting()
            && reovim_base::editor_globals::cmdwin_result() != keys[0]
        {
            reovim_base::editor_globals::set_cmdwin_result(3);
        }
        command_line::current().clear_text();
        if reovim_base::editor_globals::cmdwin_result() == constants[4]
            || reovim_base::editor_globals::cmdwin_result() == constants[5]
        {
            let command = if reovim_base::editor_globals::cmdwin_result() == constants[5] {
                c"qa"
            } else {
                c"qa!"
            };
            if history == constants[2] {
                let line = command_line::current();
                line.set_text(command.to_bytes());
                reovim_base::editor_globals::set_cmdwin_result(13);
            } else {
                crate::options::host::stuff_character(b':' as i32);
                reovim_base::key_input::with(|keys| keys.stuff_special(command.to_bytes()));
                crate::options::host::stuff_character(13);
            }
        } else if reovim_base::editor_globals::cmdwin_result() == 3 {
            command_line::current().release_text();
        } else {
            let cursor = curwin_live().expect("curwin is non-null").read(win::CURSOR);
            let curbuf = curbuf_live().expect("curbuf is non-null");
            let line = command_line::current();
            crate::storage::memline::with_buf_line(curbuf, cursor.line, |bytes| {
                line.set_text(bytes);
            });
        }
        let line = command_line::current();
        if !line.is_active() {
            line.set_text(b"");
            line.position.set(0);
            reovim_base::editor_globals::set_cmdwin_result(3);
        } else {
            let position = curwin_live()
                .expect("curwin is non-null")
                .read(win::CURSOR)
                .col;
            let length = line.length.get();
            line.position
                .set(if position == length - 1 || position > length {
                    length
                } else {
                    position
                });
            if reovim_base::editor_globals::cmdwin_result() == keys[0] {
                line.screen_column
                    .set(reovim_cmd_screencol(&line, line.position.get()));
                redraw_command_line(&line);
            }
        }
        curwin_live_mut()
            .expect("curwin is non-null")
            .write(win::CONCEAL, 0);
        let window = curwin_live().and_then(LiveWindow::id);
        let scratch = BufferNumber::of_opt(curbuf_live());
        reovim_base::editor_globals::set_skip_win_fix_cursor(true);
        window::win_goto(old_window.and_then(WindowId::live));
        if let Some(window) = listed(window).filter(|&window| Some(window) != curwin_live()) {
            window::win_close(Some(window), true, false);
        }
        if !scratch.names(curbuf_live()) {
            window::wipe_command_window_buffer(scratch);
        }
        window::win_size_restore(Some(&mut sizes));
        reovim_base::editor_globals::set_skip_win_fix_cursor(false);
    }
    free_sizes(&mut sizes);
    reovim_base::editor_globals::set_restart_edit(restart);
    reovim_base::editor_globals::set_cmdmsg_rl(previous_rtl);
    reovim_base::live_state::replace_mode_state(previous_state);
    crate::options::host::cmdline_mode_changed();
    crate::options::host::set_mouse();
    crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
    reovim_base::editor_globals::cmdwin_result()
}

pub mod boundary;

pub mod user;

pub mod modifiers;

pub mod attributes;

pub mod expansion;

pub mod registry;

pub mod user_context;

pub mod definition;

pub mod execution;

pub mod metadata;

pub mod listing;

#[cfg(test)]
mod context_parse_tests {
    use super::*;

    #[test]
    fn parse_filetype_cmd_context_handles_all_combinations() {
        assert_eq!(parse_filetype_cmd_context(b""), (0, 0));
        assert_eq!(parse_filetype_cmd_context(b"   \t "), (0, 0));
        assert_eq!(parse_filetype_cmd_context(b"on"), (0, 0));
        assert_eq!(parse_filetype_cmd_context(b"plugin on"), (7, 2));
        assert_eq!(parse_filetype_cmd_context(b"indent off"), (7, 1));
        assert_eq!(parse_filetype_cmd_context(b"  plugin\tindent  on"), (17, 3));
        assert_eq!(parse_filetype_cmd_context(b"indent plugin "), (14, 3));
        assert_eq!(parse_filetype_cmd_context(b"plug"), (0, 0));
    }

    #[test]
    fn parse_breakadd_cmd_context_handles_file_func_expr_and_digits() {
        assert_eq!(
            parse_breakadd_cmd_context(b""),
            (BreakaddContext::Default, 0)
        );
        assert_eq!(
            parse_breakadd_cmd_context(b"unknown"),
            (BreakaddContext::Default, 0)
        );
        assert_eq!(
            parse_breakadd_cmd_context(b"file foo.vim"),
            (BreakaddContext::Files, 5)
        );
        assert_eq!(
            parse_breakadd_cmd_context(b"  file 42 bar.vim"),
            (BreakaddContext::Files, 10)
        );
        assert_eq!(
            parse_breakadd_cmd_context(b"file 42x"),
            (BreakaddContext::Nothing, 0)
        );
        assert_eq!(
            parse_breakadd_cmd_context(b"file 42"),
            (BreakaddContext::Nothing, 0)
        );
        assert_eq!(
            parse_breakadd_cmd_context(b"func 10 MyFunc"),
            (BreakaddContext::UserFunc, 8)
        );
        assert_eq!(
            parse_breakadd_cmd_context(b"expr  g:var"),
            (BreakaddContext::Expression, 6)
        );
    }

    #[test]
    fn command_prefix_equal_matches_bounded_slices() {
        assert!(super::command_prefix_equal(b"echo 1", b"echo 2", 4));
        assert!(!super::command_prefix_equal(b"echo 1", b"echo 2", 6));
        assert!(super::command_prefix_equal(b"ec", b"ec", 5));
        assert!(!super::command_prefix_equal(b"ec", b"echo", 5));
        assert!(super::command_prefix_equal(b"", b"anything", 0));
    }

    #[test]
    fn completion_comparators_order_plain_function_and_fuzzy_matches() {
        use super::{compare_completion_bytes, compare_fuzzy_meta};
        use core::cmp::Ordering;

        assert_eq!(
            compare_completion_bytes(b"<SNR>1_foo", b"Bar", false),
            Ordering::Less
        );
        assert_eq!(
            compare_completion_bytes(b"<SNR>1_foo", b"Bar", true),
            Ordering::Greater
        );
        assert_eq!(
            compare_completion_bytes(b"Bar", b"<SNR>1_foo", true),
            Ordering::Less
        );
        assert_eq!(
            compare_completion_bytes(b"<SNR>1_a", b"<SNR>1_b", true),
            Ordering::Less
        );

        // Higher fuzzy score sorts first; tie breaks by original index; `<` sorts last for functions.
        assert_eq!(
            compare_fuzzy_meta(false, 90, 2, false, 80, 1, false),
            Ordering::Less
        );
        assert_eq!(
            compare_fuzzy_meta(false, 80, 1, false, 80, 2, false),
            Ordering::Less
        );
        assert_eq!(
            compare_fuzzy_meta(true, 100, 0, false, 10, 5, true),
            Ordering::Greater
        );
        assert_eq!(
            compare_fuzzy_meta(true, 100, 0, false, 10, 5, false),
            Ordering::Less
        );
    }

    #[test]
    fn shellcmd_unescape_and_dir_pattern_helpers() {
        use super::{build_shellcmd_dir_pattern, unescape_shellcmd_spaces};

        assert_eq!(unescape_shellcmd_spaces(b"my\\ cmd\\ a"), b"my cmd a");
        assert_eq!(unescape_shellcmd_spaces(b"plain\\n"), b"plain\\n");
        assert_eq!(unescape_shellcmd_spaces(b"trail\\"), b"trail\\");

        assert_eq!(
            build_shellcmd_dir_pattern(b"/usr/bin", b"ls*", 64),
            Some((b"/usr/bin/ls*\0".to_vec(), 9))
        );
        assert_eq!(
            build_shellcmd_dir_pattern(b"/usr/bin/", b"ls*", 64),
            Some((b"/usr/bin/ls*\0".to_vec(), 9))
        );
        assert_eq!(
            build_shellcmd_dir_pattern(b"", b"ls*", 64),
            Some((b"ls*\0".to_vec(), 0))
        );
        assert_eq!(build_shellcmd_dir_pattern(b"/usr/bin", b"ls*", 12), None);
    }

    #[test]
    fn lang_unlet_and_global_context_parsers() {
        assert_eq!(parse_lang_cmd_context(b""), LangCmdContext::Language);
        assert_eq!(parse_lang_cmd_context(b"en_US"), LangCmdContext::Language);
        assert_eq!(
            parse_lang_cmd_context(b"messages  ja"),
            LangCmdContext::Locales(10)
        );
        assert_eq!(parse_lang_cmd_context(b"ct\tC"), LangCmdContext::Locales(3));
        assert_eq!(
            parse_lang_cmd_context(b"bogus foo"),
            LangCmdContext::Nothing
        );

        assert_eq!(
            parse_unlet_cmd_context(b"g:foo"),
            UnletCmdContext {
                is_env: false,
                offset: 0
            }
        );
        assert_eq!(
            parse_unlet_cmd_context(b"g:foo $HOME"),
            UnletCmdContext {
                is_env: true,
                offset: 7
            }
        );
        assert_eq!(
            parse_unlet_cmd_context(b"a "),
            UnletCmdContext {
                is_env: false,
                offset: 2
            }
        );

        assert_eq!(find_cmd_after_global_offset(b""), None);
        assert_eq!(find_cmd_after_global_offset(b"/foo"), None);
        assert_eq!(find_cmd_after_global_offset(b"/foo/d"), Some(5));
        assert_eq!(find_cmd_after_global_offset(b"/a\\/b/p"), Some(6));
    }

    #[test]
    fn set_cmd_token_and_value_tail_helpers() {
        assert_eq!(find_set_cmd_token_start(b""), Err(0));
        assert_eq!(find_set_cmd_token_start(b" "), Err(1));
        assert_eq!(find_set_cmd_token_start(b"sw "), Err(3));
        assert_eq!(find_set_cmd_token_start(b"sw\\ "), Ok(0));
        assert_eq!(find_set_cmd_token_start(b"sw\\\\ "), Ok(5));
        assert_eq!(find_set_cmd_token_start(b"sw=4 ts"), Ok(5));

        assert_eq!(find_set_value_tail_offset(b"", true, true, true), 0);
        assert_eq!(find_set_value_tail_offset(b"a", true, true, true), 0);
        assert_eq!(
            find_set_value_tail_offset(b"foo,bar", false, true, false),
            4
        );
        assert_eq!(
            find_set_value_tail_offset(b"foo\\,bar", false, true, false),
            5
        );
        assert_eq!(
            find_set_value_tail_offset(b"foo\\\\,bar", false, true, false),
            0
        );
        assert_eq!(find_set_value_tail_offset(b"a:b", false, false, true), 2);
    }

    #[test]
    fn star_pattern_join_and_unescape_helpers() {
        assert_eq!(
            join_matches_with_prefix(&[b"wrap", b"number"], b"no", b' '),
            b"wrap nonumber\0"
        );
        assert_eq!(
            join_matches_with_prefix(&[b"only"], b"inv", b'\n'),
            b"only\0"
        );

        assert_eq!(
            build_regex_star_pattern(b"a*b?c.d~e\\f", true, false),
            b"^a.*b.c\\.d\\~ef\0"
        );
        assert_eq!(
            build_regex_star_pattern(b"a\\b.c", false, true),
            b"^a\\\\b.c\0"
        );

        assert_eq!(finalize_file_star_pattern(b"foo", 0), b"foo*\0");
        assert_eq!(finalize_file_star_pattern(b"foo*", 0), b"foo*\0");
        assert_eq!(finalize_file_star_pattern(b"foo\\*", 0), b"foo\\**\0");
        assert_eq!(finalize_file_star_pattern(b"foo\\\\*", 0), b"foo\\\\*\0");
        assert_eq!(finalize_file_star_pattern(b"~user", 0), b"~user\0");
        assert_eq!(finalize_file_star_pattern(b"~/dir", 2), b"~/dir*\0");
        assert_eq!(finalize_file_star_pattern(b"foo$", 0), b"foo\0");

        let mut buf = *b"a\\\\\\ b\\ c\\\\,d\0";
        let len = unescape_wild_backslashes_in_place(&mut buf, 2 | 4);
        assert_eq!(&buf[..len], b"a b\\ c,d");
    }

    #[test]
    fn wildmode_abbr_empty_pattern_incsearch_and_history_helpers() {
        assert_eq!(abbr_check_start(b"foo"), 0);
        assert_eq!(abbr_check_start(b"  'a,'bfoo"), 7);

        let vals = [1, 2, 4, 8, 16];
        assert_eq!(
            parse_wildmode_flags(b"longest:full,list", &vals),
            Some([3, 4, 4, 4])
        );
        assert_eq!(parse_wildmode_flags(b"bad", &vals), None);
        assert_eq!(
            parse_wildmode_flags(b"full,full,full,full,full", &vals),
            None
        );

        assert!(is_empty_pattern_magic(b"", 3));
        assert!(is_empty_pattern_magic(b"\\v\\c", 3));
        assert!(is_empty_pattern_magic(b"a\\|", 3));
        assert!(!is_empty_pattern_magic(b"a|", 3));
        assert!(is_empty_pattern_magic(b"a|", 4));

        assert_eq!(
            parse_incsearch_cmd(b"s /foo"),
            Some((IncsearchCmdKind::Substitute { magic_overruled: 0 }, 2))
        );
        assert_eq!(
            parse_incsearch_cmd(b"sm /foo"),
            Some((IncsearchCmdKind::Substitute { magic_overruled: 1 }, 3))
        );
        assert_eq!(
            parse_incsearch_cmd(b"sort! iu /foo"),
            Some((IncsearchCmdKind::SortOrUniq, 9))
        );
        assert_eq!(
            parse_incsearch_cmd(b"vimgrep foo"),
            Some((
                IncsearchCmdKind::VimgrepOrGlobal {
                    optional_delim: true
                },
                8
            ))
        );
        assert_eq!(parse_incsearch_cmd(b"echo foo"), None);

        assert_eq!(
            rewrite_search_history_delimiters(b"a/b\\/c?d", b'/', b'?'),
            b"a?b\\/c\\?d\0"
        );
    }

    #[test]
    fn scriptnames_isearch_substitute_and_prefix_parsers() {
        assert_eq!(parse_scriptnames_arg(b""), Some(0));
        assert_eq!(parse_scriptnames_arg(b"  foo"), Some(2));
        assert_eq!(parse_scriptnames_arg(b"  12"), None);

        assert_eq!(
            parse_cmd_after_isearch(b"12 foo"),
            IsearchCmdAfter::Incomplete
        );
        assert_eq!(
            parse_cmd_after_isearch(b"/unclosed"),
            IsearchCmdAfter::Incomplete
        );
        assert_eq!(
            parse_cmd_after_isearch(b"5 /a\\/b/  bar"),
            IsearchCmdAfter::ResetContext
        );
        assert_eq!(
            parse_cmd_after_isearch(b"/pat/  | echo"),
            IsearchCmdAfter::NextCommand(7)
        );

        assert_eq!(
            find_cmd_after_delimited_rhs_offset(b"/rep/g | echo", b'/'),
            Some(7)
        );
        assert_eq!(
            find_cmd_after_delimited_rhs_offset(b"/a\\/b/g #comment", b'/'),
            Some(8)
        );
        assert_eq!(find_cmd_after_delimited_rhs_offset(b"foo|bar", 0), Some(3));
        assert_eq!(find_cmd_after_delimited_rhs_offset(b"/rep/g", b'/'), None);

        assert_eq!(skip_leading_cmd_chars(b"  :|: echo"), 6);
        assert_eq!(skip_leading_cmd_chars(b"echo"), 0);
    }

    #[test]
    fn set_cmd_lhs_menunames_and_ex_cmd_token_helpers() {
        assert_eq!(parse_set_cmd_lhs(b"sw"), None);
        assert_eq!(parse_set_cmd_lhs(b"t_a"), None);
        assert_eq!(parse_set_cmd_lhs(b"<Esc"), None);
        assert_eq!(
            parse_set_cmd_lhs(b"sw+=4"),
            Some(SetCmdLhs {
                prefix: SetOptionPrefix::None,
                name_offset: 0,
                name: SetOptionName::Plain { len: 2 },
                assign: Some((SetAssignOp::Append, 4)),
            })
        );
        assert_eq!(
            parse_set_cmd_lhs(b"nosw-=2"),
            Some(SetCmdLhs {
                prefix: SetOptionPrefix::No,
                name_offset: 2,
                name: SetOptionName::Plain { len: 2 },
                assign: Some((SetAssignOp::Subtract, 6)),
            })
        );
        assert_eq!(
            parse_set_cmd_lhs(b"t_ku=abc"),
            Some(SetCmdLhs {
                prefix: SetOptionPrefix::None,
                name_offset: 0,
                name: SetOptionName::TermCode(*b"ku"),
                assign: Some((SetAssignOp::Assign, 5)),
            })
        );
        assert_eq!(
            parse_set_cmd_lhs(b"<Esc>:foo"),
            Some(SetCmdLhs {
                prefix: SetOptionPrefix::None,
                name_offset: 0,
                name: SetOptionName::SpecialKey { end_offset: 4 },
                assign: Some((SetAssignOp::Assign, 6)),
            })
        );

        assert_eq!(find_menunames_up_delete_offset(b"a"), None);
        assert_eq!(find_menunames_up_delete_offset(b"Edit.Paste."), Some(5));
        assert_eq!(find_menunames_up_delete_offset(b"a\\ b.c."), Some(5));
        assert_eq!(find_menunames_up_delete_offset(b"a b.c."), Some(4));
        assert_eq!(find_menunames_up_delete_offset(b"a b."), Some(2));

        assert_eq!(scan_ex_cmd_token_len(b"echo foo"), 4);
        assert_eq!(scan_ex_cmd_token_len(b"MyCmd2!"), 6);
        assert_eq!(scan_ex_cmd_token_len(b"py3do x"), 5);
        assert_eq!(scan_ex_cmd_token_len(b"!ls"), 1);
        assert_eq!(scan_ex_cmd_token_len(b"123"), 0);
    }

    #[test]
    fn wildcard_tilde_helper() {
        assert!(!is_tilde_user_pattern(b""));
        assert!(!is_tilde_user_pattern(b"~"));
        assert!(!is_tilde_user_pattern(b"~/dir"));
        assert!(!is_tilde_user_pattern(b"user"));
        assert!(is_tilde_user_pattern(b"~alice"));
    }

    #[test]
    fn wildmenu_filename_navigation_and_erase_helpers() {
        assert_eq!(command_previous_char_offset(b"abc\0", 0), 0);
        assert_eq!(command_previous_char_offset(b"abc\0", 3), 2);
        assert_eq!(command_previous_char_offset("aé\0".as_bytes(), 3), 1);
        assert_eq!(command_previous_char_offset(b"a\0", 5), 5);

        assert_eq!(
            find_wildmenu_parent_down_del_offset(b"e ../\0", 2, 5),
            Some(2)
        );
        assert_eq!(
            find_wildmenu_parent_down_del_offset(b"e ../../\0", 2, 8),
            Some(5)
        );
        assert_eq!(
            find_wildmenu_parent_down_del_offset(b"e ../foo\0", 2, 8),
            Some(2)
        );
        assert_eq!(find_wildmenu_parent_down_del_offset(b"e foo\0", 2, 5), None);

        assert_eq!(
            wildmenu_up_action(b"e foo\0", 2, 5),
            WildmenuUpAction::PutParent(2)
        );
        assert_eq!(
            wildmenu_up_action(b"e a/foo\0", 2, 7),
            WildmenuUpAction::DeleteTo(2)
        );
        assert_eq!(
            wildmenu_up_action(b"e ../foo\0", 2, 8),
            WildmenuUpAction::PutParent(5)
        );
        assert_eq!(
            wildmenu_up_action(b"e a/b/foo\0", 2, 9),
            WildmenuUpAction::DeleteTo(4)
        );
        assert_eq!(
            wildmenu_up_action(b"e a/../foo\0", 2, 10),
            WildmenuUpAction::PutParent(7)
        );
    }

    #[test]
    fn user_defined_lines_blank_scan_and_rtl_swap_helpers() {
        assert_eq!(
            split_user_defined_lines(b"").collect::<Vec<_>>(),
            Vec::<&[u8]>::new()
        );
        assert_eq!(
            split_user_defined_lines(b"foo\nbar\n").collect::<Vec<_>>(),
            vec![b"foo".as_slice(), b"bar".as_slice()]
        );
        assert_eq!(
            split_user_defined_lines(b"a\n\nb").collect::<Vec<_>>(),
            vec![b"a".as_slice(), b"".as_slice(), b"b".as_slice()]
        );

        assert_eq!(find_last_unescaped_blank_offset(b""), 0);
        assert_eq!(find_last_unescaped_blank_offset(b"edit foo"), 5);
        assert_eq!(find_last_unescaped_blank_offset(b"edit\\ foo"), 0);
        assert_eq!(find_last_unescaped_blank_offset(b"edit\\\\ foo"), 7);
        assert_eq!(find_last_unescaped_blank_offset(b"edit\tbar\\ baz"), 5);

        let pairs = [[10, 20], [30, 40]];
        assert_eq!(swap_rtl_key(10, &pairs), 20);
        assert_eq!(swap_rtl_key(20, &pairs), 10);
        assert_eq!(swap_rtl_key(99, &pairs), 99);
    }
}
