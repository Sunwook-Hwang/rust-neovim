//! Completion context parsing and display borrow the native expansion state.
pub mod ex_getln_retired;
pub mod retired;
use crate::allocation::reovim_xstrdup as copy_text;
use crate::options::{bytes, field, load};
use crate::safe_facade::{DictMut, DictRef, ListRef, TypvalKind, TypvalMut, TypvalRef};
use crate::text::reovim_text_skipwhite as skipwhite;
use crate::value::window::host::{
    curbuf_live, curbuf_live_mut, curwin_live, curwin_live_mut, lastwin_live, windows_live_iter,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::expand::{self, Expand};
use reovim_state::typed_refs::{LiveBuffer, LiveBufferMut, LiveWindow, LiveWindowMut, buf, win};
use std::cell::RefCell;

#[inline]
fn empty_saved_event() -> crate::value::abi_types::SavedEvent {
    crate::value::abi_types::SavedEvent {
        saved: false,
        table: crate::hashtab::HashTable {
            mask: 0,
            used: 0,
            filled: 0,
            changed: 0,
            locked: 0,
            array: ptr::null_mut(),
            smallarray: [crate::hashtab::HashItem {
                hash: 0,
                key: ptr::null(),
            }; 16],
        },
    }
}

#[inline]
fn empty_bufref() -> crate::value::window::BufferRef {
    crate::value::window::BufferRef {
        buffer: ptr::null_mut(),
        number: 0,
        free_count: 0,
    }
}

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

macro_rules! safe_export {
    // Entries of the generic completion table and the state-loop callbacks.
    (extern $abi:literal $name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $body:block) => {
        pub(crate) extern $abi fn $name($($arg:$typ),*) -> $ret {
            // SAFETY: Editor-thread completion helper operating on active editor state.
            unsafe { $body }
        }
    };
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $body:block) => {
        #[allow(non_snake_case, clippy::too_many_arguments)]
        pub(crate) fn $name($($arg:$typ),*) -> $ret {
            #[allow(unused_unsafe)]
            // SAFETY: Editor-thread completion helper operating on active editor state.
            unsafe { $body }
        }
    };
}
safe_export!(reovim_cmdline_fuzzy_completion_supported, (xp:*const c_void) -> bool, {
    let current = load::<i32>(xp.cast_mut(),crate::options::EXPAND_CONTEXT);
    let blocked = core::slice::from_raw_parts(crate::options::host::fuzzy_blocked_contexts(),crate::options::FUZZY_BLOCKED_COUNT);
    !blocked.contains(&current) && reovim_base::editor_globals::WOP_FLAGS.intersects(crate::options::WILDOPTION_FUZZY)
});
safe_export!(reovim_cmdline_fuzzy_complete, (text:*const u8) -> bool, {
    reovim_base::editor_globals::WOP_FLAGS.intersects(crate::options::WILDOPTION_FUZZY) && *text != 0
});
safe_export!(reovim_sort_func_compare, (left:*const c_void,right:*const c_void) -> i32, {
    let left_byte = **left.cast::<*const u8>();
    let right_byte = **right.cast::<*const u8>();
    if left_byte != b'<' && right_byte == b'<' { return -1; }
    if left_byte == b'<' && right_byte != b'<' { return 1; }
    crate::text::reovim_sort_compare(left, right).signum()
});
safe_export!(reovim_skip_wildmenu_char, (xp:*mut c_void,text:*const u8) -> i32, {
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    let menu = current == expand::MENUS || current == expand::MENUNAMES;
    if (crate::options::retired::rem_backslash(text) && current != expand::HELP && current != expand::PATTERN_IN_BUF)
        || (menu && (*text == b'\t' || (*text == b'\\' && *text.add(1) != 0))) {
        if load::<bool>(xp,crate::options::EXPAND_SHELL) && crate::options::retired::csh_like_shell() != 0
            && *text.add(1) == b'\\' && *text.add(2) == b'!' { return 2; }
        return 1;
    }
    0
});
safe_export!(reovim_wildmenu_match_len, (xp:*mut c_void,text:*const u8) -> i32, {
    let mut text=text;
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    if (current == expand::MENUS || current == expand::MENUNAMES) && crate::options::host::menu_separator(text) {
        return 1;
    }
    let mut width = 0;
    while *text != 0 {
        text = text.add(reovim_skip_wildmenu_char(xp,text) as usize);
        width += crate::options::retired::ptr2cells(text);
        text = text.add(crate::options::host::cluster_length(text) as usize);
    }
    width
});
safe_export!(reovim_showmatches_gettail, (text:*mut u8,eager:bool) -> *mut u8, {
    let mut tail = text;
    let mut value = text;
    let mut separator = false;
    while *value != 0 {
        if *value == b'/' {
            if eager { tail = value.add(1); } else { separator = true; }
        } else if separator {
            tail = value;
            separator = false;
        }
        value = value.add(crate::options::host::cluster_length(value) as usize);
    }
    tail
});
safe_export!(reovim_expand_showtail, (xp:*mut c_void) -> bool, {
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    if current != expand::FILES && current != expand::SHELLCMD && current != expand::DIRECTORIES {
        return false;
    }
    let mut text = load::<*const u8>(xp,crate::options::EXPAND_PATTERN);
    let tail = crate::paths::retired::entry_path_tail(text);
    if text == tail { return false; }
    while text < tail {
        if crate::options::retired::rem_backslash(text) { text = text.add(1); }
        else if matches!(*text,b'*' | b'?' | b'[') { return false; }
        text = text.add(1);
    }
    true
});
pub(crate) extern "C-unwind" fn reovim_get_filetypecmd_arg(
    _xp: *mut c_void,
    index: i32,
) -> *mut u8 {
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

pub(crate) extern "C-unwind" fn reovim_get_breakadd_arg(_xp: *mut c_void, index: i32) -> *mut u8 {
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
    let start = text.as_ptr().cast::<u8>().cast_mut();
    let none = ptr::null_mut();
    // SAFETY: `text` is NUL-terminated and, without output pointers, only read.
    let end = unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_skip_vimgrep_pat(start, none, ptr::null_mut())
    };
    (!end.is_null()).then(|| end.addr() - start.addr())
}

/// Bytes in the first character of `text` with the characters that combine with it.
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

pub(crate) fn reovim_set_context_in_filetype_cmd(xp: &mut Expand, argument: &CStr) {
    let (offset, selector) = parse_filetype_cmd_context(argument.to_bytes());
    crate::completion::retired::set_completion_selector(0, selector);
    xp.complete(expand::FILETYPECMD, argument, offset);
}
pub(crate) fn reovim_set_context_in_breakadd_cmd(xp: &mut Expand, argument: &CStr, command: i32) {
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
        (BreakaddContext::Nothing, _) => xp.context = expand::NOTHING,
        (BreakaddContext::Files, offset) => xp.complete(expand::FILES, argument, offset),
        (BreakaddContext::UserFunc, offset) => xp.complete(expand::USER_FUNC, argument, offset),
        (BreakaddContext::Expression, offset) => xp.complete(expand::EXPRESSION, argument, offset),
    }
}

/// `argument` is the text after the "++" of `:edit ++ff=unix`.
fn set_context_in_argopt(xp: &mut Expand, argument: &CStr) {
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

fn set_context_in_lang_cmd(xp: &mut Expand, argument: &CStr) {
    match parse_lang_cmd_context(argument.to_bytes()) {
        LangCmdContext::Language => xp.complete(expand::LANGUAGE, argument, 0),
        LangCmdContext::Locales(offset) => xp.complete(expand::LOCALES, argument, offset),
        LangCmdContext::Nothing => xp.context = expand::NOTHING,
    }
}
fn set_context_in_unlet_cmd(xp: &mut Expand, argument: &CStr) {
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

fn set_context_in_scriptnames_cmd(xp: &mut Expand, argument: &CStr) {
    match parse_scriptnames_arg(argument.to_bytes()) {
        Some(offset) => xp.complete(expand::SCRIPTNAMES, argument, offset),
        // A script number completes to nothing.
        None => xp.complete(expand::NOTHING, argument, argument.count_bytes()),
    }
}
/// Offset of the command that follows an `:isearch`-family pattern.
fn find_cmd_after_isearch_cmd(xp: &mut Expand, argument: &CStr) -> Option<usize> {
    match parse_cmd_after_isearch(argument.to_bytes()) {
        IsearchCmdAfter::Incomplete => None,
        IsearchCmdAfter::ResetContext => {
            xp.context = expand::NOTHING;
            None
        }
        IsearchCmdAfter::NextCommand(offset) => Some(offset),
    }
}
/// Offset of the first byte after a pattern that `delimiter` ends, or of the end of `text`.
fn skip_pattern(text: &CStr, delimiter: u8) -> usize {
    let start = text.as_ptr().cast::<u8>().cast_mut();
    let magic = i32::from(crate::options::reovim_magic_isset());
    // SAFETY: `text` is NUL-terminated and, without a `newp`, only read; the result points into it.
    unsafe {
        crate::regex::reovim_skip_regexp_ex(
            start,
            delimiter.into(),
            magic,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
        )
        .offset_from_unsigned(start)
    }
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
pub(crate) fn escape_text(text: *const u8, characters: *const u8) -> *mut u8 {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        crate::text_unicode::reovim_text_escape(
            text,
            characters,
            92,
            false,
            crate::options::retired::rem_backslash,
            crate::options::retired::utf8proc_grapheme_break_stateful,
            reovim_base::live_state::arabic_shaping(),
            crate::options::retired::xmalloc,
        )
    }
}
safe_export!(reovim_wildescape, (xp:*mut c_void,text:*const u8,count:i32,files:*mut *mut u8) -> (), {
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    if [expand::FILES, expand::FILES_IN_PATH, expand::SHELLCMD, expand::BUFFERS, expand::DIRECTORIES, expand::DIRS_IN_CDPATH].contains(&current) {
        let kind = if current == expand::BUFFERS { 2 } else { 0 };
        for index in 0..count as usize {
            let file = files.add(index);
            let backslash = load::<i32>(xp,crate::options::EXPAND_BACKSLASH);
            if backslash & 2 != 0 {
                let characters = if backslash & 4 != 0 { c" ," } else { c" " };
                let escaped = escape_text(*file,characters.as_ptr().cast());
                crate::allocation::xfree((*file).cast());
                *file = escaped;
            } else if backslash & 4 != 0 && bytes(*file).contains(&b',') {
                let escaped = escape_text(*file,c",".as_ptr().cast());
                crate::allocation::xfree((*file).cast());
                *file = escaped;
            }
            let escaped = reovim_vim_strsave_fnameescape(*file,if load::<bool>(xp,crate::options::EXPAND_SHELL) { 1 } else { kind });
            crate::allocation::xfree((*file).cast());
            *file = escaped;
            if *text == b'\\' && *text.add(1) == b'~' && **file == b'~' {
                reovim_escape_fname(file);
            }
        }
        *field::<i32>(xp,crate::options::EXPAND_BACKSLASH) = 0;
        if **files == b'+' { reovim_escape_fname(files); }
    } else if current == expand::TAGS {
        for index in 0..count as usize {
            let file = files.add(index);
            let escaped = escape_text(*file,c"\\|\"".as_ptr().cast());
            crate::allocation::xfree((*file).cast());
            *file = escaped;
        }
    }
});
safe_export!(reovim_ExpandEscape, (xp:*mut c_void,text:*mut u8,count:i32,files:*mut *mut u8,options:i32) -> (), {
    if options & 2 != 0 { reovim_tilde_replace(text,count,files); }
    if options & 0x80 != 0 { reovim_wildescape(xp,text,count,files); }
});
safe_export!(reovim_ExpandCleanup, (xp:*mut c_void) -> (), {
    let count = load::<i32>(xp,crate::options::EXPAND_FILE_COUNT);
    if count >= 0 {
        crate::paths::retired::entry_free_wild(count,load(xp,crate::options::EXPAND_FILES));
        *field::<i32>(xp,crate::options::EXPAND_FILE_COUNT) = -1;
    }
    let original = field::<*mut u8>(xp,crate::options::EXPAND_ORIGINAL);
    crate::allocation::xfree((*original).cast());
    *original = ptr::null_mut();
});
safe_export!(reovim_find_longest_match, (xp:*mut c_void,options:i32) -> *mut u8, {
    let files = load::<*mut *mut u8>(xp,crate::options::EXPAND_FILES);
    let count = load::<i32>(xp,crate::options::EXPAND_FILE_COUNT);
    if count == 1 { return copy_text(*files); }
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    let ignore_case = reovim_base::option_values::FILEIGNORECASE.get() && [expand::DIRECTORIES, expand::FILES, expand::SHELLCMD, expand::BUFFERS].contains(&current);
    let mut length = 0;
    while *(*files).add(length) != 0 {
        let first = (*files).add(length);
        let step = crate::options::host::cluster_length(first) as usize;
        let mut initial = crate::utf8::reovim_utf_ptr2char(first);
        if ignore_case { initial = crate::value::mbyte::reovim_mb_tolower(initial); }
        let mut mismatch = false;
        for index in 1..count as usize {
            let mut character = crate::utf8::reovim_utf_ptr2char((*files.add(index)).add(length));
            if ignore_case { character = crate::value::mbyte::reovim_mb_tolower(character); }
            if initial != character { mismatch = true; break; }
        }
        if mismatch {
            if options & 8 == 0 { crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(524288); }
            break;
        }
        length += step;
    }
    crate::allocation::xmemdupz((*files).cast(), length)
});

safe_export!(reovim_escape_fname, (filename:*mut *mut u8) -> (), {
    let length = bytes(*filename).len();
    let escaped = crate::options::retired::xmalloc(length+2);
    *escaped = b'\\';
    ptr::copy_nonoverlapping(*filename,escaped.add(1),length+1);
    crate::allocation::xfree((*filename).cast());
    *filename = escaped;
});
safe_export!(reovim_vim_strsave_fnameescape, (filename:*const u8,kind:i32) -> *mut u8, {
    let characters = match kind {
        1 => c" \t\n*?[{`$\\%#'\"|!<>();&",
        2 => c" \t\n*?[`$\\%#'\"|!<",
        _ => c" \t\n*?[{`$\\%#'\"|!<",
    };
    let mut escaped = escape_text(filename,characters.as_ptr().cast());
    if kind == 1 && crate::options::retired::csh_like_shell() != 0 {
        let replacement = escape_text(escaped,c"!".as_ptr().cast());
        crate::allocation::xfree(escaped.cast());
        escaped = replacement;
    }
    if matches!(*escaped,b'>' | b'+') || (*escaped == b'-' && *escaped.add(1) == 0) {
        reovim_escape_fname(&mut escaped);
    }
    escaped
});
safe_export!(reovim_tilde_replace, (pattern:*const u8,count:i32,files:*mut *mut u8) -> (), {
    if *pattern == b'~' && *pattern.add(1) == b'/' {
        for index in 0..count as usize {
            let file = files.add(index);
            let replacement = crate::value::window::eval_retired::reovim_buffer_replace_home(ptr::null_mut(),*file);
            crate::allocation::xfree((*file).cast());
            *file = replacement;
        }
    }
});

fn command_field<T>(line: *mut c_void, index: usize) -> *mut T {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe { field(line, *crate::options::host::cmdline_offsets().add(index)) }
}
fn command_load<T: Copy>(line: *mut c_void, index: usize) -> T {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe { command_field::<T>(line, index).read() }
}
/// The character shown at the cursor while CTRL-V, CTRL-K or CTRL-R waits for more keys, and whether
/// the text after it is shifted. It is one byte (`char special_char`) directly followed by the
/// `special_shift` flag, so it must never be read or written with a wider type.
fn special_char(line: *mut c_void) -> Option<(i8, bool)> {
    let character = command_load::<i8>(line, 20);
    (character != 0).then(|| (character, command_load(line, 21)))
}
safe_export!(reovim_text_locked, () -> bool, {
    reovim_base::editor_globals::cmdwin_type() != 0 || crate::options::host::expression_map_locked() || *crate::options::host::text_lock() != 0
});
safe_export!(reovim_allbuf_locked, () -> bool, {
    if reovim_base::editor_globals::allbuf_lock() > 0 { crate::options::retired::error_message(crate::options::host::locked_all_buffer_error()); true } else { false }
});
safe_export!(reovim_curbuf_locked, () -> bool, {
    if curbuf_live().is_some_and(|b| b.read(buf::READ_LOCK) > 0) {
        crate::options::retired::error_message(crate::options::host::locked_buffer_error());
        true
    } else { reovim_allbuf_locked() }
});
safe_export!(reovim_text_or_buf_locked, () -> bool, {
    if reovim_text_locked() { crate::value::window::eval_retired::text_locked_msg(); true }
    else { reovim_curbuf_locked() }
});
safe_export!(reovim_get_ccline_ptr, () -> *mut c_void, {
    if *crate::options::host::state() & crate::options::COMMAND_MODE == 0 { return ptr::null_mut(); }
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    if !command_load::<*mut u8>(line,0).is_null() { return line; }
    let previous = command_load::<*mut c_void>(line,19);
    if !previous.is_null() && !command_load::<*mut u8>(previous,0).is_null() { previous }
    else { ptr::null_mut() }
});
pub(crate) extern "C" fn reovim_get_cmdline_type() -> i32 {
    let line = reovim_get_ccline_ptr();
    if line.is_null() {
        return 0;
    }
    let character = command_load::<i32>(line, 5);
    if character == 0 {
        if command_load::<i32>(line, 13) != 0 {
            64
        } else {
            45
        }
    } else {
        character
    }
}
safe_export!(reovim_get_cmdline_str, () -> *mut u8, {
    if reovim_base::editor_globals::cmdline_star() > 0 { return ptr::null_mut(); }
    let line = reovim_get_ccline_ptr();
    if line.is_null() { return ptr::null_mut(); }
    let text = command_load::<*const u8>(line,0);
    let length = command_load::<i32>(line,2) as usize;
    crate::allocation::xmemdupz(text.cast(), length)
});
safe_export!(reovim_set_cmdline_pos, (position:i32) -> i32, {
    if reovim_get_ccline_ptr().is_null() { return 1; }
    *crate::completion::ex_getln_retired::c_reovim_cmdline_new_position() = position.max(0);
    0
});
safe_export!(reovim_alloc_cmdbuff, (length:i32) -> (), {
    let length = if length < 80 { 100 } else { length + 20 };
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    *command_field::<*mut u8>(line,0) = crate::options::retired::xmalloc(length as usize);
    *command_field::<i32>(line,1) = length;
});
safe_export!(reovim_dealloc_cmdbuff, () -> (), {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let text = command_field::<*mut u8>(line,0);
    crate::allocation::xfree((*text).cast());
    *text = ptr::null_mut();
    *command_field::<i32>(line,2) = 0;
    *command_field::<i32>(line,1) = 0;
});
safe_export!(reovim_realloc_cmdbuff, (length:i32) -> (), {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    if length < command_load::<i32>(line,1) { return; }
    let old = command_load::<*mut u8>(line,0);
    reovim_alloc_cmdbuff(length);
    let text = command_load::<*mut u8>(line,0);
    let used = command_load::<i32>(line,2);
    ptr::copy(old,text,used as usize);
    *text.add(used as usize) = 0;
    let expansion = command_load::<*mut c_void>(line,10);
    if !expansion.is_null() {
        let pattern = load::<*mut u8>(expansion,crate::options::EXPAND_PATTERN);
        let current = load::<i32>(expansion,crate::options::EXPAND_CONTEXT);
        if !pattern.is_null() && current != expand::NOTHING && current != crate::options::EXPAND_UNSUCCESSFUL {
            // Native completion can also use patterns outside cmdbuff; preserve integer address subtraction.
            let offset = (pattern.addr().wrapping_sub(old.addr()) as isize) as i32;
            if offset >= 0 && offset <= used { *field::<*mut u8>(expansion,crate::options::EXPAND_PATTERN) = text.add(offset as usize); }
        }
    }
    crate::allocation::xfree(old.cast());
});
safe_export!(reovim_correct_screencol, (index:i32,cells:i32,column:*mut i32) -> (), {
    let text = command_load::<*mut u8>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),0).add(index as usize);
    let columns = *crate::value::window::host::columns();
    if crate::options::host::cluster_length(text) > 1 && crate::unicode::reovim_unicode_ptr2cells(text,&crate::value::mbyte::retired::reovim_width_options(),crate::options::host::unicode_property()) > 1
        && *column % columns + cells > columns { *column += 1; }
});
safe_export!(reovim_cmd_screencol, (position:i32) -> i32, {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let mut column = command_load::<i32>(line,6) + i32::from(command_load::<i32>(line,5) != 0);
    let mut maximum = i32::MAX;
    if reovim_base::editor_globals::key_typed() {
        maximum = if let Some(window) = LiveWindow::from_raw(*crate::value::window::host::cmdline_win()) {
            window.view_width().wrapping_mul(window.view_height())
        } else {
            (*crate::value::window::host::columns()).wrapping_mul(*crate::value::window::host::rows())
        };
        if maximum < 0 { maximum = i32::MAX; }
    }
    let mut index = 0;
    while index < command_load::<i32>(line,2) && index < position {
        let text = command_load::<*mut u8>(line,0).add(index as usize);
        let cells = if reovim_base::editor_globals::cmdline_star() > 0 { 1 } else { crate::options::retired::ptr2cells(text) };
        reovim_correct_screencol(index,cells,&mut column);
        column += cells;
        if column >= maximum { column -= cells; break; }
        index += crate::options::host::cluster_length(text);
    }
    column
});
safe_export!(reovim_compute_cmdrow, () -> (), {
    let row = if reovim_base::editor_globals::exmode_active() || reovim_base::editor_globals::msg_scrolled() != 0 { *crate::value::window::host::rows() - 1 }
        else {
            let window = core::iter::successors(lastwin_live(), |w| w.prev())
                .find(|w| !w.is_floating())
                .expect("at least one non-floating window");
            window.row() + window.height() + window.hsep() + window.status_height()
                + crate::value::window::reovim_global_stl_height()
        };
    reovim_base::editor_globals::set_cmdline_row(if row == *crate::value::window::host::rows() && reovim_base::option_values::CMDHEIGHT.get() > 0 { row - 1 } else { row });
    reovim_base::editor_globals::set_lines_left(reovim_base::editor_globals::cmdline_row());
});
safe_export!(reovim_cursorcmd, () -> (), {
    if reovim_base::editor_globals::cmd_silent() || crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) { return; }
    let column = command_load::<i32>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),4);
    reovim_base::editor_globals::set_msg_row((reovim_base::editor_globals::cmdline_row() + column / *crate::value::window::host::columns()).min(*crate::value::window::host::rows()-1));
    reovim_base::editor_globals::set_msg_col(column % *crate::value::window::host::columns());
    crate::options::host::message_goto(reovim_base::editor_globals::msg_row(),reovim_base::editor_globals::msg_col());
});
safe_export!(reovim_gotocmdline, (clear:bool) -> (), {
    if crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) { return; }
    crate::value::window::eval_retired::msg_start();
    reovim_base::editor_globals::set_msg_col(0);
    if clear { crate::options::host::message_clear(); }
    crate::options::host::message_goto(reovim_base::editor_globals::cmdline_row(),0);
});
#[repr(C)]
#[derive(Clone, Copy)]
struct CommandColor {
    start: i32,
    end: i32,
    highlight: i32,
}
#[repr(C)]
struct CommandColors {
    size: usize,
    capacity: usize,
    items: *mut CommandColor,
}
safe_export!(reovim_draw_cmdline, (start:i32,length:i32) -> (), {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    if command_load::<*mut u8>(line,0).is_null() || !reovim_color_cmdline(line) { return; }
    if crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) {
        *command_field::<i8>(line,20) = 0;
        *command_field::<i32>(line,22) = 2;
        return;
    }
    if reovim_base::editor_globals::cmdline_star() > 0 {
        let mut index = 0;
        while index < length {
            crate::options::host::message_character(42);
            let text = command_load::<*mut u8>(line,0).add((start+index) as usize);
            index += crate::options::host::cluster_length(text);
        }
    } else {
        let colors = field::<CommandColors>(line,crate::options::CMDLINE_COLOR_VECTOR);
        if (*colors).size > 0 {
            let mut index = 0;
            while index < (*colors).size {
                let chunk = (*colors).items.add(index).read();
                if chunk.end > start {
                    let first = chunk.start.max(start);
                    let text = command_load::<*mut u8>(line,0).add(first as usize);
                    crate::options::host::message_text(text,chunk.end-first,chunk.highlight,false);
                }
                index += 1;
            }
        } else { crate::options::host::message_text(command_load::<*mut u8>(line,0).add(start as usize),length,0,false); }
    }
});
safe_export!(reovim_redrawcmd, () -> (), {
    if reovim_base::editor_globals::cmd_silent() { return; }
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    if crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) { reovim_draw_cmdline(0,command_load(line,2)); return; }
    if command_load::<*mut u8>(line,0).is_null() {
        crate::options::host::message_goto(reovim_base::editor_globals::cmdline_row(),0);
        crate::options::host::message_clear();
        return;
    }
    reovim_base::editor_globals::set_redrawing_cmdline(true);
    crate::message::reovim_sb_text_restart_cmdline();
    crate::value::window::eval_retired::msg_start();
    reovim_redrawcmdprompt();
    reovim_base::editor_globals::set_msg_no_more(true);
    reovim_draw_cmdline(0,command_load(line,2));
    crate::options::host::message_clear();
    reovim_base::editor_globals::set_msg_no_more(false);
    *command_field::<i32>(line,4) = reovim_cmd_screencol(command_load(line,3));
    if let Some((character,shift)) = special_char(line) { reovim_putcmdline(character,shift); }
    reovim_base::editor_globals::set_msg_scroll(0);
    reovim_base::editor_globals::set_skip_redraw(false);
    reovim_base::editor_globals::set_cmdline_was_last_drawn(true);
    reovim_base::editor_globals::set_redrawing_cmdline(false);
});
safe_export!(reovim_redrawcmdline, () -> (), {
    if reovim_base::editor_globals::cmd_silent() { return; }
    reovim_base::editor_globals::set_need_wait_return(false);
    reovim_compute_cmdrow();
    reovim_redrawcmd();
    reovim_cursorcmd();
    crate::options::host::cursor_shape();
});
safe_export!(reovim_cmdline_ui_flush, () -> (), {
    if !crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) { return; }
    let mut line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let mut level = command_load::<i32>(line,18);
    while level > 0 && !line.is_null() {
        if command_load::<i32>(line,18) == level {
            let redraw = command_load::<i32>(line,22);
            *command_field::<i32>(line,22) = 0;
            if redraw == 2 { reovim_base::editor_globals::set_cmdline_was_last_drawn(true); reovim_ui_ext_cmdline_show(line); }
            else if redraw == 1 && reovim_base::editor_globals::cmdline_was_last_drawn() {
                crate::upcalls_l6_ui::reovim_upcall_l6u_c_cmdline_pos(i64::from(command_load::<i32>(line,3)),i64::from(command_load::<i32>(line,18)));
            }
            level -= 1;
        }
        line = command_load(line,19);
    }
});
safe_export!(reovim_cmdline_screen_cleared, () -> (), {
    if !crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) { return; }
    let block=crate::completion::ex_getln_retired::c_reovim_cmdline_block();
    if (*block).size!=0 { crate::options::retired::ui_call_cmdline_block_show(*block); }
    let current = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let mut level = command_load::<i32>(current,18)-1;
    let mut line = command_load::<*mut c_void>(current,19);
    while level > 0 && !line.is_null() {
        if command_load::<i32>(line,18) == level {
            if level != reovim_base::editor_globals::cmdwin_level() { *command_field::<i32>(line,22) = 2; }
            level -= 1;
        }
        line = command_load(line,19);
    }
    reovim_redrawcmd();
});
safe_export!(reovim_abandon_cmdline, () -> (), {
    reovim_dealloc_cmdbuff();
    if reovim_base::editor_globals::msg_scrolled() == 0 { reovim_compute_cmdrow(); }
    if !command_load::<bool>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),23) {
        crate::options::host::empty_message();
        reovim_base::editor_globals::set_redraw_cmdline(true);
    }
});
safe_export!(reovim_set_cmdline_str, (text:*const u8,position:i32) -> i32, {
    let line = reovim_get_ccline_ptr();
    if line.is_null() { return 1; }
    let length = bytes(text).len() as i32;
    reovim_realloc_cmdbuff(length+1);
    *command_field::<i32>(line,2) = length;
    ptr::copy_nonoverlapping(text,command_load::<*mut u8>(line,0),length as usize+1);
    let position = if position < 0 || position > length { length } else { position };
    *command_field::<i32>(line,3) = position;
    *crate::completion::ex_getln_retired::c_reovim_cmdline_new_position() = position;
    *command_field::<bool>(line,14) = true;
    reovim_redrawcmd();
    reovim_do_autocmd_cmdlinechanged(reovim_get_cmdline_type());
    0
});
fn completion_context_for_line(line: *mut c_void) -> (*mut c_void, i32) {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let xp = command_load::<*mut c_void>(line, 10);
        if xp.is_null() {
            return (xp, crate::options::EXPAND_UNSUCCESSFUL);
        }
        let mut current = load::<i32>(xp, crate::options::EXPAND_CONTEXT);
        if current == expand::NOTHING {
            reovim_set_expand_context(xp);
            current = load(xp, crate::options::EXPAND_CONTEXT);
            *field::<i32>(xp, crate::options::EXPAND_CONTEXT) = expand::NOTHING;
        }
        (xp, current)
    }
}
safe_export!(reovim_get_cmdline_completion_pattern, () -> *mut u8, {
    if reovim_base::editor_globals::cmdline_star() > 0 { return ptr::null_mut(); }
    let line = reovim_get_ccline_ptr();
    if line.is_null() { return ptr::null_mut(); }
    let (xp,current) = completion_context_for_line(line);
    if current == crate::options::EXPAND_UNSUCCESSFUL { return ptr::null_mut(); }
    let pattern = load::<*mut u8>(xp,crate::options::EXPAND_PATTERN);
    if pattern.is_null() { return ptr::null_mut(); }
    let value = bytes(pattern);
    crate::allocation::xmemdupz(pattern.cast(), value.len())
});
safe_export!(reovim_get_cmdline_completion, () -> *mut u8, {
    if reovim_base::editor_globals::cmdline_star() > 0 { return ptr::null_mut(); }
    let line = reovim_get_ccline_ptr();
    if line.is_null() { return ptr::null_mut(); }
    let (xp,current) = completion_context_for_line(line);
    if current == crate::options::EXPAND_UNSUCCESSFUL { return ptr::null_mut(); }
    crate::completion::user_context::usercmd_retired::cmdcomplete_type_to_str(current,load(xp,crate::options::EXPAND_ARGUMENT))
});
safe_export!(reovim_cmdline_paste_str, (text:*const u8,literally:bool) -> (), {
    let mut text=text;
    if literally { reovim_put_on_cmdline(text,-1,true); }
    else {
        while *text != 0 {
            let control = *text;
            if control == 22 && *text.add(1) != 0 { text = text.add(1); }
            let character = crate::utf8::reovim_utf_ptr2char(text);
            text = text.add(crate::utf8::reovim_utf_ptr2len(text) as usize);
            if control == 22 || matches!(character,27 | 3 | 13 | 10 | 12) || (character == 28 && *text == 14) {
                crate::options::host::stuff_character(22);
            }
            crate::options::host::stuff_character(character);
        }
    }
});

fn option_hidden(index: i32) -> bool {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        if index == -1 {
            return false;
        }
        let option = crate::options::retired::get_option(index);
        let default = field::<crate::options::OptionValue>(option, crate::options::OPTION_DEFAULT);
        load::<bool>(option, crate::options::OPTION_IMMUTABLE)
            && load::<*mut c_void>(option, crate::options::OPTION_VAR)
                == ptr::addr_of_mut!((*default).data).cast()
    }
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

safe_export!(reovim_set_context_in_set_cmd, (xp:&mut Expand,argument:&CStr,option_flags:i32) -> (), {
    let argument=argument.as_ptr().cast::<u8>().cast_mut();
    let state = &*crate::options::retired::reovim_option_completion_state();
    *state.flags = option_flags;
    xp.context = expand::SETTINGS;
    let end = argument.add(bytes(argument).len());
    let token = match find_set_cmd_token_start(bytes(argument)) {
        Err(offset) => {
            xp.pattern = argument.add(offset);
            return;
        }
        Ok(offset) => argument.add(offset),
    };
    let Some(lhs) = parse_set_cmd_lhs(bytes(token)) else {
        let prefix_offset = if bytes(token).starts_with(b"no") {
            xp.context = expand::BOOL_SETTINGS;
            xp.prefix = expand::PREFIX_NO;
            2
        } else if bytes(token).starts_with(b"inv") {
            xp.context = expand::BOOL_SETTINGS;
            xp.prefix = expand::PREFIX_INV;
            3
        } else {
            0
        };
        xp.pattern = token.add(prefix_offset);
        return;
    };
    match lhs.prefix {
        SetOptionPrefix::No => {
            xp.context = expand::BOOL_SETTINGS;
            xp.prefix = expand::PREFIX_NO;
        }
        SetOptionPrefix::Inv => {
            xp.context = expand::BOOL_SETTINGS;
            xp.prefix = expand::PREFIX_INV;
        }
        SetOptionPrefix::None => {}
    }
    let name_ptr = token.add(lhs.name_offset);
    xp.pattern = name_ptr;
    let mut flags = 0;
    let mut index = 0;
    let terminal;
    match lhs.name {
        SetOptionName::SpecialKey { .. } => {
            let key = crate::keycodes::reovim_get_special_key_code(name_ptr.add(1));
            if key == 0 {
                xp.context = expand::NOTHING;
                return;
            }
            terminal = true;
            *state.name.add(2) = key.wrapping_neg() as u8;
            *state.name.add(3) = (key.wrapping_neg() as u32 >> 8) as u8;
        }
        SetOptionName::TermCode([b0, b1]) => {
            terminal = true;
            *state.name.add(2) = b0;
            *state.name.add(3) = b1;
        }
        SetOptionName::Plain { len } => {
            index = crate::options::retired::find_option_len(name_ptr, len);
            if index == -1 || option_hidden(index) {
                xp.context = expand::NOTHING;
                return;
            }
            let option = crate::options::retired::get_option(index);
            flags = load::<u32>(option,crate::options::OPTION_FLAGS);
            if load::<i32>(option,crate::options::OPTION_TYPE) == 0 {
                xp.context = expand::NOTHING;
                return;
            }
            terminal = false;
        }
    }
    *state.append = false;
    let Some((assign_op, value_offset)) = lhs.assign else {
        xp.context = expand::UNSUCCESSFUL;
        return;
    };
    if lhs.prefix != SetOptionPrefix::None {
        xp.context = expand::UNSUCCESSFUL;
        return;
    }
    let subtract = assign_op == SetAssignOp::Subtract;
    *state.append = assign_op == SetAssignOp::Append;
    let value_ptr = token.add(value_offset);
    *state.index = if terminal { -1 } else { index };
    xp.pattern = value_ptr;
    *state.start_column = value_ptr.offset_from(xp.line) as i32;
    let option = crate::options::retired::get_option(index);
    let variable = load::<*const c_void>(option,crate::options::OPTION_VAR);
    let special = core::slice::from_raw_parts(crate::options::host::option_completion_variables(),12);
    for (variable_index,kind) in [(0,expand::OWNSYNTAX),(1,expand::FILETYPE),(2,expand::KEYMAP)] {
        if variable == special[variable_index] { xp.context = kind; return; }
    }
    if subtract { xp.context = expand::SETTING_SUBTRACT; return; }
    if *state.index != -1 && !load::<*mut c_void>(crate::options::retired::get_option(*state.index),crate::options::OPTION_EXPAND_CALLBACK).is_null() {
        xp.context = expand::STRING_SETTING;
    } else if *xp.pattern == 0 {
        xp.context = expand::OLD_SETTING;
        return;
    } else { xp.context = expand::NOTHING; }
    if terminal || load::<i32>(option,crate::options::OPTION_TYPE) == 1 { return; }
    if flags & 1 != 0 {
        let directory = special[3..10].contains(&variable);
        xp.context = if directory { expand::DIRECTORIES } else { expand::FILES };
        xp.backslash = if variable == special[5] || variable == special[8] || (!directory && variable == special[10]) { 2 } else { 1 };
        if flags & (1<<10) != 0 { xp.backslash |= 4; }
    }
    if flags & (1 | (1<<10) | (1<<25)) != 0 {
        let pattern_ptr = xp.pattern;
        let tail_offset = find_set_value_tail_offset(
            bytes(pattern_ptr),
            xp.backslash & 2 != 0,
            flags & (1<<10) != 0,
            flags & (1<<25) != 0,
        );
        if tail_offset != 0 {
            xp.pattern = pattern_ptr.add(tail_offset);
        }
    }
    if flags & (1<<13) != 0 { xp.pattern = end; }
    if variable == special[11] {
        let pattern = xp.pattern;
        if bytes(pattern).starts_with(b"file:") { xp.pattern = pattern.add(5); }
        else if !load::<*mut c_void>(crate::options::retired::get_option(*state.index),crate::options::OPTION_EXPAND_CALLBACK).is_null() {
            xp.context = expand::STRING_SETTING;
        }
    }
});

