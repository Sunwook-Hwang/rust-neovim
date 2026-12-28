//! Command filename substitutions and findfunc callbacks retain Native reentry/ownership contracts.
use super::{
    ex_docmd_retired::filename_native as native, parser::expression_length,
    substitution::find_vimgrep_pattern,
};
use crate::option_callbacks::{self, CallbackOwner, CallbackUse, HeldCallback};
use crate::{
    message::emsg_cstr,
    paths::{full_name_save, native::path_tail_slice, retired::has_wildcard},
    value::{BOOL, Callback, LIST, List, STRING, TypedPayload, Value, owned::OwnedList},
};
use crate::{
    upcalls_runtime::reovim_upcall_rt_estack_sfile,
    value::execution_stack::{self, SourceName},
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
use reovim_base::buffer_store::BufferNumber;
use reovim_base::editor_globals::SharedCStr;
use reovim_base::ex_scan::SpecialName;
use reovim_base::found_names::{FoundNames, NameMatches};
use reovim_base::{
    expand::Expand, option_slot::OptionSlot, option_values::OptionText, options_consts::OptionSet,
};
use reovim_features::ex_command::ExCommand;
use reovim_features::safe_facade::{ListRef, TypvalMut, TypvalRef};
use reovim_state::typed_refs::{FieldOffset, LiveBuffer, buf};
use std::ffi::CString;
pub(super) fn filename_error_cstr(kind: i32) -> &'static CStr {
    match kind {
        0 => c"E194: No alternate file name to substitute for '#'",
        1 => c"E495: No autocommand file name to substitute for \"<afile>\"",
        2 => c"E496: No autocommand buffer number to substitute for \"<abuf>\"",
        3 => c"E497: No autocommand match name to substitute for \"<amatch>\"",
        4 => c"E498: No :source file name to substitute for \"<sfile>\"",
        5 => c"E489: No call stack to substitute for \"<stack>\"",
        6 => c"E1274: No script file name to substitute for \"<script>\"",
        7 => c"E842: No line number to use for \"<slnum>\"",
        8 => c"E961: No line number to use for \"<sflnum>\"",
        9 => c"E81: Using <SID> not in a script context",
        10 => c"E499: Empty file name for '%' or '#', only works with \":p:h\"",
        11 => c"E500: Evaluates to an empty string",
        12 => c"E1514: 'findfunc' did not return a List type",
        14 => c"E523: Not allowed here",
        15 => c"E192: Recursive use of :normal too deep",
        16 => c"E25: Nvim does not have a built-in GUI",
        _ => c"E474: Invalid argument",
    }
}
pub(super) fn filename_error_text(kind: i32) -> *const u8 {
    filename_error_cstr(kind).as_ptr().cast()
}
/// Format `value` (or `<SNR>{value}_` when `script` is true) into `out`, NUL-terminating
/// when `out` is non-empty. Returns the number of bytes written excluding the trailing NUL.
pub(crate) fn format_number_slice(out: &mut [u8], value: i32, script: bool) -> usize {
    if out.is_empty() {
        return 0;
    }
    let mut buf = [0u8; 32];
    let mut len = 0usize;
    if script {
        buf[..5].copy_from_slice(b"<SNR>");
        len = 5;
    }
    let neg = value < 0;
    let mut mag = value.unsigned_abs();
    let mut digits = [0u8; 16];
    let mut dpos = digits.len();
    loop {
        dpos -= 1;
        digits[dpos] = b'0' + (mag % 10) as u8;
        mag /= 10;
        if mag == 0 {
            break;
        }
    }
    if neg {
        buf[len] = b'-';
        len += 1;
    }
    let dslice = &digits[dpos..];
    buf[len..len + dslice.len()].copy_from_slice(dslice);
    len += dslice.len();
    if script {
        buf[len] = b'_';
        len += 1;
    }
    let n = len.min(out.len() - 1);
    out[..n].copy_from_slice(&buf[..n]);
    out[n] = 0;
    n
}

/// Match a leading command-line filename variable (`%`, `#`, `<cword>`, `<SID>`, etc.),
/// returning `Some((spec_index, matched_len))`.
pub(crate) fn match_cmdline_variable(src: &[u8]) -> Option<(usize, usize)> {
    const SUBJECTS: [&[u8]; 15] = [
        b"%",
        b"#",
        b"<cword>",
        b"<cWORD>",
        b"<cexpr>",
        b"<cfile>",
        b"<sfile>",
        b"<slnum>",
        b"<stack>",
        b"<script>",
        b"<afile>",
        b"<abuf>",
        b"<amatch>",
        b"<sflnum>",
        b"<SID>",
    ];
    for (i, s) in SUBJECTS.iter().enumerate() {
        if src.starts_with(s) {
            return Some((i, s.len()));
        }
    }
    None
}