pub use crate::value::abi_types::FuzzyString;

struct LuaNameCache {
    health_names: crate::decoration::ApiObject,
    health_generation: u32,
    lsp_names: crate::decoration::ApiObject,
    lsp_generation: u32,
    lsp_line: Vec<u8>,
}

impl LuaNameCache {
    const fn new() -> Self {
        Self {
            health_names: crate::decoration::ApiObject {
                kind: 0,
                data: crate::decoration::ApiData { integer: 0 },
            },
            health_generation: 0,
            lsp_names: crate::decoration::ApiObject {
                kind: 0,
                data: crate::decoration::ApiData { integer: 0 },
            },
            lsp_generation: 0,
            lsp_line: Vec::new(),
        }
    }
}

struct FuzzyMatchEntry {
    item: FuzzyString,
    is_special: bool,
}

impl FuzzyMatchEntry {
    #[inline]
    fn new(index: i32, text: *mut u8, first_byte: Option<u8>, score: i32) -> Self {
        Self {
            item: FuzzyString { index, text, score },
            is_special: first_byte == Some(b'<'),
        }
    }
}

thread_local! {
    static EXPAND_PLAIN_BUF: RefCell<Vec<*mut u8>> = const { RefCell::new(Vec::new()) };
    static EXPAND_FUZZY_BUF: RefCell<Vec<FuzzyMatchEntry>> = const { RefCell::new(Vec::new()) };
    static CMDLINE_PUM_ITEMS: RefCell<Vec<PopupItem>> = const { RefCell::new(Vec::new()) };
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

fn fuzzy_item_order(
    a: &FuzzyMatchEntry,
    b: &FuzzyMatchEntry,
    function_sort: bool,
) -> core::cmp::Ordering {
    compare_fuzzy_meta(
        a.is_special,
        a.item.score,
        a.item.index,
        b.is_special,
        b.item.score,
        b.item.index,
        function_sort,
    )
}

fn export_matches_from_slice(items: &[*mut u8], matches: *mut *mut *mut u8, count: *mut i32) {
    if items.is_empty() {
        return;
    }
    // SAFETY: Caller expects a FreeWild-compatible `xmalloc` array of `*mut u8` pointers.
    unsafe {
        let out = crate::options::retired::xmalloc(core::mem::size_of_val(items)).cast::<*mut u8>();
        ptr::copy_nonoverlapping(items.as_ptr(), out, items.len());
        *matches = out;
        *count = items.len() as i32;
    }
}

fn export_fuzzy_matches(
    items: &mut [FuzzyMatchEntry],
    matches: *mut *mut *mut u8,
    count: *mut i32,
    function_sort: bool,
) {
    if items.is_empty() {
        return;
    }
    if items.len() > 1 {
        items.sort_unstable_by(|a, b| fuzzy_item_order(a, b, function_sort));
    }
    let ptrs: Vec<*mut u8> = items.iter().map(|entry| entry.item.text).collect();
    export_matches_from_slice(&ptrs, matches, count);
}

safe_export!(reovim_match_str, (text:*mut u8,expression:*mut crate::regex::Match,matches:*mut *mut u8,index:i32,test_only:bool,fuzzy:bool,pattern:*const u8,fuzzy_matches:*mut FuzzyString) -> bool, {

    if !fuzzy {
        if crate::regex::reovim_vim_regexec_string(expression,text,0,false) {
            if !test_only { *matches.add(index as usize) = copy_text(text); }
            return true;
        }
    } else {
        let score = crate::options::host::fuzzy_string_match(text,pattern);
        if score != i32::MIN {
            if !test_only { fuzzy_matches.add(index as usize).write(FuzzyString{index,text:copy_text(text),score}); }
            return true;
        }
    }
    false
});
safe_export!(reovim_ExpandSettings, (xp:*mut c_void,expression:*mut crate::regex::Match,pattern:*const u8,count:*mut i32,matches:*mut *mut *mut u8,can_fuzzy:bool) -> i32, {
    let ignore_case = (*expression).ic;
    let fuzzy = can_fuzzy && reovim_cmdline_fuzzy_complete(pattern);
    let bool_only = load::<i32>(xp,crate::options::EXPAND_CONTEXT) == expand::BOOL_SETTINGS;
    (*expression).ic = ignore_case;
    if fuzzy {
        EXPAND_FUZZY_BUF.with_borrow_mut(|buf| {
            buf.clear();
            if !bool_only {
                let all = c"all".as_ptr().cast_mut().cast();
                let score = crate::options::host::fuzzy_string_match(all, pattern);
                if score != i32::MIN {
                    buf.push(FuzzyMatchEntry::new(
                        buf.len() as i32,
                        copy_text(all),
                        Some(b'a'),
                        score,
                    ));
                }
            }
            for index in 0..crate::options::OPTION_COUNT as i32 {
                let option = crate::options::retired::get_option(index);
                let text = load::<*mut u8>(option, crate::options::OPTION_NAME);
                if option_hidden(index) { continue; }
                if bool_only && load::<i32>(option, crate::options::OPTION_TYPE) != 0 { continue; }
                let score = crate::options::host::fuzzy_string_match(text, pattern);
                if score != i32::MIN {
                    buf.push(FuzzyMatchEntry::new(
                        buf.len() as i32,
                        copy_text(text),
                        bytes(text).first().copied(),
                        score,
                    ));
                }
            }
            export_fuzzy_matches(buf.as_mut_slice(), matches, count, false);
            buf.clear();
            if buf.capacity() > 4096 {
                buf.shrink_to(4096);
            }
        });
    } else {
        EXPAND_PLAIN_BUF.with_borrow_mut(|buf| {
            buf.clear();
            if !bool_only {
                let all = c"all".as_ptr().cast_mut().cast();
                if crate::regex::reovim_vim_regexec_string(expression, all, 0, false) {
                    buf.push(copy_text(all));
                }
            }
            for index in 0..crate::options::OPTION_COUNT as i32 {
                let option = crate::options::retired::get_option(index);
                let text = load::<*mut u8>(option, crate::options::OPTION_NAME);
                if option_hidden(index) { continue; }
                if bool_only && load::<i32>(option, crate::options::OPTION_TYPE) != 0 { continue; }
                let matched = crate::regex::reovim_vim_regexec_string(expression, text, 0, false);
                if matched {
                    buf.push(copy_text(text));
                } else {
                    let short = load::<*mut u8>(option, crate::options::OPTION_SHORTNAME);
                    if !short.is_null() && crate::regex::reovim_vim_regexec_string(expression, short, 0, false) {
                        buf.push(copy_text(text));
                    }
                }
            }
            export_matches_from_slice(buf.as_slice(), matches, count);
            buf.clear();
            if buf.capacity() > 4096 {
                buf.shrink_to(4096);
            }
        });
    }
    1
});
safe_export!(duplicate_generic_item, (text:*const u8, escaped:bool, is_menu_names:bool) -> *mut u8, {
    let owned = if escaped {
        escape_text(text, c" \t\\.".as_ptr().cast())
    } else {
        copy_text(text)
    };
    if is_menu_names {
        let slice = bytes(owned);
        if let Some(last_idx) = slice.len().checked_sub(1)
            && slice[last_idx] == 1
        {
            *owned.add(last_idx) = b'.';
        }
    }
    owned
});
safe_export!(reovim_ExpandGeneric, (pattern:*const u8,xp:*mut c_void,expression:*mut crate::regex::Match,matches:*mut *mut *mut u8,count:*mut i32,callback:crate::options::OptionGetter,escaped:bool) -> (), {

    let fuzzy = reovim_cmdline_fuzzy_complete(pattern);
    *matches = ptr::null_mut();
    *count = 0;
    let getter = callback;
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    let is_menu_names = current == expand::MENUNAMES;
    let sort = !fuzzy && ![expand::MENUNAMES, expand::STRING_SETTING, expand::MENUS, expand::SCRIPTNAMES, expand::ARGOPT].contains(&current);
    let function_sort = [expand::EXPRESSION, expand::FUNCTIONS, expand::USER_FUNC].contains(&current);
    let has_pattern = *load::<*mut u8>(xp,crate::options::EXPAND_PATTERN) != 0;
    let mut index = 0;
    if fuzzy {
        let mut items: Vec<FuzzyMatchEntry> = Vec::with_capacity(32);
        loop {
            let text = getter(xp,index);
            index += 1;
            if text.is_null() { break; }
            if *text == 0 { continue; }
            let mut score = 0;
            if has_pattern {
                score = crate::options::host::fuzzy_string_match(text,pattern);
                if score == i32::MIN { continue; }
            }
            let owned = duplicate_generic_item(text, escaped, is_menu_names);
            items.push(FuzzyMatchEntry::new(
                items.len() as i32,
                owned,
                bytes(owned).first().copied(),
                score,
            ));
        }
        if !items.is_empty() {
            export_fuzzy_matches(&mut items, matches, count, function_sort);
            crate::options::host::reset_highlight_expansion();
        }
    } else {
        let mut items: Vec<*mut u8> = Vec::with_capacity(32);
        loop {
            let text = getter(xp,index);
            index += 1;
            if text.is_null() { break; }
            if *text == 0 { continue; }
            if has_pattern && !crate::regex::reovim_vim_regexec_string(expression,text,0,false) {
                continue;
            }
            let owned = duplicate_generic_item(text, escaped, is_menu_names);
            items.push(owned);
        }
        if !items.is_empty() {
            if sort {
                items.sort_unstable_by(|left, right| {
                    compare_completion_bytes(bytes(*left), bytes(*right), function_sort)
                });
            }
            export_matches_from_slice(&items, matches, count);
            crate::options::host::reset_highlight_expansion();
        }
    }
});

pub use crate::value::abi_types::PopupItem;
#[derive(Clone, Copy)]
#[repr(C)]
pub struct CompletionRuntime {
    pub matches: *mut *mut PopupItem,
    pub size: *mut i32,
    pub selected: *mut i32,
    pub column: *mut i32,
    pub show_tail: *mut bool,
    pub may_expand: *mut bool,
}
safe_export!(reovim_cmdline_pum_create, (line:*mut c_void,xp:*mut c_void,matches:*mut *mut u8,count:i32,show_tail:bool,no_select:bool) -> (), {
    let state = crate::completion::retired::reovim_completion_runtime();
    let n = count.max(0) as usize;
    CMDLINE_PUM_ITEMS.with_borrow_mut(|items| {
        items.clear();
        items.reserve(n);
        for index in 0..n {
            let text = *matches.add(index);
            items.push(PopupItem{
                text:if show_tail { reovim_showmatches_gettail(text,false) } else { text },
                kind:ptr::null_mut(),extra:ptr::null_mut(),info:ptr::null_mut(),
                source:0,abbr_highlight:-1,kind_highlight:-1,
            });
        }
        *state.matches = if items.is_empty() { ptr::null_mut() } else { items.as_mut_ptr() };
    });
    *state.size = count;
    let pattern = load::<*mut u8>(xp,crate::options::EXPAND_PATTERN);
    let end = if show_tail { reovim_showmatches_gettail(pattern,no_select) } else { pattern };
    let position = end.offset_from(command_load::<*mut u8>(line,0)) as i32;
    *state.column = if crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) && (*crate::value::window::host::cmdline_win()).is_null() { position }
        else { reovim_cmd_screencol(position) };
});
safe_export!(reovim_cmdline_pum_display, (changed:bool) -> (), {
    let state = crate::completion::retired::reovim_completion_runtime();
    crate::upcalls_l6_grid::reovim_upcall_l6g_pum_display((*state.matches).cast(),*state.size,*state.selected,changed,*state.column);
});
safe_export!(reovim_cmdline_pum_active, () -> bool, {
    crate::options::host::popup_visible() && !(*crate::completion::retired::reovim_completion_runtime().matches).is_null()
});
safe_export!(reovim_cmdline_pum_remove, (defer:bool) -> (), {
    crate::options::host::popup_undisplay(!defer);
    let state = crate::completion::retired::reovim_completion_runtime();
    CMDLINE_PUM_ITEMS.with_borrow_mut(|items| {
        items.clear();
        if items.capacity() > 4096 {
            items.shrink_to(4096);
        }
    });
    *state.matches = ptr::null_mut();
    *state.size = 0;
});
safe_export!(reovim_get_next_or_prev_match, (mode:i32,xp:*mut c_void) -> *mut u8, {
    let count = load::<i32>(xp,crate::options::EXPAND_FILE_COUNT);
    if count <= 0 { return ptr::null_mut(); }
    let mut index = load::<i32>(xp,crate::options::EXPAND_SELECTED);
    let state = crate::completion::retired::reovim_completion_runtime();
    match mode {
        5 => { if index == -1 { index = count; } index -= 1; },
        4 => index += 1,
        11 | 12 => {
            let mut height = crate::options::host::popup_height();
            if height > 3 { height -= 2; }
            if mode == 11 {
                index = if index == 0 { -1 } else if index < 0 { count-1 } else { (index-height).max(0) };
            } else {
                index = if index == count-1 { -1 } else if index < 0 { 0 } else { (index+height).min(count-1) };
            }
        }
        _ => { let want = reovim_base::editor_globals::PUM_WANT.get(); debug_assert!(want.active); index = want.item; },
    }
    if index < 0 || index >= count {
        index = if !load::<*mut u8>(xp,crate::options::EXPAND_ORIGINAL).is_null() { -1 }
            else if index < 0 { count-1 } else { 0 };
    }
    if reovim_base::option_values::WILDMENU.get() {
        if !(*state.matches).is_null() {
            *state.selected = index;
            reovim_cmdline_pum_display(false);
        } else if crate::options::host::completion_use_popup(true) {
            reovim_cmdline_pum_create(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),xp,load(xp,crate::options::EXPAND_FILES),load(xp,crate::options::EXPAND_FILE_COUNT),*state.show_tail,false);
            *state.selected = index;
            crate::options::host::popup_clear();
            reovim_cmdline_pum_display(true);
        } else {
            reovim_redraw_wildmenu(xp,load(xp,crate::options::EXPAND_FILE_COUNT),load(xp,crate::options::EXPAND_FILES),index,*state.show_tail);
        }
    }
    *field::<i32>(xp,crate::options::EXPAND_SELECTED) = index;
    let text = if index == -1 { load(xp,crate::options::EXPAND_ORIGINAL) }
        else { *load::<*mut *mut u8>(xp,crate::options::EXPAND_FILES).add(index as usize) };
    copy_text(text)
});
safe_export!(reovim_ExpandOne_start, (mode:i32,xp:*mut c_void,pattern:*mut u8,options:i32) -> *mut u8, {
    let status = reovim_ExpandFromContext(xp,pattern,field(xp,crate::options::EXPAND_FILES),field(xp,crate::options::EXPAND_FILE_COUNT),options);
    if status == 0 { return ptr::null_mut(); }
    let count = load::<i32>(xp,crate::options::EXPAND_FILE_COUNT);
    if count == 0 {
        if options & 0x40 == 0 { crate::message::semsg_fmt(c"E480: No match: %s".as_ptr().cast(), &[crate::message::FormatArg::Str(pattern)]); }
    } else {
        reovim_ExpandEscape(xp,pattern,count,load(xp,crate::options::EXPAND_FILES),options);
        if !matches!(mode,6..=8) {
            let mut non_suffix = if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) != 0 { load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) } else { 1 };
            let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
            if (current == expand::FILES || current == expand::DIRECTORIES) && load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) > 1 {
                non_suffix = 0;
                for index in 0..2 {
                    if crate::paths::retired::entry_match_suffix(*load::<*mut *mut u8>(xp,crate::options::EXPAND_FILES).add(index)) { non_suffix += 1; }
                }
            }
            if non_suffix != 1 {
                if options & 0x40 == 0 { crate::options::retired::error_message(crate::options::host::completion_too_many()); }
                else if options & 8 == 0 { crate::options::host::completion_beep_flush(); }
            }
            if !(non_suffix != 1 && mode == 2) { return copy_text(*load::<*mut *mut u8>(xp,crate::options::EXPAND_FILES)); }
        }
    }
    ptr::null_mut()
});
safe_export!(reovim_ExpandOne, (xp:*mut c_void,pattern:*mut u8,original:*mut u8,options:i32,mode:i32) -> *mut u8, {
    if matches!(mode,4 | 5 | 11 | 12 | 13) { return reovim_get_next_or_prev_match(mode,xp); }
    let mut result = ptr::null_mut();
    let mut original_saved = false;
    if mode == 9 {
        let text = load::<*mut u8>(xp,crate::options::EXPAND_ORIGINAL);
        result = copy_text(if text.is_null() { c"".as_ptr().cast() } else { text });
    } else if mode == 10 {
        let index = load::<i32>(xp,crate::options::EXPAND_SELECTED);
        let text = if index == -1 {
            let original = load::<*mut u8>(xp,crate::options::EXPAND_ORIGINAL);
            if original.is_null() { c"".as_ptr().cast() } else { original.cast_const() }
        } else { (*load::<*mut *mut u8>(xp,crate::options::EXPAND_FILES).add(index as usize)).cast_const() };
        result = copy_text(text);
    }
    if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) != -1 && !matches!(mode,6 | 7) {
        reovim_ExpandCleanup(xp);
        if !(*crate::completion::retired::reovim_completion_runtime().matches).is_null() { reovim_cmdline_pum_remove(false); }
    }
    *field::<i32>(xp,crate::options::EXPAND_SELECTED) = if options & 0x4000 != 0 { -1 } else { 0 };
    if mode == 1 { return ptr::null_mut(); }
    if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) == -1 && !matches!(mode,10 | 9) {
        let slot = field::<*mut u8>(xp,crate::options::EXPAND_ORIGINAL);
        crate::allocation::xfree((*slot).cast());
        *slot = original;
        original_saved = true;
        result = reovim_ExpandOne_start(mode,xp,pattern,options);
    }
    if mode == 7 && load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) > 0 {
        result = reovim_find_longest_match(xp,options);
        *field::<i32>(xp,crate::options::EXPAND_SELECTED) = -1;
    }
    if mode == 6 && load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) > 0 && !reovim_base::editor_globals::got_int() {
        let count = load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) as usize;
        let files = core::slice::from_raw_parts(load::<*mut *mut u8>(xp,crate::options::EXPAND_FILES), count);
        let prefix = match load::<i32>(xp,crate::options::EXPAND_PREFIX) {
            1 => b"no".as_slice(),
            2 => b"inv".as_slice(),
            _ => b"".as_slice(),
        };
        let slices: Vec<&[u8]> = files.iter().map(|&p| bytes(p)).collect();
        let separator = if options & 4 != 0 { b'\n' } else { b' ' };
        let joined = join_matches_with_prefix(&slices, prefix, separator);
        result = crate::allocation::xmemdupz(joined.as_ptr().cast(), joined.len() - 1);
    }
    if matches!(mode,2 | 6) { reovim_ExpandCleanup(xp); }
    if !original_saved { crate::allocation::xfree(original.cast()); }
    result
});
/// What `pattern` expands to in a completion that nothing else takes part in: the allocated text
/// that `mode` asks for, or null.
pub(crate) fn expand_text(context: i32, pattern: &CStr, options: i32, mode: i32) -> *mut u8 {
    let mut xp = Expand {
        context,
        ..Expand::initial()
    };
    let pattern = pattern.as_ptr().cast_mut().cast();
    reovim_ExpandOne(
        ptr::from_mut(&mut xp).cast(),
        pattern,
        ptr::null_mut(),
        options,
        mode,
    )
}
/// Calls `receive` once with everything `pattern` matches in a completion of its own.
pub(crate) fn expand_matches(
    context: i32,
    pattern: &CStr,
    options: i32,
    receive: &mut crate::upcalls_features::ReceiveMatches<'_>,
) {
    let mut xp = Expand {
        context,
        ..Expand::initial()
    };
    let state: *mut c_void = ptr::from_mut(&mut xp).cast();
    let pattern = pattern.as_ptr().cast_mut().cast();
    reovim_ExpandOne(state, pattern, ptr::null_mut(), options, 8);
    let count = usize::try_from(xp.file_count).unwrap_or(0);
    let files: &[*mut u8] = if count == 0 || xp.files.is_null() {
        &[]
    } else {
        // SAFETY: a completion that found `count` matches keeps that many of them in `files`.
        unsafe { core::slice::from_raw_parts(xp.files, count) }
    };
    // SAFETY: every match is an allocated string that lives until the cleanup below.
    receive(
        &mut files
            .iter()
            .map(|&file| unsafe { CStr::from_ptr(file.cast()) }),
    );
    reovim_ExpandCleanup(ptr::from_mut(&mut xp).cast());
}
safe_export!(reovim_set_cmd_context, (xp:*mut c_void,text:*mut u8,length:i32,column:i32,use_line:i32) -> (), {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    // Only text after the column has to be cut off: an empty `text` is a string constant.
    let cut = (column < length).then(|| text.add(column as usize).replace(0));
    if use_line != 0 && command_load::<i32>(line,5) == 61 {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_set_context_for_expr(xp,text.cast(),crate::value::window::COMMAND_SIZE);
    } else if use_line != 0 && command_load::<i32>(line,13) != 0 {
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = command_load(line,11);
        *field::<*mut u8>(xp,crate::options::EXPAND_PATTERN) = command_load(line,0);
        *field::<*mut u8>(xp,crate::options::EXPAND_ARGUMENT) = command_load(line,12);
        if load::<i32>(xp,crate::options::EXPAND_CONTEXT) == expand::SHELLCMDLINE {
            let mut current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
            set_context_for_wildcard_arg(&mut *xp.cast(),CStr::from_ptr(load(xp,crate::options::EXPAND_PATTERN)),false,&mut current);
        }
    } else {
        let line = CStr::from_ptr(text.cast_const().cast());
        let mut start = Some(0);
        while let Some(offset) = start {
            start = set_one_cmd_context(&mut *xp.cast(), cstr_tail(line, offset)).map(|next| offset + next);
        }
    }
    *field::<*mut u8>(xp,crate::options::EXPAND_LINE) = text;
    *field::<i32>(xp,crate::options::EXPAND_COLUMN) = column;
    if let Some(old) = cut { *text.add(column as usize) = old; }
});
safe_export!(reovim_set_expand_context, (xp:*mut c_void) -> (), {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let character = command_load::<i32>(line,5);
    let state = crate::completion::retired::reovim_completion_runtime();
    if matches!(character,47 | 63) && *state.may_expand {
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = expand::PATTERN_IN_BUF;
        *field::<i32>(xp,crate::options::EXPAND_SEARCH_DIRECTION) = if character == 47 { 1 } else { -1 };
        *field::<*mut u8>(xp,crate::options::EXPAND_PATTERN) = command_load(line,0);
        *field::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH) = command_load::<i32>(line,3) as usize;
        reovim_base::editor_globals::set_search_first_line(0);
        return;
    }
    if !matches!(character,58 | 62 | 61) && command_load::<i32>(line,13) == 0 {
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = expand::NOTHING;
        return;
    }
    reovim_set_cmd_context(xp,command_load(line,0),command_load(line,2),command_load(line,3),1);
});
safe_export!(reovim_expand_cmdline, (xp:*mut c_void,text:*const u8,column:i32,count:*mut i32,matches:*mut *mut *mut u8) -> i32, {
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    if current == crate::options::EXPAND_UNSUCCESSFUL { crate::options::host::completion_beep_flush(); return current; }
    if current == expand::NOTHING { return current; }
    let pattern = load::<*mut u8>(xp,crate::options::EXPAND_PATTERN);
    let length = text.add(column as usize).offset_from(pattern) as usize;
    *field::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH) = length;
    let expanded = if reovim_cmdline_fuzzy_completion_supported(xp) { copy_text(pattern) }
        else { reovim_addstar(pattern,length,current) };
    let options = 0x10 | 0x40 | if reovim_base::option_values::WILDIGNORECASE.get() { 0x100 } else { 0 };
    if reovim_ExpandFromContext(xp,expanded,matches,count,options) == 0 { *count = 0; *matches = ptr::null_mut(); }
    crate::allocation::xfree(expanded.cast());
    -1
});

safe_export!(reovim_cmdline_del, (line:*mut c_void,from:i32) -> (), {
    let text = command_load::<*mut u8>(line,0);
    let position = command_load::<i32>(line,3);
    let length = command_load::<i32>(line,2);
    ptr::copy(text.add(position as usize),text.add(from as usize),(length-position+1) as usize);
    *command_field::<i32>(line,2) -= position-from;
    *command_field::<i32>(line,3) = from;
});
safe_export!(reovim_wildmenu_translate_key, (line:*mut c_void,key:i32,xp:*mut c_void,listed:bool) -> i32, {
    let mut key=key;
    if reovim_cmdline_pum_active() || listed || reovim_base::editor_globals::wild_menu_showing() != 0 {
        if key == crate::value::window::KEY_LEFT { key = 16; } else if key == crate::value::window::KEY_RIGHT { key = 14; }
    }
    let position = command_load::<i32>(line,3);
    let text = command_load::<*mut u8>(line,0);
    if load::<i32>(xp,crate::options::EXPAND_CONTEXT) == expand::MENUNAMES && position > 1
        && *text.add(position as usize-1) == b'.' && *text.add(position as usize-2) != b'\\'
        && (matches!(key,10 | 13) || key == crate::options::MENU_KEY_ENTER) { key = crate::value::window::KEY_DOWN; }
    key
});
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

safe_export!(reovim_wildmenu_process_key_menunames, (line:*mut c_void,key:i32,xp:*mut c_void) -> i32, {
    let mut key=key;
    let position = command_load::<i32>(line,3);
    let text = command_load::<*mut u8>(line,0);
    if key == crate::value::window::KEY_DOWN && position > 0 && *text.add(position as usize-1) == b'.' {
        key = reovim_base::option_values::WILDCHAR.get() as i32;
        reovim_base::editor_globals::set_key_typed(true);
    } else if key == crate::value::window::KEY_UP {
        let pattern_offset = load::<*mut u8>(xp,crate::options::EXPAND_PATTERN).offset_from(text);
        let prefix = if pattern_offset > 0 {
            core::slice::from_raw_parts(text, pattern_offset as usize)
        } else {
            &[]
        };
        if let Some(start) = find_menunames_up_delete_offset(prefix) {
            reovim_cmdline_del(line, start as i32);
        }
        key = reovim_base::option_values::WILDCHAR.get() as i32;
        reovim_base::editor_globals::set_key_typed(true);
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = expand::NOTHING;
    }
    key
});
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

safe_export!(reovim_wildmenu_process_key_filenames, (line:*mut c_void,key:i32,xp:*mut c_void) -> i32, {
    let mut key=key;
    let text = command_load::<*mut u8>(line,0);
    let position = command_load::<i32>(line,3);
    let pattern = load::<*mut u8>(xp,crate::options::EXPAND_PATTERN);
    if key == crate::value::window::KEY_DOWN && position > 0 && *text.add(position as usize-1) == b'/'
        && (position < 3 || *text.add(position as usize-2) != b'.' || *text.add(position as usize-3) != b'.') {
        key = reovim_base::option_values::WILDCHAR.get() as i32;
        reovim_base::editor_globals::set_key_typed(true);
    } else if bytes(pattern).starts_with(b"../") && key == crate::value::window::KEY_DOWN {
        let start = pattern.offset_from(text).max(0) as usize;
        let line_len = command_load::<i32>(line, 2).max(0) as usize;
        let slice = core::slice::from_raw_parts(text, line_len + 1);
        if let Some(del_offset) = find_wildmenu_parent_down_del_offset(slice, start, position.max(0) as usize) {
            reovim_cmdline_del(line, del_offset as i32);
            key = reovim_base::option_values::WILDCHAR.get() as i32;
            reovim_base::editor_globals::set_key_typed(true);
        }
    } else if key == crate::value::window::KEY_UP {
        let start = pattern.offset_from(text).max(0) as usize;
        let line_len = command_load::<i32>(line, 2).max(0) as usize;
        let slice = core::slice::from_raw_parts(text, line_len + 1);
        match wildmenu_up_action(slice, start, position.max(0) as usize) {
            WildmenuUpAction::PutParent(offset) => {
                reovim_cmdline_del(line, offset as i32);
                reovim_put_on_cmdline(c"../".as_ptr().cast(), 3, false);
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
});
safe_export!(reovim_wildmenu_process_key, (line:*mut c_void,key:i32,xp:*mut c_void) -> i32, {
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    if current == expand::MENUNAMES { return reovim_wildmenu_process_key_menunames(line,key,xp); }
    if [expand::FILES, expand::DIRECTORIES, expand::SHELLCMD].contains(&current) { return reovim_wildmenu_process_key_filenames(line,key,xp); }
    key
});
safe_export!(reovim_wildmenu_cleanup, (line:*mut c_void) -> (), {
    if !reovim_base::option_values::WILDMENU.get() || reovim_base::editor_globals::wild_menu_showing() == 0 { return; }
    let typed = reovim_base::editor_globals::key_typed();
    let disabled = reovim_base::editor_globals::redrawing_disabled();
    if command_load::<i32>(line,13) != 0 { reovim_base::editor_globals::set_redrawing_disabled(0); }
    crate::options::host::no_search_highlight(true);
    if reovim_base::editor_globals::wild_menu_showing() == 2 {
        reovim_base::editor_globals::adjust_cmdline_row(-1);
        reovim_redrawcmd();
        reovim_base::editor_globals::set_wild_menu_showing(0);
    } else if reovim_base::editor_globals::save_p_ls() != -1 {
        reovim_base::option_values::LASTSTATUS.set(reovim_base::editor_globals::save_p_ls() as i64);
        reovim_base::option_values::WINMINHEIGHT.set(reovim_base::editor_globals::save_p_wmh() as i64);
        crate::value::window::reovim_last_status(false);
        crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
        reovim_redrawcmd();
        reovim_base::editor_globals::set_save_p_ls(-1);
        reovim_base::editor_globals::set_wild_menu_showing(0);
    } else {
        crate::upcalls_l6_screen::reovim_upcall_l6s_win_redraw_last_status();
        reovim_base::editor_globals::set_wild_menu_showing(0);
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_statuslines();
    }
    reovim_base::editor_globals::set_key_typed(typed);
    if command_load::<i32>(line,13) != 0 { reovim_base::editor_globals::set_redrawing_disabled(disabled); }
});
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

safe_export!(reovim_addstar, (filename:*mut u8,length:usize,current:i32) -> *mut u8, {
    let source = if length == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(filename, length)
    };
    let built = if ![expand::FILES, expand::FILES_IN_PATH, expand::SHELLCMD, expand::DIRECTORIES, expand::DIRS_IN_CDPATH].contains(&current) {
        let literals = core::slice::from_raw_parts(
            crate::options::host::star_literal_contexts(),
            crate::options::STAR_LITERAL_COUNT,
        );
        if literals.contains(&current)
            || ((current == expand::TAGS || current == expand::TAGS_LISTFILES) && source.first() == Some(&b'/'))
        {
            let mut copy = Vec::with_capacity(length + 1);
            copy.extend_from_slice(source);
            copy.push(0);
            copy
        } else {
            build_regex_star_pattern(
                source,
                current == expand::BUFFERS,
                current == expand::USER_DEFINED || current == expand::USER_LIST,
            )
        }
    } else {
        let mut tmp = Vec::with_capacity(length + 1);
        tmp.extend_from_slice(source);
        tmp.push(0);
        let tail = crate::paths::retired::entry_path_tail(tmp.as_ptr());
        let tail_offset = tail.offset_from(tmp.as_ptr()) as usize;
        finalize_file_star_pattern(source, tail_offset)
    };
    crate::allocation::xmemdupz(built.as_ptr().cast(), built.len() - 1)
});
/// Returns `true` when `pattern` is a non-empty `~user` prefix with no path separator.
pub(crate) fn is_tilde_user_pattern(pattern: &[u8]) -> bool {
    pattern.starts_with(b"~") && pattern.len() > 1 && !pattern[1..].contains(&b'/')
}

// Completes a file name, shell command, environment variable or user name: the last word of
// `argument`. `shell` when a shell gets the argument (`:!`, `:terminal`, a filter), which
// SHELLCMDLINE in `completion` says too.
safe_export!(set_context_for_wildcard_arg, (xp:&mut Expand,argument:&CStr,shell:bool,completion:&mut i32) -> (), {
    let text = argument.to_bytes();
    let character = |at: usize| crate::utf8::reovim_utf_ptr2char(argument.as_ptr().cast::<u8>().add(at));
    let start = text.iter().take_while(|&&byte| matches!(byte, b' ' | b'\t')).count();
    let (mut pattern, mut at) = (start, start);
    let (mut quoted, mut word) = (false, None);
    while at < text.len() {
        match character(at) {
            92 if at + 1 < text.len() => at += 1,
            96 => {
                if !quoted { pattern = at; word = Some(at + 1); }
                quoted = !quoted;
            }
            124 | 10 | 34 | 32 | 9 => {
                let mut length = 0;
                while at < text.len() {
                    let value = character(at);
                    if value == 96 || crate::upcalls_l4_eval::reovim_upcall_l4e_x_isfilec_or_wc(value) { break; }
                    length = cluster_length(&text[at..]);
                    at += length;
                }
                if quoted { word = Some(at); } else { pattern = at; }
                at -= length;
            }
            _ => {}
        }
        at += cluster_length(&text[at..]);
    }
    if quoted && let Some(word) = word { pattern = word; }
    let mut context = expand::FILES;
    if shell || *completion == expand::SHELLCMDLINE {
        xp.shell = true;
        if pattern == start { context = expand::SHELLCMD; }
    }
    if let [b'$', name @ ..] = &text[pattern..] {
        let chartab = core::slice::from_raw_parts(
            crate::value::mbyte::retired::reovim_width_options().chartab,
            256,
        );
        if name.iter().all(|&b| chartab[b as usize] & 0x20 != 0) {
            context = expand::ENV_VARS;
            pattern += 1;
            if *completion != expand::USER_DEFINED && *completion != expand::USER_LIST { *completion = expand::ENV_VARS; }
        }
    }
    if is_tilde_user_pattern(&text[pattern..])
        && crate::environment::users::entry_match_user(argument.as_ptr().cast::<u8>().add(pattern + 1)) >= 1
    {
        context = expand::USER;
        pattern += 1;
    }
    xp.complete(context, argument, pattern);
});

pub type UserExpand = unsafe extern "C-unwind" fn(*const c_void, i32, *mut c_void) -> *mut c_void;
safe_export!(reovim_call_user_expand_func, (callback:UserExpand,xp:*mut c_void) -> *mut c_void, {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let saved_context = *crate::options::host::current_context();
    let name = load::<*const u8>(xp,crate::options::EXPAND_ARGUMENT);
    if name.is_null() || *name == 0 || load::<*mut u8>(xp,crate::options::EXPAND_LINE).is_null() { return ptr::null_mut(); }
    let mut keep = 0;
    let text = command_load::<*mut u8>(line,0);
    if !text.is_null() {
        let end = text.add(command_load::<i32>(line,2) as usize);
        keep = *end;
        *end = 0;
    }
    let length = load::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH);
    let mut pattern_buf = Vec::with_capacity(length + 1);
    pattern_buf.extend_from_slice(core::slice::from_raw_parts(load::<*const u8>(xp,crate::options::EXPAND_PATTERN), length));
    pattern_buf.push(0);
    let mut arguments = [
        crate::value::Value{kind:2,lock:0,data:crate::value::Payload{string:pattern_buf.as_mut_ptr()}},
        crate::value::Value{kind:2,lock:0,data:crate::value::Payload{string:load(xp,crate::options::EXPAND_LINE)}},
        crate::value::Value{kind:1,lock:0,data:crate::value::Payload{number:load::<i32>(xp,crate::options::EXPAND_COLUMN) as i64}},
        crate::value::Value{kind:0,lock:0,data:crate::value::Payload{number:0}},
    ];
    *crate::options::host::current_context().cast_mut() = load(xp,crate::options::EXPAND_SCRIPT_CONTEXT);
    let result = callback(name.cast(), 3, arguments.as_mut_ptr().cast());
    *crate::options::host::current_context().cast_mut() = saved_context;
    let text = command_load::<*mut u8>(line,0);
    if !text.is_null() { *text.add(command_load::<i32>(line,2) as usize) = keep; }
    result
});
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

safe_export!(reovim_ExpandUserDefined, (pattern:*const u8,xp:*mut c_void,expression:*mut crate::regex::Match,matches:*mut *mut *mut u8,count:*mut i32) -> i32, {
    let fuzzy = reovim_cmdline_fuzzy_complete(pattern);
    *matches = ptr::null_mut();
    *count = 0;
    let returned = reovim_call_user_expand_func(crate::upcalls_l4_eval::reovim_upcall_l4e_e_call_func_retstr,xp).cast::<u8>();
    if returned.is_null() { return 0; }
    let has_pattern = *load::<*mut u8>(xp,crate::options::EXPAND_PATTERN) != 0;
    let raw = bytes(returned);
    let mut scratch: Vec<u8> = Vec::new();
    if fuzzy {
        let mut items: Vec<FuzzyMatchEntry> = Vec::new();
        for entry in split_user_defined_lines(raw) {
            scratch.clear();
            scratch.extend_from_slice(entry);
            scratch.push(0);
            let score = if has_pattern {
                crate::options::host::fuzzy_string_match(scratch.as_mut_ptr(), pattern)
            } else {
                0
            };
            if !has_pattern || score != i32::MIN {
                let text = crate::allocation::xmemdupz(entry.as_ptr().cast(), entry.len());
                items.push(FuzzyMatchEntry::new(
                    items.len() as i32,
                    text,
                    entry.first().copied(),
                    score,
                ));
            }
        }
        crate::allocation::xfree(returned.cast());
        export_fuzzy_matches(&mut items, matches, count, false);
    } else {
        let mut items: Vec<*mut u8> = Vec::new();
        for entry in split_user_defined_lines(raw) {
            scratch.clear();
            scratch.extend_from_slice(entry);
            scratch.push(0);
            let matched = !has_pattern
                || crate::regex::reovim_vim_regexec_string(
                    expression,
                    scratch.as_mut_ptr(),
                    0,
                    false,
                );
            if matched {
                items.push(crate::allocation::xmemdupz(entry.as_ptr().cast(), entry.len()));
            }
        }
        crate::allocation::xfree(returned.cast());
        export_matches_from_slice(&items, matches, count);
    }
    1
});
safe_export!(reovim_process_user_list, (list:*mut crate::value::List,matches:*mut *mut *mut u8,count:*mut i32) -> (), {
    let mut items: Vec<*mut u8> = Vec::new();
    if let Some(list_ref) = ListRef::from_ptr(list) {
        for item in list_ref.iter() {
            if let Some(ptr) = item.as_str_ptr() {
                items.push(copy_text(ptr));
            }
        }
    }
    crate::value::reovim_tv_list_unref(list);
    *matches = ptr::null_mut();
    *count = 0;
    export_matches_from_slice(&items, matches, count);
});
safe_export!(reovim_ExpandUserList, (xp:*mut c_void,matches:*mut *mut *mut u8,count:*mut i32) -> i32, {
    *matches = ptr::null_mut();
    *count = 0;
    let list = reovim_call_user_expand_func(crate::upcalls_l4_eval::reovim_upcall_l4e_e_call_func_retlist,xp).cast::<crate::value::List>();
    if list.is_null() { return 0; }
    reovim_process_user_list(list,matches,count);
    1
});
safe_export!(reovim_ExpandUserLua, (xp:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8) -> i32, {
    let mut value = crate::value::Value{kind:0,lock:0,data:crate::value::Payload{number:0}};
    crate::options::host::call_user_lua(xp,&mut value);
    let Some(list_ptr) = TypvalRef::from_ref(&value).as_list_ptr() else {
        TypvalMut::from_mut(&mut value).clear();
        return 0;
    };
    reovim_process_user_list(list_ptr, matches, count);
    1
});
fn cached_name(names: crate::decoration::ApiObject, index: i32) -> *mut u8 {
    if names.kind != 5 || index < 0 {
        return ptr::null_mut();
    }
    // SAFETY: `names` is an owned `ApiObject` array (`kind == 5`) with `size` initialized items.
    unsafe {
        let items = if names.data.array.items.is_null() || names.data.array.size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(names.data.array.items, names.data.array.size)
        };
        items
            .get(index as usize)
            .filter(|value| value.kind == 4)
            .map_or(ptr::null_mut(), |value| value.data.string.data)
    }
}
safe_export!(extern "C-unwind" reovim_get_healthcheck_names, (_xp:*mut c_void,index:i32) -> *mut u8, {
    let generation = crate::options::host::prompt_generation();
    let needs_refresh = LUA_NAME_CACHE.with_borrow(|c| c.health_generation != generation || c.health_generation == 0);
    if needs_refresh {
        let mut error = crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};
        let text = crate::script::api_object::ApiString {
            data: c"return vim.health._complete()".as_ptr().cast_mut().cast(),
            size: c"return vim.health._complete()".to_bytes().len(),
        };
        let result = crate::upcalls::nlua_exec(
            text,
            ptr::null(),
            crate::script::api_object::ApiArray { size: 0, capacity: 0, items: ptr::null_mut() },
            0,
            ptr::null_mut(),
            (&raw mut error).cast(),
        );
        crate::options::host::clear_error(&mut error);
        let old = LUA_NAME_CACHE.with_borrow_mut(|c| {
            let prev = c.health_names;
            c.health_names = result;
            c.health_generation = generation;
            prev
        });
        crate::options::host::free_api_object(old);
    }
    let names = LUA_NAME_CACHE.with_borrow(|c| c.health_names);
    cached_name(names, index)
});
safe_export!(extern "C-unwind" reovim_get_lsp_arg, (xp:*mut c_void,index:i32) -> *mut u8, {
    let line = load::<*const u8>(xp,crate::options::EXPAND_LINE);
    let line_bytes = bytes(line);
    let generation = crate::options::host::prompt_generation();
    let needs_refresh = LUA_NAME_CACHE.with_borrow(|c| {
        c.lsp_generation != generation || c.lsp_line.is_empty() || c.lsp_line.as_slice() != line_bytes
    });
    if needs_refresh {
        let mut error = crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};
        let mut argument = crate::script::api_object::ApiObject {
            kind: 4,
            data: crate::script::api_object::ApiData {
                string: crate::script::api_object::ApiString {
                    data: line.cast_mut(),
                    size: if line.is_null() { 0 } else { bytes(line).len() },
                },
            },
        };
        let text = crate::script::api_object::ApiString {
            data: c"return require'vim._core.ex_cmd'.lsp_complete(...)".as_ptr().cast_mut().cast(),
            size: c"return require'vim._core.ex_cmd'.lsp_complete(...)".to_bytes().len(),
        };
        let result = crate::upcalls::nlua_exec(
            text,
            ptr::null(),
            crate::script::api_object::ApiArray { size: 1, capacity: 1, items: &raw mut argument },
            0,
            ptr::null_mut(),
            (&raw mut error).cast(),
        );
        crate::options::host::clear_error(&mut error);
        let old = LUA_NAME_CACHE.with_borrow_mut(|c| {
            c.lsp_line.clear();
            c.lsp_line.extend_from_slice(line_bytes);
            let prev = c.lsp_names;
            c.lsp_names = result;
            c.lsp_generation = generation;
            prev
        });
        crate::options::host::free_api_object(old);
    }
    let names = LUA_NAME_CACHE.with_borrow(|c| c.lsp_names);
    cached_name(names, index)
});

/// Offset of the command that `:filter /pattern/` runs.
fn set_context_in_filter_cmd(xp: &mut Expand, argument: &CStr) -> Option<usize> {
    let bytes = argument.to_bytes();
    let end = if bytes.is_empty() {
        None
    } else {
        skip_vimgrep_pattern(argument)
    };
    let Some(end) = end.filter(|&end| end < bytes.len()) else {
        xp.context = expand::NOTHING;
        return None;
    };
    Some(skip_ascii_blanks(bytes, end))
}
/// Offset of the command that follows `:match Group /pattern/`.
fn set_context_in_match_cmd(xp: &mut Expand, argument: &CStr) -> Option<usize> {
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
            xp.context = expand::NOTHING;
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

safe_export!(reovim_expand_files_and_dirs, (xp:*mut c_void,pattern:*mut u8,matches:*mut *mut *mut u8,count:*mut i32,flags:i32,options:i32) -> i32, {
    let mut pattern=pattern; let mut flags=flags;
    let backslash = load::<i32>(xp,crate::options::EXPAND_BACKSLASH);
    let owned = backslash != 0;
    if owned {
        pattern = copy_text(pattern);
        let len = bytes(pattern).len();
        unescape_wild_backslashes_in_place(core::slice::from_raw_parts_mut(pattern, len + 1), backslash);
    }
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    let result = if current == crate::options::COMPLETION_FIND_CONTEXT { crate::options::retired::expand_findfunc(pattern,matches,count) }
    else {
        if current == expand::FILES { flags |= 2; }
        else if current == expand::FILES_IN_PATH { flags |= 2 | 0x80; }
        else if current == expand::DIRS_IN_CDPATH { flags = (flags | 1 | 0x20000) & !2; }
        else { flags = (flags | 1) & !2; }
        if options & 0x100 != 0 { flags |= 0x100; }
        crate::paths::retired::entry_expand_wildcards_eval(&mut pattern,count,matches,flags)
    };
    if owned { crate::allocation::xfree(pattern.cast()); }
    result
});
safe_export!(reovim_globpath, (path:*mut u8,file:*mut u8,array:*mut crate::garray::GArray,options:i32,directories:bool) -> (), {
    let mut storage = [0usize; 64];
    let xp = storage.as_mut_ptr().cast::<c_void>();
    xp.cast::<Expand>().write(Expand::initial());
    *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = if directories { expand::DIRECTORIES } else { expand::FILES };
    let capacity = crate::options::PATH_CAPACITY;
    let file = bytes(file);
        for directory in reovim_base::text::option_parts(bytes(path)).at_most(capacity - 1) {
            let mut pattern = directory.into_owned();
            if pattern.last().is_some_and(|&byte| byte != b'/') { pattern.push(b'/'); }
            pattern.extend_from_slice(file);
            if pattern.len() < capacity {
                pattern.push(0);
            let mut matches = ptr::null_mut();
            let mut count = 0;
            reovim_ExpandFromContext(xp,pattern.as_mut_ptr(),&mut matches,&mut count,0x40 | options);
            if count > 0 {
                reovim_ExpandEscape(xp,pattern.as_mut_ptr(),count,matches,0x40 | options);
                crate::garray::reovim_ga_grow(array,count);
                ptr::copy_nonoverlapping(matches,(*array).data.cast::<*mut u8>().add((*array).len as usize),count as usize);
                (*array).len += count;
                crate::allocation::xfree(matches.cast());
            }
        }
    }
});

safe_export!(reovim_copy_substring_from_pos, (start:*mut crate::value::mbyte::Position,end:*mut crate::value::mbyte::Position,result:*mut *mut u8,match_end:*mut crate::value::mbyte::Position) -> i32, {

    if (*start).line > (*end).line || ((*start).line == (*end).line && (*start).col >= (*end).col) { return 0; }
    let exact = reovim_base::editor_globals::WOP_FLAGS.intersects(crate::options::COMPLETION_EXACT_TEXT);
    let single = (*start).line == (*end).line;
    let mut text = Vec::<u8>::new();
    let first = crate::options::host::completion_current_line((*start).line);
    let first_length = if single { ((*end).col-(*start).col) as usize }
        else { bytes(first).len()-(*start).col as usize };
    text.extend_from_slice(core::slice::from_raw_parts(first.add((*start).col as usize),first_length));
    if !single {
        text.extend_from_slice(if exact { b"\\n" } else { b"\n" });
        for line in (*start).line+1..(*end).line {
            let value = crate::options::host::completion_current_line(line);
            text.extend_from_slice(bytes(value));
            text.extend_from_slice(if exact { b"\\n" } else { b"\n" });
        }
    }
    let last = crate::options::host::completion_current_line((*end).line);
    let word_end = crate::options::host::completion_word_end(last.add((*end).col as usize));
    let last_length = word_end.offset_from(last) as usize;
    let offset = if single { (*end).col as usize } else { 0 };
    text.extend_from_slice(core::slice::from_raw_parts(last.add(offset),last_length-offset));
    let owned = crate::allocation::xmemdupz(text.as_ptr().cast(), text.len());
    *result = owned;
    (*match_end).line = (*end).line;
    (*match_end).col = last_length as i32;
    1
});
safe_export!(reovim_is_regex_match, (pattern:*mut u8,text:*mut u8) -> bool, {
    if bytes(pattern) == bytes(text) { return true; }
    reovim_base::editor_globals::add_emsg_off(1);
    reovim_base::editor_globals::add_msg_silent(1);
    let program = crate::regex::reovim_vim_regcomp(pattern,3);
    reovim_base::editor_globals::add_emsg_off(-(1));
    reovim_base::editor_globals::add_msg_silent(-(1));
    if program.is_null() { return false; }
    let mut expression = crate::regex::Match{prog:program,start:[ptr::null_mut();10],end:[ptr::null_mut();10],col:0,ic:reovim_base::option_values::IGNORECASE.get()};
    if reovim_base::option_values::IGNORECASE.get() && reovim_base::option_values::SMARTCASE.get() {
        expression.ic = !crate::search::patterns::reovim_pat_has_uppercase(pattern);
    }
    reovim_base::editor_globals::add_emsg_off(1);
    reovim_base::editor_globals::add_msg_silent(1);
    let matched = crate::regex::reovim_vim_regexec_string(&mut expression,text,0,true);
    reovim_base::editor_globals::add_emsg_off(-(1));
    reovim_base::editor_globals::add_msg_silent(-(1));
    crate::options::host::completion_free_regex(expression.prog);
    matched
});
safe_export!(reovim_concat_pattern_with_buffer_match, (pattern:*mut u8,length:i32,end:*mut crate::value::mbyte::Position,lowercase:bool) -> *mut u8, {

    let line = crate::options::host::completion_current_line((*end).line);
    let suffix = line.add((*end).col as usize);
    let word_end = crate::options::host::completion_word_end(suffix);
    let suffix_length = word_end.offset_from(suffix) as usize;
    let result = crate::options::retired::xmalloc(length as usize+suffix_length+1);
    ptr::copy(pattern,result,length as usize);
    if suffix_length != 0 {
        if lowercase {
            let mut temporary = Vec::with_capacity(suffix_length + 1);
            temporary.extend_from_slice(core::slice::from_raw_parts(suffix, suffix_length));
            temporary.push(0);
            let converted = crate::upcalls_l4_eval::reovim_upcall_l4e_t_strcase_save(temporary.as_ptr(),false);
            ptr::copy(converted,result.add(length as usize),suffix_length);
            crate::allocation::xfree(converted.cast());
        } else { ptr::copy(suffix,result.add(length as usize),suffix_length); }
    }
    *result.add(length as usize+suffix_length) = 0;
    result
});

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
safe_export!(reovim_ExpandOther, (pattern:*mut u8,xp:*mut c_void,expression:*mut crate::regex::Match,matches:*mut *mut *mut u8,count:*mut i32) -> i32, {

    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    if let Some(entry) = crate::completion::retired::generic_completion(current) {
        if entry.ignore_case { (*expression).ic = true; }
        reovim_ExpandGeneric(pattern,xp,expression,matches,count,entry.callback,entry.escaped);
        return 1;
    }
    0
});

safe_export!(reovim_ExpandFromContext, (xp:*mut c_void,pattern:*mut u8,matches:*mut *mut *mut u8,count:*mut i32,options:i32) -> i32, {
    let mut pattern=pattern;
    let flags = reovim_map_wildopts_to_ewflags(options);
    let fuzzy = reovim_cmdline_fuzzy_complete(pattern) && reovim_cmdline_fuzzy_completion_supported(xp);
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    if [expand::FILES,expand::DIRECTORIES,expand::FILES_IN_PATH,crate::options::COMPLETION_FIND_CONTEXT,expand::DIRS_IN_CDPATH].contains(&current) {
        return reovim_expand_files_and_dirs(xp,pattern,matches,count,flags,options);
    }
    *matches = ptr::null_mut(); *count = 0;
    if current == expand::HELP {
        let help = if *pattern == 0 { c"help".as_ptr().cast() } else { pattern.cast_const() };
        if crate::options::retired::find_help_tags(help,count,matches,false) == 1 {
            crate::options::retired::cleanup_help_tags(*count,*matches); return 1;
        }
        return 0;
    }
    if current == expand::SHELLCMD { reovim_expand_shellcmd(pattern,matches,count,flags); return 1; }
    if current == expand::OLD_SETTING { return crate::options::reovim_ExpandOldSetting(count,matches); }
    if current == expand::BUFFERS || current == *crate::options::host::completion_special_contexts() {
        return crate::value::window::reovim_ExpandBufnames(pattern,count,matches,options | if current == *crate::options::host::completion_special_contexts() { 0x2000 } else { 0 });
    }
    if current == expand::TAGS || current == expand::TAGS_LISTFILES { return crate::options::retired::expand_tags(current == expand::TAGS,pattern,count,matches); }
    let mut directories: [*mut u8;4] = [ptr::null_mut();4];
    let mut directory_flags = 0;
    if current == *crate::options::host::completion_special_contexts().add(1) { directories[0] = c"colors".as_ptr().cast_mut().cast(); directory_flags = 0x18; }
    else if current == *crate::options::host::completion_special_contexts().add(2) { directories[0] = c"compiler".as_ptr().cast_mut().cast(); }
    else if current == expand::OWNSYNTAX { directories[0] = c"syntax".as_ptr().cast_mut().cast(); }
    else if current == expand::FILETYPE {
        directories[0] = c"syntax".as_ptr().cast_mut().cast();
        directories[1] = c"indent".as_ptr().cast_mut().cast();
        directories[2] = c"ftplugin".as_ptr().cast_mut().cast();
    } else if current == expand::KEYMAP { directories[0] = c"keymap".as_ptr().cast_mut().cast(); }
    if !directories[0].is_null() { return crate::options::retired::ExpandRTDir(pattern,directory_flags,count,matches,directories.as_mut_ptr()); }
    if current == expand::USER_LIST { return reovim_ExpandUserList(xp,matches,count); }
    if current == *crate::options::host::completion_special_contexts().add(3) { return reovim_ExpandUserLua(xp,count,matches); }
    if current == *crate::options::host::completion_special_contexts().add(4) { return crate::options::retired::ExpandPackAddDir(pattern,count,matches); }
    if current == *crate::options::host::completion_special_contexts().add(5) { return crate::options::retired::expand_runtime_cmd(pattern,count,matches); }
    if current == expand::PATTERN_IN_BUF { return reovim_expand_pattern_in_buf(pattern,load(xp,crate::options::EXPAND_SEARCH_DIRECTION),matches,count); }
    let mut owned_buf: Vec<u8> = Vec::new();
    let pattern_bytes = bytes(pattern);
    if current == expand::USER_FUNC && pattern_bytes.starts_with(b"^s:") {
        let prefix = b"^<SNR>\\d\\+_";
        let suffix = &pattern_bytes[3..];
        owned_buf.reserve(prefix.len() + suffix.len() + 1);
        owned_buf.extend_from_slice(prefix);
        owned_buf.extend_from_slice(suffix);
        owned_buf.push(0);
        pattern = owned_buf.as_mut_ptr();
    }
    if current == *crate::options::host::completion_special_contexts().add(6) { return crate::options::host::completion_lua_matches(count,matches); }
    let mut expression = crate::regex::Match{prog:ptr::null_mut(),start:[ptr::null_mut();10],end:[ptr::null_mut();10],col:0,ic:false};
    if !fuzzy {
        expression.prog = crate::regex::reovim_vim_regcomp(pattern,i32::from(crate::options::reovim_magic_isset()));
        if expression.prog.is_null() { return 0; }
        expression.ic = crate::search::patterns::reovim_ignorecase_opt(pattern,i32::from(reovim_base::option_values::IGNORECASE.get()),i32::from(reovim_base::option_values::SMARTCASE.get())) != 0;
    }
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    let result = if current == expand::SETTINGS || current == expand::BOOL_SETTINGS {
        reovim_ExpandSettings(xp,&mut expression,pattern,count,matches,fuzzy)
    } else if current == expand::STRING_SETTING { crate::options::reovim_ExpandStringSetting(xp,(&mut expression as *mut crate::regex::Match).cast(),count,matches) }
    else if current == expand::SETTING_SUBTRACT { crate::options::reovim_ExpandSettingSubtract(xp,(&mut expression as *mut crate::regex::Match).cast(),count,matches) }
    else if current == *crate::options::host::completion_special_contexts().add(7) { crate::options::host::completion_mappings(pattern,&mut expression,count,matches) }
    else if current == expand::ARGOPT { crate::upcalls_l4_eval::reovim_upcall_l4e_expand_argopt(pattern,xp,(&raw mut expression).cast(),matches,count) }
    else if current == expand::USER_DEFINED { reovim_ExpandUserDefined(pattern,xp,&mut expression,matches,count) }
    else { reovim_ExpandOther(pattern,xp,&mut expression,matches,count) };
    if !fuzzy { crate::options::host::completion_free_regex(expression.prog); }
    result
});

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

safe_export!(reovim_expand_pattern_in_buf, (pattern:*mut u8,direction:i32,matches:*mut *mut *mut u8,count:*mut i32) -> i32, {
    let exact = reovim_base::editor_globals::WOP_FLAGS.intersects(crate::options::COMPLETION_EXACT_TEXT);
    let has_range = reovim_base::editor_globals::search_first_line() != 0;
    *matches = ptr::null_mut(); *count = 0;
    if pattern.is_null() || *pattern == 0 { return 0; }
    let length = bytes(pattern).len();
    let zero = crate::value::mbyte::Position{line:0,col:0,extra:0};
    let mut position = if has_range { crate::value::mbyte::Position{line:reovim_base::editor_globals::search_first_line(),..zero} }
        else { crate::completion::retired::completion_search_origin() };
    let mut previous = zero;
    let mut end = zero;
    let mut word_end = zero;
    let flags = 0x10 | 0x80 | 0x800 | 0x08 | if has_range { 0x100 } else { 0 };
    let mut items: Vec<*mut u8> = Vec::new();
    let mut seen: std::collections::HashSet<Vec<u8>> = std::collections::HashSet::new();
    let mut looped = false;
    let mut started = false;
    loop {
        reovim_base::editor_globals::add_emsg_off(1);
        reovim_base::editor_globals::add_msg_silent(1);
        let found = crate::search::patterns::reovim_searchit(ptr::null_mut(),curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr),&mut position,&mut end,direction,pattern,length,1,flags,2,ptr::null_mut());
        reovim_base::editor_globals::add_msg_silent(-(1));
        reovim_base::editor_globals::add_emsg_off(-(1));
        if found == 0 { break; }
        if has_range && (position.line < reovim_base::editor_globals::search_first_line() || position.line > reovim_base::editor_globals::search_last_line()) { break; }
        if started && ((direction == 1 && (position.line,position.col) <= (previous.line,previous.col))
            || (direction == -1 && (previous.line,previous.col) <= (position.line,position.col))) {
            if looped { break; }
            looped = true;
        }
        started = true;
        previous = position;
        if crate::options::host::completion_character_available() || reovim_base::editor_globals::got_int() {
            if reovim_base::editor_globals::got_int() { crate::options::host::completion_peek_character(); reovim_base::editor_globals::set_got_int(false); }
            for entry in items { crate::allocation::xfree(entry.cast()); }
            return 0;
        }
        if end.line > curbuf_live().map_or(0, LiveBuffer::line_count) {
            position = crate::value::mbyte::Position{line:1,col:0,extra:0};
            continue;
        }
        let mut full = ptr::null_mut();
        if reovim_copy_substring_from_pos(&mut position,&mut end,&mut full,&mut word_end) == 0 { break; }
        let mut value = full;
        if !exact {
            value = reovim_concat_pattern_with_buffer_match(pattern,length as i32,&mut end,false);
            if !reovim_is_regex_match(value,full) {
                crate::allocation::xfree(value.cast());
                value = reovim_concat_pattern_with_buffer_match(pattern,length as i32,&mut end,true);
                if !reovim_is_regex_match(value,full) {
                    crate::allocation::xfree(value.cast());
                    crate::allocation::xfree(full.cast());
                    continue;
                }
            }
            crate::allocation::xfree(full.cast());
        }
        if seen.insert(bytes(value).to_vec()) {
            items.push(value);
            if items.len() > 300 { break; }
        } else {
            crate::allocation::xfree(value.cast());
        }
        if has_range { position = word_end; }
    }
    export_matches_from_slice(&items, matches, count);
    1
});

safe_export!(reovim_expand_shellcmd, (file_pattern:*mut u8,matches:*mut *mut *mut u8,count:*mut i32,flags:i32) -> (), {
    let mut flags = flags | 2 | 0x40 | 0x2000;
    let pattern_bytes = unescape_shellcmd_spaces(bytes(file_pattern));
    let mut owned_path = false;
    let path_ptr = if pattern_bytes.starts_with(b"./") || pattern_bytes.starts_with(b"../") {
        c".".as_ptr().cast::<u8>()
    } else {
        let p = if matches!(pattern_bytes.first(), Some(b'/' | b'~')) {
            ptr::null_mut()
        } else {
            crate::options::retired::vim_getenv(c"PATH".as_ptr().cast())
        };
        if p.is_null() { c"".as_ptr().cast() } else { owned_path = true; p.cast_const() }
    };
    let path_bytes = bytes(path_ptr);
    let mut items: Vec<*mut u8> = Vec::new();
    let mut seen: std::collections::HashSet<Vec<u8>> = std::collections::HashSet::new();
    let mut current_directory = false;
    let mut rest = path_bytes;
    loop {
        let dir = if rest.is_empty() {
            if current_directory { break; }
            current_directory = true;
            flags |= 1;
            &[][..]
        } else {
            let split = rest.iter().position(|&b| b == b':').unwrap_or(rest.len());
            let dir = &rest[..split];
            rest = if split < rest.len() { &rest[split + 1..] } else { &[] };
            if dir.is_empty() || dir == b"." {
                current_directory = true;
                flags |= 1;
            } else {
                flags &= !1;
            }
            dir
        };
        if let Some((mut buf, prefix_len)) = build_shellcmd_dir_pattern(dir, &pattern_bytes, crate::options::PATH_CAPACITY) {
            let mut pat_ptr = buf.as_mut_ptr();
            if crate::paths::retired::entry_expand_wildcards(1, &mut pat_ptr, count, matches, flags) == 1 {
                for index in 0..*count as usize {
                    let name = *(*matches).add(index);
                    let name_len = bytes(name).len();
                    if name_len > prefix_len && seen.insert(bytes(name)[prefix_len..].to_vec()) {
                        if prefix_len > 0 {
                            ptr::copy(name.add(prefix_len), name, name_len - prefix_len + 1);
                        }
                        items.push(name);
                    } else {
                        crate::allocation::xfree(name.cast());
                    }
                }
                crate::allocation::xfree((*matches).cast());
            }
        }
    }
    *matches = ptr::null_mut();
    *count = 0;
    export_matches_from_slice(&items, matches, count);
    if owned_path { crate::allocation::xfree(path_ptr.cast_mut().cast()); }
});

safe_export!(reovim_get_list_range, (text:*mut *mut u8,first:*mut i32,last:*mut i32) -> i32, {
    let mut got_first = false;
    *text = skipwhite(*text);
    if **text == b'-' || (**text).is_ascii_digit() {
        let mut length = 0;
        let mut number = 0i64;
        crate::text::reovim_text_str2nr(*text,ptr::null_mut(),&mut length,0,&mut number,ptr::null_mut(),0,false,ptr::null_mut());
        *text = (*text).add(length as usize);
        if number > i32::MAX as i64 { return 0; }
        *first = number as i32; got_first = true;
    }
    *text = skipwhite(*text);
    if **text == b',' {
        *text = skipwhite((*text).add(1));
        let mut length = 0;
        let mut number = 0i64;
        crate::text::reovim_text_str2nr(*text,ptr::null_mut(),&mut length,0,&mut number,ptr::null_mut(),0,false,ptr::null_mut());
        if length > 0 {
            *text = skipwhite((*text).add(length as usize));
            if number > i32::MAX as i64 { return 0; }
            *last = number as i32;
        } else if !got_first { return 0; }
    } else if got_first { *last = *first; }
    1
});
safe_export!(reovim_putcmdline, (character:i8,shift:bool) -> (), {
    if reovim_base::editor_globals::cmd_silent() { return; }
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    if !crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) {
        reovim_base::editor_globals::set_msg_no_more(true);
        crate::options::host::message_character(character as i32);
        if shift { reovim_draw_cmdline(command_load(line,3),command_load::<i32>(line,2)-command_load::<i32>(line,3)); }
        reovim_base::editor_globals::set_msg_no_more(false);
    } else if command_load::<i32>(line,22) != 2 { crate::completion::ex_getln_retired::c_reovim_cmdline_special_ui(character as i32,shift,command_load(line,18)); }
    reovim_cursorcmd();
    *command_field::<i8>(line,20) = character;
    *command_field::<bool>(line,21) = shift;
    crate::options::host::cursor_shape();
});
safe_export!(reovim_unputcmdline, () -> (), {
    if reovim_base::editor_globals::cmd_silent() { return; }
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    reovim_base::editor_globals::set_msg_no_more(true);
    let position = command_load::<i32>(line,3);
    if command_load::<i32>(line,2) == position && !crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) { crate::options::host::message_character(b' ' as i32); }
    else { reovim_draw_cmdline(position,crate::options::host::cluster_length(command_load::<*mut u8>(line,0).add(position as usize))); }
    reovim_base::editor_globals::set_msg_no_more(false);
    reovim_cursorcmd();
    *command_field::<i8>(line,20) = 0;
    crate::options::host::cursor_shape();
});
safe_export!(reovim_put_on_cmdline, (text:*const u8,length:i32,redraw:bool) -> (), {
    let mut length=length;
    if length < 0 { length = bytes(text).len() as i32; }
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    reovim_realloc_cmdbuff(command_load::<i32>(line,2)+length+1);
    let buffer = command_load::<*mut u8>(line,0);
    let position = command_load::<i32>(line,3);
    let old_length = command_load::<i32>(line,2);
    if !command_load::<bool>(line,9) {
        ptr::copy(buffer.add(position as usize),buffer.add((position+length) as usize),(old_length-position) as usize);
        *command_field::<i32>(line,2) += length;
    } else {
        let mut characters = 0;
        let mut index = 0;
        while index < length { characters += 1; index += crate::options::host::cluster_length(text.add(index as usize)); }
        index = position;
        while index < old_length && characters > 0 { characters -= 1; index += crate::options::host::cluster_length(buffer.add(index as usize)); }
        if index < old_length {
            ptr::copy(buffer.add(index as usize),buffer.add((position+length) as usize),(old_length-index) as usize);
            *command_field::<i32>(line,2) += position+length-index;
        } else { *command_field::<i32>(line,2) = position+length; }
    }
    ptr::copy(text,buffer.add(position as usize),length as usize);
    *buffer.add(command_load::<i32>(line,2) as usize) = 0;
    if position > 0 && *buffer.add(position as usize) >= 0x80 {
        let offset = crate::value::mbyte::reovim_utf_head_off(buffer,buffer.add(position as usize));
        if offset != 0 {
            *command_field::<i32>(line,3) -= offset;
            length += offset;
            *command_field::<i32>(line,4) = reovim_cmd_screencol(command_load(line,3));
        }
    }
    if redraw && !reovim_base::editor_globals::cmd_silent() {
        reovim_base::editor_globals::set_msg_no_more(true);
        let row = reovim_base::editor_globals::cmdline_row();
        reovim_cursorcmd();
        reovim_draw_cmdline(command_load(line,3),command_load::<i32>(line,2)-command_load::<i32>(line,3));
        if reovim_base::editor_globals::cmdline_row() != row || command_load::<bool>(line,9) { crate::options::host::cmdline_clear_eos(); }
        reovim_base::editor_globals::set_msg_no_more(false);
    }
    let mut maximum = i32::MAX;
    if reovim_base::editor_globals::key_typed() { maximum = (*crate::value::window::host::columns()).wrapping_mul(*crate::value::window::host::rows()); if maximum < 0 { maximum = i32::MAX; } }
    let mut index = 0;
    while index < length {
        let position = command_load::<i32>(line,3);
        let text = command_load::<*mut u8>(line,0).add(position as usize);
        let cells = if reovim_base::editor_globals::cmdline_star() > 0 { 1 } else { crate::options::retired::ptr2cells(text) };
        reovim_correct_screencol(position,cells,command_field(line,4));
        if command_load::<i32>(line,4)+cells < maximum { *command_field::<i32>(line,4) += cells; }
        let extra = (crate::options::host::cluster_length(text)-1).min(length-index-1);
        *command_field::<i32>(line,3) += extra+1;
        index += extra+1;
    }
    if redraw { crate::options::host::cmdline_message_check(); }
});
safe_export!(reovim_redrawcmdprompt, () -> (), {
    if reovim_base::editor_globals::cmd_silent() { return; }
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    if crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) { *command_field::<i32>(line,22) = 2; return; }
    let first = command_load::<i32>(line,5);
    if first != 0 { crate::options::host::message_character(first); }
    let prompt = command_load::<*mut u8>(line,7);
    if !prompt.is_null() {
        crate::options::host::cmdline_prompt_text(prompt,command_load(line,8),false);
        *command_field::<i32>(line,6) = reovim_base::editor_globals::msg_col() + (reovim_base::editor_globals::msg_row()-reovim_base::editor_globals::cmdline_row())* *crate::value::window::host::columns();
        if command_load::<i32>(line,5) != 0 { *command_field::<i32>(line,6) -= 1; }
    } else { for _ in 0..command_load::<i32>(line,6) { crate::options::host::message_character(b' ' as i32); } }
});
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