/// Given the bytes before `=` in a `++opt=` completion context, return the completion
/// getter table index (`0` = fileformat, `1` = encoding, `2` = bad), or `None`.
pub(crate) fn argopt_value_getter_index(before_eq: &[u8]) -> Option<usize> {
    const NAMES: [(&[u8], usize); 5] = [
        (b"ff", 0),
        (b"fileformat", 0),
        (b"enc", 1),
        (b"encoding", 1),
        (b"bad", 2),
    ];
    for (name, index) in NAMES {
        if before_eq.ends_with(name) {
            return Some(index);
        }
    }
    None
}

use native::id;

/// Pure Safe Rust filename extension stripper (`:r` / `<` modifier): returns the byte length
/// before the last `.` at or after `tail_offset`, or `bytes.len()` if none.
#[inline]
pub(crate) fn strip_extension_len(bytes: &[u8], tail_offset: usize) -> usize {
    if let Some(dot) = bytes.iter().rposition(|&b| b == b'.')
        && dot >= tail_offset
    {
        dot
    } else {
        bytes.len()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArgoptAction {
    None,
    ValueGetter(usize),
    FileFormatEquals,
    DefaultArgopt,
}

fn classify_argopt(
    before_pattern: Option<&[u8]>,
    pat_len: usize,
    pat_bytes: &[u8],
) -> ArgoptAction {
    if let Some(prefix) = before_pattern
        && let Some(before_eq) = prefix.strip_suffix(b"=")
    {
        return match argopt_value_getter_index(before_eq) {
            Some(index) => ArgoptAction::ValueGetter(index),
            None => ArgoptAction::None,
        };
    }
    if pat_len == 2 && pat_bytes.starts_with(b"ff") {
        ArgoptAction::FileFormatEquals
    } else {
        ArgoptAction::DefaultArgopt
    }
}
/// What completes the `++opt` argument in front of the cursor; `None` when nothing does.
pub fn reovim_expand_argopt(
    typed: &CStr,
    xp: &Expand,
    matches: &mut NameMatches<'_>,
) -> Option<FoundNames> {
    let (pattern, start, line) = (xp.pattern()?, xp.start()?, xp.text()?);
    let before_pattern = (start > 0).then(|| &line.as_bytes()[..start]);
    let getter = match classify_argopt(before_pattern, xp.pattern_length.get(), pattern.to_bytes())
    {
        ArgoptAction::None => return None,
        ArgoptAction::ValueGetter(index) => super::ex_docmd_retired::ARGOPT_GETTERS[index],
        ArgoptAction::FileFormatEquals => {
            let mut found = FoundNames::default();
            found.push(b"fileformat=");
            return Some(found);
        }
        ArgoptAction::DefaultArgopt => super::ex_docmd_retired::ARGOPT_GETTERS[3],
    };
    Some(
        crate::upcalls_features::reovim_upcall_feat_cmp_expand_generic(
            typed, xp, matches, &getter, false,
        ),
    )
}
pub(super) fn append_command_into(io_buf: &mut [u8], cmd: &[u8]) {
    let cap = io_buf.len();
    if cap == 0 {
        return;
    }
    let mut len = io_buf.iter().position(|&b| b == 0).unwrap_or(cap - 1);
    if cap > 100 && len > cap - 100 {
        let trunc = cap - 100 - crate::value::mbyte::utf_head_off_slice(io_buf, cap - 100);
        if trunc + 4 <= cap {
            io_buf[trunc..trunc + 3].copy_from_slice(b"...");
            io_buf[trunc + 3] = 0;
            len = trunc + 3;
        }
    }
    for &b in b": " {
        if len + 1 < cap {
            io_buf[len] = b;
            len += 1;
        }
    }
    let arabic = reovim_base::live_state::arabic_shaping();
    let mut src = 0usize;
    while src < cmd.len() && len + 5 < cap {
        if cmd[src] == 0xc2 && src + 1 < cmd.len() && cmd[src + 1] == 0xa0 {
            io_buf[len..len + 4].copy_from_slice(b"<a0>");
            len += 4;
            src += 2;
        } else {
            // With its composing characters.
            let char_len = reovim_base::diff_text::cluster_slice(&cmd[src..], arabic);
            if len + char_len + 1 >= cap {
                break;
            }
            io_buf[len..len + char_len].copy_from_slice(&cmd[src..src + char_len]);
            len += char_len;
            src += char_len;
        }
    }
    io_buf[len] = 0;
}

fn format_makeprg_command(program: &[u8], arg: &[u8]) -> Vec<u8> {
    if let Some(replaced) = reovim_base::text::strrep_bytes(program, b"$*", arg) {
        return replaced;
    }
    let mut out = Vec::with_capacity(program.len() + 1 + arg.len());
    out.extend_from_slice(program);
    out.push(b' ');
    out.extend_from_slice(arg);
    out
}

/// Whether the command is one of the four of `:grep`.
#[inline]
fn is_grep(cmdidx: i32) -> bool {
    cmdidx == id(0) || cmdidx == id(1) || cmdidx == id(2) || cmdidx == id(3)
}

/// Whether [`reovim_replace_makeprg`] can have something to do: every command asks this.
#[inline]
pub fn may_run_program(cmdidx: i32) -> bool {
    is_grep(cmdidx) || cmdidx == id(4) || cmdidx == id(5)
}

/// Puts 'makeprg' or 'grepprg' with the argument in place of the line of `:make` or `:grep`; that is
/// the argument then.
pub fn reovim_replace_makeprg(e: &mut ExCommand<'_>) {
    let cmdidx = e.cmdidx;
    let grep = is_grep(cmdidx);
    if !may_run_program(cmdidx) || native::grep_internal(cmdidx) != 0 {
        return;
    }
    let cur = crate::value::window::host::curbuf_live().expect("curbuf is non-null");
    let local = cur.read_cstr_bytes(if grep { buf::GREPPRG } else { buf::MAKEPRG });
    let global = if grep {
        &reovim_base::option_values::GREPPRG
    } else {
        &reovim_base::option_values::MAKEPRG
    }
    .read();
    let program = if local.is_empty() {
        global.to_bytes()
    } else {
        &local
    };
    e.advance_arg(super::arguments::skipwhite_offset(e.arg()));
    let line = format_makeprg_command(program, e.arg());
    crate::message::msg_make_cstr(e.arg_cstr());
    e.replace_line(&line);
}

/// Parses `#` / `#<` / `#N` / `#<N` filename specifiers.
/// Returns `(index, used_bytes, is_oldfiles)`.
fn parse_hash_spec(src: &[u8]) -> (i32, usize, bool) {
    let is_oldfiles = src.get(1) == Some(&b'<');
    let start = if is_oldfiles { 2 } else { 1 };
    let (n, consumed) = reovim_base::text::getdigits_i32_bytes(&src[start..], false, 0);
    let mut used = start + consumed;
    if used == 2 && src.get(1) == Some(&b'-') {
        used = 1;
    }
    (n, used, is_oldfiles)
}

/// The name of `buffer`, whether that is "~", and whether it has one.
fn buffer_name(buffer: LiveBuffer<'_>) -> (Vec<u8>, bool, bool) {
    let named = !buffer.text_ptr(buf::FNAME).is_null();
    let name = buffer.read_cstr_bytes(buf::FNAME).to_vec();
    let tilde = name == b"~";
    (name, tilde, named)
}

/// What the `%`, `#`, `<cword>` and the like at the start of `src` stands for (nvim's `eval_vars()`),
/// with the modifiers behind it. The caller has looked for a backslash in front of it. The text of an
/// error is empty when there is nothing to say or it was said. `empty_error`: a name that is empty is
/// an error.
pub fn reovim_eval_filename(src: &CStr, empty_error: bool) -> Result<SpecialName, &'static CStr> {
    let src_bytes = src.to_bytes();
    let mut found = SpecialName {
        text: None,
        used: 1,
        last_line: false,
        escaped: false,
    };
    let Some((spec, matched_len)) = match_cmdline_variable(src_bytes) else {
        return Ok(found);
    };
    found.used = matched_len;
    if matches!(spec, 2..=4) {
        let word = super::ex_docmd_retired::ident_under_cursor(match spec {
            2 => id(7),
            4 => id(8),
            _ => id(9),
        });
        found.text = Some(word.ok_or(c"")?.0);
        return Ok(found);
    }
    let mut named = true;
    let mut tilde = false;
    let mut skip_mod = false;
    let mut number = [0u8; 65];
    let mut numbered = |value: i32, script: bool| {
        let len = format_number_slice(&mut number, value, script);
        number[..len].to_vec()
    };
    let mut name = match spec {
        0 => {
            let current = crate::value::window::host::curbuf_live().expect("curbuf is non-null");
            let name;
            (name, tilde, named) = buffer_name(current);
            name
        }
        1 if src_bytes.get(1) == Some(&b'#') => {
            found.used = 2;
            found.escaped = true;
            skip_mod = true;
            super::ex_docmd_retired::all_arguments()
        }
        1 => {
            let (n, used, is_oldfiles) = parse_hash_spec(src_bytes);
            found.used = used;
            if is_oldfiles && n != 0 {
                if used < 2 {
                    found.used = 1;
                    return Ok(found);
                }
                let index = n.wrapping_sub(1);
                let Some(name) = super::global::old_file(index) else {
                    crate::message::semsg_fmt(
                        c"E684: List index out of range: %lld",
                        &[crate::message::FormatArg::Signed(index.into())],
                    );
                    return Err(c"");
                };
                name.into_bytes()
            } else {
                if n == 0 && is_oldfiles && used > 1 {
                    found.used = 1;
                }
                let buffer = LiveBuffer::find(crate::value::window::reovim_buflist_findnr(n))
                    .ok_or(filename_error_cstr(0))?;
                found.last_line = true;
                let name;
                (name, tilde, named) = buffer_name(buffer);
                name
            }
        }
        5 => native::cursor_filename(id(11)).ok_or(c"")?,
        10 => {
            let name = afile().ok_or(filename_error_cstr(1))?;
            let name = name.as_c_str();
            name.to_bytes()[crate::paths::retired::offset_in_current_directory(name)..].to_vec()
        }
        11 => {
            let buffer = reovim_base::editor_globals::autocmd_bufnr();
            if buffer <= 0 {
                return Err(filename_error_cstr(2));
            }
            numbered(buffer, false)
        }
        12 => {
            let name = reovim_base::editor_globals::AUTOCMD_MATCH.get();
            let name = name.ok_or(filename_error_cstr(3))?;
            name.as_c_str().to_bytes().to_vec()
        }
        6 | 8 | 9 => {
            let (source, error) = match spec {
                6 => (SourceName::File, 4),
                8 => (SourceName::Stack, 5),
                _ => (SourceName::Script, 6),
            };
            let name = reovim_upcall_rt_estack_sfile(source);
            name.ok_or(filename_error_cstr(error))?.to_bytes().to_vec()
        }
        7 => {
            let line = execution_stack::line();
            if !execution_stack::has_name() || line == 0 {
                return Err(filename_error_cstr(7));
            }
            numbered(line, false)
        }
        13 => {
            let line =
                reovim_base::editor_globals::CURRENT_SCRIPT.get().line + execution_stack::line();
            if line == 0 {
                return Err(filename_error_cstr(8));
            }
            numbered(line, false)
        }
        14 => {
            let script = reovim_base::editor_globals::CURRENT_SCRIPT.id();
            if script <= 0 {
                return Err(filename_error_cstr(9));
            }
            numbered(script, true)
        }
        _ => return Err(c""),
    };
    // A name that is not there can get one from ":p:h".
    let mut valid = named;
    if src_bytes.get(found.used) == Some(&b'<') {
        found.used += 1;
        let tail = name.len() - path_tail_slice(&name).len();
        name.truncate(strip_extension_len(&name, tail));
    } else if !skip_mod {
        let text = CString::new(name).unwrap_or_default();
        let modified = crate::value::fs::modify_fname(&src_bytes[found.used..], tilde, &text);
        found.used += modified.used;
        valid = (if named { id(6) } else { 0 }) | modified.valid == id(6);
        name = modified.text;
    }
    if name.is_empty() || !valid {
        if empty_error {
            return Err(filename_error_cstr(if valid { 11 } else { 10 }));
        }
        return Ok(found);
    }
    found.text = Some(name);
    Ok(found)
}
/// `<afile>`: the autocommand file name, turned into a full path on first use
/// (postponed by the autocommand to avoid the delay when `<afile>` is unused).
fn afile() -> Option<SharedCStr> {
    let name = reovim_base::editor_globals::AUTOCMD_FNAME.get()?;
    if reovim_base::editor_globals::autocmd_fname_full() != 0 {
        return Some(name);
    }
    reovim_base::editor_globals::set_autocmd_fname_full(1);
    let full = crate::paths::resolve::save_full_name_bytes(
        name.as_c_str(),
        false,
        crate::paths::HOST_PATH_FLAGS,
    );
    let full = CStr::from_bytes_until_nul(&full).map_or(&[][..], CStr::to_bytes);
    // Cut to the `xstrlcpy(autocmd_fname, full, MAXPATHL)` capacity.
    let [full_name] = SharedCStr::pack(
        [Some(&full[..full.len().min(native::PATH_SIZE - 1)])],
        |_, _| {},
    );
    let name = full_name.expect("a present name is packed");
    reovim_base::editor_globals::AUTOCMD_FNAME.replace(Some(name.clone()));
    Some(name)
}
/// `text` with each `<sfile>` replaced; `None` after an error.
pub fn reovim_expand_sfile(text: &CStr) -> Option<CString> {
    const SFILE: &[u8] = b"<sfile>";
    let mut out = text.to_bytes().to_vec();
    let mut at = 0;
    while let Some(found) = memchr::memmem::find(&out[at..], SFILE) {
        at += found;
        if at > 0 && out[at - 1] == b'\\' {
            out.remove(at - 1);
            continue;
        }
        let rest = CString::new(&out[at..]).unwrap_or_default();
        match reovim_eval_filename(&rest, true) {
            Err(error) => {
                if !error.is_empty() {
                    crate::message::emsg_cstr(error);
                }
                return None;
            }
            Ok(SpecialName {
                text: Some(name),
                used,
                ..
            }) => {
                let len = name.len();
                out.splice(at..at + used, name);
                at += len;
            }
            Ok(SpecialName { used, .. }) => at += used,
        }
    }
    CString::new(out).ok()
}

/// How many bytes at the start of the argument are the pattern of a `:vimgrep`, in which nothing is
/// expanded and no command ends.
fn skip_grep_pattern(e: &ExCommand<'_>) -> usize {
    if e.first_of_arg() != 0
        && ((15..19).any(|i| e.cmdidx == id(i)) || native::grep_internal(e.cmdidx) != 0)
    {
        find_vimgrep_pattern(e.arg_cstr(), false).map_or(0, |pattern| pattern.next)
    } else {
        0
    }
}

fn is_nextcmd_separator(
    byte: u8,
    cmdidx: i32,
    argt: u32,
    at_arg_start: bool,
    at_at_prefix: bool,
) -> bool {
    (byte == b'"'
        && argt & id(21) as u32 == 0
        && (cmdidx != id(22) || !at_arg_start)
        && (cmdidx != id(23) || !at_at_prefix))
        || (byte == b'|' && !(24..27).any(|i| cmdidx == id(i)))
        || byte == b'\n'
}

/// Ends the argument of `e` before the next command, which it finds.
pub fn reovim_separate_nextcmd(e: &mut ExCommand<'_>) {
    let mut at = skip_grep_pattern(e);
    // Every other byte, also each byte of a longer character, is passed.
    let special = |byte: &u8| matches!(*byte, 22 | b'`' | b'"' | b'|' | b'\n');
    while let Some(passed) = e.arg()[at..].iter().position(special) {
        at += passed;
        let byte = e.arg()[at];
        if byte == 22 {
            if e.argt & (id(19) | id(20)) as u32 != 0 {
                at += 1;
            } else {
                e.drop_arg_byte(at);
            }
            // The byte behind it is no separator.
            if at == e.arg().len() {
                break;
            }
        } else if byte == b'`' && e.arg().get(at + 1) == Some(&b'=') && e.argt & id(20) as u32 != 0
        {
            at += 2;
            at += expression_length(e.argument_text().after(at));
            if at == e.arg().len() {
                break;
            }
        } else if is_nextcmd_separator(
            byte,
            e.cmdidx,
            e.argt,
            at == 0,
            at == 1 && e.first_of_arg() == b'@',
        ) {
            if (!reovim_base::option_values::CPOPTIONS.has_flag(id(27) as u8)
                || e.argt & id(19) as u32 == 0)
                && e.drop_backslash_before(at)
            {
                // The separator is one byte earlier now, or in front of the argument.
                continue;
            }
            e.end_arg_before_next(at);
            if byte == b'"' {
                e.set_next_in_cmd(None);
            }
            break;
        }
        at += 1;
    }
    if e.argt & id(21) as u32 == 0 {
        e.trim_arg_end();
    }
}

fn should_escape_filename_chars(cmdidx: i32, usefilter: i32, argt: u32, escaped: i32) -> bool {
    usefilter == 0
        && escaped == 0
        && !((0..6).any(|i| cmdidx == id(i)) || cmdidx == id(28) || cmdidx == id(29))
        && argt & id(30) as u32 == 0
}

fn should_escape_bang(cmdidx: i32, usefilter: i32) -> bool {
    usefilter != 0 || cmdidx == id(28) || cmdidx == id(29)
}

/// Expands `%`, `#`, `<cword>` and the like, and then wildcards, in the argument of `command`, whose
/// line is replaced. On failure gives the text of the error if there is one; it is empty when the
/// error was reported already.
pub fn reovim_expand_filename(e: &mut ExCommand<'_>) -> Result<(), Option<&'static CStr>> {
    let escaped = |text: &[u8], chars: &[u8]| {
        let arabic = reovim_base::live_state::arabic_shaping();
        crate::text_unicode::escape_chars(text, chars, b'\\', arabic)
    };
    let mut at = skip_grep_pattern(e);
    let mut wild = has_wildcard(&e.arg_cstr()[at..]);
    let special = |byte: &u8| matches!(*byte, b'`' | b'%' | b'#' | b'<');
    while let Some(passed) = e.arg()[at..].iter().position(special) {
        at += passed;
        if e.arg()[at] == b'`' {
            if e.arg().get(at + 1) == Some(&b'=') {
                at += 2;
                at += expression_length(e.argument_text().after(at));
                if e.arg().get(at) != Some(&b'`') {
                    continue;
                }
            }
            at += 1;
            continue;
        }
        let src = &e.arg_cstr()[at..];
        if at > 0 && e.arg()[at - 1] == b'\\' && match_cmdline_variable(src.to_bytes()).is_some() {
            e.drop_arg_byte(at - 1);
            continue;
        }
        let found = reovim_eval_filename(src, true).map_err(Some)?;
        if found.last_line {
            e.set_file_line(id(10));
        }
        let Some(mut name) = found.text else {
            at += found.used;
            continue;
        };
        if name.contains(&b'$') || name.contains(&b'~') {
            let text = CString::new(name).unwrap_or_default();
            name = crate::environment::expand::expand_env_owned(&text);
        }
        if should_escape_filename_chars(e.cmdidx, e.usefilter, e.argt, i32::from(found.escaped)) {
            let chars = native::escape_chars().to_bytes();
            if name.iter().any(|byte| chars.contains(byte)) {
                name = escaped(&name, chars);
            }
        }
        if should_escape_bang(e.cmdidx, e.usefilter) && name.contains(&b'!') {
            name = escaped(&name, b"!");
        }
        e.replace_in_arg(at, found.used, &name);
        at += name.len();
    }
    if e.argt & id(30) as u32 == 0 || e.usefilter != 0 {
        return Ok(());
    }
    if wild && (e.arg().contains(&b'$') || e.arg().contains(&b'~')) {
        let mut expanded = vec![0; native::PATH_SIZE];
        let source = e.arg_cstr().to_bytes_with_nul();
        crate::environment::expand::expand_env_into(source, &mut expanded, true, true, None);
        let text = CStr::from_bytes_until_nul(&expanded).unwrap_or_default();
        wild = has_wildcard(text);
        e.replace_in_arg(0, e.arg().len(), text.to_bytes());
    }
    if !cfg!(unix) || !wild {
        e.edit_arg(|text| {
            crate::text::halve_in_place(text, crate::text::rem_backslash);
            ((), 0)
        });
    }
    if wild {
        let flags = id(31)
            + if reovim_base::option_values::WILDIGNORECASE.get() {
                id(32)
            } else {
                0
            };
        let expanded = crate::upcalls_features::reovim_upcall_feat_cmp_expand_text(
            id(33),
            e.arg_cstr(),
            flags,
            id(34),
        );
        let expanded = expanded.ok_or(None)?;
        e.replace_in_arg(0, e.arg().len(), expanded.to_bytes());
    }
    Ok(())
}

/// The function of 'findfunc': the one of the current buffer, or else the global one.
fn find_callback() -> HeldCallback {
    let buffer = crate::value::window::host::curbuf_live().expect("curbuf is non-null");
    let owner = if buffer.read_cstr_bytes(buf::FIND_FUNCTION).is_empty() {
        CallbackOwner::Global
    } else {
        CallbackOwner::Buffer(BufferNumber::of(buffer))
    };
    option_callbacks::callback(owner, CallbackUse::Find)
}
fn call_findfunc(pattern: &CStr, complete: bool) -> Option<OwnedList> {
    let mut args = [
        Value::new(TypedPayload::Text(pattern.as_ptr().cast_mut().cast())),
        Value::new(TypedPayload::Bool(i32::from(complete))),
        Value::unknown(),
    ];
    let lock = reovim_base::live_state::TextLock::enter();
    let option = super::ex_docmd_retired::get_option(id(35));
    let script = reovim_base::editor_globals::CURRENT_SCRIPT.enter(option.context.get());
    let cb = find_callback();
    let mut result = Value::unknown();
    let status = crate::value::expression::evaluator::callback_call(&cb, &mut args, &mut result);
    drop(script);
    drop(lock);
    let mut list = None;
    if status {
        if result.kind == LIST {
            let copy_id = super::ex_docmd_retired::get_copyID();
            list = result.as_list_mut().and_then(|names| names.copy(copy_id));
        } else {
            emsg_cstr(filename_error_cstr(12));
        }
        TypvalMut::from_mut(&mut result).clear();
    }
    list
}

fn collect_list_strings<'a>(list: ListRef<'a>) -> Vec<&'a [u8]> {
    list.iter().filter_map(|item| item.as_str_bytes()).collect()
}