safe_export!(reovim_ccheck_abbr, (character:i32) -> i32, {
    if reovim_base::option_values::PASTE.get() || reovim_base::editor_globals::no_abbr() { return 0; }
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let text = command_load::<*mut u8>(line,0);
    let length = command_load::<i32>(line,2).max(0) as usize;
    let slice = if length == 0 || text.is_null() {
        &[]
    } else {
        core::slice::from_raw_parts(text, length)
    };
    let start = abbr_check_start(slice);
    i32::from(crate::options::host::cmdline_check_abbreviation(character,text,command_load(line,3),start))
});
safe_export!(reovim_check_opt_wim, () -> i32, {
    let wildmode = reovim_base::option_values::WILDMODE.read();
    let text = wildmode.to_bytes();
    let values = core::slice::from_raw_parts(crate::options::host::cmdline_wildmode_values(), 5);
    let Some(flags) = parse_wildmode_flags(text, &[values[0], values[1], values[2], values[3], values[4]]) else {
        return 0;
    };
    ptr::copy_nonoverlapping(flags.as_ptr(), crate::options::host::cmdline_wildmode_flags(), 4);
    1
});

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
safe_export!(command_name, (command:&CStr,xp:&mut Expand) -> Option<CommandName>, {
    let [k_command, unknown, substitute] = *crate::options::host::completion_command_ids().cast::<[i32; 3]>();
    let name = command.to_bytes();
    let upper = name.first().is_some_and(u8::is_ascii_uppercase);
    let fuzzy = reovim_cmdline_fuzzy_complete(command.as_ptr().cast());
    let mut end;
    let mut index;
    if !fuzzy && !reovim_base::option_values::IGNORECASE.get() && name.first() == Some(&b'k') && name.get(1) != Some(&b'e') {
        index = k_command;
        end = 1;
    } else {
        end = scan_ex_cmd_token_len(name);
        if end == 0 { xp.context = expand::UNSUCCESSFUL; return None; }
        index = crate::options::retired::excmd_get_cmdidx(command.as_ptr().cast(), end);
        if upper || (fuzzy && index != crate::options::BANG_COMMAND && end < name.len()) {
            end += name[end..]
                .iter()
                .take_while(|b| b.is_ascii_alphanumeric() || **b == b'*')
                .count();
        }
    }
    if end == name.len() && name[end - 1].is_ascii_alphanumeric() { return None; }
    let mut user = None;
    if index == unknown {
        if let [b's', b'c' | b'g' | b'r' | b'i' | b'I', ..] = name {
            index = substitute;
            end = 1;
        } else if upper && let Some((found, uc)) = crate::completion::user_context::find_user_command(&name[..end]) {
            xp.lua_ref = uc.completion_reference;
            xp.argument = uc.completion_argument;
            xp.script_context = uc.context;
            xp.script_context.line += crate::completion::user_context::usercmd_retired::reovim_usercmd_native_registry_sourcing();
            if let Some(length) = found.name_length {
                index = if found.buffer_local { crate::completion::user_context::usercmd_retired::CMD_USER_BUF } else { crate::completion::user_context::usercmd_retired::CMD_USER };
                end = length;
                user = Some((found.flags, uc.completion));
            }
        }
    }
    if index == unknown { xp.context = expand::UNSUCCESSFUL; return None; }
    Some(CommandName { index, end, user })
});

safe_export!(reovim_showmatches_oneline, (xp:*mut c_void,matches:*mut *mut u8,count:i32,lines:i32,row:i32,width:i32,tail:bool) -> (), {
    let mut previous_width = 999;
    let mut index = row;
    while index < count {
        let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
        let name = *matches.add(index as usize);
        if current == expand::TAGS_LISTFILES {
            crate::options::host::completion_display_text(name,crate::options::COMPLETION_DIRECTORY_HIGHLIGHT,false);
            let rest = name.add(bytes(name).len()+1);
            crate::options::host::message_advance(width+1);
            crate::options::host::completion_display_plain(rest);
            crate::options::host::message_advance(width+3);
            crate::options::host::completion_display_long(rest.add(2),crate::options::COMPLETION_DIRECTORY_HIGHLIGHT);
            break;
        }
        for _ in 0..width-previous_width { crate::options::host::message_character(b' ' as i32); }
        let mut directory = false;
        let text = if [expand::FILES,expand::SHELLCMD,expand::BUFFERS].contains(&current) {
            if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) != -1 {
                let expanded = crate::environment::expand::expand_env_save_opt_c(name.cast_const().cast(),true);
                let path = if expanded.is_null() { name } else { expanded };
                let halved = crate::options::retired::backslash_halve_save(path);
                directory = crate::options::host::completion_is_directory(halved);
                crate::allocation::xfree(expanded.cast());
                if halved != path { crate::allocation::xfree(halved.cast()); }
            } else { directory = crate::options::host::completion_is_directory(name); }
            if tail { reovim_showmatches_gettail(name,false) }
                else { crate::options::host::completion_home_display(name,crate::options::host::name_buffer(),crate::options::PATH_CAPACITY); crate::options::host::name_buffer() }
        } else { if tail { reovim_showmatches_gettail(name,false) } else { name } };
        previous_width = crate::options::host::completion_display_text(text,if directory { crate::options::COMPLETION_DIRECTORY_HIGHLIGHT } else { 0 },false);
        index += lines;
    }
    if reovim_base::editor_globals::msg_col() > 0 { crate::options::host::cmdline_clear_eos(); crate::options::host::message_character(b'\n' as i32); }
});
safe_export!(reovim_showmatches, (xp:*mut c_void,display_menu:bool,display_list:bool,noselect:bool) -> i32, {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let mut count;
    let mut matches;
    let tail;
    if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) == -1 {
        reovim_set_expand_context(xp);
        if load::<i32>(xp,crate::options::EXPAND_CONTEXT) == *crate::options::host::completion_special_contexts().add(6) { crate::options::host::completion_lua_pattern(xp); }
        count = 0; matches = ptr::null_mut();
        let result = reovim_expand_cmdline(xp,command_load(line,0),command_load(line,3),&mut count,&mut matches);
        if result != -1 { return result; }
        tail = reovim_expand_showtail(xp);
    } else {
        count = load(xp,crate::options::EXPAND_FILE_COUNT); matches = load(xp,crate::options::EXPAND_FILES);
        tail = *crate::completion::retired::reovim_completion_runtime().show_tail;
    }
    if crate::options::host::completion_use_popup(display_menu && !display_list) {
        reovim_cmdline_pum_create(line,xp,matches,count,tail,noselect);
        *crate::completion::retired::reovim_completion_runtime().selected = if noselect { -1 } else { 0 };
        crate::options::host::popup_clear(); reovim_cmdline_pum_display(true);
        return -1;
    }
    if display_list {
        reovim_base::editor_globals::set_msg_didany(false);
        crate::value::window::eval_retired::msg_start();
        if !crate::value::window::eval_retired::reovim_buffer_messages_ui() { crate::options::host::message_character(b'\n' as i32); }
        crate::options::host::completion_ui_flush();
        reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
        reovim_base::editor_globals::set_msg_didany(false);
        crate::options::host::completion_message_kind(c"wildlist".as_ptr().cast());
        crate::value::window::eval_retired::msg_start();
    }
    if reovim_base::editor_globals::got_int() { reovim_base::editor_globals::set_got_int(false); }
    else if display_menu && !display_list { reovim_redraw_wildmenu(xp,count,matches,if noselect { -1 } else { 0 },tail); }
    else if display_list {
        let mut width = 0;
        for index in 0..count as usize {
            let name = *matches.add(index);
            let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
            let text = if !tail && [expand::FILES,expand::SHELLCMD,expand::BUFFERS].contains(&current) {
                crate::options::host::completion_home_display(name,crate::options::host::name_buffer(),crate::options::PATH_CAPACITY); crate::options::host::name_buffer()
            } else if tail { reovim_showmatches_gettail(name,false) } else { name };
            width = width.max(crate::options::retired::vim_strsize(text));
        }
        let rows = if load::<i32>(xp,crate::options::EXPAND_CONTEXT) == expand::TAGS_LISTFILES { count }
        else { width += 2; let columns = ((*crate::value::window::host::columns()+2)/width).max(1); (count+columns-1)/columns };
        if load::<i32>(xp,crate::options::EXPAND_CONTEXT) == expand::TAGS_LISTFILES {
            crate::options::host::cmdline_prompt_text(crate::options::retired::translate(c"tagname".as_ptr().cast()),crate::options::COMPLETION_TITLE_HIGHLIGHT,false);
            crate::options::host::cmdline_clear_eos(); crate::options::host::message_advance(width-3);
            crate::options::host::cmdline_prompt_text(crate::options::retired::translate(c" kind file\n".as_ptr().cast()),crate::options::COMPLETION_TITLE_HIGHLIGHT,false);
        }
        for row in 0..rows {
            reovim_showmatches_oneline(xp,matches,count,rows,row,width,tail);
            if reovim_base::editor_globals::got_int() { reovim_base::editor_globals::set_got_int(false); break; }
        }
        reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
    }
    if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) == -1 { crate::paths::retired::entry_free_wild(count,matches); }
    -1
});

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

safe_export!(reovim_empty_pattern_magic, (pattern:*mut u8,length:usize,magic:i32) -> bool, {
    let slice = if length == 0 || pattern.is_null() {
        &[]
    } else {
        core::slice::from_raw_parts(pattern, length)
    };
    is_empty_pattern_magic(slice, magic)
});
safe_export!(reovim_empty_pattern, (pattern:*mut u8,length:usize,delimiter:i32) -> bool, {
    if length == 0 { return true; }
    let mut magic = 3;
    crate::regex::reovim_skip_regexp_ex(pattern,delimiter,crate::options::reovim_magic_isset() as i32,
        ptr::null_mut(),ptr::null_mut(),&mut magic);
    reovim_empty_pattern_magic(pattern,length,magic)
});

safe_export!(reovim_parse_pattern_and_range, (start:*mut crate::value::mbyte::Position,delimiter:*mut i32,skip:*mut i32,length:*mut i32) -> bool, {

    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    *skip = 0; *length = command_load(line,2);
    reovim_base::editor_globals::set_search_first_line(0);
    reovim_base::editor_globals::set_search_last_line(i32::MAX);
    let mut command_storage = [0usize; 64];
    let ex = command_storage.as_mut_ptr().cast::<c_void>();
    crate::completion::ex_getln_retired::c_reovim_search_parse_initialize(ex,command_load(line,0));
    let mut modifier_storage = [0usize; 32];
    let mut error = ptr::null();
    crate::options::host::search_parse_modifiers(ex,&mut error,modifier_storage.as_mut_ptr().cast(),true);
    let command = load::<*mut u8>(ex,crate::options::COMPLETION_EX_COMMAND);
    let command = command.add(reovim_base::ex_scan::skip_ex_range(bytes(command)).0);
    let Some((cmd_kind, arg_offset)) = parse_incsearch_cmd(bytes(command)) else {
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
    let mut text = command.add(arg_offset);
    let chartab = core::slice::from_raw_parts(
        crate::value::mbyte::retired::reovim_width_options().chartab,
        256,
    );
    let search_delimiter = if optional && *text > 0 && chartab[*text as usize] & 0x20 != 0 { b' ' as i32 }
        else { let value = *text as i32; text = text.add(1); value };
    *delimiter = search_delimiter;
    let mut magic = 0;
    let end = crate::regex::reovim_skip_regexp_ex(text,search_delimiter,crate::options::reovim_magic_isset() as i32,ptr::null_mut(),ptr::null_mut(),&mut magic);
    let last_pattern = end == text && *end as i32 == search_delimiter;
    if end == text && !last_pattern { return false; }
    if !last_pattern {
        let saved = *end; *end = 0;
        let empty = reovim_empty_pattern_magic(text,end.offset_from(text) as usize,magic);
        *end = saved;
        if empty { return false; }
    }
    *skip = text.offset_from(command_load::<*mut u8>(line,0)) as i32;
    *length = end.offset_from(text) as i32;
    let saved = {
        let mut win = curwin_live_mut().expect("curwin is non-null");
        let saved = win.read(win::CURSOR);
        win.write(win::CURSOR, *start);
        saved
    };
    crate::options::host::search_parse_address(ex,&mut error,true);
    let offsets = crate::options::host::search_address_offsets();
    if load::<i32>(ex,*offsets.add(2)) > 0 {
        let first = load::<i32>(ex,*offsets); let last = load::<i32>(ex,*offsets.add(1));
        reovim_base::editor_globals::set_search_first_line(first.min(last));
        reovim_base::editor_globals::set_search_last_line(first.max(last));
    } else if *command == b's' && *command.add(1) != b'o' {
        let row = curwin_live().expect("curwin is non-null").read(win::CURSOR).line;
        reovim_base::editor_globals::set_search_first_line(row); reovim_base::editor_globals::set_search_last_line(row);
    }
    curwin_live_mut().expect("curwin is non-null").write(win::CURSOR, saved);
    true
});
safe_export!(reovim_do_incsearch_highlighting, (first:i32,delimiter:*mut i32,state:*mut c_void,skip:*mut i32,length:*mut i32) -> bool, {
    *skip = 0; *length = command_load(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),2);
    if !reovim_base::option_values::INCSEARCH.get() || reovim_base::editor_globals::cmd_silent() { return false; }
    reovim_base::editor_globals::set_search_first_line(0); reovim_base::editor_globals::set_search_last_line(i32::MAX);
    if first == b'/' as i32 || first == b'?' as i32 { *delimiter = first; return true; }
    if first != b':' as i32 { return false; }
    reovim_base::editor_globals::add_emsg_off(1);
    let result = reovim_parse_pattern_and_range(field(state,*crate::completion::ex_getln_retired::c_reovim_search_incstate_fields()),delimiter,skip,length);
    reovim_base::editor_globals::add_emsg_off(-(1));
    result
});
safe_export!(set_context_with_pattern, (xp:&mut Expand) -> (), {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    reovim_base::editor_globals::add_emsg_off(1);
    let mut skip = 0; let mut delimiter = 0; let mut length = 0;
    let valid = reovim_parse_pattern_and_range(crate::completion::retired::reovim_completion_search_origin_mut(),&mut delimiter,&mut skip,&mut length);
    reovim_base::editor_globals::add_emsg_off(-(1));
    let position = command_load::<i32>(line,3);
    if !valid || position <= skip || position > skip+length { return; }
    xp.pattern = command_load::<*mut u8>(line,0).add(skip as usize);
    xp.pattern_length = (position-skip) as usize;
    xp.context = expand::PATTERN_IN_BUF;
    xp.search_direction = 1;
});
safe_export!(reovim_set_search_match, (position:*mut crate::value::mbyte::Position) -> (), {

    (*position).line += *crate::options::host::search_match_lines();
    (*position).col = *crate::options::host::search_match_end();
    let count = curbuf_live().expect("curbuf is non-null").line_count();
    if (*position).line > count {
        (*position).line = count;
        crate::options::host::search_column_advance(curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr), i32::MAX);
    }
});

safe_export!(reovim_finish_incsearch_highlighting, (escaped:bool,state:*mut c_void,update:bool) -> (), {
    let offsets = crate::completion::ex_getln_retired::c_reovim_search_incstate_fields();
    if !load::<bool>(state,*offsets.add(2)) { return; }
    *field::<bool>(state,*offsets.add(2)) = false;
    let saved = load::<crate::value::mbyte::Position>(state,*offsets.add(1));
    if escaped {
        curwin_live_mut().expect("curwin is non-null").write(win::CURSOR, saved);
    } else {
        let start = load::<crate::value::mbyte::Position>(state,*offsets);
        if (saved.line,saved.col,saved.extra) != (start.line,start.col,start.extra) {
            curwin_live_mut().expect("curwin is non-null").write(win::CURSOR, saved);
            crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark();
        }
        curwin_live_mut().expect("curwin is non-null").write(win::CURSOR, load(state,*offsets));
    }
    let win_ptr = curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr);
    preview_copy_view(
        win_ptr,
        field(state, *offsets.add(3)),
        true,
    );
    reovim_base::editor_globals::set_highlight_match(0);
    reovim_base::editor_globals::set_search_first_line(0); reovim_base::editor_globals::set_search_last_line(i32::MAX);
    reovim_base::editor_globals::set_magic_overruled(load(state,*offsets.add(4)));
    crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(win_ptr);
    crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_all();
    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(35);
    if update { crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen(); }
});

safe_export!(reovim_may_do_incsearch_highlighting, (first:i32,count:i32,state:*mut c_void) -> (), {
    let offsets = crate::completion::ex_getln_retired::c_reovim_search_incstate_fields();
    crate::search::patterns::reovim_save_last_search_pattern();
    let mut delimiter = 0; let mut skip = 0; let mut length = 0;
    if !reovim_do_incsearch_highlighting(first,&mut delimiter,state,&mut skip,&mut length) {
        crate::search::patterns::reovim_restore_last_search_pattern();
        reovim_finish_incsearch_highlighting(false,state,true); return;
    }
    if crate::options::host::completion_character_available() {
        crate::search::patterns::reovim_restore_last_search_pattern();
        *field::<bool>(state,*offsets.add(5)) = true; return;
    }
    *field::<bool>(state,*offsets.add(5)) = false;
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let mut next = *command_load::<*mut u8>(line,0).add((skip+length) as usize);
    let last_pattern = length == 0 && skip > 0 && *command_load::<*mut u8>(line,0).add((skip-1) as usize) == next;
    if length != 0 || last_pattern { crate::options::host::search_busy_start(); crate::options::host::completion_ui_flush(); }
    let first_line = reovim_base::editor_globals::search_first_line();
    let line_count = curbuf_live().expect("curbuf is non-null").line_count();
    {
        let mut win = curwin_live_mut().expect("curwin is non-null");
        if first_line == 0 {
            win.write(win::CURSOR, load(state,*offsets));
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
        if !reovim_base::option_values::HLSEARCH.get() { flags |= 0x400; }
        if reovim_base::editor_globals::search_first_line() != 0 { flags |= 0x100; }
        let mut time = crate::profile_retired::profile_setlimit(500);
        let mut extra = crate::search::patterns::SearchArgs{stop_line:0,time:&mut time,timed_out:0,wrapped:0};
        *command_load::<*mut u8>(line,0).add((skip+length) as usize) = 0;
        reovim_base::editor_globals::add_emsg_off(1);
        found = crate::search::patterns::reovim_do_search(ptr::null_mut(),if first == b':' as i32 { b'/' as i32 } else { first },delimiter,command_load::<*mut u8>(line,0).add(skip as usize),length as usize,count,flags,&mut extra);
        reovim_base::editor_globals::add_emsg_off(-(1));
        *command_load::<*mut u8>(line,0).add((skip+length) as usize) = next;
        let cursor = curwin_live().expect("curwin is non-null").read(win::CURSOR);
        if cursor.line < reovim_base::editor_globals::search_first_line() || cursor.line > reovim_base::editor_globals::search_last_line() {
            found = 0;
            curwin_live_mut().expect("curwin is non-null").write(win::CURSOR, load(state,*offsets));
        }
        if reovim_base::editor_globals::got_int() { crate::options::host::completion_peek_character(); reovim_base::editor_globals::set_got_int(false); found = 0; }
        else if crate::options::host::completion_character_available() { *field::<bool>(state,*offsets.add(5)) = true; }
        crate::options::host::search_busy_stop();
    } else { crate::options::host::no_search_highlight(true); crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(35); }
    reovim_base::editor_globals::set_highlight_match(i32::from(found != 0));
    let win_ptr = curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr);
    preview_copy_view(
        win_ptr,
        field(state, *offsets.add(3)),
        true,
    );
    crate::options::host::search_changed_line(win_ptr); crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(win_ptr);
    let mut end = curwin_live().expect("curwin is non-null").read(win::CURSOR);
    if found != 0 {
        *field::<crate::value::mbyte::Position>(state,*offsets.add(6)) = end;
        reovim_set_search_match(curwin_live_mut().expect("curwin is non-null").field_ptr(win::CURSOR));
        crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(win_ptr);
        *field::<crate::value::mbyte::Position>(state,*offsets.add(7)) = curwin_live().expect("curwin is non-null").read(win::CURSOR);
        curwin_live_mut().expect("curwin is non-null").write(win::CURSOR, end);
        end = load(state,*offsets.add(7));
    }
    if !last_pattern {
        next = *command_load::<*mut u8>(line,0).add((skip+length) as usize);
        *command_load::<*mut u8>(line,0).add((skip+length) as usize) = 0;
        if reovim_empty_pattern(command_load::<*mut u8>(line,0).add(skip as usize),length as usize,delimiter) && !reovim_base::editor_globals::no_hlsearch() {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(35); crate::options::host::no_search_highlight(true);
        }
        *command_load::<*mut u8>(line,0).add((skip+length) as usize) = next;
    }
    crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(win_ptr);
    if reovim_base::option_values::RULER.get()
        && let Some(mut win) = curwin_live_mut()
        && (win.as_ref().status_height() > 0 || crate::value::window::reovim_global_stl_height() > 0)
    {
        win.set_redr_status(true);
    }
    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(win_ptr, 35);
    crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
    reovim_base::editor_globals::set_highlight_match(0);
    crate::search::patterns::reovim_restore_last_search_pattern();
    if *command_load::<*mut u8>(line,0).add((skip+length) as usize) != 0 {
        curwin_live_mut().expect("curwin is non-null").write(win::CURSOR, load(state,*offsets));
    } else if found != 0 {
        let mut win = curwin_live_mut().expect("curwin is non-null");
        win.write(win::CURSOR, end);
        win.write(win::VALID_CURSOR, end);
    }
    crate::options::host::search_message_start(); reovim_redrawcmdline();
    *field::<bool>(state,*offsets.add(2)) = true;
});

safe_export!(reovim_may_add_char_to_search, (first:i32,character:*mut i32,state:*mut c_void) -> i32, {
    let offsets = crate::completion::ex_getln_retired::c_reovim_search_incstate_fields();
    crate::search::patterns::reovim_save_last_search_pattern();
    let mut delimiter = 0; let mut skip = 0; let mut length = 0;
    if !reovim_do_incsearch_highlighting(first,&mut delimiter,state,&mut skip,&mut length) {
        crate::search::patterns::reovim_restore_last_search_pattern(); return 0;
    }
    crate::search::patterns::reovim_restore_last_search_pattern();
    if load::<bool>(state,*offsets.add(2)) {
        curwin_live_mut().expect("curwin is non-null").write(win::CURSOR, load(state,*offsets.add(7)));
        *character = crate::options::host::search_cursor_character();
        if *character != 0 {
            if reovim_base::option_values::IGNORECASE.get() && reovim_base::option_values::SMARTCASE.get() &&
                !crate::search::patterns::reovim_pat_has_uppercase(command_load::<*mut u8>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),0).add(skip as usize)) {
                *character = crate::value::mbyte::reovim_mb_tolower(*character);
            }
            let special: &[u8] = if crate::options::reovim_magic_isset() { b"\\~^$.*[" } else { b"\\^$" };
            if *character == delimiter || (*character >= 0 && *character <= 255 && special.contains(&(*character as u8))) {
                crate::options::host::stuff_character(*character); *character = b'\\' as i32;
            }
            if crate::text_unicode::reovim_text_charlen(*character) != crate::options::host::cluster_length(crate::options::host::search_cursor_text()) {
                let saved = *character;
                while crate::text_unicode::reovim_text_charlen(*character) != crate::options::host::cluster_length(crate::options::host::search_cursor_text()) {
                    let mut win = curwin_live_mut().expect("curwin is non-null");
                    let mut cursor = win.read(win::CURSOR);
                    cursor.col += crate::text_unicode::reovim_text_charlen(*character);
                    win.write(win::CURSOR, cursor);
                    *character = crate::options::host::search_cursor_character();
                    crate::options::host::stuff_character(*character);
                }
                *character = saved;
            }
            return 0;
        }
    }
    1
});

safe_export!(reovim_f_getcompletion, (arguments:*mut crate::value::Value,result:*mut crate::value::Value,_data:*mut c_void) -> (), {

    if crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_str(arguments,1) == 0 { return; }
    let arg0 = TypvalRef::from_ref(&*arguments);
    let arg1 = TypvalRef::from_ref(&*arguments.add(1));
    let arg2 = TypvalRef::from_ref(&*arguments.add(2));
    let kind = arg1.as_str_ptr().unwrap_or_else(crate::value::host::empty);
    let filtered = !arg2.is_unknown() && arg2.get_number_or_minus_one() != 0;
    let mut options = 0x40 | 0x04 | 0x10 | 0x08 | 0x02;
    if reovim_base::option_values::WILDIGNORECASE.get() { options |= 0x100; }
    if !filtered { options |= 0x20; }
    if arg0.kind() != TypvalKind::String { crate::options::retired::error_message(crate::options::retired::translate(crate::options::host::invalid_argument())); return; }
    let pattern = arg0.as_str_ptr().unwrap_or_else(crate::value::host::empty);
    let mut origin = pattern;
    let mut storage = [0usize; 64];
    let xp = storage.as_mut_ptr().cast::<c_void>();
    let kind_bytes = bytes(kind);
    if kind_bytes == b"cmdline" {
        let length = bytes(pattern).len() as i32;
        reovim_set_cmd_context(xp,pattern.cast_mut(),length,length,0);
        origin = load(xp,crate::options::EXPAND_PATTERN);
        *field::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH) = bytes(origin).len();
        *field::<i32>(xp,crate::options::EXPAND_COLUMN) = length;
    } else {
        xp.cast::<Expand>().write(Expand::initial());
        *field::<*const u8>(xp,crate::options::EXPAND_PATTERN) = pattern;
        *field::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH) = bytes(pattern).len();
        *field::<*const u8>(xp,crate::options::EXPAND_LINE) = pattern;
        let current = crate::completion::user_context::usercmd_retired::cmdcomplete_str_to_type(kind);
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = current;
        if current == expand::NOTHING { crate::message::semsg_fmt(c"E475: Invalid argument: %s".as_ptr().cast(), &[crate::message::FormatArg::Str(kind)]); return; }
        if current == expand::USER_DEFINED {
            if !kind_bytes.starts_with(b"custom,") { crate::message::semsg_fmt(c"E475: Invalid argument: %s".as_ptr().cast(), &[crate::message::FormatArg::Str(kind)]); return; }
            *field::<*const u8>(xp,crate::options::EXPAND_ARGUMENT) = kind.add(7);
        } else if current == expand::USER_LIST {
            if !kind_bytes.starts_with(b"customlist,") { crate::message::semsg_fmt(c"E475: Invalid argument: %s".as_ptr().cast(), &[crate::message::FormatArg::Str(kind)]); return; }
            *field::<*const u8>(xp,crate::options::EXPAND_ARGUMENT) = kind.add(11);
        } else if current == expand::MENUS || current == crate::options::COMPLETION_SIGN_TYPE || current == *crate::options::host::completion_special_contexts().add(5) || current == expand::SHELLCMDLINE {
            if current == expand::MENUS { crate::upcalls_l6_ui::reovim_upcall_l6u_menu_set_context(xp,c"menu".as_ptr().cast(),load(xp,crate::options::EXPAND_PATTERN),false); }
            else if current == crate::options::COMPLETION_SIGN_TYPE { crate::options::host::completion_sign_context(xp,load(xp,crate::options::EXPAND_PATTERN)); }
            else if current == *crate::options::host::completion_special_contexts().add(5) { crate::options::retired::set_context_in_runtime_cmd(xp,load(xp,crate::options::EXPAND_PATTERN)); }
            else { let mut current = expand::SHELLCMDLINE; set_context_for_wildcard_arg(&mut *xp.cast(),CStr::from_ptr(load(xp,crate::options::EXPAND_PATTERN)),false,&mut current); }
            *field::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH) -= load::<*const u8>(xp,crate::options::EXPAND_PATTERN).offset_from(origin) as usize;
        } else if current == expand::FILETYPECMD { crate::completion::retired::set_completion_selector(0, 0); }
    }
    if load::<i32>(xp,crate::options::EXPAND_CONTEXT) == *crate::options::host::completion_special_contexts().add(6) {
        *field::<i32>(xp,crate::options::EXPAND_COLUMN) = bytes(load(xp,crate::options::EXPAND_LINE)).len() as i32;
        crate::options::host::completion_lua_pattern(xp);
        *field::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH) -= load::<*const u8>(xp,crate::options::EXPAND_PATTERN).offset_from(origin) as usize;
    }
    let mut expanded_vec: Vec<u8> = Vec::new();
    let (expanded, free_expanded) = if reovim_cmdline_fuzzy_completion_supported(xp) {
        let length = load::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH);
        expanded_vec.reserve(length + 1);
        expanded_vec.extend_from_slice(core::slice::from_raw_parts(load::<*const u8>(xp,crate::options::EXPAND_PATTERN), length));
        expanded_vec.push(0);
        (expanded_vec.as_mut_ptr(), false)
    } else {
        (reovim_addstar(load(xp,crate::options::EXPAND_PATTERN),load(xp,crate::options::EXPAND_PATTERN_LENGTH),load(xp,crate::options::EXPAND_CONTEXT)), true)
    };
    reovim_ExpandOne(xp,expanded,ptr::null_mut(),options,8);
    let file_count = load::<i32>(xp,crate::options::EXPAND_FILE_COUNT);
    crate::value::reovim_tv_list_alloc_ret(result,file_count as isize);
    if file_count > 0
        && let Some(list_ptr) = TypvalRef::from_ref(&*result).as_list_ptr()
    {
        let files = core::slice::from_raw_parts(
            load::<*mut *mut u8>(xp,crate::options::EXPAND_FILES),
            file_count as usize,
        );
        for &file in files {
            crate::value::reovim_tv_list_append_string(list_ptr,file,-1);
        }
    }
    if free_expanded { crate::allocation::xfree(expanded.cast()); }
    reovim_ExpandCleanup(xp);
});
safe_export!(reovim_f_getcompletiontype, (arguments:*mut crate::value::Value,result:*mut crate::value::Value,_data:*mut c_void) -> (), {

    (*result).kind = 2; (*result).data.string = ptr::null_mut();
    if crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_str(arguments,0) == 0 { return; }
    let value = TypvalRef::from_ref(&*arguments)
        .as_str_ptr()
        .unwrap_or_else(crate::value::host::empty);
    let mut storage = [0usize; 64];
    let xp = storage.as_mut_ptr().cast::<c_void>();
    xp.cast::<Expand>().write(Expand::initial());
    let length = bytes(value).len() as i32;
    reovim_set_cmd_context(xp,value.cast_mut(),length,length,0);
    (*result).data.string = crate::completion::user_context::usercmd_retired::cmdcomplete_type_to_str(load(xp,crate::options::EXPAND_CONTEXT),load(xp,crate::options::EXPAND_ARGUMENT));
    reovim_ExpandCleanup(xp);
});
safe_export!(reovim_f_cmdcomplete_info, (_arguments:*mut crate::value::Value,result:*mut crate::value::Value,_data:*mut c_void) -> (), {

    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    crate::value::reovim_tv_dict_alloc_ret(result);
    if line.is_null() { return; }
    let xp = command_load::<*mut c_void>(line,10);
    if xp.is_null() || load::<*mut *mut u8>(xp,crate::options::EXPAND_FILES).is_null() { return; }
    let Some(mut dict) = DictMut::from_mut_ptr(TypvalRef::from_ref(&*result).as_dict_ptr().unwrap_or(ptr::null_mut())) else {
        return;
    };
    if !dict.add_cstr_ptr("cmdline_orig", crate::completion::retired::reovim_completion_original_line()) { return; }
    if !dict.add_number("pum_visible", i64::from(crate::options::host::popup_visible())) { return; }
    if !dict.add_number("selected", load::<i32>(xp,crate::options::EXPAND_SELECTED) as i64) { return; }
    let file_count = load::<i32>(xp,crate::options::EXPAND_FILE_COUNT);
    let list = crate::value::reovim_tv_list_alloc(file_count as isize);
    if dict.add_list_ptr("matches", list) && file_count > 0 {
        let files = core::slice::from_raw_parts(
            load::<*mut *mut u8>(xp,crate::options::EXPAND_FILES),
            file_count as usize,
        );
        for &file in files {
            crate::value::reovim_tv_list_append_string(list,file,-1);
        }
    }
});

safe_export!(reovim_f_setcmdline, (arguments:*mut crate::value::Value,result:*mut crate::value::Value,_data:*mut c_void) -> (), {

    if crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_str(arguments,0) == 0 { return; }
    let arg1 = TypvalRef::from_ref(&*arguments.add(1));
    if !arg1.is_unknown() && crate::upcalls_l4_eval::reovim_upcall_l4e_x_tv_check_for_number_arg(arguments,1) == 0 { return; }
    let mut position = -1;
    if !arg1.is_unknown() {
        let Some(num) = arg1.get_number_checked() else { return; };
        position = (num as i32).wrapping_sub(1);
        if position < 0 { crate::options::retired::error_message(crate::options::retired::translate(crate::options::host::positive_error())); return; }
    }
    let value = TypvalRef::from_ref(&*arguments)
        .as_str_ptr()
        .unwrap_or_else(crate::value::host::empty);
    TypvalMut::from_mut(&mut *result).set_number(reovim_set_cmdline_str(value,position) as i64);
});
safe_export!(reovim_script_get, (command:*mut c_void,length:*mut usize) -> *mut u8, {
    let text = load::<*mut u8>(command,crate::value::window::EX_ARGUMENT);
    let text_bytes = bytes(text);
    if !text_bytes.starts_with(b"<<") || load::<*const c_void>(command,crate::options::SCRIPT_GETLINE).is_null() {
        *length = text_bytes.len();
        return if load::<i32>(command,crate::options::SCRIPT_SKIP) != 0 { ptr::null_mut() } else { copy_text(text) };
    }
    let list = crate::options::host::script_heredoc(command,text.add(2),true);
    let Some(list_ref) = ListRef::from_ptr(list) else { return ptr::null_mut(); };
    let skip = load::<i32>(command, crate::options::SCRIPT_SKIP) != 0;
    let mut buf: Vec<u8> = Vec::new();
    if !skip {
        let mut temporary = [0u8; 65];
        for item in list_ref.iter() {
            let line_text = item.to_cstr_or_empty(&mut temporary);
            buf.extend_from_slice(bytes(line_text));
            buf.push(b'\n');
        }
    }
    *length = buf.len();
    crate::value::reovim_tv_list_free(list);
    if skip {
        ptr::null_mut()
    } else {
        crate::allocation::xmemdupz(buf.as_ptr().cast(), buf.len())
    }
});
safe_export!(reovim_f_wildtrigger, (_arguments:*mut crate::value::Value,_result:*mut crate::value::Value,_data:*mut c_void) -> (), {

    if *crate::options::host::state() & crate::options::COMMAND_MODE == 0 || crate::options::host::completion_character_available() || reovim_base::editor_globals::wild_menu_showing() != 0 || reovim_cmdline_pum_active() { return; }
    let kind = reovim_get_cmdline_type();
    if matches!(kind,58 | 47 | 63) {
        let mut key = [0u8;4]; ptr::copy_nonoverlapping(crate::options::host::cmdline_trigger_key(),key.as_mut_ptr(),4);
        crate::options::host::cmdline_insert_typeahead(key.as_mut_ptr(),crate::options::CMDLINE_REMAP_NONE,0,true,false);
    }
});

fn state_field<T>(state: *mut c_void, index: usize) -> *mut T {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        field(
            state,
            *crate::completion::ex_getln_retired::c_reovim_command_state_fields().add(index),
        )
    }
}
fn state_load<T: Copy>(state: *mut c_void, index: usize) -> T {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe { state_field::<T>(state, index).read() }
}
safe_export!(extern "C" reovim_command_line_check, (state:*mut c_void) -> i32, {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    *state_field::<i32>(state,0) = command_load(line,3);
    let previous = state_field::<*mut u8>(state,1);
    crate::allocation::xfree((*previous).cast()); *previous = ptr::null_mut();
    reovim_base::editor_globals::set_redir_off(true); reovim_base::editor_globals::set_quit_more(false); reovim_base::editor_globals::set_did_emsg(0);
    if reovim_base::editor_globals::ex_normal_busy() == 0 && crate::options::host::command_stuff_empty() && *crate::options::host::command_typeahead_length() == 0 { *state_field::<bool>(state,4) = true; }
    crate::options::host::command_safe_state(load::<i32>(state_field::<c_void>(state,6),crate::options::EXPAND_FILE_COUNT)<=0);
    let text = command_load::<*mut u8>(line,0);
    if !text.is_null() { *state_field::<*mut u8>(state,1) = copy_text(text); }
    if state_load::<i32>(state,3) == crate::options::COMMAND_WILD_KEY && state_load::<i32>(state,2) != b'@' as i32 { *state_field::<bool>(state,5) = true; }
    reovim_cursorcmd(); crate::options::host::cursor_shape();
    1
});
safe_export!(reovim_command_line_toggle_langmap, (state:*mut c_void) -> (), {
    let buffer = state_load::<*mut c_void>(state,12);
    let mode = if crate::value::window::reovim_buf_valid(buffer) { state_load::<*mut i64>(state,11) } else { ptr::null_mut() };
    if crate::options::host::command_language_mapping(c"".as_ptr().cast(),0x20,false) {
        *crate::options::host::state().cast_mut() ^= 0x20;
        if !mode.is_null() { *mode = i64::from(*crate::options::host::state() & 0x20 != 0); }
    }
    let curbuf = curbuf_live().expect("curbuf is non-null");
    if !mode.is_null() {
        if mode == curbuf.field_ptr(buf::INSERT_MODE) {
            reovim_base::option_values::IMINSERT.set(curbuf.read(buf::INSERT_MODE));
        } else {
            reovim_base::option_values::IMSEARCH.set(curbuf.read(buf::SEARCH_MODE));
        }
    }
    crate::options::host::cursor_shape();
    crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_buf(curbuf.as_ptr());
});
safe_export!(reovim_command_line_left_right_mouse, (state:*mut c_void) -> (), {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    *state_field::<bool>(state,10) = [*crate::options::host::command_mouse_release_keys(),*crate::options::host::command_mouse_release_keys().add(1)].contains(&state_load::<i32>(state,3));
    *command_field::<i32>(line,4) = command_load::<i32>(line,6)+i32::from(command_load::<i32>(line,5)!=0);
    *command_field::<i32>(line,3) = 0;
    while command_load::<i32>(line,3) < command_load::<i32>(line,2) {
        let position = command_load::<i32>(line,3);
        let text = command_load::<*mut u8>(line,0).add(position as usize);
        let cells = if reovim_base::editor_globals::cmdline_star()>0 { 1 } else { crate::options::retired::ptr2cells(text) };
        let column = command_load::<i32>(line,4);
        if reovim_base::editor_globals::mouse_row() <= reovim_base::editor_globals::cmdline_row()+column / *crate::value::window::host::columns() && reovim_base::editor_globals::mouse_col() < column % *crate::value::window::host::columns()+cells { break; }
        reovim_correct_screencol(position,cells,command_field(line,4));
        *command_field::<i32>(line,3) += crate::options::host::cluster_length(text);
        *command_field::<i32>(line,4) += cells;
    }
});
safe_export!(reovim_may_trigger_cursormovedc, (state:*mut c_void) -> (), {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    if command_load::<i32>(line,3) != state_load::<i32>(state,0) {
        let name = [state_load::<i32>(state,7) as u8,0];
        crate::options::host::autocommands(crate::options::COMMAND_CURSOR_EVENT,name.as_ptr().cast_mut(),name.as_ptr().cast_mut(),false,curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr));
        *command_field::<i32>(line,22) = command_load::<i32>(line,22).max(1);
    }
});
safe_export!(reovim_do_autocmd_cmdlinechanged, (first:i32) -> (), {
    if !crate::options::host::command_has_event(crate::options::COMMAND_CHANGED_EVENT) { return; }
    let mut error = crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};
    let mut saved = empty_saved_event();
    let dict = crate::upcalls_l4_eval::reovim_upcall_l4e_p_get_v_event(&mut saved);
    let name = [first as u8,0];
    if let Some(mut dict_mut) = DictMut::from_mut_ptr(dict) {
        dict_mut.add_cstr_ptr("cmdtype", name.as_ptr());
        dict_mut.add_number(
            "cmdlevel",
            command_load::<i32>(
                crate::completion::ex_getln_retired::c_reovim_cmdline_current(),
                18,
            ) as i64,
        );
    }
    crate::value::reovim_tv_dict_set_keys_readonly(dict);
    let mut try_state = [0usize; 16];
    crate::options::host::command_try_enter(try_state.as_mut_ptr().cast());
    crate::options::host::autocommands(crate::options::COMMAND_CHANGED_EVENT,name.as_ptr().cast_mut(),name.as_ptr().cast_mut(),false,curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr));
    crate::upcalls_l4_eval::reovim_upcall_l4e_p_restore_v_event(dict,&mut saved);
    crate::options::host::command_try_leave(try_state.as_mut_ptr().cast(),&mut error);
    if error.kind != -1 {
        if !crate::value::window::eval_retired::reovim_buffer_messages_ui() { crate::options::host::message_character(b'\n' as i32); }
        reovim_base::editor_globals::set_msg_scroll(1);
        crate::options::host::cmdline_prompt_text(error.message,crate::options::COMMAND_ERROR_HIGHLIGHT,true);
        crate::options::host::command_clear_error(&mut error);
        reovim_redrawcmd();
    }
});
safe_export!(reovim_command_line_changed, (state:*mut c_void) -> i32, {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let previous_preview = *crate::options::host::preview_active();
    if state_load::<i32>(state,2) == b':' as i32 && (*crate::options::host::current_context()).id == 0 && reovim_base::option_values::INCCOMMAND.first_byte() != 0 && !reovim_base::editor_globals::exmode_active() && reovim_base::editor_globals::cmdline_star() == 0 && crate::options::host::command_peek_any() == 0 && reovim_cmdpreview_may_show(state) {
    } else {
        *crate::options::host::preview_active().cast_mut() = false;
        if previous_preview { crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen(); }
        if load::<i32>(state_field::<c_void>(state,6),crate::options::EXPAND_CONTEXT) == expand::NOTHING && (reovim_base::editor_globals::key_typed() || crate::options::host::completion_peek_character()==0) {
            reovim_may_do_incsearch_highlighting(state_load(state,2),state_load(state,9),state_field(state,8));
        }
    }
    let previous = state_load::<*mut u8>(state,1);
    if !command_load::<bool>(line,14) && (command_load::<i32>(line,3)!=state_load::<i32>(state,0) || (!previous.is_null() && bytes(previous)!=bytes(command_load(line,0)))) {
        let first = state_load::<i32>(state,2);
        reovim_do_autocmd_cmdlinechanged(if first>0 { first } else { b'-' as i32 });
    }
    reovim_may_trigger_cursormovedc(state);
    if reovim_base::live_state::arabic_shaping() && !crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) && crate::options::host::completion_peek_character()==0 { reovim_redrawcmd(); }
    1
});
safe_export!(reovim_command_line_not_changed, (state:*mut c_void) -> i32, {
    reovim_may_trigger_cursormovedc(state);
    *state_field::<i32>(state,0) = command_load(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),3);
    let search = state_field::<c_void>(state,8);
    if !load::<bool>(search,*crate::completion::ex_getln_retired::c_reovim_search_incstate_fields().add(5)) { return 1; }
    reovim_command_line_changed(state)
});

// Each row describes the corresponding native buffer and saved-undo field.
// These fields are copied as bytes to retain native pointer/integer layouts.
safe_export!(reovim_cmdpreview_save_undo, (saved:*mut c_void,buffer:*mut c_void) -> (), {
    let layout = crate::completion::ex_getln_retired::c_reovim_preview_undo_fields();
    for index in 0..13 {
        let row = layout.add(index*3);
        ptr::copy_nonoverlapping(buffer.cast::<u8>().add(*row),
            saved.cast::<u8>().add(*row.add(1)),*row.add(2));
    }
});
safe_export!(reovim_cmdpreview_restore_undo, (saved:*const c_void,buffer:*mut c_void) -> (), {
    let layout = crate::completion::ex_getln_retired::c_reovim_preview_undo_fields();
    for index in 1..13 {
        let row = layout.add(index*3);
        ptr::copy_nonoverlapping(saved.cast::<u8>().add(*row.add(1)),
            buffer.cast::<u8>().add(*row),*row.add(2));
    }
    // Restoring synchronized state is conditional on the restored current head.
    if load::<*mut c_void>(buffer,*layout.add(3*3)).is_null() {
        ptr::copy_nonoverlapping(saved.cast::<u8>().add(*layout.add(1)),
            buffer.cast::<u8>().add(*layout),*layout.add(2));
    }
});

fn command_api_string(value: *mut u8) -> crate::decoration::ApiString {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        crate::decoration::ApiString {
            data: value,
            size: if value.is_null() {
                0
            } else {
                bytes(value).len()
            },
        }
    }
}
fn command_content_item(
    arena: *mut crate::script::api_object::UiArena,
    attribute: i32,
    text: crate::decoration::ApiString,
    highlight: i32,
) -> crate::decoration::ApiObject {
    use crate::decoration::{ApiData, ApiObject};
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let mut item = crate::options::host::cmdline_arena_array(arena, 3);
        item.items.write(ApiObject {
            kind: 2,
            data: ApiData {
                integer: attribute as i64,
            },
        });
        item.items.add(1).write(ApiObject {
            kind: 4,
            data: ApiData { string: text },
        });
        item.items.add(2).write(ApiObject {
            kind: 2,
            data: ApiData {
                integer: highlight as i64,
            },
        });
        item.size = 3;
        ApiObject {
            kind: 5,
            data: ApiData { array: item },
        }
    }
}
safe_export!(reovim_ui_ext_cmdline_show, (line:*mut c_void) -> (), {
    use crate::decoration::ApiString;
    let mut arena=crate::script::api_object::UiArena{current_block:ptr::null_mut(),position:0,size:0};
    let colors=field::<CommandColors>(line,crate::options::CMDLINE_COLOR_VECTOR);
    let mut content;
    if reovim_base::editor_globals::cmdline_star()!=0 {
        content=crate::options::host::cmdline_arena_array(&mut arena,1);
        let mut text=command_load::<*mut u8>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),0);
        let mut length=0;
        while *text!=0 { length+=1; text=text.add(crate::options::host::cluster_length(text) as usize); }
        let masked=crate::options::host::cmdline_arena_alloc(&mut arena,length,false);
        ptr::write_bytes(masked,b'*',length);
        content.items.write(command_content_item(&mut arena,0,ApiString{data:masked,size:length},0));
        content.size=1;
    } else if (*colors).size!=0 {
        content=crate::options::host::cmdline_arena_array(&mut arena,(*colors).size);
        for index in 0..(*colors).size {
            let chunk=(*colors).items.add(index).read();
            let attribute=if chunk.highlight==0 { 0 } else {
                let mut optional=false;
                crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_ns_id2attr(-1,chunk.highlight,&mut optional)
            };
            assert!(chunk.end>=chunk.start);
            let text=ApiString{data:command_load::<*mut u8>(line,0).add(chunk.start as usize),size:(chunk.end-chunk.start) as usize};
            content.items.add(index).write(command_content_item(&mut arena,attribute,text,chunk.highlight));
            content.size+=1;
        }
    } else {
        content=crate::options::host::cmdline_arena_array(&mut arena,1);
        content.items.write(command_content_item(&mut arena,0,command_api_string(command_load(line,0)),0));
        content.size=1;
    }
    let mut first=[command_load::<i32>(line,5) as u8,0];
    crate::options::retired::ui_call_cmdline_show(content,command_load::<i32>(line,3) as i64,
        command_api_string(first.as_mut_ptr()),command_api_string(command_load(line,7)),
        command_load::<i32>(line,6) as i64,command_load::<i32>(line,18) as i64,command_load::<i32>(line,8) as i64);
    if let Some((character,shift))=special_char(line) { crate::completion::ex_getln_retired::c_reovim_cmdline_special_ui(character as i32,shift,command_load(line,18)); }
    let memory=crate::options::host::cmdline_arena_finish(&mut arena);
    crate::options::host::cmdline_arena_free(memory);
});

safe_export!(reovim_cmdline_paste, (register:i32,literally:bool,remove_carriage_return:bool) -> bool, {
    if !matches!(register,6 | 16 | 23 | 1 | 12) && !crate::options::host::cmdline_valid_register(register,false) { return false; }
    crate::options::host::cmdline_paste_breakcheck();
    if reovim_base::editor_globals::got_int() { return false; }
    let mut argument=ptr::null_mut();
    let mut allocated=false;
    *crate::options::host::text_lock().cast_mut()+=1;
    let special=crate::options::host::cmdline_special_register(register,&mut argument,&mut allocated,true);
    *crate::options::host::text_lock().cast_mut()-=1;
    if !special { return crate::options::host::cmdline_register_paste(register,literally,remove_carriage_return); }
    if argument.is_null() { return false; }
    let mut text=argument;
    if reovim_base::option_values::INCSEARCH.get() && register==23 {
        let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
        let buffer=command_load::<*mut u8>(line,0);
        let end=buffer.add(command_load::<i32>(line,3) as usize);
        let mut word=end;
        while word>buffer {
            let length=crate::value::mbyte::reovim_utf_head_off(buffer,word.sub(1))+1;
            let previous=word.sub(length as usize);
            if !crate::options::retired::vim_iswordc(crate::utf8::reovim_utf_ptr2char(previous)) { break; }
            word=previous;
        }
        let length=end.offset_from(word) as usize;
        let same = if reovim_base::option_values::IGNORECASE.get() {
            crate::options::host::cmdline_compare_insensitive(word, argument, length) == 0
        } else {
            command_prefix_equal(bytes(word), bytes(argument), length)
        };
        if same { text=text.add(length); }
    }
    reovim_cmdline_paste_str(text,literally);
    if allocated { crate::allocation::xfree(argument.cast()); }
    true
});

fn command_history_entry(kind: i32, index: i32) -> *mut c_void {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        crate::options::host::cmdline_history_entries(kind)
            .cast::<u8>()
            .add(index as usize * *crate::options::host::cmdline_history_layout())
            .cast()
    }
}
fn command_prefix_equal(left: &[u8], right: &[u8], length: usize) -> bool {
    let n_left = left.len().min(length);
    let n_right = right.len().min(length);
    n_left == n_right && left[..n_left] == right[..n_right]
}
/// Steps the circular command-line history index, returning `(next_index, should_stop)`.
pub(crate) fn advance_history_index(
    current: i32,
    latest: i32,
    length: i32,
    fallback: i32,
    next_match: bool,
) -> (i32, bool) {
    let next = if !next_match {
        if current == length {
            latest
        } else if current == 0 && latest != length - 1 {
            length - 1
        } else if current != latest + 1 {
            current - 1
        } else {
            return (fallback, true);
        }
    } else if current == latest || current == length {
        return (length, true);
    } else if current == length - 1 {
        0
    } else {
        current + 1
    };
    if next < 0 {
        (fallback, true)
    } else {
        (next, false)
    }
}

safe_export!(reovim_command_line_next_histidx, (state:*mut c_void,next_match:bool) -> (), {
    loop {
        let kind=state_load::<i32>(state,15);
        let length=crate::options::host::cmdline_history_length();
        let latest = *crate::options::host::cmdline_history_index(kind);
        let current=state_field::<i32>(state,13);
        let (next, stop) = advance_history_index(*current, latest, length, state_load(state,14), next_match);
        *current = next;
        if stop { break; }
        let entry=command_history_entry(kind,*current);
        let text=load::<*mut u8>(entry,*crate::options::host::cmdline_history_layout().add(1));
        if text.is_null() { *current=state_load(state,14);break; }
        let key=state_load::<i32>(state,3);
        if (key!= *crate::options::host::cmdline_history_keys() && key!= *crate::options::host::cmdline_history_keys().add(1))
            || *current==state_load::<i32>(state,14)
            || command_prefix_equal(
                bytes(text),
                bytes(state_load::<*const u8>(state, 16)),
                state_load::<i32>(state, 17) as usize,
            ) { break; }
    }
});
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

safe_export!(reovim_command_line_browse_history, (state:*mut c_void) -> i32, {
    let kind=state_load::<i32>(state,15);
    if kind== -1 || crate::options::host::cmdline_history_length()==0 || state_load::<i32>(state,2)==0 { return 1; }
    *state_field::<i32>(state,14)=state_load(state,13);
    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    if state_load::<*mut u8>(state,16).is_null() {
        let length=command_load::<i32>(line,2) as usize;
        let old=crate::options::retired::xmalloc(length+1);
        ptr::copy_nonoverlapping(command_load::<*mut u8>(line,0),old,length+1);
        let position=command_load::<i32>(line,3);
        *old.add(position as usize)=0;
        *state_field::<*mut u8>(state,16)=old;
        *state_field::<i32>(state,17)=position;
    }
    let key=state_load::<i32>(state,3);
    let next=key==14 || core::slice::from_raw_parts(crate::options::host::cmdline_history_keys().add(1),4).contains(&key);
    reovim_command_line_next_histidx(state,next);
    let index=state_load::<i32>(state,13);
    if index==state_load::<i32>(state,14) { crate::options::host::completion_beep_flush();return 1; }
    reovim_dealloc_cmdbuff();
    *field::<i32>(state_field::<c_void>(state,6),crate::options::EXPAND_CONTEXT)=expand::NOTHING;
    let old=state_load::<*mut u8>(state,16);
    let (text,length)=if index==crate::options::host::cmdline_history_length() { (old,state_load::<i32>(state,17)) }
        else { let entry=command_history_entry(kind,index);(load::<*mut u8>(entry,*crate::options::host::cmdline_history_layout().add(1)),load::<usize>(entry,*crate::options::host::cmdline_history_layout().add(2)) as i32) };
    let first=state_load::<i32>(state,2);
    if kind==1 && text!=old && *text.add(length as usize+1) as i32!=first {
        let separator = *text.add(length as usize+1);
        let rewritten = rewrite_search_history_delimiters(bytes(text), separator, first as u8);
        let final_length = rewritten.len() - 1;
        reovim_alloc_cmdbuff(final_length as i32);
        ptr::copy_nonoverlapping(rewritten.as_ptr(), command_load::<*mut u8>(line,0), rewritten.len());
        *command_field::<i32>(line,3)=final_length as i32;
        *command_field::<i32>(line,2)=final_length as i32;
    } else {
        reovim_alloc_cmdbuff(length);
        ptr::copy_nonoverlapping(text,command_load::<*mut u8>(line,0),bytes(text).len()+1);
        *command_field::<i32>(line,3)=length;
        *command_field::<i32>(line,2)=length;
    }
    reovim_redrawcmd();
    2
});

safe_export!(reovim_command_line_insert_reg, (state:*mut c_void) -> i32, {
    let new_position=crate::completion::ex_getln_retired::c_reovim_cmdline_new_position();
    let saved = *new_position;
    reovim_putcmdline(b'"' as i8,true);
    *crate::options::host::cmdline_no_mapping()+=1;reovim_base::editor_globals::adjust_allow_keys(1);
    let mut key=crate::options::host::cmdline_plain_character();
    *state_field::<i32>(state,3)=key;
    if key==15 { key=18; }
    if key==18 { *state_field::<i32>(state,3)=crate::options::host::cmdline_plain_character(); }
    *crate::options::host::cmdline_no_mapping()-=1;reovim_base::editor_globals::adjust_allow_keys(-1);
    *new_position = -1;
    if state_load::<i32>(state,3)==b'=' as i32 {
        if command_load::<i32>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),5)==b'=' as i32 || reovim_base::editor_globals::cmdline_star()>0 {
            crate::options::host::completion_beep_flush();*state_field::<i32>(state,3)=27;
        } else { *state_field::<i32>(state,3)=crate::options::host::cmdline_expression_register(); }
    }
    let mut literally=false;
    let register=state_load::<i32>(state,3);
    if register!=27 {
        literally=key==18 || register==b'*' as i32 || register==b'+' as i32
            || (0..=127).contains(&register) && (register as u8).is_ascii_alphanumeric();
        reovim_cmdline_paste(register,literally,false);
        if crate::options::retired::aborting() { *state_field::<bool>(state,18)=true;return 3; }
        reovim_base::editor_globals::set_key_typed(false);
        if *new_position>=0 {
            let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
            *command_field::<i32>(line,3)=command_load::<i32>(line,2).min(*new_position);
        }
    }
    *new_position=saved;
    *command_field::<i8>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),20) = 0;
    reovim_redrawcmd();
    if literally { 2 } else { 1 }
});
safe_export!(reovim_command_line_handle_ctrl_bsl, (state:*mut c_void) -> i32, {
    *crate::options::host::cmdline_no_mapping()+=1;reovim_base::editor_globals::adjust_allow_keys(1);
    let key=crate::options::host::cmdline_plain_character();
    *state_field::<i32>(state,3)=key;
    *crate::options::host::cmdline_no_mapping()-=1;reovim_base::editor_globals::adjust_allow_keys(-1);
    if key!=14 && key!=7 && (key!=b'e' as i32
        || (command_load::<i32>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),5)==b'=' as i32 && reovim_base::editor_globals::key_typed())
        || reovim_base::editor_globals::cmdline_star()>0) {
        crate::options::host::cmdline_unget_character(key);return 4;
    }
    if key==b'e' as i32 {
        let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
        let position=command_load::<i32>(line,3);
        *crate::completion::ex_getln_retired::c_reovim_cmdline_new_position()=if position==command_load::<i32>(line,2) { 99999 } else { position };
        let expression=crate::options::host::cmdline_expression_register();
        *state_field::<i32>(state,3)=expression;
        if expression==b'=' as i32 {
            *crate::options::host::text_lock().cast_mut()+=1;
            let text=crate::options::host::cmdline_expression_line();
            *crate::options::host::text_lock().cast_mut()-=1;
            if !text.is_null() {
                let length=bytes(text).len();
                reovim_realloc_cmdbuff(length as i32+1);
                let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
                *command_field::<i32>(line,2)=length as i32;
                ptr::copy_nonoverlapping(text,command_load::<*mut u8>(line,0),length+1);
                crate::allocation::xfree(text.cast());
                *command_field::<i32>(line,3)=(length as i32).min(*crate::completion::ex_getln_retired::c_reovim_cmdline_new_position());
                reovim_base::editor_globals::set_key_typed(false);
                reovim_redrawcmd();return 2;
            }
        }
        crate::options::host::completion_beep_flush();
        reovim_base::editor_globals::set_got_int(false);reovim_base::editor_globals::set_did_emsg(0);reovim_base::editor_globals::set_emsg_on_display(false);
        reovim_redrawcmd();return 1;
    }
    *state_field::<bool>(state,18)=true;
    3
});

/// Steps backward by one UTF-8 character/grapheme cluster inside `buf` starting from byte offset `pos`.
pub(crate) fn command_previous_char_offset(buf: &[u8], pos: usize) -> usize {
    if pos == 0 || pos > buf.len() {
        return pos;
    }
    let prev = pos - 1;
    prev.saturating_sub(crate::value::mbyte::utf_head_off_slice(buf, prev))
}

safe_export!(reovim_command_line_erase_chars, (state:*mut c_void) -> i32, {
    let delete = *crate::options::host::cmdline_delete_keys();
    let key=state_field::<i32>(state,3);
    if *key== *crate::options::host::cmdline_delete_keys().add(1) { *key=delete; }
    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let buffer=command_load::<*mut u8>(line,0);
    let position=command_field::<i32>(line,3);
    if *key==delete && *position!=command_load::<i32>(line,2) { *position+=1; }
    if *key==delete { *position+=crate::value::mbyte::reovim_mb_off_next(buffer,buffer.add(*position as usize)); }
    if *position>0 {
        let previous = *position;
        let line_len = command_load::<i32>(line, 2).max(0) as usize;
        let buf_slice = core::slice::from_raw_parts(buffer, line_len.max(previous as usize) + 1);
        let mut offset = command_previous_char_offset(buf_slice, previous as usize);
        if *key == 23 {
            while offset > 0 && matches!(buf_slice[offset], 9..=13 | 32) {
                offset = command_previous_char_offset(buf_slice, offset);
            }
            let class = crate::value::mbyte::retired::mb_get_class(buffer.add(offset));
            while offset > 0 && crate::value::mbyte::retired::mb_get_class(buffer.add(offset)) == class {
                offset = command_previous_char_offset(buf_slice, offset);
            }
            if crate::value::mbyte::retired::mb_get_class(buffer.add(offset)) != class {
                offset += crate::options::host::cluster_length(buffer.add(offset)) as usize;
            }
        }
        *position = offset as i32;
        let length=command_field::<i32>(line,2);
        *length-=previous-*position;
        ptr::copy(buffer.add(previous as usize),buffer.add(*position as usize),(*length-*position) as usize);
        *buffer.add(*length as usize)=0;
        if *length==0 {
            let search=state_field::<c_void>(state,8);
            let layout=crate::completion::ex_getln_retired::c_reovim_search_incstate_fields();
            *field::<crate::value::mbyte::Position>(search,*layout)=load(search,*layout.add(1));
            let old=field::<c_void>(search,*layout.add(3));
            let initial=field::<c_void>(search,*layout.add(8));
            let view=crate::completion::ex_getln_retired::c_reovim_search_view_fields();
            for index in 0..7 { let offset = *view.add(index*2+1);*field::<i32>(old,offset)=load(initial,offset); }
        }
        reovim_redrawcmd();
    } else if command_load::<i32>(line,2)==0 && *key!=23 && command_load::<*mut u8>(line,7).is_null() && state_load::<i32>(state,19)==0 {
        if reovim_base::editor_globals::exmode_active() || command_load::<i32>(line,5)==b'>' as i32 { return 1; }
        reovim_dealloc_cmdbuff();
        if !reovim_base::editor_globals::cmd_silent() && !crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) {
            reovim_base::editor_globals::set_msg_col(0);
            crate::options::host::message_character(b' ' as i32);
        }
        let search=state_field::<c_void>(state,8);
        let layout=crate::completion::ex_getln_retired::c_reovim_search_incstate_fields();
        *field::<crate::value::mbyte::Position>(search,*layout)=load(search,*layout.add(1));
        reovim_base::editor_globals::set_redraw_cmdline(true);
        return 3;
    }
    2
});
safe_export!(reovim_command_line_end_wildmenu, (state:*mut c_void,key_is_wild:bool,key:i32) -> (), {
    if reovim_cmdline_pum_active() {
        if key!= -1 {
            let deleting=core::slice::from_raw_parts(crate::options::host::cmdline_delete_keys(),3).contains(&key) || matches!(key,8 | 23 | 21);
            *state_field::<bool>(state,5)=state_load::<bool>(state,5) && !key_is_wild && !matches!(key,9 | 32)
                && (crate::options::retired::vim_isprintc(key) || deleting);
        }
        reovim_cmdline_pum_remove(key!= -1 && state_load(state,5));
    }
    let xp=state_field::<c_void>(state,6);
    if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)!= -1 { reovim_ExpandOne(xp,ptr::null_mut(),ptr::null_mut(),0,1); }
    *state_field::<bool>(state,20)=false;
    if !reovim_base::option_values::WILDMENU.get() || (key!= *crate::options::host::cmdline_history_keys() && key!= *crate::options::host::cmdline_history_keys().add(1)) { *field::<i32>(xp,crate::options::EXPAND_CONTEXT)=expand::NOTHING; }
    *state_field::<i32>(state,21)=0;
    reovim_wildmenu_cleanup(crate::completion::ex_getln_retired::c_reovim_cmdline_current());
});

fn command_copy_bounded(text: *const u8, length: usize) -> *mut u8 {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let mut count = 0;
        while count < length && *text.add(count) != 0 {
            count += 1;
        }
        let copied = crate::options::retired::xmalloc(length + 1);
        ptr::copy_nonoverlapping(text, copied, count);
        ptr::write_bytes(copied.add(count), 0, length + 1 - count);
        copied
    }
}
safe_export!(reovim_nextwild, (xp:*mut c_void,mode:i32,options:i32,escape:bool) -> i32, {
    let triggered=options & 0x10000!=0;
    let navigating=matches!(mode,4 | 5 | 11 | 12 | 13);
    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let runtime=crate::completion::retired::reovim_completion_runtime();
    if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)== -1 {
        crate::completion::retired::set_completion_search_origin(load(xp,crate::options::COMPLETION_PRESEARCH_OFFSET));
        if command_load::<i32>(line,13)!=0 && command_load::<i32>(line,11)==crate::options::COMPLETION_COMMAND_CONTEXT {
            reovim_set_cmd_context(xp,command_load(line,0),command_load(line,2),command_load(line,3),0);
        } else {
            *runtime.may_expand=options & 0x8000!=0;
            reovim_set_expand_context(xp);
            *runtime.may_expand=false;
        }
        if load::<i32>(xp,crate::options::EXPAND_CONTEXT)== *crate::options::host::completion_special_contexts().add(6) { crate::options::host::completion_lua_pattern(xp); }
        *runtime.show_tail=reovim_expand_showtail(xp);
    }
    let current=load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    if current==crate::options::EXPAND_UNSUCCESSFUL { crate::options::host::completion_beep_flush();return 1; }
    if current==expand::NOTHING { return 0; }
    let start=load::<*mut u8>(xp,crate::options::EXPAND_PATTERN).offset_from(command_load::<*mut u8>(line,0)) as i32;
    let position=command_load::<i32>(line,3);
    assert!(position>=start);
    *field::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH)=position as usize-start as usize;
    if triggered && current==crate::options::COMPLETION_COMMAND_CONTEXT && load::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH)==0 { return 0; }
    if !reovim_base::editor_globals::cmd_silent() && !triggered && !navigating && !crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) && !crate::upcalls_l6_ui::reovim_upcall_l6u_has(3) {
        crate::value::window::eval_retired::msg_puts(c"...".as_ptr().cast());crate::options::host::completion_ui_flush();
    }
    let selected=if navigating { reovim_ExpandOne(xp,ptr::null_mut(),ptr::null_mut(),0,mode) }
        else {
            let pattern=load::<*mut u8>(xp,crate::options::EXPAND_PATTERN);
            let length=load::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH);
            let temporary=if reovim_cmdline_fuzzy_completion_supported(xp) || current==expand::PATTERN_IN_BUF { command_copy_bounded(pattern,length) }
                else { reovim_addstar(pattern,length,current) };
            let flags=options | 0x02 | 0x10 | 0x40 | if escape { 0x80 } else { 0 } | if reovim_base::option_values::WILDIGNORECASE.get() { 0x100 } else { 0 };
            let original=command_copy_bounded(command_load::<*mut u8>(line,0).add(start as usize),length);
            let mut result=reovim_ExpandOne(xp,temporary,original,flags,mode);
            crate::allocation::xfree(temporary.cast());
            if !result.is_null() && mode == 7 {
                let length = load::<usize>(xp, crate::options::EXPAND_PATTERN_LENGTH);
                let buffer = if length == 0 {
                    &[]
                } else {
                    core::slice::from_raw_parts(
                        command_load::<*mut u8>(line, 0).add(start as usize),
                        length,
                    )
                };
                let prefix = buffer
                    .iter()
                    .position(|&b| matches!(b, b'*' | b'?'))
                    .unwrap_or(length);
                if bytes(result).len() < prefix {
                    crate::allocation::xfree(result.cast());
                    result = ptr::null_mut();
                }
            }
            result
        };
    let buffer=command_load::<*mut u8>(line,0);
    if !navigating && !buffer.is_null() {
        let original=crate::completion::retired::reovim_completion_original_slot();
        crate::allocation::xfree((*original).cast());
        *original=command_copy_bounded(buffer,command_load::<i32>(line,2) as usize);
    }
    if !selected.is_null() && !reovim_base::editor_globals::got_int() && options & 0x4000==0 {
        let length=bytes(selected).len();
        let difference=length as i32-load::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH) as i32;
        let old_length=command_load::<i32>(line,2);
        if old_length+difference+4>command_load::<i32>(line,1) {
            reovim_realloc_cmdbuff(old_length+difference+4);
            *field::<*mut u8>(xp,crate::options::EXPAND_PATTERN)=command_load::<*mut u8>(line,0).add(start as usize);
        }
        let position=command_load::<i32>(line,3);
        assert!(position<=command_load::<i32>(line,2));
        let buffer=command_load::<*mut u8>(line,0);
        ptr::copy(buffer.add(position as usize),buffer.add((position+difference) as usize),(old_length-position+1) as usize);
        ptr::copy(selected,buffer.add(start as usize),length);
        *command_field::<i32>(line,2)+=difference;
        *command_field::<i32>(line,3)+=difference;
    }
    reovim_redrawcmd();reovim_cursorcmd();
    if load::<i32>(xp,crate::options::EXPAND_CONTEXT)== *crate::options::host::completion_special_contexts().add(7) && selected.is_null() { return 0; }
    if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)<=0 && selected.is_null() { crate::options::host::completion_beep_flush(); }
    else if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)==1 && options & 0x4000==0 && !navigating { reovim_ExpandOne(xp,ptr::null_mut(),ptr::null_mut(),0,1); }
    crate::allocation::xfree(selected.cast());
    1
});