/// The names that `'findfunc'` gives for `pattern`, or `None` when it gives no list or an empty one.
pub fn reovim_expand_findfunc(pattern: &CStr) -> Option<FoundNames> {
    let list = call_findfunc(pattern, true)?;
    let names = ListRef::from_ref(&list);
    (!names.is_empty()).then(|| {
        let mut found = FoundNames::with_room(names.len() as usize);
        for name in collect_list_strings(names) {
            found.push(name);
        }
        found
    })
}

fn format_findfunc_error(more: bool, pattern: &[u8]) -> Option<std::ffi::CString> {
    use crate::paths::file_search::{E_CANT_FIND_FILE, E_NO_MORE_FILE};
    let template = if more {
        E_NO_MORE_FILE
    } else {
        E_CANT_FIND_FILE
    }
    .to_bytes();
    let at = template.windows(2).position(|w| w == b"%s")?;
    let mut msg = Vec::with_capacity(template.len() + pattern.len());
    msg.extend_from_slice(&template[..at]);
    msg.extend_from_slice(pattern);
    msg.extend_from_slice(&template[at + 2..]);
    std::ffi::CString::new(msg).ok()
}

/// Invokes `'findfunc'` for `pattern` and returns the 1-based `count`-th match as NUL-terminated bytes.
pub(crate) fn findfunc_file(pattern: &[u8], count: i32) -> Option<CString> {
    let mut pat_buf = Vec::with_capacity(pattern.len() + 1);
    pat_buf.extend_from_slice(pattern);
    pat_buf.push(0);
    let pat_cstr = CStr::from_bytes_until_nul(&pat_buf).unwrap_or(c"");
    let list = call_findfunc(pat_cstr, false);
    let n = list.as_ref().map_or(0, |list| list.len());
    if n == 0 || count > n {
        if let Some(msg) = format_findfunc_error(n != 0, pattern) {
            emsg_cstr(&msg);
        }
        return None;
    }
    let text = list
        .as_ref()
        .and_then(|list| list.find(count - 1))
        .and_then(|found| TypvalRef::from_ref(found).as_str_bytes())?;
    CString::new(text).ok()
}
pub(crate) extern "C" fn reovim_set_findfunc(optset: &mut OptionSet<'_>) -> *const u8 {
    let buffer = CallbackOwner::Buffer(BufferNumber::of(optset.buffer.as_ref()));
    let set = if optset.flags & id(36) != 0 {
        option_callbacks::set_named(buffer, CallbackUse::Find, &optset.text().read())
    } else {
        let text = reovim_base::option_values::FINDFUNC.read();
        let set = option_callbacks::set_named(CallbackOwner::Global, CallbackUse::Find, &text);
        if optset.flags & id(37) == 0 {
            option_callbacks::set(buffer, CallbackUse::Find, HeldCallback::NONE);
        }
        set
    };
    if !set {
        return filename_error_text(13);
    }
    let option = optset.text();
    let name = super::ex_docmd_retired::scriptlocal_function_name(option.read().as_ref());
    if let Some(name) = name {
        drop(option.replace(OptionText::copy_of(name.to_bytes())));
    }
    ptr::null()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_number_slice_handles_plain_negative_and_snr() {
        let mut buf = [0u8; 32];
        let n = format_number_slice(&mut buf, 42, false);
        assert_eq!(&buf[..n], b"42");
        assert_eq!(buf[n], 0);

        let n = format_number_slice(&mut buf, -7, false);
        assert_eq!(&buf[..n], b"-7");

        let n = format_number_slice(&mut buf, i32::MIN, false);
        assert_eq!(&buf[..n], b"-2147483648");

        let n = format_number_slice(&mut buf, 12, true);
        assert_eq!(&buf[..n], b"<SNR>12_");

        let mut small = [0xFFu8; 6];
        let n = format_number_slice(&mut small, 12, true);
        assert_eq!(n, 5);
        assert_eq!(&small, b"<SNR>\0");
    }

    #[test]
    fn match_cmdline_variable_recognizes_all_specifiers() {
        assert_eq!(match_cmdline_variable(b"%:p"), Some((0, 1)));
        assert_eq!(match_cmdline_variable(b"#2"), Some((1, 1)));
        assert_eq!(match_cmdline_variable(b"<cword>"), Some((2, 7)));
        assert_eq!(match_cmdline_variable(b"<cWORD>x"), Some((3, 7)));
        assert_eq!(match_cmdline_variable(b"<sfile>:h"), Some((6, 7)));
        assert_eq!(match_cmdline_variable(b"<SID>foo"), Some((14, 5)));
        assert_eq!(match_cmdline_variable(b"<unknown>"), None);
        assert_eq!(match_cmdline_variable(b""), None);
    }

    #[test]
    fn argopt_value_getter_index_matches_suffixes() {
        assert_eq!(argopt_value_getter_index(b"e ++ff"), Some(0));
        assert_eq!(argopt_value_getter_index(b"e ++fileformat"), Some(0));
        assert_eq!(argopt_value_getter_index(b"e ++enc"), Some(1));
        assert_eq!(argopt_value_getter_index(b"e ++encoding"), Some(1));
        assert_eq!(argopt_value_getter_index(b"e ++bad"), Some(2));
        assert_eq!(argopt_value_getter_index(b"e ++bin"), None);
        assert_eq!(argopt_value_getter_index(b""), None);
    }

    #[test]
    fn append_command_into_formats_nbsp_utf8_and_truncation() {
        let mut buf = [0u8; 64];
        buf[..4].copy_from_slice(b"E492");
        append_command_into(&mut buf, b"foo\xc2\xa0bar");
        let end = buf.iter().position(|&b| b == 0).unwrap();
        assert_eq!(&buf[..end], b"E492: foo<a0>bar");

        let mut long_buf = [0u8; 120];
        long_buf[..25].fill(b'x');
        append_command_into(&mut long_buf, b"cmd");
        let end = long_buf.iter().position(|&b| b == 0).unwrap();
        assert_eq!(&long_buf[..end], b"xxxxxxxxxxxxxxxxxxxx...: cmd");
    }

    #[test]
    fn strip_extension_len_strips_only_after_tail_offset() {
        assert_eq!(strip_extension_len(b"dir.d/file.txt", 6), 10);
        assert_eq!(strip_extension_len(b"dir.d/file", 6), 10);
        assert_eq!(strip_extension_len(b"a.b.c", 0), 3);
    }

    #[test]
    fn classify_argopt_routes_eq_ff_and_default() {
        assert_eq!(
            classify_argopt(Some(b"e ++ff="), 0, b""),
            ArgoptAction::ValueGetter(0)
        );
        assert_eq!(
            classify_argopt(Some(b"e ++encoding="), 3, b"utf"),
            ArgoptAction::ValueGetter(1)
        );
        assert_eq!(
            classify_argopt(Some(b"e ++unknown="), 0, b""),
            ArgoptAction::None
        );
        assert_eq!(
            classify_argopt(Some(b"e ++"), 2, b"ff"),
            ArgoptAction::FileFormatEquals
        );
        assert_eq!(
            classify_argopt(None, 3, b"enc"),
            ArgoptAction::DefaultArgopt
        );
    }

    #[test]
    fn format_makeprg_command_substitutes_dollar_star_or_appends() {
        assert_eq!(
            format_makeprg_command(b"rg --vimgrep $* --json", b"needle"),
            b"rg --vimgrep needle --json"
        );
        assert_eq!(format_makeprg_command(b"make", b"-j4"), b"make -j4");
    }

    #[test]
    fn parse_hash_spec_handles_alternate_and_oldfiles() {
        assert_eq!(parse_hash_spec(b"#"), (0, 1, false));
        assert_eq!(parse_hash_spec(b"#12x"), (12, 3, false));
        assert_eq!(parse_hash_spec(b"#<3"), (3, 3, true));
        assert_eq!(parse_hash_spec(b"#<0"), (0, 3, true));
        assert_eq!(parse_hash_spec(b"#-4"), (-4, 3, false));
        assert_eq!(parse_hash_spec(b"#-x"), (0, 1, false));
    }

    #[test]
    fn collect_list_strings_filters_non_strings_without_unsafe() {
        use crate::value::NUMBER;
        let s1 = b"alpha.rs\0";
        let s2 = b"beta.rs\0";
        let mut list = crate::value::List::default();
        for payload in [
            TypedPayload::Text(s1.as_ptr().cast_mut()),
            TypedPayload::Number(99),
            TypedPayload::Text(s2.as_ptr().cast_mut()),
            TypedPayload::Text(ptr::null_mut()),
        ] {
            list.append_owned(Value::new(payload));
        }
        let collected = collect_list_strings(ListRef::from_ref(&list));
        assert_eq!(
            collected,
            vec![
                b"alpha.rs".as_slice(),
                b"beta.rs".as_slice(),
                b"".as_slice()
            ]
        );
    }

    #[test]
    fn format_findfunc_error_formats_and_rejects_interior_nul() {
        assert_eq!(
            format_findfunc_error(false, b"foo.rs").as_deref(),
            Some(c"E345: Can't find file \"foo.rs\" in path")
        );
        assert_eq!(
            format_findfunc_error(true, b"foo.rs").as_deref(),
            Some(c"E347: No more file \"foo.rs\" found in path")
        );
        assert!(format_findfunc_error(false, b"foo\0bar").is_none());
    }
}