safe_export!(reovim_command_line_wildchar_complete, (state:*mut c_void) -> i32, {
    let mut options=0x08;
    let escape=state_load::<i32>(state,2)!=b'@' as i32;
    let key=state_load::<i32>(state,3);
    let clear_if_empty=key==crate::options::COMMAND_WILD_KEY;
    let values=core::slice::from_raw_parts(crate::options::host::cmdline_wildmode_values(),5);
    let noselect = reovim_base::option_values::WILDMENU.get() && *crate::options::host::cmdline_wildmode_flags() & values[4]!=0;
    let xp=state_field::<c_void>(state,6);
    if *crate::options::host::cmdline_wildmode_flags().add(state_load::<i32>(state,21) as usize) & values[3]!=0 { options|=0x1000; }
    let result;
    if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)>0 {
        let active = *crate::options::host::cmdline_wildmode_flags().add(state_load::<i32>(state,21) as usize);
        if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)>1 && !state_load::<bool>(state,20) && active & values[2]!=0 {
            reovim_showmatches(xp,false,true,noselect);reovim_redrawcmd();
            *state_field::<bool>(state,20)=true;
        }
        result=if active & values[0]!=0 { reovim_nextwild(xp,7,options,escape) }
            else if active & values[1]!=0 { reovim_nextwild(xp,4,options,escape) } else { 1 };
    } else {
        let longest = *crate::options::host::cmdline_wildmode_flags() & values[0]!=0;
        let list = *crate::options::host::cmdline_wildmode_flags() & values[2]!=0;
        let full = *crate::options::host::cmdline_wildmode_flags() & values[1]!=0;
        *state_field::<i32>(state,21)=0;
        if key== reovim_base::option_values::WILDCHAR.get() as i32 || key== reovim_base::option_values::WILDCHARM.get() as i32 || key==crate::options::COMMAND_WILD_KEY || key==26 {
            options|=0x8000;
            if key==crate::options::COMMAND_WILD_KEY { options|=0x10000; }
            let search=state_field::<c_void>(state,8);
            *field::<crate::value::mbyte::Position>(xp,crate::options::COMPLETION_PRESEARCH_OFFSET)=load(search,*crate::completion::ex_getln_retired::c_reovim_search_incstate_fields());
        }
        let before=command_load::<i32>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),3);
        result=if longest { reovim_nextwild(xp,7,options,escape) }
            else { if noselect || list { options|=0x4000; } reovim_nextwild(xp,3,options,escape) };
        if clear_if_empty && load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)<=0 { crate::options::host::cmdline_popup_check_clear(); }
        if reovim_base::editor_globals::got_int() {
            crate::options::host::completion_peek_character();reovim_base::editor_globals::set_got_int(false);
            reovim_ExpandOne(xp,ptr::null_mut(),ptr::null_mut(),0,1);
            *field::<i32>(xp,crate::options::EXPAND_CONTEXT)=expand::NOTHING;return 2;
        }
        if result==1 && load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)>if noselect { 0 } else { 1 } {
            if longest {
                let found=command_load::<i32>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),3)!=before;
                if list || (reovim_base::option_values::WILDMENU.get() && full) { reovim_showmatches(xp,reovim_base::option_values::WILDMENU.get(),list,true); }
                else if !found {
                    let list_next = *crate::options::host::cmdline_wildmode_flags().add(1) & values[2]!=0;
                    let full_next = *crate::options::host::cmdline_wildmode_flags().add(1) & values[1]!=0;
                    let noselect_next = *crate::options::host::cmdline_wildmode_flags().add(1) & values[4]!=0;
                    if list_next || (reovim_base::option_values::WILDMENU.get() && (full_next || noselect_next)) {
                        if full_next && !noselect_next { reovim_nextwild(xp,4,options,escape); }
                        else { reovim_showmatches(xp,reovim_base::option_values::WILDMENU.get(),list_next,noselect_next); }
                        if list_next { *state_field::<bool>(state,20)=true; }
                    }
                }
            } else if list || (reovim_base::option_values::WILDMENU.get() && (full || noselect)) {
                reovim_showmatches(xp,reovim_base::option_values::WILDMENU.get(),list,noselect);
            } else { crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(524288); }
            reovim_redrawcmd();
            if list { *state_field::<bool>(state,20)=true; }
        } else if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)== -1 { *field::<i32>(xp,crate::options::EXPAND_CONTEXT)=expand::NOTHING; }
    }
    let index=state_field::<i32>(state,21);
    if *index<3 { *index+=1; }
    if state_load::<i32>(state,3)==27 { *state_field::<bool>(state,18)=true; }
    if result==1 { 2 } else { 1 }
});

safe_export!(reovim_cmdpreview_open_buf, () -> *mut c_void, {
    let number = *crate::completion::ex_getln_retired::c_reovim_cmdpreview_buffer_number();
    let mut buffer=if number!=0 { crate::value::window::reovim_buflist_findnr(number) } else { ptr::null_mut() };
    if buffer.is_null() {
        let mut error=crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};
        let created=crate::options::host::cmdpreview_create_buffer(false,true,&mut error);
        if error.kind!= -1 { return ptr::null_mut(); }
        buffer=crate::value::window::reovim_buflist_findnr(created as i32);
    }
    if buffer == curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr) { return ptr::null_mut(); }
    let mut save=[0usize; 128];
    crate::options::host::cmdpreview_prepare_buffer(save.as_mut_ptr().cast(),buffer);
    let renamed=crate::options::host::cmdpreview_rename_buffer(c"[Preview]".as_ptr().cast());
    crate::options::host::cmdpreview_restore_buffer(save.as_mut_ptr().cast());
    if renamed==0 { return ptr::null_mut(); }
    crate::options::host::cmdpreview_prepare_buffer(save.as_mut_ptr().cast(),buffer);
    crate::value::window::reovim_buf_clear();
    let mut current = curbuf_live_mut().expect("curbuf is non-null");
    current.write(buf::MODIFIABLE, 1);
    current.write(buf::UNDOLEVELS, -1);
    current.write(buf::TEXTWIDTH, 0);
    crate::options::host::cmdpreview_restore_buffer(save.as_mut_ptr().cast());
    *crate::completion::ex_getln_retired::c_reovim_cmdpreview_buffer_number() =
        LiveBuffer::from_raw(buffer).map_or(0, LiveBuffer::number);
    buffer
});
safe_export!(reovim_cmdpreview_open_win, (buffer:*mut c_void) -> *mut c_void, {
    let saved = curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr);
    if crate::value::window::reovim_win_split(reovim_base::option_values::CMDWINHEIGHT.get() as i32,crate::value::window::SPLIT_BOTTOM)==0 { return ptr::null_mut(); }
    let preview = curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr);
    let mut error=crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};
    let mut tried=[0usize; 16];
    crate::options::host::command_try_enter(tried.as_mut_ptr().cast());
    let buf_num = LiveBuffer::from_raw(buffer).map_or(0, LiveBuffer::number);
    let result=crate::value::window::reovim_do_buffer_ext(crate::options::CMDPREVIEW_GOTO_BUFFER,crate::options::CMDPREVIEW_FIRST_BUFFER,1,buf_num,0);
    crate::options::host::command_try_leave(tried.as_mut_ptr().cast(),&mut error);
    if error.kind!= -1 || result==0 { crate::options::host::command_clear_error(&mut error);return ptr::null_mut(); }
    if let Some(mut current) = curwin_live_mut() {
        current.write(win::CURSORLINE, 0);
        current.write(win::CURSORCOLUMN, 0);
        current.write(win::SPELL, 0);
        *field::<i32>(current.as_ptr(), crate::options::CMDPREVIEW_FOLD_ENABLED) = 0;
    }
    crate::value::window::reovim_win_enter_ext(saved,crate::options::CMDPREVIEW_ENTER_FLAGS);
    preview
});
safe_export!(reovim_cmdpreview_close_win, () -> (), {
    let number = *crate::completion::ex_getln_retired::c_reovim_cmdpreview_buffer_number();
    let buffer=if number!=0 { crate::value::window::reovim_buflist_findnr(number) } else { ptr::null_mut() };
    if !buffer.is_null() { crate::value::window::reovim_close_windows(buffer,false); }
});

#[repr(C)]
struct PreviewVector {
    size: usize,
    capacity: usize,
    items: *mut u8,
}

impl PreviewVector {
    fn push_raw(&mut self, src: *const u8, item_size: usize) {
        // SAFETY: `self` is a valid `kvec_t`-layout vector with element stride `item_size`,
        // and `src` points to `item_size` initialized bytes (or a `Copy` C-ABI value).
        unsafe {
            if self.size == self.capacity {
                let capacity = if self.capacity == 0 {
                    8
                } else {
                    self.capacity * 2
                };
                let items = crate::options::retired::xmalloc(capacity * item_size);
                if self.size != 0 {
                    ptr::copy_nonoverlapping(self.items, items, self.size * item_size);
                }
                crate::allocation::xfree(self.items.cast());
                self.items = items;
                self.capacity = capacity;
            }
            ptr::copy_nonoverlapping(src, self.items.add(self.size * item_size), item_size);
            self.size += 1;
        }
    }

    fn push_bytes(&mut self, src: &[u8]) {
        self.push_raw(src.as_ptr(), src.len());
    }

    fn push_typed<T: Copy>(&mut self, value: T) {
        self.push_raw((&raw const value).cast::<u8>(), core::mem::size_of::<T>());
    }
}
fn preview_copy_view(window: *mut c_void, view: *mut c_void, restore: bool) {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let layout = crate::completion::ex_getln_retired::c_reovim_search_view_fields();
        for index in 0..7 {
            let win_offset = *layout.add(index * 2);
            let saved_offset = *layout.add(index * 2 + 1);
            if restore {
                *field::<i32>(window, win_offset) = load(view, saved_offset);
            } else {
                *field::<i32>(view, saved_offset) = load(window, win_offset);
            }
        }
    }
}
safe_export!(reovim_cmdpreview_prepare, (info:*mut c_void) -> (), {
    let layout=crate::completion::ex_getln_retired::c_reovim_cmdpreview_state_layout();
    let buffers=field::<PreviewVector>(info,*layout);
    let windows=field::<PreviewVector>(info,*layout.add(1));
    buffers.write(PreviewVector{size:0,capacity:0,items:ptr::null_mut()});
    windows.write(PreviewVector{size:0,capacity:0,items:ptr::null_mut()});
    let mut seen=std::collections::HashSet::new();
    for window in windows_live_iter() {
        let Some(buffer) = window.buffer() else { continue; };
        let buffer_ptr = buffer.as_ptr();
        if buffer.number() != *crate::completion::ex_getln_retired::c_reovim_cmdpreview_buffer_number() {
            if seen.insert(buffer_ptr as usize) {
                let mut storage=[0usize; 128];let saved=storage.as_mut_ptr().cast::<c_void>();
                *field::<*mut c_void>(saved,*layout.add(14))=buffer_ptr;
                *field::<i32>(saved,*layout.add(15))=buffer.modifiable();
                *field::<i64>(saved,*layout.add(16))=buffer.read(buf::UNDOLEVELS);
                *field::<i32>(saved,*layout.add(17))=buffer.changed();
                *field::<crate::value::mbyte::Position>(saved,*layout.add(18))=buffer.read(buf::OP_START);
                *field::<crate::value::mbyte::Position>(saved,*layout.add(19))=buffer.read(buf::OP_END);
                *field::<i64>(saved,*layout.add(20))=buffer.read(buf::CHANGEDTICK);
                reovim_cmdpreview_save_undo(field(saved,*layout.add(21)),buffer_ptr);
                (*buffers).push_bytes(core::slice::from_raw_parts(saved.cast::<u8>(), *layout.add(5)));
                crate::options::host::cmdpreview_clear_undo(buffer_ptr);
                if let Some(mut buf_mut) = LiveBufferMut::from_raw(buffer_ptr) {
                    buf_mut.write(buf::UNDOLEVELS, i32::MAX as i64);
                }
            }
            let mut storage=[0usize; 128];let saved=storage.as_mut_ptr().cast::<c_void>();
            *field::<*mut c_void>(saved,*layout.add(22))=window.as_ptr();
            *field::<crate::value::mbyte::Position>(saved,*layout.add(23))=window.read(win::CURSOR);
            preview_copy_view(window.as_ptr(),field(saved,*layout.add(24)),false);
            *field::<i32>(saved,*layout.add(25))=window.read(win::CURSORLINE);
            *field::<i32>(saved,*layout.add(26))=window.read(win::CURSORCOLUMN);
            (*windows).push_bytes(core::slice::from_raw_parts(saved.cast::<u8>(), *layout.add(6)));
            if let Some(mut win_mut) = LiveWindowMut::from_raw(window.as_ptr()) {
                win_mut.write(win::CURSORLINE, 0);
                win_mut.write(win::CURSORCOLUMN, 0);
            }
        }
    }
    drop(seen);
    *field::<bool>(info,*layout.add(2)) = reovim_base::option_values::HLSEARCH.get();
    ptr::copy_nonoverlapping(crate::options::host::cmdpreview_modifiers().cast::<u8>(),field(info,*layout.add(3)),*layout.add(7));
    crate::value::window::reovim_win_size_save(field(info,*layout.add(4)));
    crate::options::host::cmdpreview_save_search();
    reovim_base::option_values::HLSEARCH.set(false);
    *field::<i32>(crate::options::host::cmdpreview_modifiers(),*layout.add(11))=0;
    *field::<i32>(crate::options::host::cmdpreview_modifiers(),*layout.add(12))=0;
    *field::<i32>(crate::options::host::cmdpreview_modifiers(),*layout.add(13))|=crate::options::CMDPREVIEW_NO_SWAP;
    crate::options::host::undo_sync(true);
});
safe_export!(reovim_cmdpreview_restore_state, (info:*mut c_void) -> (), {
    let layout=crate::completion::ex_getln_retired::c_reovim_cmdpreview_state_layout();
    let buffers=field::<PreviewVector>(info,*layout);
    let undo_layout=crate::completion::ex_getln_retired::c_reovim_preview_undo_fields();
    for index in 0..(*buffers).size {
        let saved=(*buffers).items.add(index * *layout.add(5)).cast::<c_void>();
        let buffer=load::<*mut c_void>(saved,*layout.add(14));
        if let Some(mut buf_mut) = LiveBufferMut::from_raw(buffer) {
            buf_mut.write(buf::CHANGED, load(saved,*layout.add(17)));
        }
        crate::options::host::cmdpreview_clear_marks(buffer,crate::completion::ex_getln_retired::c_reovim_cmdpreview_namespace() as u32,0,0,i32::MAX,i32::MAX);
        let undo=field::<c_void>(saved,*layout.add(21));
        if load::<i32>(buffer,*undo_layout.add(7*3))!=load::<i32>(undo,*undo_layout.add(7*3+1)) {
            let current=load::<*mut c_void>(buffer,*undo_layout.add(3*3));
            let mut header=if current.is_null() { load(buffer,*undo_layout.add(2*3)) } else { current };
            let mut count=0;
            while !header.is_null() { header=load(header,crate::options::CMDPREVIEW_UNDO_NEXT);count+=1; }
            let mut context=[0usize; 128];
            crate::options::host::cmdpreview_prepare_buffer(context.as_mut_ptr().cast(),buffer);
            if curbuf_live().is_some_and(|b| !b.read(buf::UNDO_SYNCED)) { crate::options::host::undo_sync(true); }
            if !crate::options::retired::u_undo_and_forget(count,false) { std::process::abort(); }
            crate::options::host::cmdpreview_restore_buffer(context.as_mut_ptr().cast());
        }
        crate::options::host::cmdpreview_free_blocks(buffer);
        reovim_cmdpreview_restore_undo(undo,buffer);
        let tick=load::<i64>(saved,*layout.add(20));
        let old_tick = LiveBuffer::from_raw(buffer).map_or(0, |b| b.read(buf::CHANGEDTICK));
        if tick != old_tick { crate::value::window::reovim_buf_set_changedtick(buffer,tick); }
        if let Some(mut buf_mut) = LiveBufferMut::from_raw(buffer) {
            buf_mut.write(buf::OP_START, load(saved,*layout.add(18)));
            buf_mut.write(buf::OP_END, load(saved,*layout.add(19)));
            buf_mut.write(buf::UNDOLEVELS, load(saved,*layout.add(16)));
            buf_mut.write(buf::MODIFIABLE, load(saved,*layout.add(15)));
        }
    }
    let windows=field::<PreviewVector>(info,*layout.add(1));
    for index in 0..(*windows).size {
        let saved=(*windows).items.add(index * *layout.add(6)).cast::<c_void>();
        let window=load::<*mut c_void>(saved,*layout.add(22));
        if let Some(mut win_mut) = LiveWindowMut::from_raw(window) {
            win_mut.write(win::CURSOR, load(saved,*layout.add(23)));
            preview_copy_view(window,field(saved,*layout.add(24)),true);
            win_mut.write(win::CURSORLINE, load(saved,*layout.add(25)));
            win_mut.write(win::CURSORCOLUMN, load(saved,*layout.add(26)));
        }
        crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(window);
    }
    ptr::copy_nonoverlapping(field::<u8>(info,*layout.add(3)),crate::options::host::cmdpreview_modifiers().cast(),*layout.add(7));
    reovim_base::option_values::HLSEARCH.set(load::<bool>(info,*layout.add(2)));
    crate::options::host::cmdpreview_restore_search();
    let view=field::<crate::garray::GArray>(info,*layout.add(4));
    crate::value::window::reovim_win_size_restore(view);
    crate::garray::reovim_ga_clear(view);
    crate::allocation::xfree((*windows).items.cast());
    crate::allocation::xfree((*buffers).items.cast());
});

safe_export!(reovim_cmdpreview_may_show, (_state:*mut c_void) -> bool, {
    let mut command_storage=[0usize; 128];
    let mut parsed_storage=[0usize; 128];
    let command=command_storage.as_mut_ptr().cast::<c_void>();
    let parsed=parsed_storage.as_mut_ptr().cast::<c_void>();
    let mut text=copy_text(command_load(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),0));
    let mut message=ptr::null();
    reovim_base::editor_globals::add_emsg_off(1);
    let valid=crate::options::host::cmdpreview_parse(&mut text,command,parsed,&mut message);
    reovim_base::editor_globals::add_emsg_off(-(1));
    if !valid { crate::allocation::xfree(text.cast());return false; }
    let layout=crate::completion::ex_getln_retired::c_reovim_cmdpreview_dispatch_layout();
    let flags=load::<u32>(command,*layout);
    if flags & crate::options::CMDPREVIEW_PREVIEW_FLAG==0 {
        crate::options::retired::undo_cmdmod(field(parsed,*layout.add(3)));
        crate::allocation::xfree(text.cast());return false;
    }
    reovim_cursorcmd();reovim_cmdline_ui_flush();
    let first=field::<i32>(command,*layout.add(1));let last=field::<i32>(command,*layout.add(2));
    if flags & crate::options::CMDPREVIEW_RANGE_FLAG!=0 && *first>*last { ptr::swap(first,last); }
    let mut saved_storage=[0usize; 128];
    let saved=saved_storage.as_mut_ptr().cast::<c_void>();
    let mut split = reovim_base::option_values::INCCOMMAND.first_byte()==b's';
    let mut buffer=ptr::null_mut();let mut window=ptr::null_mut();
    reovim_base::editor_globals::adjust_emsg_silent(1);reovim_base::editor_globals::add_msg_silent(1);
    crate::options::host::cmdpreview_block_events();
    reovim_cmdpreview_prepare(saved);
    if split {
        buffer=reovim_cmdpreview_open_buf();
        if buffer.is_null() {
            let value=crate::options::OptionValue{kind:2,data:crate::options::OptionData{string:crate::options::OptionString{data:c"nosplit".as_ptr().cast_mut().cast(),size:7}}};
            crate::options::reovim_set_option_direct(crate::options::CMDPREVIEW_OPTION_INDEX,value,0,crate::options::NO_SCRIPT_ID);
            split=false;
        }
    }
    let namespace=crate::completion::ex_getln_retired::c_reovim_cmdpreview_namespace_slot();
    if *namespace==0 { *namespace=crate::options::host::cmdpreview_create_namespace(crate::decoration::ApiString{data:ptr::null_mut(),size:0}) as i32; }
    *crate::options::host::preview_active().cast_mut()=true;
    let mut error=crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};
    let mut tried=[0usize; 16];
    crate::options::host::command_try_enter(tried.as_mut_ptr().cast());
    let mut preview=crate::options::retired::execute_cmd(command,parsed,true);
    crate::options::host::command_try_leave(tried.as_mut_ptr().cast(),&mut error);
    if error.kind!= -1 { crate::options::host::command_clear_error(&mut error);preview=0; }
    if split && preview==2 {
        window=reovim_cmdpreview_open_win(buffer);
        if window.is_null() { preview=1; }
    }
    if preview!=0 {
        let disabled = reovim_base::editor_globals::redrawing_disabled();
        reovim_base::editor_globals::set_redrawing_disabled(0);
        crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
        reovim_base::editor_globals::set_redrawing_disabled(disabled);
    }
    if split && preview==2 && !window.is_null() { reovim_cmdpreview_close_win(); }
    reovim_cmdpreview_restore_state(saved);
    crate::options::host::cmdpreview_unblock_events();
    reovim_base::editor_globals::add_msg_silent(-(1));reovim_base::editor_globals::adjust_emsg_silent(-(1));
    reovim_redrawcmdline();
    crate::allocation::xfree(text.cast());
    preview!=0
});

safe_export!(reovim_getcmdline_prompt, (first:i32,prompt:*const u8,highlight:i32,expand:i32,argument:*const u8,callback:crate::value::Callback,one_key:bool,mouse_used:*mut bool) -> *mut u8, {
    let saved_column = reovim_base::editor_globals::msg_col();
    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let mut storage=[0usize; 128];
    let saved=storage.as_mut_ptr().cast::<c_void>();
    let restore = !command_load::<*mut u8>(line,0).is_null();
    if restore { ptr::copy_nonoverlapping(line.cast::<u8>(),saved.cast::<u8>(),crate::options::CMDLINE_STRUCTURE_SIZE); }
    ptr::write_bytes(line.cast::<u8>(),0,crate::options::CMDLINE_STRUCTURE_SIZE);
    if restore { *command_field::<*mut c_void>(line,19)=saved; }
    let sequence=crate::completion::ex_getln_retired::c_reovim_cmdline_prompt_sequence();
    *command_field::<u32>(line,15) = *sequence;*sequence=(*sequence).wrapping_add(1);
    *command_field::<*const u8>(line,7)=prompt;
    *command_field::<i32>(line,8)=highlight;
    *command_field::<i32>(line,11)=expand;
    *command_field::<*const u8>(line,12)=argument;
    *command_field::<i32>(line,13)=i32::from(first==b'@' as i32);
    *command_field::<crate::value::Callback>(line,16)=callback;
    *command_field::<bool>(line,23)=one_key;
    *command_field::<*mut bool>(line,24)=mouse_used;
    let silent = reovim_base::editor_globals::cmd_silent();
    let message_silent = reovim_base::editor_globals::msg_silent();
    reovim_base::editor_globals::set_msg_silent(0);reovim_base::editor_globals::set_cmd_silent(false);
    let result=reovim_command_line_enter(first,1,0,false);
    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    *command_field::<i32>(line,22)=0;
    if restore { ptr::copy_nonoverlapping(saved.cast::<u8>(),line.cast::<u8>(),crate::options::CMDLINE_STRUCTURE_SIZE); }
    reovim_base::editor_globals::set_msg_silent(message_silent);reovim_base::editor_globals::set_cmd_silent(silent);
    if !command_load::<*mut u8>(line,0).is_null() { reovim_base::editor_globals::set_msg_col(saved_column); }
    result
});

safe_export!(reovim_ui_ext_cmdline_block_append, (indent:usize,line:*const u8) -> (), {
    use crate::decoration::{ApiArray,ApiData,ApiObject,ApiString};
    let length=bytes(line).len();
    let text=crate::options::retired::xmalloc(indent+length+1);
    ptr::write_bytes(text,b' ',indent);
    ptr::copy_nonoverlapping(line,text.add(indent),length+1);
    let mut item=ApiArray{size:0,capacity:0,items:ptr::null_mut()};
    let item_vec = (&raw mut item).cast::<PreviewVector>();
    (*item_vec).push_typed(ApiObject{kind:2,data:ApiData{integer:0}});
    (*item_vec).push_typed(ApiObject{kind:4,data:ApiData{string:ApiString{data:text,size:indent+length}}});
    (*item_vec).push_typed(ApiObject{kind:2,data:ApiData{integer:0}});
    let mut content=ApiArray{size:0,capacity:0,items:ptr::null_mut()};
    let content_vec = (&raw mut content).cast::<PreviewVector>();
    (*content_vec).push_typed(ApiObject{kind:5,data:ApiData{array:item}});
    let block=crate::completion::ex_getln_retired::c_reovim_cmdline_block();
    (*block.cast::<PreviewVector>()).push_typed(ApiObject{kind:5,data:ApiData{array:content}});
    if (*block).size>1 { crate::options::retired::ui_call_cmdline_block_append(content); }
    else { crate::options::retired::ui_call_cmdline_block_show(*block); }
});

pub use crate::value::abi_types::{CommandExprAst, CommandExprError};
#[repr(C)]
#[derive(Clone, Copy)]
struct CommandParserLine {
    data: *const u8,
    size: usize,
    allocated: bool,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct CommandParserChunk {
    line: usize,
    start: usize,
    end: usize,
    group: *const u8,
}
#[repr(C)]
struct CommandParserColors {
    size: usize,
    capacity: usize,
    items: *mut CommandParserChunk,
    inline: [CommandParserChunk; 16],
}
fn command_color_push(vector: &mut PreviewVector, start: i32, end: i32, highlight: i32) {
    vector.push_typed(CommandColor {
        start,
        end,
        highlight,
    });
}
safe_export!(reovim_color_expr_cmdline, (line:*const c_void,colored:*mut c_void) -> (), {
    let text=command_load::<*const u8>(line.cast_mut(),0);
    let mut lines=[CommandParserLine{data:text,size:bytes(text).len(),allocated:false},CommandParserLine{data:ptr::null(),size:0,allocated:false}];
    let mut current=lines.as_mut_ptr();
    let empty=CommandParserChunk{line:0,start:0,end:0,group:ptr::null()};
    let mut colors=CommandParserColors{size:0,capacity:16,items:ptr::null_mut(),inline:[empty;16]};
    colors.items=colors.inline.as_mut_ptr();
    let mut storage=[0usize; 256];
    let state=storage.as_mut_ptr().cast::<c_void>();
    crate::options::retired::cmdline_expression_parser_init(state,(&mut current as *mut *mut CommandParserLine).cast(),(&mut colors as *mut CommandParserColors).cast());
    let ast=crate::options::retired::viml_pexpr_parse(state,crate::options::CMDLINE_EXPRESSION_FLAGS);
    crate::options::retired::viml_pexpr_free_ast(ast);
    crate::options::retired::viml_parser_destroy(state);
    let output=&mut *field::<PreviewVector>(colored,crate::options::CMDLINE_COLORED_VECTOR);
    output.capacity=colors.size;
    output.items=crate::allocation::xrealloc(output.items.cast(),colors.size*core::mem::size_of::<CommandColor>()).cast();
    let mut previous=0;
    for index in 0..colors.size {
        let chunk=colors.items.add(index).read();
        assert!(chunk.start<i32::MAX as usize);assert!(chunk.end<i32::MAX as usize);
        if chunk.start!=previous { command_color_push(output,previous as i32,chunk.start as i32,0); }
        let highlight=crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_name2id_len(chunk.group,bytes(chunk.group).len());
        command_color_push(output,chunk.start as i32,chunk.end as i32,highlight);
        previous=chunk.end;
    }
    let length=command_load::<i32>(line.cast_mut(),2);
    if previous<length as usize { command_color_push(output,previous as i32,length,0); }
    if colors.items!=colors.inline.as_mut_ptr() { crate::allocation::xfree(colors.items.cast()); }
});

#[allow(clippy::too_many_arguments)] // Native diagnostic formatter requires these independent arguments.
fn command_color_error(
    kind: i32,
    index: i32,
    start: i64,
    end: i64,
    previous: i64,
    length: i32,
    message: *const u8,
) {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        reovim_base::editor_globals::set_msg_scroll(1);
        crate::options::host::message_character(10);
        use crate::message::FormatArg::{Signed, Str};
        const HLF_E: i32 = 6;
        let (format, args): (&core::ffi::CStr, &[crate::message::FormatArg]) = match kind {
            0 => (
                c"%s",
                &[Str(c"E5400: Callback should return list".as_ptr().cast())],
            ),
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
            7 => (
                c"E5407: Callback has thrown an exception: %s",
                &[Str(message)],
            ),
            8 => (
                c"E5408: Unable to get g:Nvim_color_cmdline callback: %s",
                &[Str(message)],
            ),
            _ => (c"E685: Internal error: %s", &[Str(message)]),
        };
        crate::message::smsg_fmt(HLF_E, format.as_ptr().cast(), args);
    }
}
safe_export!(reovim_color_cmdline, (line:*mut c_void) -> bool, {
    use crate::value::{Value,Payload,Callback,CallbackPayload};
    let colored=command_field::<c_void>(line,17);
    let cache=field::<*mut u8>(colored,crate::options::CMDLINE_COLOR_CACHE_TEXT);
    let prompt=command_load::<u32>(line,15);
    let text=command_load::<*mut u8>(line,0);
    if load::<u32>(colored,crate::options::CMDLINE_COLOR_CACHE_PROMPT)==prompt && !(*cache).is_null() && bytes(*cache)==bytes(text) { return true; }
    let colors=field::<PreviewVector>(colored,crate::options::CMDLINE_COLORED_VECTOR);
    (*colors).size=0;
    if text.is_null() || *text==0 { crate::allocation::xfree((*cache).cast());*cache=ptr::null_mut();return true; }
    let mut arg=Value{kind:2,lock:0,data:Payload{string:text}};
    let mut value=Value{kind:0,lock:0,data:Payload{number:0}};
    let mut allocated=false;
    let mut callback=Callback{data:CallbackPayload{pointer:ptr::null_mut()},kind:0};
    let mut free_callback=false;
    let mut error=crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};
    let mut error_kind=9;
    let mut failed=false;
    let previous=crate::options::host::cmdline_color_previous_prompt();
    let errors=crate::options::host::cmdline_color_previous_errors();
    'work: {
        if prompt!= *previous { *errors=0;*previous=prompt; }
        else if *errors>=crate::options::host::cmdline_color_error_limit() { break 'work; }
        callback=command_load(line,16);
        if callback.kind!=0 { assert!(command_load::<i32>(line,13)!=0); }
        else if command_load::<i32>(line,5)==58 {
            let mut tried=[0usize; 16];
            crate::options::host::command_try_enter(tried.as_mut_ptr().cast());
            error_kind=8;
            let ok=crate::value::reovim_tv_dict_get_callback(crate::options::host::cmdline_color_global_dictionary(),c"Nvim_color_cmdline".as_ptr().cast(),18,&mut callback);
            crate::options::host::command_try_leave(tried.as_mut_ptr().cast(),&mut error);
            free_callback=true;
            if error.kind!= -1 || !ok { failed=true;break 'work; }
        } else if command_load::<i32>(line,5)==61 { reovim_color_expr_cmdline(line,colored); }
        if callback.kind==0 { break 'work; }
        let text=command_load::<*mut u8>(line,0);
        let length=command_load::<i32>(line,2);
        if *text.add(length as usize)!=0 {
            allocated=true;
            arg.data.string=crate::allocation::xmemdupz(text.cast(), length as usize);
        }
        *crate::completion::ex_getln_retired::c_reovim_cmdline_color_interrupted()=false;
        let mut tried=[0usize; 16];
        crate::options::host::command_try_enter(tried.as_mut_ptr().cast());
        error_kind=7;
        let column = reovim_base::editor_globals::msg_col();
        reovim_base::editor_globals::add_msg_silent(1);
        let ok = crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_call(
            &mut callback,
            1,
            &mut arg,
            &mut value,
        );
        reovim_base::editor_globals::add_msg_silent(-1);
        reovim_base::editor_globals::set_msg_col(column);
        if reovim_base::editor_globals::got_int() { *crate::completion::ex_getln_retired::c_reovim_cmdline_color_interrupted()=true; }
        crate::options::host::command_try_leave(tried.as_mut_ptr().cast(),&mut error);
        if error.kind!= -1 || !ok { failed=true;break 'work; }
        let value_ref = TypvalRef::from_ref(&value);
        if value_ref.kind() != TypvalKind::List { command_color_error(0,0,0,0,0,0,ptr::null());failed=true;break 'work; }
        let Some(list_ptr) = value_ref.as_list_ptr() else { break 'work; };
        let Some(list_ref) = ListRef::from_ptr(list_ptr) else { break 'work; };
        let mut previous=0i64;
        for (idx, item) in list_ref.iter().enumerate() {
            let index = idx as i32;
            if item.kind() != TypvalKind::List { command_color_error(1,index,0,0,0,0,ptr::null());failed=true;break 'work; }
            let chunk_ref = item.as_list_ptr().and_then(|p| ListRef::from_ptr(p));
            let count = chunk_ref.map_or(0, |c| c.len());
            if count!=3 { command_color_error(2,index,0,0,0,count,ptr::null());failed=true;break 'work; }
            let mut chunk_iter = chunk_ref.expect("count == 3 implies non-null chunk").iter();
            let (Some(first_tv), Some(second_tv), Some(third_tv)) = (chunk_iter.next(), chunk_iter.next(), chunk_iter.next()) else {
                failed = true;
                break 'work;
            };
            let Some(start) = first_tv.get_number_checked() else { failed=true;break 'work; };
            let length=command_load::<i32>(line,2);
            if !(previous<=start && start<length as i64) { command_color_error(3,index,start,0,previous,length,ptr::null());failed=true;break 'work; }
            let text=command_load::<*mut u8>(line,0);
            if *crate::options::host::cmdline_color_utf8_lengths().add(*text.add(start as usize) as usize)==0 { command_color_error(5,index,start,0,0,0,ptr::null());failed=true;break 'work; }
            if start!=previous { command_color_push(&mut *colors,previous as i32,start as i32,0); }
            let Some(end) = second_tv.get_number_checked() else { failed=true;break 'work; };
            if !(start<end && end<=length as i64) { command_color_error(4,index,start,end,0,length,ptr::null());failed=true;break 'work; }
            if end<length as i64 && *crate::options::host::cmdline_color_utf8_lengths().add(*text.add(end as usize) as usize)==0 { command_color_error(6,index,0,end,0,0,ptr::null());failed=true;break 'work; }
            previous=end;
            let mut number=[0u8;65];
            let Some(group) = third_tv.to_cstr_ptr(&mut number) else { failed=true;break 'work; };
            let highlight=crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_name2id_len(group,bytes(group).len());
            command_color_push(&mut *colors,start as i32,end as i32,highlight);
        }
        let length=command_load::<i32>(line,2);
        if previous<length as i64 { command_color_push(&mut *colors,previous as i32,length,0); }
        *errors=0;break 'work;
    }
    if failed {
        if error.kind!= -1 { command_color_error(error_kind,0,0,0,0,0,error.message);crate::options::host::command_clear_error(&mut error); }
        *errors+=1;(*colors).size=0;
        reovim_redrawcmdline();
    }
    assert!(error.kind== -1);
    if free_callback { crate::options::host::callback_free(&mut callback); }
    crate::allocation::xfree((*cache).cast());
    *field::<u32>(colored,crate::options::CMDLINE_COLOR_CACHE_PROMPT)=command_load(line,15);
    *cache=if allocated { arg.data.string } else {
        let length=command_load::<i32>(line,2) as usize;
        crate::allocation::xmemdupz(command_load::<*mut u8>(line,0).cast(), length)
    };
    TypvalMut::from_mut(&mut value).clear();
    !failed
});

safe_export!(reovim_may_do_command_line_next_incsearch, (first:i32,count:i32,state:*mut c_void,next:bool) -> i32, {
    use crate::value::mbyte::Position;
    crate::search::patterns::reovim_save_last_search_pattern();
    let mut skip=0;let mut length=0;let mut delimiter=0;
    if !reovim_do_incsearch_highlighting(first,&mut delimiter,state,&mut skip,&mut length) {
        crate::search::patterns::reovim_restore_last_search_pattern();return 1;
    }
    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let text=command_load::<*mut u8>(line,0);
    if length==0 && *text.add(skip as usize)==0 {
        crate::search::patterns::reovim_restore_last_search_pattern();return 0;
    }
    crate::options::host::search_busy_start();crate::options::host::completion_ui_flush();
    let pattern=if delimiter== *text.add(skip as usize) as i32 {
        let pattern=crate::options::retired::last_search_pattern();
        if pattern.is_null() { crate::search::patterns::reovim_restore_last_search_pattern();return 0; }
        length=crate::options::retired::last_search_pattern_len() as i32;
        pattern
    } else { text.add(skip as usize) };
    let mut backslash=false;
    if length>2 && first== *pattern.add(length as usize-1) as i32 {
        length-=1;
        if *pattern.add(length as usize-1)==b'\\' { *pattern.add(length as usize-1)=first as u8;backslash=true; }
    }
    let offsets=crate::completion::ex_getln_retired::c_reovim_search_incstate_fields();
    let start=field::<Position>(state,*offsets.add(6));
    let end=field::<Position>(state,*offsets.add(7));
    let mut position=if next { end.read() } else { start.read() };
    let mut flags=0x80;
    if next {
        if ((*start).line,(*start).col)<((*end).line,(*end).col) { crate::options::host::cmdline_position_decrease(&mut position); }
        flags+=0x1000;
    }
    if !reovim_base::option_values::HLSEARCH.get() { flags+=0x400; }
    reovim_base::editor_globals::add_emsg_off(1);
    let saved = *pattern.add(length as usize);*pattern.add(length as usize)=0;
    let found=crate::search::patterns::reovim_searchit(curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr),curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr),&mut position,ptr::null_mut(),if next { 1 } else { -1 },pattern,length as usize,count,flags,0,ptr::null_mut());
    reovim_base::editor_globals::add_emsg_off(-(1));
    *pattern.add(length as usize)=saved;
    if backslash { *pattern.add(length as usize-1)=b'\\'; }
    crate::options::host::search_busy_stop();
    if found!=0 {
        let search=field::<Position>(state,*offsets);
        search.write(start.read());end.write(position);start.write(position);
        if !next && first!=b'?' as i32 { search.write(position);crate::options::host::cmdline_position_decrease(search); }
        else if next && first==b'?' as i32 { search.write(position);crate::options::host::cmdline_position_increase(search); }
        if (position.line,position.col)<((*search).line,(*search).col) && next {
            search.write(position);
            if first==b'?' as i32 { crate::options::host::cmdline_position_increase(search); } else { crate::options::host::cmdline_position_decrease(search); }
        }
        reovim_set_search_match(end);
        let win_ptr = {
            let mut win = curwin_live_mut().expect("curwin is non-null");
            win.write(win::CURSOR, start.read());
            win.as_ptr()
        };
        crate::options::host::search_changed_line(win_ptr);crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(win_ptr);crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(win_ptr);
        reovim_base::editor_globals::set_highlight_match(1);
        preview_copy_view(win_ptr,field(state,*offsets.add(3)),false);
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(win_ptr, 40);
        crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
        reovim_base::editor_globals::set_highlight_match(0);
        reovim_redrawcmdline();
        curwin_live_mut().expect("curwin is non-null").write(win::CURSOR, end.read());
    } else { crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(64); }
    crate::search::patterns::reovim_restore_last_search_pattern();
    0
});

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
fn set_one_cmd_context(xp: &mut Expand, line: &CStr) -> Option<usize> {
    use crate::completion::user_context::usercmd_retired as excmd;
    let text = line.to_bytes();
    *xp = Expand::initial();
    xp.line = line.as_ptr().cast();
    let start = skip_leading_cmd_chars(text);
    xp.complete(expand::COMMANDS, line, start);
    // Only a comment, or nothing at all, can end the search before and after the range.
    match text.get(start) {
        None => return None,
        Some(b'"') => {
            xp.context = expand::NOTHING;
            return None;
        }
        Some(_) => {}
    }
    let (range, incomplete) = reovim_base::ex_scan::skip_ex_range(&text[start..]);
    if incomplete {
        xp.context = expand::NOTHING;
    }
    let command = start + range;
    xp.set_pattern(line, command);
    match text.get(command) {
        None => return None,
        Some(b'"') => {
            xp.context = expand::NOTHING;
            return None;
        }
        Some(b'|' | b'\n') => return Some(command + 1),
        Some(_) => {}
    }
    let name = command_name(cstr_tail(line, command), xp)?;
    xp.context = expand::NOTHING;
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

fn wildmenu_shown_match(matches: *mut *mut u8, index: i32, tail: bool) -> *mut u8 {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let text = *matches.add(index as usize);
        if tail {
            reovim_showmatches_gettail(text, false)
        } else {
            text
        }
    }
}
safe_export!(reovim_redraw_wildmenu, (xp:*mut c_void,count:i32,matches:*mut *mut u8,selected:i32,tail:bool) -> (), {
    let mut selected=selected;
    if matches.is_null() { return; }
    let mut buffer_vec = vec![0u8; (*crate::value::window::host::columns()).max(0) as usize * crate::options::COMPLETION_MAX_CHARACTER_BYTES + 1];
    let buffer = buffer_vec.as_mut_ptr();
    let first=crate::options::host::completion_first_match();
    let mut highlight=true;
    let mut selected_start=ptr::null_mut();let mut selected_end=ptr::null_mut();let mut selected_column=0;
    if selected== -1 { selected=0;highlight=false; }
    let mut cells=reovim_wildmenu_match_len(xp,wildmenu_shown_match(matches,selected,tail))+3;
    let mut add_left=false;
    if selected==0 { *first=0; }
    else if selected<*first { *first=selected;add_left=true; }
    else {
        for index in *first..selected { cells+=reovim_wildmenu_match_len(xp,wildmenu_shown_match(matches,index,tail))+2; }
        if *first>0 { cells+=2; }
        if cells>*crate::value::window::host::columns() {
            *first=selected;cells=2;
            let mut index=selected;
            while index<count {
                cells+=reovim_wildmenu_match_len(xp,wildmenu_shown_match(matches,index,tail))+2;
                if cells>= *crate::value::window::host::columns() { break; }index+=1;
            }
            if index==count { add_left=true; }
        }
    }
    if add_left {
        while *first>0 {
            cells+=reovim_wildmenu_match_len(xp,wildmenu_shown_match(matches,*first-1,tail))+2;
            if cells>= *crate::value::window::host::columns() { break; }*first-=1;
        }
    }
    let mut group=0;
    let win_ptr = curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr);
    let fill=crate::upcalls_l6_grid::reovim_upcall_l6g_stl_fillchar_status(&mut group, win_ptr);
    let attribute=crate::upcalls_l6_screen::reovim_upcall_l6s_screen_window_highlight(win_ptr,group);
    let mut length=if *first==0 { *buffer=0;0 } else { *buffer=b'<';*buffer.add(1)=b' ';*buffer.add(2)=0;2 };
    cells=length as i32;
    let mut index = *first;
    while cells+reovim_wildmenu_match_len(xp,wildmenu_shown_match(matches,index,tail))+2<*crate::value::window::host::columns() {
        if index==selected { selected_start=buffer.add(length);selected_column=cells; }
        let mut text=wildmenu_shown_match(matches,index,tail);
        let context_value=load::<i32>(xp,crate::options::EXPAND_CONTEXT);
        if (context_value==expand::MENUS || context_value==expand::MENUNAMES) && crate::options::host::menu_separator(text) {
            let translated=crate::options::retired::transchar(b'|' as i32);let size=bytes(translated).len();
            ptr::copy_nonoverlapping(translated,buffer.add(length),size+1);length+=size;cells+=size as i32;
        } else {
            while *text!=0 {
                text=text.add(reovim_skip_wildmenu_char(xp,text) as usize);
                cells+=crate::options::retired::ptr2cells(text);
                let size=crate::options::host::cluster_length(text) as usize;
                if size>1 { ptr::copy_nonoverlapping(text,buffer.add(length),size);text=text.add(size);length+=size; }
                else {
                    let translated=crate::options::host::completion_translate_byte(*text as i32);let size=bytes(translated).len();
                    ptr::copy_nonoverlapping(translated,buffer.add(length),size+1);length+=size;text=text.add(1);
                }
            }
        }
        if index==selected { selected_end=buffer.add(length); }
        *buffer.add(length)=b' ';*buffer.add(length+1)=b' ';length+=2;cells+=2;
        index+=1;if index==count { break; }
    }
    if index!=count { *buffer.add(length)=b'>';length+=1;cells+=1; }
    *buffer.add(length)=0;
    let mut row = reovim_base::editor_globals::cmdline_row()-1;
    if row>=0 {
        if reovim_base::editor_globals::wild_menu_showing()==0 {
            if reovim_base::editor_globals::msg_scrolled()>0 {
                if reovim_base::editor_globals::cmdline_row()== *crate::value::window::host::rows()-1 { crate::options::host::completion_message_scroll_up(false,false);reovim_base::editor_globals::adjust_msg_scrolled(1); }
                else { reovim_base::editor_globals::adjust_cmdline_row(1);row+=1; }
                reovim_base::editor_globals::set_wild_menu_showing(2);
            } else {
                if lastwin_live().is_some_and(|w| w.status_height() == 0) && crate::value::window::reovim_global_stl_height()==0 {
                    reovim_base::editor_globals::set_save_p_ls(reovim_base::option_values::LASTSTATUS.get() as i32);reovim_base::editor_globals::set_save_p_wmh(reovim_base::option_values::WINMINHEIGHT.get() as i32);
                    reovim_base::option_values::LASTSTATUS.set(2);reovim_base::option_values::WINMINHEIGHT.set(0);
                    crate::value::window::reovim_last_status(false);
                }
                reovim_base::editor_globals::set_wild_menu_showing(1);
            }
        }
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_start((if reovim_base::editor_globals::wild_menu_showing()==2 { crate::options::host::completion_message_grid_view() } else { crate::options::host::completion_default_grid_view() }).cast(), row);
        crate::options::host::completion_grid_puts(0,buffer,-1,attribute);
        if !selected_start.is_null() && highlight {
            *selected_end=0;
            let selected_attribute=crate::upcalls_l6_grid::reovim_upcall_l6g_stl_global_attribute(crate::options::COMPLETION_SELECTED_HIGHLIGHT);
            crate::options::host::completion_grid_puts(selected_column,selected_start,-1,selected_attribute);
        }
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_fill(cells, *crate::value::window::host::columns(), fill, attribute);crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_flush();
    }
    crate::upcalls_l6_screen::reovim_upcall_l6s_win_redraw_last_status();
});

// Small public adapters are migrated support, excluded from new body counts.
safe_export!(reovim_f_getcmdprompt, (_arguments:*mut crate::value::Value,result:*mut crate::value::Value,_data:*mut c_void) -> (), {

    let line=reovim_get_ccline_ptr();
    (*result).kind=2;
    let prompt=if line.is_null() { ptr::null_mut() } else { command_load::<*mut u8>(line,7) };
    (*result).data.string=if prompt.is_null() { ptr::null_mut() } else { copy_text(prompt) };
});
safe_export!(reovim_f_setcmdpos, (arguments:*mut crate::value::Value,result:*mut crate::value::Value,_data:*mut c_void) -> (), {

    let position = (TypvalRef::from_ref(&*arguments).get_number_or_zero() as i32).saturating_sub(1);
    if position >= 0 {
        TypvalMut::from_mut(&mut *result).set_number(reovim_set_cmdline_pos(position) as i64);
    }
});
safe_export!(reovim_getexline, (character:i32,_cookie:*mut c_void,indent:i32,_concat:bool) -> *mut u8, {
    if reovim_base::editor_globals::exec_from_reg() && crate::options::host::completion_peek_character()==b':' as i32 { crate::options::host::cmdline_get_character(); }
    reovim_command_line_enter(character,1,indent,true)
});

safe_export!(reovim_get_user_input, (arguments:*const crate::value::Value,result:*mut crate::value::Value,dialog:bool,secret:bool) -> (), {

    use crate::value::{Value,Payload,Callback,CallbackPayload};
    (*result).kind=2;(*result).data.string=ptr::null_mut();
    if *crate::options::host::preview_active() { return; }
    let prompt;
    let mut initial=c"".as_ptr().cast::<u8>();
    let mut cancel=ptr::null();
    let mut cancel_value=Value{kind:0,lock:0,data:Payload{number:0}};
    let mut completion=ptr::null();
    let mut callback=Callback{data:CallbackPayload{pointer:ptr::null_mut()},kind:0};
    let mut prompt_buffer=[0u8;65];let mut initial_buffer=[0u8;65];
    let mut cancel_buffer=[0u8;65];let mut completion_buffer=[0u8;65];let default=[0u8];
    let arg0 = TypvalRef::from_ref(&*arguments);
    let arg1 = TypvalRef::from_ref(&*arguments.add(1));
    if arg0.kind() == TypvalKind::Dict {
        if !arg1.is_unknown() { crate::options::retired::error_message(crate::options::retired::translate(crate::options::host::cmdline_input_options_error()));return; }
        let dictionary = arg0.as_dict_ptr().unwrap_or(ptr::null_mut());
        let Some(dict_ref) = DictRef::from_ptr(dictionary) else { return; };
        prompt=crate::value::reovim_tv_dict_get_string_buf_chk(dictionary,c"prompt".as_ptr().cast(),6,prompt_buffer.as_mut_ptr(),c"".as_ptr().cast());
        if prompt.is_null() { return; }
        initial=crate::value::reovim_tv_dict_get_string_buf_chk(dictionary,c"default".as_ptr().cast(),7,initial_buffer.as_mut_ptr(),c"".as_ptr().cast());
        if initial.is_null() { return; }
        if let Some(cancel_tv) = dict_ref.find("cancelreturn") {
            cancel = cancel_tv.as_raw();
        }
        completion=crate::value::reovim_tv_dict_get_string_buf_chk(dictionary,c"completion".as_ptr().cast(),10,completion_buffer.as_mut_ptr(),default.as_ptr());
        if completion.is_null() { return; }
        if completion==default.as_ptr() { completion=ptr::null(); }
        if !crate::value::reovim_tv_dict_get_callback(dictionary,c"highlight".as_ptr().cast(),9,&mut callback) { return; }
    } else {
        let Some(p) = arg0.to_cstr_ptr(&mut prompt_buffer) else { return; };
        prompt = p;
        if !arg1.is_unknown() {
            let Some(init) = arg1.to_cstr_ptr(&mut initial_buffer) else { return; };
            initial = init;
            let arg2 = TypvalRef::from_ref(&*arguments.add(2));
            if !arg2.is_unknown() {
                let Some(third) = arg2.to_cstr_ptr(&mut cancel_buffer) else { return; };
                if dialog { cancel_value.kind=2;cancel_value.data.string=third.cast_mut();cancel=&cancel_value; }
                else { completion=third; }
            }
        }
    }
    let mut kind=expand::NOTHING;let mut argument=ptr::null_mut();
    if !completion.is_null() {
        let mut flags=0;
        if crate::completion::user_context::usercmd_retired::parse_compl_arg(completion,bytes(completion).len() as i32,&mut kind,&mut flags,&mut argument)==0 { return; }
    }
    let mut tail=prompt;
    if !crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) && let Some(index)=bytes(prompt).iter().rposition(|&character|character==10) {
            tail=prompt.add(index+1);
            crate::value::window::eval_retired::msg_start();crate::options::host::message_clear();
            crate::options::host::cmdline_message_puts_len(prompt,tail.offset_from(prompt),crate::options::retired::get_echo_hl_id(),false);
            reovim_base::editor_globals::set_msg_didout(false);crate::options::host::search_message_start();
    }
    reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
    crate::options::host::cmdline_stuff_read_buffer(initial);
    let busy = reovim_base::editor_globals::ex_normal_busy();reovim_base::editor_globals::set_ex_normal_busy(0);
    (*result).data.string=reovim_getcmdline_prompt(if secret { 0 } else { b'@' as i32 },tail,crate::options::retired::get_echo_hl_id(),kind,argument,callback,false,ptr::null_mut());
    reovim_base::editor_globals::set_ex_normal_busy(busy);
    crate::options::host::callback_free(&mut callback);
    if (*result).data.string.is_null() && !cancel.is_null() { crate::value::reovim_tv_copy(cancel,result); }
    crate::allocation::xfree(argument.cast());
    reovim_base::editor_globals::set_need_wait_return(false);
    reovim_base::editor_globals::set_msg_didout(false);
});

// Script-name lookup remains migrated support rather than a new logic body.
safe_export!(extern "C-unwind" reovim_get_scriptnames_arg, (_xp:*mut c_void,index:i32) -> *mut u8, {
    let id=index.wrapping_add(1);
    if id<=0 || id>(*crate::options::host::completion_scripts()).len { return ptr::null_mut(); }
    let script = *(*crate::options::host::completion_scripts()).data.cast::<*mut c_void>().add(index as usize);
    crate::options::host::completion_home_display(load(script,crate::options::COMPLETION_SCRIPT_NAME_OFFSET),crate::options::host::name_buffer(),crate::options::PATH_CAPACITY);
    crate::options::host::name_buffer()
});

pub use crate::value::abi_types::CommandContextRule;

// One original dispatch body. Immutable rule entries do not count as ported functions.
/// Sets what the argument of `command`, whose number is `index`, completes to. The result is the
/// offset in `argument` of the next command that is still to be looked at.
fn set_context_by_cmdname(
    command: &CStr,
    index: i32,
    xp: &mut Expand,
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
        2 => xp.context = rule.context,              // CONTEXT_ONLY
        3 if xp.context == expand::FILES => {
            // FIND
            xp.context = if findfunc_is_set() {
                expand::FINDFUNC
            } else {
                expand::FILES_IN_PATH
            };
        }
        4 if xp.context == expand::FILES => xp.context = expand::DIRS_IN_CDPATH, // CD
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
    fn run(self, xp: &mut Expand, argument: &CStr) -> Option<usize> {
        let xp: *mut c_void = ptr::from_mut(xp).cast();
        let argument = argument.as_ptr().cast::<u8>().cast_mut();
        // SAFETY: the state and both strings are borrowed for the whole call; the parsers write
        // only the state and leave in it pointers into the argument, as `Expand` says.
        let next: *const u8 = unsafe {
            match self {
                Self::Autocmd { event_group } => {
                    crate::autocmd::retired::set_context_in_autocmd(xp, argument, event_group)
                }
                Self::Syntax => {
                    crate::upcalls_l6_ui::reovim_upcall_l6u_syn_set_context_syntax(xp, argument);
                    ptr::null()
                }
                Self::Echohl => {
                    crate::upcalls_l6_ui::reovim_upcall_l6u_syn_set_context_echohl(xp, argument);
                    ptr::null()
                }
                Self::Expression { index } => {
                    crate::upcalls_l4_eval::reovim_upcall_l4e_e_set_context_for_expr(
                        xp,
                        argument.cast(),
                        index,
                    );
                    ptr::null()
                }
                Self::Highlight => {
                    crate::upcalls_l4_display::reovim_upcall_l4d_hg_set_context_cmd(
                        xp.cast(),
                        argument,
                    );
                    ptr::null()
                }
                Self::Sign => {
                    crate::options::host::completion_sign_context(xp, argument);
                    ptr::null()
                }
                Self::Map {
                    command,
                    force,
                    is_abbreviation,
                    is_unmap,
                    index,
                } => {
                    let command = command.as_ptr().cast::<u8>().cast_mut();
                    crate::options::host::completion_map_context(
                        xp,
                        command,
                        argument,
                        force,
                        is_abbreviation,
                        is_unmap,
                        index,
                    )
                }
                Self::Menu { command, force } => {
                    crate::upcalls_l6_ui::reovim_upcall_l6u_menu_set_context(
                        xp,
                        command.as_ptr().cast(),
                        argument,
                        force,
                    )
                }
                Self::Runtime => {
                    crate::options::retired::set_context_in_runtime_cmd(xp, argument);
                    ptr::null()
                }
                Self::Profile => {
                    crate::profile_retired::set_context_in_profile_cmd(xp, argument);
                    ptr::null()
                }
            }
        };
        (!next.is_null()).then(|| next.addr() - argument.addr())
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

safe_export!(extern "C" reovim_command_line_execute, (state:*mut c_void,key:i32) -> i32, {
    let keys=core::slice::from_raw_parts(crate::options::host::cmdline_execute_keys(),23);
    if keys[..2].contains(&key) { return -1; }
    let layout=crate::completion::ex_getln_retired::c_reovim_cmdline_execute_layout();
    let display_tick=load::<u64>(curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr),*layout);
    let xp=state_field::<c_void>(state,6);
    let search=state_field::<c_void>(state,8);
    let search_layout=crate::completion::ex_getln_retired::c_reovim_search_incstate_fields();
    *state_field::<i32>(state,3)=key;
    if command_load::<bool>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),14) && load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)>0 { reovim_command_line_end_wildmenu(state,false,-1); }
    *command_field::<bool>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),14)=false;
    if key==crate::options::COMMAND_WILD_KEY && state_load::<bool>(state,22) {
        *state_field::<bool>(state,22)=false;return 1;
    }
    if keys[2..5].contains(&key) {
        if key==keys[2] { crate::options::host::cmdline_handle_event(); }
        else if key==keys[3] { crate::completion::ex_getln_retired::c_reovim_cmdline_execute_command(); }
        else { crate::options::host::cmdline_execute_lua(false,false); }
        if load::<i32>(search,*layout.add(1))!=curwin_live().map_or(0, LiveWindow::handle) { crate::options::host::cmdline_init_search(search); }
        if load::<u64>(curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr),*layout)>display_tick && load::<bool>(search,*search_layout.add(2)) {
            reovim_may_do_incsearch_highlighting(state_load(state,2),state_load(state,9),search);
        }
        if command_load::<bool>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),14) { reovim_command_line_changed(state); }
        if reovim_base::editor_globals::PUM_WANT.get().active {
            if reovim_cmdline_pum_active() {
                let escape=state_load::<i32>(state,2)!=b'@' as i32;
                reovim_nextwild(xp,13,0,escape);
                if reovim_base::editor_globals::PUM_WANT.get().finish {
                    reovim_nextwild(xp,10,0x08,escape);
                    reovim_command_line_end_wildmenu(state,false,state_load(state,3));
                }
            }
            reovim_base::editor_globals::PUM_WANT.clear_active();
        }
        if !reovim_base::editor_globals::cmdline_was_last_drawn() { reovim_redrawcmdline(); }
        return 1;
    }
    if reovim_base::editor_globals::key_typed() {
        *state_field::<bool>(state,4)=true;
        if reovim_base::editor_globals::cmdmsg_rl() && !reovim_base::editor_globals::key_stuffed() {
            let swapped = swap_rtl_key(state_load::<i32>(state,3), keys[5..11].as_chunks::<2>().0);
            *state_field::<i32>(state,3) = swapped;
        }
    }
    let mut key=state_load::<i32>(state,3);
    if key==3 && state_load::<i32>(state,2)!=b'@' as i32 && (!state_load::<bool>(state,23) || reovim_base::editor_globals::exmode_active()) && reovim_base::editor_globals::global_busy()==0 { reovim_base::editor_globals::set_got_int(false); }
    let lookfor=state_load::<*mut u8>(state,16);
    if !lookfor.is_null() && !keys[11..19].contains(&key) && !keys[5..7].contains(&key)
        && (load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)>0 || !matches!(key,16 | 14)) {
        crate::allocation::xfree(lookfor.cast());*state_field::<*mut u8>(state,16)=ptr::null_mut();*state_field::<i32>(state,17)=0;
    }
    if key!= reovim_base::option_values::WILDCHAR.get() as i32 && key==keys[19] && load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)>0 { key=16;*state_field::<i32>(state,3)=key; }
    if reovim_base::option_values::WILDMENU.get() {
        key=reovim_wildmenu_translate_key(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),key,xp,state_load(state,20));
        *state_field::<i32>(state,3)=key;
    }
    let key_is_wild=(key== reovim_base::option_values::WILDCHAR.get() as i32 && reovim_base::editor_globals::key_typed()) || key== reovim_base::option_values::WILDCHARM.get() as i32;
    let mut wild_type=0;
    if (reovim_cmdline_pum_active() || reovim_base::editor_globals::wild_menu_showing()!=0 || state_load::<bool>(state,20)) && !key_is_wild && load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)>0 && matches!(key,5 | 25) {
        wild_type=if key==5 { 9 } else { 10 };reovim_nextwild(xp,wild_type,0x08,state_load::<i32>(state,2)!=b'@' as i32);
    }
    key=state_load(state,3);
    if (reovim_base::editor_globals::key_typed() && (matches!(key,10 | 13 | 27) || key==keys[21])) || key==3 {
        crate::completion::ex_getln_retired::c_reovim_cmdline_leave_pre(key,state_load(state,7));*state_field::<bool>(state,24)=true;
        if matches!(state_load::<i32>(state,3),27 | 3) && *crate::options::host::cmdline_wildmode_flags() & *crate::options::host::cmdline_wildmode_values().add(2)!=0 { crate::options::host::no_search_highlight(true); }
    }
    key=state_load(state,3);
    let end_wildmenu = !key_is_wild && !matches!(key,26 | 14 | 16 | 1 | 12)
        && (!reovim_cmdline_pum_active() || !keys[15..19].contains(&key));
    if end_wildmenu { reovim_command_line_end_wildmenu(state,key_is_wild,key); }
    if reovim_base::option_values::WILDMENU.get() { *state_field::<i32>(state,3)=reovim_wildmenu_process_key(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),state_load(state,3),xp); }
    if state_load::<i32>(state,3)==28 {
        match reovim_command_line_handle_ctrl_bsl(state) {
            2=>return reovim_command_line_changed(state),
            1=>return reovim_command_line_not_changed(state),
            3=>return 0,
            _=>{ *state_field::<i32>(state,3)=28; }
        }
    }
    key=state_load(state,3);
    if key== *crate::completion::ex_getln_retired::c_reovim_cmdline_edit_key() || key==keys[20] {
        if (key==keys[20] || reovim_base::editor_globals::ex_normal_busy()==0) && !reovim_base::editor_globals::got_int() {
            *state_field::<i32>(state,3)=reovim_open_cmdwin();*state_field::<bool>(state,4)=true;
        }
    } else { *state_field::<i32>(state,3)=crate::options::host::cmdline_digraph(key); }
    key=state_load(state,3);
    if matches!(key,10 | 13) || key==keys[21] || (key==27 && (!reovim_base::editor_globals::key_typed() || reovim_base::option_values::CPOPTIONS.has_flag(crate::options::host::cmdline_escape_option()))) {
        let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();let position=command_load::<i32>(line,3);
        if reovim_base::editor_globals::exmode_active() && key!=27 && position==command_load::<i32>(line,2) && position>0 && *command_load::<*mut u8>(line,0).add(position as usize-1)==b'\\' {
            if key==keys[21] { *state_field::<i32>(state,3)=10; }
        } else {
            *state_field::<bool>(state,18)=false;
            if reovim_ccheck_abbr(key.wrapping_add(crate::options::CMDLINE_ABBREVIATION_OFFSET))!=0 { return reovim_command_line_changed(state); }
            if !reovim_base::editor_globals::cmd_silent() {
                if !crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) { crate::options::host::message_goto(reovim_base::editor_globals::msg_row(),0); }
                crate::options::host::completion_ui_flush();
            }
            return 0;
        }
    }
    key=state_load(state,3);
    if (key== reovim_base::option_values::WILDCHAR.get() as i32 && !state_load::<bool>(state,18) && reovim_base::editor_globals::key_typed()) || key== reovim_base::option_values::WILDCHARM.get() as i32 || key==crate::options::COMMAND_WILD_KEY || key==26 {
        if key==crate::options::COMMAND_WILD_KEY { reovim_base::editor_globals::adjust_emsg_silent(1); }
        let result=reovim_command_line_wildchar_complete(state);
        if state_load::<i32>(state,3)==crate::options::COMMAND_WILD_KEY { reovim_base::editor_globals::adjust_emsg_silent(-(1)); }
        if result==2 { return reovim_command_line_changed(state); }
        if state_load::<i32>(state,3)==crate::options::COMMAND_WILD_KEY { return reovim_command_line_not_changed(state); }
    }
    *state_field::<bool>(state,18)=false;
    if state_load::<i32>(state,3)==keys[19] && reovim_base::editor_globals::key_typed() && reovim_nextwild(xp,3,0,state_load::<i32>(state,2)!=b'@' as i32)==1 {
        if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)>1 && ((!state_load::<bool>(state,20) && *crate::options::host::cmdline_wildmode_flags().add(state_load::<i32>(state,21) as usize) & *crate::options::host::cmdline_wildmode_values().add(2)!=0) || reovim_base::option_values::WILDMENU.get()) {
            reovim_showmatches(xp,reovim_base::option_values::WILDMENU.get(),*crate::options::host::cmdline_wildmode_flags().add(state_load::<i32>(state,21) as usize) & *crate::options::host::cmdline_wildmode_values().add(2)!=0,*crate::options::host::cmdline_wildmode_flags() & *crate::options::host::cmdline_wildmode_values().add(4)!=0);
        }
        let escape=state_load::<i32>(state,2)!=b'@' as i32;
        reovim_nextwild(xp,5,0,escape);reovim_nextwild(xp,5,0,escape);return reovim_command_line_changed(state);
    }
    key=state_load(state,3);
    if key==0 || key==keys[22] { *state_field::<i32>(state,3)=10; }
    *state_field::<bool>(state,25)=true;
    if matches!(wild_type,9 | 10) {
        if load::<i32>(search,*layout.add(1))!=curwin_live().map_or(0, LiveWindow::handle) { crate::options::host::cmdline_init_search(search); }
        if reovim_base::editor_globals::key_typed() || crate::options::host::completion_peek_character()==0 { reovim_may_do_incsearch_highlighting(state_load(state,2),state_load(state,9),search); }
        return reovim_command_line_not_changed(state);
    }
    reovim_command_line_handle_key(state)
});

pub use crate::value::abi_types::CommandKeyRule;

safe_export!(reovim_command_line_handle_key, (state:*mut c_void) -> i32, {
    let xp=state_field::<c_void>(state,6);
    let search=state_field::<c_void>(state,8);
    let key=state_load::<i32>(state,3);
    if !(command_load::<bool>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),23) && !matches!(key,27 | 3)) {
        let rules=core::slice::from_raw_parts(crate::options::host::cmdline_key_rules(),crate::options::CMDLINE_KEY_RULE_COUNT);
        let action=rules.iter().find(|rule|rule.key==key).map_or(0,|rule|rule.action);
        let keys=core::slice::from_raw_parts(crate::options::host::cmdline_execute_keys(),23);
        match action {
            1 => { // Delete characters.
                return match reovim_command_line_erase_chars(state) {
                    1=>reovim_command_line_not_changed(state),3=>0,_=>reovim_command_line_changed(state)
                };
            }
            2 => { // Toggle insert/overwrite.
                let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();*command_field::<bool>(line,9) = !command_load::<bool>(line,9);
                crate::options::host::cursor_shape();crate::options::host::cmdline_mode_changed();
                crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_buf(curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr));crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_statuslines();
                return reovim_command_line_not_changed(state);
            }
            3 => { reovim_command_line_toggle_langmap(state);return reovim_command_line_not_changed(state); }
            4 => { // Delete everything before the cursor.
                let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();let position=command_load::<i32>(line,3);
                let length=command_load::<i32>(line,2)-position;
                *command_field::<i32>(line,2)=length;*command_field::<i32>(line,3)=0;
                let buffer=command_load::<*mut u8>(line,0);ptr::copy(buffer.add(position as usize),buffer,length as usize);*buffer.add(length as usize)=0;
                if length==0 { let offsets=crate::completion::ex_getln_retired::c_reovim_search_incstate_fields();*field::<crate::value::mbyte::Position>(search,*offsets)=load(search,*offsets.add(1)); }
                reovim_redrawcmd();return reovim_command_line_changed(state);
            }
            5 => {
                if (reovim_base::editor_globals::exmode_active() && (reovim_base::editor_globals::ex_normal_busy()==0 || *crate::options::host::command_typeahead_length()>0)) || (*crate::completion::ex_getln_retired::c_reovim_cmdline_color_interrupted() && key==3) {
                    *crate::completion::ex_getln_retired::c_reovim_cmdline_color_interrupted()=false;return reovim_command_line_not_changed(state);
                }
                *state_field::<bool>(state,18)=true;return 0;
            }
            6 => { return match reovim_command_line_insert_reg(state) { 3=>0,2=>reovim_command_line_changed(state),_=>reovim_command_line_not_changed(state) }; }
            7 => {
                if reovim_showmatches(xp,false,true,*crate::options::host::cmdline_wildmode_flags() & *crate::options::host::cmdline_wildmode_values().add(4)!=0)!=expand::NOTHING { reovim_redrawcmd();return 1; }
            }
            8 => { // Move right by grapheme, optionally to the next word.
                loop {
                    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();let position=command_load::<i32>(line,3);
                    if position>=command_load::<i32>(line,2) { break; }
                    let cells=if reovim_base::editor_globals::cmdline_star()>0 { 1 } else { crate::options::retired::ptr2cells(command_load::<*mut u8>(line,0).add(position as usize)) };
                    if reovim_base::editor_globals::key_typed() && command_load::<i32>(line,4).wrapping_add(cells)>=(*crate::value::window::host::columns()).wrapping_mul(*crate::value::window::host::rows()) { break; }
                    *command_field::<i32>(line,4)+=cells;
                    *command_field::<i32>(line,3)+=crate::options::host::cluster_length(command_load::<*mut u8>(line,0).add(position as usize));
                    if !(key==keys[7] || key==keys[9] || reovim_base::editor_globals::mod_mask() & 6!=0) || *command_load::<*mut u8>(line,0).add(command_load::<i32>(line,3) as usize)==b' ' { break; }
                }
                let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();*command_field::<i32>(line,4)=reovim_cmd_screencol(command_load(line,3));
                return reovim_command_line_not_changed(state);
            }
            9 => { // Move left without splitting UTF-8 characters.
                if command_load::<i32>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),3)==0 { return reovim_command_line_not_changed(state); }
                loop {
                    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();let buffer=command_load::<*mut u8>(line,0);
                    let position=command_load::<i32>(line,3)-1;
                    let position=position-crate::value::mbyte::reovim_utf_head_off(buffer,buffer.add(position as usize));
                    *command_field::<i32>(line,3)=position;
                    *command_field::<i32>(line,4)-=if reovim_base::editor_globals::cmdline_star()>0 { 1 } else { crate::options::retired::ptr2cells(buffer.add(position as usize)) };
                    if position<=0 || !(key==keys[8] || key==keys[10] || reovim_base::editor_globals::mod_mask() & 6!=0) || *buffer.add(position as usize-1)==b' ' { break; }
                }
                let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();*command_field::<i32>(line,4)=reovim_cmd_screencol(command_load(line,3));
                if let Some((character,shift))=special_char(line) { reovim_putcmdline(character,shift); }
                return reovim_command_line_not_changed(state);
            }
            10 => { return reovim_command_line_not_changed(state); }
            11 => { reovim_cmdline_paste(if crate::upcalls_l4_eval::reovim_upcall_l4e_e_eval_has_provider(c"clipboard".as_ptr().cast(),false) { b'*' as i32 } else { 0 },true,true);reovim_redrawcmd();return reovim_command_line_changed(state); }
            12..=14 => {
                if action==12 && state_load::<bool>(state,10) { return reovim_command_line_not_changed(state); }
                if action!=14 {
                    let mouse=command_load::<*mut bool>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),24);
                    if !mouse.is_null() && reovim_base::editor_globals::mouse_row()<reovim_base::editor_globals::cmdline_row() { *mouse=true;return 0; }
                }
                reovim_command_line_left_right_mouse(state);return reovim_command_line_not_changed(state);
            }
            15 => { let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();*command_field::<i32>(line,3)=0;*command_field::<i32>(line,4)=command_load::<i32>(line,6)+i32::from(command_load::<i32>(line,5)!=0);return reovim_command_line_not_changed(state); }
            16 => { let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();*command_field::<i32>(line,3)=command_load(line,2);*command_field::<i32>(line,4)=reovim_cmd_screencol(command_load(line,3));return reovim_command_line_not_changed(state); }
            17 => {
                if reovim_cmdline_pum_active() { reovim_cmdline_pum_remove(false);reovim_wildmenu_cleanup(crate::completion::ex_getln_retired::c_reovim_cmdline_current()); }
                if reovim_nextwild(xp,6,0,state_load::<i32>(state,2)!=b'@' as i32)!=0 {
                    *field::<i32>(xp,crate::options::EXPAND_CONTEXT)=expand::NOTHING;*state_field::<bool>(state,20)=false;return reovim_command_line_changed(state);
                }
            }
            18 => {
                if reovim_may_add_char_to_search(state_load(state,2),state_field(state,3),search)==1 { return reovim_command_line_not_changed(state); }
                if reovim_nextwild(xp,7,0,state_load::<i32>(state,2)!=b'@' as i32)!=0 { return reovim_command_line_changed(state); }
            }
            19 | 20 => {
                if action==19 && load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)>0 {
                    if reovim_nextwild(xp,if key==16 { 5 } else { 4 },0,state_load::<i32>(state,2)!=b'@' as i32)!=0 { return reovim_command_line_changed(state); }
                } else if reovim_cmdline_pum_active() && keys[15..19].contains(&key) {
                    let mode=if key==keys[15] || key==keys[17] { 12 } else { 11 };
                    if reovim_nextwild(xp,mode,0,state_load::<i32>(state,2)!=b'@' as i32)!=0 { return reovim_command_line_changed(state); }
                } else {
                    return match reovim_command_line_browse_history(state) {
                        2=>{ *state_field::<bool>(state,22)=true;reovim_command_line_changed(state) },3=>0,_=>reovim_command_line_not_changed(state)
                    };
                }
            }
            21 => { if reovim_may_do_command_line_next_incsearch(state_load(state,2),state_load(state,9),search,key==7)==0 { return reovim_command_line_not_changed(state); } }
            22 => {
                *state_field::<bool>(state,10)=true;reovim_putcmdline(b'^' as i8,true);
                let character=crate::upcalls_l5_input::reovim_upcall_l5i_edit_get_literal(reovim_base::editor_globals::mod_mask() & 2!=0);*state_field::<i32>(state,3)=character;
                *state_field::<bool>(state,25)=false;*command_field::<i8>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),20) = 0;
                if crate::value::mbyte::retired::utf_iscomposing_first(character) && !reovim_base::editor_globals::cmd_silent() {
                    if crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) { reovim_unputcmdline(); }
                    else { let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();reovim_draw_cmdline(command_load(line,3),command_load::<i32>(line,2)-command_load::<i32>(line,3));crate::options::host::message_character(b' ' as i32);reovim_cursorcmd(); }
                }
            }
            23 => {
                *state_field::<bool>(state,10)=true;reovim_putcmdline(b'?' as i8,true);
                let character=crate::options::host::cmdline_get_digraph(true);*state_field::<i32>(state,3)=character;*command_field::<i8>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),20) = 0;
                if character==0 { reovim_redrawcmd();return reovim_command_line_not_changed(state); }
            }
            24 => { if reovim_base::option_values::ALLOWREVINS.get() { return reovim_command_line_not_changed(state); } }
            25 => {
                let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();if !command_load::<*mut bool>(line,24).is_null() { *command_load::<*mut u8>(line,0)=0;return 0; }
                if state_load::<i32>(state,3)>=0 { reovim_base::editor_globals::set_mod_mask(0); }
            }
            _ => { if state_load::<i32>(state,3)>=0 { reovim_base::editor_globals::set_mod_mask(0); } }
        }
        let key=state_load::<i32>(state,3);
        if state_load::<bool>(state,25) && (key<0 || !crate::options::retired::vim_iswordc(key)) && (reovim_ccheck_abbr(if key>=0x100 { key.wrapping_add(crate::options::CMDLINE_ABBREVIATION_OFFSET) } else { key })!=0 || key==29) { return reovim_command_line_changed(state); }
    }
    let key=state_load::<i32>(state,3);
    if key<0 || reovim_base::editor_globals::mod_mask()!=0 {
        reovim_put_on_cmdline(crate::keycodes::reovim_get_special_key_name(key,reovim_base::editor_globals::mod_mask()),-1,true);
    } else {
        let length=crate::unicode::reovim_utf_char2bytes(key,crate::options::host::io_buffer());*crate::options::host::io_buffer().add(length as usize)=0;
        reovim_put_on_cmdline(crate::options::host::io_buffer(),length,true);
    }
    if command_load::<bool>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),23) { 0 } else { reovim_command_line_changed(state) }
});

// Shared event dictionary construction is support code, excluded from original-function counts.
fn command_prompt_event(
    state: *mut c_void,
    event: i32,
    name: *mut u8,
    leaving: bool,
    error: *mut crate::decoration::ApiError,
) {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let mut saved = empty_saved_event();
        let dictionary = crate::upcalls_l4_eval::reovim_upcall_l4e_p_get_v_event(&mut saved);
        if let Some(mut dict_mut) = DictMut::from_mut_ptr(dictionary) {
            dict_mut.add_cstr_ptr("cmdtype", name);
            dict_mut.add_number(
                "cmdlevel",
                command_load::<i32>(
                    crate::completion::ex_getln_retired::c_reovim_cmdline_current(),
                    18,
                ) as i64,
            );
        }
        crate::value::reovim_tv_dict_set_keys_readonly(dictionary);
        if leaving {
            crate::value::reovim_tv_dict_add_bool(
                dictionary,
                c"abort".as_ptr().cast(),
                5,
                i32::from(state_load::<bool>(state, 18)),
            );
            crate::options::host::cmdline_set_variable_character(state_load(state, 3));
        }
        let mut try_state = [0usize; 16];
        crate::options::host::command_try_enter(try_state.as_mut_ptr().cast());
        crate::options::host::autocommands(
            event,
            name,
            name,
            false,
            curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr),
        );
        if !leaving {
            crate::upcalls_l4_eval::reovim_upcall_l4e_p_restore_v_event(dictionary, &mut saved);
        }
        crate::options::host::command_try_leave(try_state.as_mut_ptr().cast(), error);
        if leaving {
            if DictRef::from_ptr(dictionary).is_some_and(|d| d.get_number_def(c"abort", 0) != 0) {
                *state_field::<bool>(state, 18) = true;
            }
            crate::upcalls_l4_eval::reovim_upcall_l4e_p_restore_v_event(dictionary, &mut saved);
        }
    }
}

safe_export!(reovim_command_line_enter, (first:i32,count:i32,indent:i32,clear_line:bool) -> *mut u8, {

    let level=crate::options::host::cmdline_level();*level+=1;
    let previous_preview = *crate::options::host::preview_active();*crate::options::host::preview_active().cast_mut()=false;
    let layout=crate::completion::ex_getln_retired::c_reovim_cmdline_enter_layout();
    let mut state_storage=[0usize; 256];
    let state=state_storage.as_mut_ptr().cast::<c_void>();ptr::write_bytes(state.cast::<u8>(),0,*layout);
    *state_field::<i32>(state,2)=first;*state_field::<i32>(state,9)=count;*state_field::<i32>(state,19)=indent;
    *state_field::<i32>(state,26) = reovim_base::editor_globals::msg_scroll();*state_field::<i32>(state,27) = *crate::options::host::state();
    *state_field::<i32>(state,0) = -1;*state_field::<bool>(state,10)=true;
    *state_field::<*mut u8>(state,28)=copy_text(reovim_base::option_values::INCCOMMAND.read().as_ptr().cast_mut().cast());
    crate::options::host::cmdline_init_search(state_field(state,8));
    let mut saved_storage=[0usize; 128];let saved=saved_storage.as_mut_ptr().cast::<c_void>();
    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();let restore = !command_load::<*mut u8>(line,0).is_null();
    if restore {
        assert!(clear_line);ptr::copy_nonoverlapping(line.cast::<u8>(),saved.cast::<u8>(),crate::options::CMDLINE_STRUCTURE_SIZE);
        ptr::write_bytes(line.cast::<u8>(),0,crate::options::CMDLINE_STRUCTURE_SIZE);*command_field::<*mut c_void>(line,19)=saved;
    } else if clear_line { ptr::write_bytes(line.cast::<u8>(),0,crate::options::CMDLINE_STRUCTURE_SIZE); }
    if first== -1 { *state_field::<i32>(state,2)=0;*state_field::<bool>(state,23)=true; }
    let first=state_load::<i32>(state,2);boundary::init_line(first,indent,line);
    assert!(!command_load::<*mut u8>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),0).is_null());
    let sequence=crate::completion::ex_getln_retired::c_reovim_cmdline_prompt_sequence();*command_field::<u32>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),15) = *sequence;*sequence=(*sequence).wrapping_add(1);
    *command_field::<i32>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),18) = *level;
    if *level==50 { crate::options::retired::error_message(crate::options::retired::translate(crate::options::host::cmdline_recursion_error())); }
    else {
        let xp=state_field::<c_void>(state,6);xp.cast::<Expand>().write(Expand::initial());*command_field::<*mut c_void>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),10)=xp;
        let original=crate::completion::retired::reovim_completion_original_slot();crate::allocation::xfree((*original).cast());*original=ptr::null_mut();
        let curwin_ptr = curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr);
        reovim_base::editor_globals::set_cmdmsg_rl(load::<i32>(curwin_ptr,crate::options::RIGHTLEFT_WINDOW)!=0 && *load::<*const u8>(curwin_ptr,*layout.add(1))==b's' && matches!(first,47 | 63));
        crate::options::host::cmdline_grid_validate();reovim_base::editor_globals::set_redir_off(true);
        if !reovim_base::editor_globals::cmd_silent() {
            reovim_gotocmdline(true);reovim_redrawcmdprompt();
            let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();*command_field::<i32>(line,4)=command_load::<i32>(line,6)+i32::from(command_load::<i32>(line,5)!=0);
        }
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT)=expand::NOTHING;*field::<i32>(xp,crate::options::EXPAND_BACKSLASH)=0;
        if !crate::options::host::cmdline_shell_backslashes() { *field::<bool>(xp,crate::options::EXPAND_SHELL)=false; }
        let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
        if command_load::<i32>(line,13)!=0 {
            *field::<i32>(xp,crate::options::EXPAND_CONTEXT)=command_load(line,11);*field::<*mut u8>(xp,crate::options::EXPAND_PATTERN)=command_load(line,0);*field::<*const u8>(xp,crate::options::EXPAND_ARGUMENT)=command_load(line,12);
        }
        reovim_base::editor_globals::set_msg_scroll(0);*crate::options::host::state().cast_mut()=crate::options::COMMAND_MODE;
        let constants=core::slice::from_raw_parts(crate::options::host::cmdline_enter_constants(),4);
        if matches!(first,47 | 63 | 64) {
            let buffer = curbuf_live().expect("curbuf is non-null");
            let input_mode=field::<i64>(buffer.as_ptr(),if buffer.read(buf::SEARCH_MODE)==constants[2] as i64 { crate::options::BUFFER_INSERT_MODE } else { crate::options::BUFFER_SEARCH_MODE });
            *state_field::<*mut i64>(state,11)=input_mode;*state_field::<*mut c_void>(state,12)=buffer.as_ptr();
            if *input_mode==constants[3] as i64 { *crate::options::host::state().cast_mut()|=0x20; }
        }
        crate::options::host::set_mouse();let typechar=if first>0 { first } else { b'-' as i32 };*state_field::<i32>(state,7)=typechar;
        let mut name=[typechar as u8,0];let mut error=crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};
        if crate::options::host::command_has_event(crate::options::CMDLINE_ENTER_EVENT) {
            command_prompt_event(state,crate::options::CMDLINE_ENTER_EVENT,name.as_mut_ptr(),false,&mut error);
            if error.kind!= -1 {
                if !crate::value::window::eval_retired::reovim_buffer_messages_ui() { crate::options::host::message_character(10); }
                reovim_base::editor_globals::set_msg_scroll(1);crate::options::host::cmdline_prompt_text(error.message,crate::options::COMMAND_ERROR_HIGHLIGHT,true);crate::options::host::command_clear_error(&mut error);reovim_redrawcmd();
            }
            error=crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};
        }
        crate::options::host::cmdline_mode_changed();crate::options::host::cmdline_history_initialize();*state_field::<i32>(state,13)=crate::options::host::cmdline_history_length();*state_field::<i32>(state,15)=crate::options::host::cmdline_history_type(first);crate::options::host::cmdline_digraph(-1);
        if reovim_base::editor_globals::did_emsg()!=0 { reovim_redrawcmd(); }
        if !reovim_base::editor_globals::cmd_silent() && !reovim_base::editor_globals::exmode_active() {
            let mut found=false;
            for window in windows_live_iter() {
                if reovim_base::option_values::STATUSLINE.first_byte()!=0
                    || !window.read_cstr_bytes(win::STATUSLINE).is_empty()
                    || reovim_base::option_values::WINBAR.first_byte()!=0
                    || !window.read_cstr_bytes(win::WINBAR).is_empty()
                {
                    if let Some(mut win_mut) = LiveWindowMut::from_raw(window.as_ptr()) {
                        win_mut.set_redr_status(true);
                    }
                    found=true;
                }
            }
            if reovim_base::option_values::TABLINE.first_byte()!=0 { reovim_base::editor_globals::set_redraw_tabline(true);found=true; }
            if crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_custom_title_later() { found=true; }
            if found { crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_statuslines(); }
        }
        reovim_base::editor_globals::set_did_emsg(0);reovim_base::editor_globals::set_got_int(false);crate::completion::ex_getln_retired::c_reovim_cmdline_state_enter(state);
        if !state_load::<bool>(state,24) { crate::completion::ex_getln_retired::c_reovim_cmdline_leave_pre(state_load(state,3),state_load(state,7)); }
        if crate::options::host::command_has_event(crate::options::CMDLINE_LEAVE_EVENT) { command_prompt_event(state,crate::options::CMDLINE_LEAVE_EVENT,name.as_mut_ptr(),true,&mut error); }
        reovim_base::editor_globals::set_cmdmsg_rl(false);
        if reovim_cmdline_pum_active() { reovim_cmdline_pum_remove(false); } else { crate::options::host::cmdline_popup_check_clear(); }
        reovim_wildmenu_cleanup(crate::completion::ex_getln_retired::c_reovim_cmdline_current());*state_field::<bool>(state,20)=false;*state_field::<i32>(state,21)=0;
        reovim_ExpandCleanup(xp);*command_field::<*mut c_void>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),10)=ptr::null_mut();
        let original=crate::completion::retired::reovim_completion_original_slot();crate::allocation::xfree((*original).cast());*original=ptr::null_mut();
        reovim_finish_incsearch_highlighting(state_load(state,18),state_field(state,8),false);
        let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
        if !command_load::<*mut u8>(line,0).is_null() {
            let history=state_load::<i32>(state,15);let length=command_load::<i32>(line,2);
            if history!=constants[0] && length!=0 && first!=0 && (state_load::<bool>(state,4) || history==constants[1]) {
                crate::options::host::cmdline_history_add(history,command_load(line,0),length as usize,true,if history==constants[1] { first } else { 0 });
                if first==b':' as i32 { let copy=command_copy_bounded(command_load(line,0),length as usize);reovim_base::editor_globals::NEW_LAST_CMDLINE.replace(Some(core::ffi::CStr::from_ptr(copy.cast()).to_owned()));crate::allocation::xfree(copy.cast()); }
            }
            if state_load::<bool>(state,18) { reovim_abandon_cmdline(); }
        }
        crate::options::host::cmdline_message_check();if reovim_base::option_values::CMDHEIGHT.get()==0 && !crate::value::window::eval_retired::reovim_buffer_messages_ui() { crate::upcalls_l6_screen::reovim_upcall_l6s_set_must_redraw(10); }
        reovim_base::editor_globals::set_msg_scroll(state_load(state,26));reovim_base::editor_globals::set_redir_off(false);
        if error.kind!= -1 {
            if !crate::value::window::eval_retired::reovim_buffer_messages_ui() { crate::options::host::message_character(10); }
            crate::options::retired::error_message(error.message);reovim_base::editor_globals::set_did_emsg(0);crate::options::host::command_clear_error(&mut error);
        }
        if state_load::<bool>(state,4) && error.kind== -1 { reovim_base::editor_globals::set_need_wait_return(false); }
        let preview_option=state_load::<*mut u8>(state,28);
        crate::options::reovim_set_option_direct(crate::options::CMDPREVIEW_OPTION_INDEX,crate::options::OptionValue{kind:2,data:crate::options::OptionData{string:crate::options::OptionString{data:preview_option,size:bytes(preview_option).len()}}},0,crate::options::CMDLINE_NO_SCRIPT_ID);
        *crate::options::host::state().cast_mut()=state_load(state,27);
        if *crate::options::host::preview_active()!=previous_preview { *crate::options::host::preview_active().cast_mut()=previous_preview;crate::options::host::all_redraw(35); }
        crate::options::host::cmdline_mode_changed();crate::options::host::set_mouse();crate::message::reovim_sb_text_end_cmdline();
    }
    crate::allocation::xfree(state_load::<*mut u8>(state,28).cast());
    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();let colored=command_field::<c_void>(line,17);
    crate::allocation::xfree(load::<*mut u8>(colored,crate::options::CMDLINE_COLOR_CACHE_TEXT).cast());crate::allocation::xfree((*field::<PreviewVector>(colored,crate::options::CMDLINE_COLORED_VECTOR)).items.cast());
    let result=command_load::<*mut u8>(line,0);
    if crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) { if reovim_base::editor_globals::exmode_active() && !result.is_null() { reovim_ui_ext_cmdline_block_append(0,result); }crate::options::host::cmdline_ui_hide(state_load(state,18)); }
    if !reovim_base::editor_globals::cmd_silent() { crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_custom_title_later();crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_all(); }
    *level-=1;
    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();if restore { ptr::copy_nonoverlapping(saved.cast::<u8>(),line.cast::<u8>(),crate::options::CMDLINE_STRUCTURE_SIZE); } else { *command_field::<*mut u8>(line,0)=ptr::null_mut(); }
    crate::allocation::xfree(state_load::<*mut u8>(state,1).cast());
    result
});

// Shared reset is support code; it is not another original port.
fn command_window_reset(clear_buffer: bool) {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        reovim_base::editor_globals::set_cmdwin_type(0);
        reovim_base::editor_globals::set_cmdwin_level(0);
        *crate::value::window::host::command_win() = ptr::null_mut();
        *crate::value::window::host::cmdwin_old_win() = ptr::null_mut();
        if clear_buffer {
            *crate::value::window::host::cmdwin_buffer() = ptr::null_mut();
        }
    }
}

safe_export!(reovim_open_cmdwin, () -> i32, {
    use crate::value::window::{self,BufferRef};
    use crate::options::{OptionValue,OptionData,OptionString};
    let old_window = curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr);
    let restart = reovim_base::editor_globals::restart_edit();let previous_state = *crate::options::host::state();
    let previous_exmode = reovim_base::editor_globals::exmode_active();let previous_rtl = reovim_base::editor_globals::cmdmsg_rl();
    let keys=core::slice::from_raw_parts(crate::options::host::cmdline_execute_keys(),23);
    if reovim_text_or_buf_locked() || reovim_base::editor_globals::cmdwin_type()!=0 || reovim_base::editor_globals::cmdline_star()>0 { crate::options::host::completion_beep_flush();return keys[0]; }
    let mut old_buffer = empty_bufref();
    crate::value::window::eval_retired::reovim_window_set_buffer_ref((&raw mut old_buffer).cast(),curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr));
    let mut sizes = empty_garray();window::reovim_win_size_save(&mut sizes);
    crate::options::host::cmdwin_hide_popup(true);
    let modifiers=crate::completion::ex_getln_retired::c_reovim_cmdpreview_state_layout();*field::<i32>(crate::options::host::cmdpreview_modifiers(),*modifiers.add(12))=0;*field::<i32>(crate::options::host::cmdpreview_modifiers(),*modifiers.add(13))|=crate::options::CMDPREVIEW_NO_SWAP;
    if window::reovim_win_split(reovim_base::option_values::CMDWINHEIGHT.get() as i32,crate::value::window::SPLIT_BOTTOM)==0 {
        crate::options::host::completion_beep_flush();crate::allocation::xfree(sizes.data.cast());return keys[0];
    }
    let old_window_valid = |win_ptr: *mut c_void, buf_ref: &mut BufferRef| -> bool {
        crate::options::host::cmdwin_valid_window(win_ptr)
            && window::reovim_bufref_valid(buf_ref)
            && LiveWindow::from_raw(win_ptr)
                .and_then(LiveWindow::buffer)
                .map_or(ptr::null_mut(), LiveBuffer::as_ptr)
                == buf_ref.buffer
    };
    if !old_window_valid(old_window, &mut old_buffer) || curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr)==old_window {
        crate::options::host::completion_beep_flush();crate::allocation::xfree(sizes.data.cast());return 3;
    }
    reovim_base::editor_globals::set_got_int(false);
    reovim_base::editor_globals::set_cmdwin_type(reovim_get_cmdline_type());reovim_base::editor_globals::set_cmdwin_level(command_load(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),18));
    let cmdwin_ptr = curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr);
    *crate::value::window::host::command_win() = cmdwin_ptr;*crate::value::window::host::cmdwin_old_win()=old_window;
    let new_status=window::reovim_buf_open_scratch(0,ptr::null_mut());
    let window_valid=crate::options::host::cmdwin_valid_window(*crate::value::window::host::command_win());
    if new_status==0 || !window_valid || curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr)!= *crate::value::window::host::command_win() || !old_window_valid(old_window, &mut old_buffer) {
        let mut buffer = empty_bufref();
        if new_status==1 { crate::value::window::eval_retired::reovim_window_set_buffer_ref((&raw mut buffer).cast(),curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr)); }
        if window_valid && !crate::options::host::cmdwin_last_window(*crate::value::window::host::command_win()) { window::reovim_win_close(*crate::value::window::host::command_win(),true,false); }
        if new_status==1 && window::reovim_bufref_valid(&mut buffer) && buffer.buffer!= curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr) { window::reovim_close_buffer(ptr::null_mut(),buffer.buffer,crate::value::window::WIPE_ACTION,false,false); }
        command_window_reset(false);crate::options::host::completion_beep_flush();crate::allocation::xfree(sizes.data.cast());return 3;
    }
    *crate::value::window::host::cmdwin_buffer() = curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr);
    let constants=core::slice::from_raw_parts(crate::options::host::cmdwin_constants(),8);
    crate::options::reovim_set_option_value_give_err(constants[0],OptionValue{kind:2,data:OptionData{string:OptionString{data:c"wipe".as_ptr().cast_mut().cast(),size:4}}},2);
    curbuf_live_mut().expect("curbuf is non-null").write(buf::MODIFIABLE, 1);
    *field::<i32>(curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr),crate::options::CMDPREVIEW_FOLD_ENABLED)=0;
    *field::<i32>(curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr),crate::options::RIGHTLEFT_WINDOW)=i32::from(reovim_base::editor_globals::cmdmsg_rl());reovim_base::editor_globals::set_cmdmsg_rl(false);
    {
        let mut curbuf = curbuf_live_mut().expect("curbuf is non-null");
        let lock = curbuf.as_ref().read(buf::READ_LOCK);
        curbuf.write(buf::READ_LOCK, lock + 1);
    }
    reovim_base::editor_globals::set_need_wait_return(false);
    let history=crate::options::host::cmdline_history_type(reovim_base::editor_globals::cmdwin_type());
    if history==constants[2] || history==constants[3] {
        if reovim_base::option_values::WILDCHAR.get()==9 {
            crate::options::host::cmdwin_add_mapping(c"<Tab>".as_ptr().cast(),c"<C-X><C-V>".as_ptr().cast(),constants[6],true);
            crate::options::host::cmdwin_add_mapping(c"<Tab>".as_ptr().cast(),c"a<C-X><C-V>".as_ptr().cast(),constants[7],true);
        }
        crate::options::reovim_set_option_value_give_err(constants[1],OptionValue{kind:2,data:OptionData{string:OptionString{data:c"vim".as_ptr().cast_mut().cast(),size:3}}},2);
    }
    {
        let mut curbuf = curbuf_live_mut().expect("curbuf is non-null");
        let lock = curbuf.as_ref().read(buf::READ_LOCK);
        curbuf.write(buf::READ_LOCK, lock - 1);
        curbuf.write(buf::TEXTWIDTH, 0);
    }
    crate::options::host::cmdline_history_initialize();
    if crate::options::host::cmdline_history_length()>0 && history!= *crate::options::host::cmdline_enter_constants() {
        let mut index = *crate::options::host::cmdline_history_index(history);
        if index>=0 {
            let mut line=0;
            loop {
                index+=1;if index==crate::options::host::cmdline_history_length() { index=0; }
                let text=load::<*mut u8>(command_history_entry(history,index),*crate::options::host::cmdline_history_layout().add(1));
                if !text.is_null() { crate::options::host::cmdwin_append_line(line,text,0,false);line+=1; }
                if index== *crate::options::host::cmdline_history_index(history) { break; }
            }
        }
    }
    let lines = curbuf_live().expect("curbuf is non-null").line_count();
    crate::options::host::cmdwin_replace_line(lines,command_load(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),0),true);
    {
        let mut curwin = curwin_live_mut().expect("curwin is non-null");
        let mut cursor = curwin.read(win::CURSOR);
        cursor.line = lines;
        cursor.col = command_load(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),3);
        curwin.write(win::CURSOR, cursor);
    }
    let curwin_ptr = curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr);
    crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_line_abv_curs();crate::upcalls_l5_cursor::reovim_upcall_l5c_invalidate_botline_win(curwin_ptr);crate::options::host::cmdline_ui_hide(false);crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(curwin_ptr, 35);
    reovim_base::editor_globals::set_exmode_active(false);*crate::options::host::state().cast_mut()=constants[7];crate::options::host::set_mouse();crate::upcalls_l5_input::reovim_upcall_l5i_nm_clear_showcmd();
    reovim_base::editor_globals::set_cmdwin_result(0);crate::completion::ex_getln_retired::c_reovim_cmdwin_trigger_event(reovim_base::editor_globals::cmdwin_type(),true);
    if reovim_base::editor_globals::restart_edit()!=0 { crate::options::host::stuff_character(keys[1]); }
    let disabled = reovim_base::editor_globals::redrawing_disabled();reovim_base::editor_globals::set_redrawing_disabled(0);let batch=crate::options::host::cmdwin_save_batch();
    crate::options::host::cmdwin_normal_enter(true,false);reovim_base::editor_globals::set_redrawing_disabled(disabled);crate::options::host::cmdwin_restore_batch(batch);
    let typed = reovim_base::editor_globals::key_typed();crate::completion::ex_getln_retired::c_reovim_cmdwin_trigger_event(reovim_base::editor_globals::cmdwin_type(),false);reovim_base::editor_globals::set_key_typed(typed);
    command_window_reset(true);reovim_base::editor_globals::set_exmode_active(previous_exmode);
    if !old_window_valid(old_window, &mut old_buffer) {
        reovim_base::editor_globals::set_cmdwin_result(3);crate::options::retired::error_message(crate::options::retired::translate(crate::options::host::cmdwin_changed_error()));
    } else {
        if crate::options::retired::aborting() && reovim_base::editor_globals::cmdwin_result()!=keys[0] { reovim_base::editor_globals::set_cmdwin_result(3); }
        reovim_dealloc_cmdbuff();
        if reovim_base::editor_globals::cmdwin_result()==constants[4] || reovim_base::editor_globals::cmdwin_result()==constants[5] {
            let command=if reovim_base::editor_globals::cmdwin_result()==constants[5] { c"qa" } else { c"qa!" };
            let length=command.to_bytes().len();
            if history==constants[2] {
                let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();*command_field::<*mut u8>(line,0)=command_copy_bounded(command.as_ptr().cast(),length);*command_field::<i32>(line,2)=length as i32;*command_field::<i32>(line,1)=length as i32+1;reovim_base::editor_globals::set_cmdwin_result(13);
            } else { crate::options::host::stuff_character(b':' as i32);crate::options::host::cmdline_stuff_read_buffer(command.as_ptr().cast());crate::options::host::stuff_character(13); }
        } else if reovim_base::editor_globals::cmdwin_result()==3 { *command_field::<*mut u8>(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),0)=ptr::null_mut(); }
        else {
            let cursor=curwin_live().expect("curwin is non-null").read(win::CURSOR);
            let curbuf_ptr = curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr);
            let length=crate::value::window::eval_retired::reovim_buffer_get_line_len(curbuf_ptr,cursor.line);
            let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();*command_field::<i32>(line,2)=length;*command_field::<i32>(line,1)=length+1;
            *command_field::<*mut u8>(line,0)=command_copy_bounded(crate::value::window::eval_retired::reovim_buffer_get_line(curbuf_ptr,cursor.line),length as usize);
        }
        let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
        if command_load::<*mut u8>(line,0).is_null() {
            *command_field::<*mut u8>(line,0)=command_copy_bounded(c"".as_ptr().cast(),0);*command_field::<i32>(line,2)=0;*command_field::<i32>(line,1)=1;*command_field::<i32>(line,3)=0;reovim_base::editor_globals::set_cmdwin_result(3);
        } else {
            let position=curwin_live().expect("curwin is non-null").read(win::CURSOR).col;
            let length=command_load::<i32>(line,2);*command_field::<i32>(line,3)=if position==length-1 || position>length { length } else { position };
            if reovim_base::editor_globals::cmdwin_result()==keys[0] { *command_field::<i32>(line,4)=reovim_cmd_screencol(command_load(line,3));reovim_redrawcmd(); }
        }
        curwin_live_mut().expect("curwin is non-null").write(win::CONCEAL, 0);
        let window = curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr);let mut buffer = empty_bufref();crate::value::window::eval_retired::reovim_window_set_buffer_ref((&raw mut buffer).cast(),curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr));
        reovim_base::editor_globals::set_skip_win_fix_cursor(true);window::reovim_win_goto(old_window);
        if crate::options::host::cmdwin_valid_window(window) && window!= curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr) { window::reovim_win_close(window,true,false); }
        if window::reovim_bufref_valid(&mut buffer) && buffer.buffer!= curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr) { window::reovim_close_buffer(ptr::null_mut(),buffer.buffer,crate::value::window::WIPE_ACTION,false,false); }
        window::reovim_win_size_restore(&mut sizes);reovim_base::editor_globals::set_skip_win_fix_cursor(false);
    }
    crate::allocation::xfree(sizes.data.cast());reovim_base::editor_globals::set_restart_edit(restart);reovim_base::editor_globals::set_cmdmsg_rl(previous_rtl);
    *crate::options::host::state().cast_mut()=previous_state;crate::options::host::cmdline_mode_changed();crate::options::host::set_mouse();crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
    reovim_base::editor_globals::cmdwin_result()
});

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
    fn wildcard_tilde_and_history_index_helpers() {
        assert!(!is_tilde_user_pattern(b""));
        assert!(!is_tilde_user_pattern(b"~"));
        assert!(!is_tilde_user_pattern(b"~/dir"));
        assert!(!is_tilde_user_pattern(b"user"));
        assert!(is_tilde_user_pattern(b"~alice"));

        assert_eq!(advance_history_index(5, 4, 5, 5, false), (4, false));
        assert_eq!(advance_history_index(0, 2, 5, 0, false), (4, false));
        assert_eq!(advance_history_index(3, 2, 5, 9, false), (9, true));
        assert_eq!(advance_history_index(4, 4, 5, 0, true), (5, true));
        assert_eq!(advance_history_index(4, 1, 5, 0, true), (0, false));
        assert_eq!(advance_history_index(2, 1, 5, 0, true), (3, false));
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
